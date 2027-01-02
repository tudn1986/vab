use super::*;

impl Db {
    pub(crate) async fn list_employees(
        &self,
        _actor: &Actor,
        month: Option<&str>,
    ) -> Result<Vec<EmployeeView>, AppError> {
        let month = match month.filter(|m| !m.is_empty()) {
            Some(m) => month_arg(m)?,
            None => today_month(),
        };
        let mut r = self.read().await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[EMP_SELECT, " ORDER BY o.code"]))
            .fetch_all(&mut *r)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for row in &rows {
            let m = master_of(row)?;
            let n = dependents_in(&mut r, m.id, month).await?;
            out.push(m.view(n)?);
        }
        Ok(out)
    }

    pub(crate) async fn get_employee(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<EmployeeDetail, AppError> {
        let mut r = self.read().await?;
        let m = master_by_id(&mut r, id).await?;
        let n = dependents_in(&mut r, id, today_month()).await?;
        type DepRow = (
            i64,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            Option<String>,
        );
        let rows: Vec<DepRow> = sqlx::query_as(
            "SELECT id, name, relation, tax_code, birth_date, id_type, id_number, from_month, to_month FROM dependent \
             WHERE employee_id = ?1 ORDER BY from_month, id",
        )
        .bind(id)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(EmployeeDetail {
            employee: m.view(n)?,
            dependents: rows
                .into_iter()
                .map(
                    |(
                        id,
                        name,
                        relation,
                        tax_code,
                        birth_date,
                        id_type,
                        id_number,
                        from_month,
                        to_month,
                    )| DependentView {
                        id,
                        name,
                        relation,
                        tax_code,
                        birth_date,
                        id_type,
                        id_number,
                        from_month,
                        to_month,
                    },
                )
                .collect(),
        })
    }

    pub(crate) async fn add_employee(
        &self,
        actor: &Actor,
        input: &EmployeeInput,
    ) -> Result<EmployeeView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            add_employee_in_tx(c, actor, input).await
        })
    }

    pub(crate) async fn add_employee_as(
        &self,
        actor: &Actor,
        input: &EmployeeEdit,
    ) -> Result<EmployeeView, AppError> {
        let elsewhere = elsewhere_arg(input.deduct_elsewhere_from.as_deref())?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let v = add_employee_in_tx(c, actor, &input.employee).await?;
            set_elsewhere(c, v.id, elsewhere.as_ref()).await?;
            master_by_id(c, v.id).await?.view(0)
        })
    }

    pub(crate) async fn employees_import(
        &self,
        actor: &Actor,
        rows: &[EmployeeInput],
    ) -> Result<usize, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            for (i, r) in rows.iter().enumerate() {
                add_employee_in_tx(c, actor, r).await.map_err(|mut e| {
                    e.message_vi = format!("Dòng {}: {}", i + 2, e.message_vi);
                    e
                })?;
            }
            Ok::<usize, AppError>(rows.len())
        })
    }

    pub(crate) async fn update_employee(
        &self,
        actor: &Actor,
        id: i64,
        input: &EmployeeInput,
    ) -> Result<EmployeeView, AppError> {
        let edit = EmployeeEdit {
            employee: input.clone(),
            deduct_elsewhere_from: None,
        };
        self.update_employee_as(actor, id, &edit).await
    }

    pub(crate) async fn update_employee_as(
        &self,
        actor: &Actor,
        id: i64,
        edit: &EmployeeEdit,
    ) -> Result<EmployeeView, AppError> {
        let input = &edit.employee;
        let f = employee_fields(input)?;
        let elsewhere = elsewhere_arg(edit.deduct_elsewhere_from.as_deref())?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let m = master_by_id(c, id).await?;
            sqlx::query(
                "UPDATE employee SET group_code = ?1, pit_mode = ?2, insured = ?3, unemployment = ?4, union_member = ?5, \
                 base_salary = ?6, insurance_salary = ?7, start_date = ?8, end_date = ?9, note = ?10, id_number = ?12, bhxh_no = ?13 WHERE id = ?11",
            )
            .bind(&f.group)
            .bind(&f.pit_mode)
            .bind(i64::from(f.insured))
            .bind(i64::from(f.unemployment))
            .bind(i64::from(f.union_member))
            .bind(f.base_salary)
            .bind(f.insurance_salary)
            .bind(d2s(input.start_date))
            .bind(input.end_date.map(d2s))
            .bind(input.note.trim())
            .bind(id)
            .bind(&f.id_number)
            .bind(&f.bhxh_no)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE accounting_object SET name = ?1, tax_code = ?2 WHERE id = ?3")
                .bind(input.name.trim())
                .bind(&input.tax_code)
                .bind(&m.object)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            set_elsewhere(c, id, elsewhere.as_ref()).await?;
            let before = m.audit_fields();
            let m = master_by_id(c, id).await?;
            audit::append_change(
                c,
                &actor.username,
                "employee_updated",
                &m.code,
                &before,
                &m.audit_fields(),
            )
            .await?;
            let n = dependents_in(c, id, today_month()).await?;
            m.view(n)
        })
    }

    pub(crate) async fn delete_employee(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let m = master_by_id(c, id).await?;
            let n: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM payroll_line WHERE employee_id = ?1")
                    .bind(id)
                    .fetch_one(&mut *c)
                    .await
                    .map_err(db)?;
            if n > 0 {
                return Err(AppError::conflict(
                    "employee_in_use",
                    "Nhân viên đã có trên bảng lương, không xóa được. Hãy nhập ngày nghỉ việc.",
                ));
            }
            let accounts: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT a.code FROM ledger_line l JOIN ledger_entry en ON en.id = l.entry_id \
                 JOIN account a ON a.id = l.account_id WHERE l.object_id = ?1 AND en.voided = 0 ORDER BY a.code",
            )
            .bind(&m.object)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            if !accounts.is_empty() {
                return Err(AppError::conflict(
                    "employee_in_use",
                    format!(
                        "{} ({}) còn phát sinh trên sổ cái, tài khoản {}. Xóa hồ sơ thì sổ theo dõi tạm ứng, lương không còn khớp sổ cái. Hãy giữ hồ sơ và nhập ngày nghỉ việc.",
                        m.code,
                        m.name,
                        accounts.join(", ")
                    ),
                ));
            }
            let settled: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM advance_settlement WHERE employee_id = ?1",
            )
            .bind(&m.object)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if settled > 0 {
                return Err(AppError::conflict(
                    "employee_in_use",
                    format!(
                        "{} ({}) còn phiếu quyết toán tạm ứng, không xóa được. Hãy giữ hồ sơ và nhập ngày nghỉ việc.",
                        m.code, m.name
                    ),
                ));
            }
            for sql in [
                "DELETE FROM attendance WHERE employee_id = ?1",
                "DELETE FROM dependent WHERE employee_id = ?1",
                "DELETE FROM employee_leave WHERE employee_id = ?1",
                "DELETE FROM pit_authorization WHERE employee_id = ?1",
                "DELETE FROM employee_pit_year WHERE employee_id = ?1",
                "DELETE FROM salary_advance_doc WHERE employee_id = ?1",
                "DELETE FROM employee WHERE id = ?1",
            ] {
                sqlx::query(sql)
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
            }
            audit::append(c, &actor.username, "employee_deleted", &m.code, "").await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn add_dependent(
        &self,
        actor: &Actor,
        employee: i64,
        input: &DependentInput,
    ) -> Result<EmployeeDetail, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            add_dependent_in_tx(c, actor, employee, input).await
        })?;
        self.get_employee(actor, employee).await
    }

    pub(crate) async fn dependents_import(
        &self,
        actor: &Actor,
        rows: &[DependentImportRow],
    ) -> Result<usize, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            for (i, r) in rows.iter().enumerate() {
                one_dependent(c, actor, r).await.map_err(|mut e| {
                    e.message_vi = format!("Dòng {}: {}", i + 2, e.message_vi);
                    e
                })?;
            }
            Ok::<usize, AppError>(rows.len())
        })
    }

    pub(crate) async fn update_dependent(
        &self,
        actor: &Actor,
        id: i64,
        input: &DependentInput,
    ) -> Result<EmployeeDetail, AppError> {
        let f = dependent_fields(input)?;
        let employee = in_tx!(self, |tx| {
            let c = tx.c();
            let old = dependent_by_id(c, id).await?;
            let m = master_by_id(c, old.employee).await?;
            let lost: Vec<String> = posted_months(c, old.employee, &old.from, old.to.as_deref())
                .await?
                .into_iter()
                .filter(|mo| *mo < f.from.to_string() || f.to.is_some_and(|t| *mo > t.to_string()))
                .collect();
            if !lost.is_empty() {
                return Err(AppError::conflict(
                    "payroll_posted",
                    format!(
                        "{} đã được giảm trừ ở bảng lương đã ghi sổ tháng {}, nên khoảng tháng phải gồm các tháng này. Muốn thôi giảm trừ, hãy chọn Đến tháng từ {} trở đi.",
                        old.name,
                        months_text(&lost)?,
                        vn_month(month_arg(lost.last().expect("not empty"))?),
                    ),
                ));
            }
            no_double_dependent(c, &m, Some(id), input, &f).await?;
            sqlx::query(
                "UPDATE dependent SET name = ?2, relation = ?3, tax_code = ?4, from_month = ?5, to_month = ?6, birth_date = ?7, \
                 id_type = ?8, id_number = ?9 WHERE id = ?1",
            )
            .bind(id)
            .bind(input.name.trim())
            .bind(input.relation.trim())
            .bind(&input.tax_code)
            .bind(f.from.to_string())
            .bind(f.to.map(|t| t.to_string()))
            .bind(&f.birth)
            .bind(&f.id_type)
            .bind(&f.id_number)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let new = dependent_by_id(c, id).await?;
            audit::append_change(
                c,
                &actor.username,
                "dependent_updated",
                &format!("{} {}", m.code, old.name),
                &old.audit_fields(),
                &new.audit_fields(),
            )
            .await?;
            Ok::<i64, AppError>(old.employee)
        })?;
        self.get_employee(actor, employee).await
    }

    pub(crate) async fn delete_dependent(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = dependent_by_id(c, id).await?;
            let m = master_by_id(c, old.employee).await?;
            let used = posted_months(c, old.employee, &old.from, old.to.as_deref()).await?;
            if !used.is_empty() {
                return Err(AppError::conflict(
                    "payroll_posted",
                    format!(
                        "{} đã được giảm trừ cho {} ở bảng lương đã ghi sổ tháng {}, không xóa được. Hãy sửa dòng này và nhập Đến tháng để thôi giảm trừ.",
                        old.name,
                        m.code,
                        months_text(&used)?
                    ),
                ));
            }
            sqlx::query("DELETE FROM dependent WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "dependent_deleted",
                &m.code,
                &format!("{} {}", old.name, old.span()?),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

struct SavedDependent {
    employee: i64,
    name: String,
    relation: String,
    tax_code: String,
    birth: String,
    id_type: String,
    id_number: String,
    from: String,
    to: Option<String>,
}

impl SavedDependent {
    fn span(&self) -> Result<String, AppError> {
        Ok(span_text(
            month_arg(&self.from)?,
            self.to.as_deref().map(month_arg).transpose()?,
        ))
    }

    fn audit_fields(&self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name, "relation": self.relation, "tax_code": self.tax_code, "birth_date": self.birth,
            "id_type": self.id_type, "id_number": self.id_number, "from_month": self.from, "to_month": self.to,
        })
    }
}

async fn dependent_by_id(c: &mut SqliteConnection, id: i64) -> Result<SavedDependent, AppError> {
    let r = sqlx::query(
        "SELECT employee_id, name, relation, tax_code, birth_date, id_type, id_number, from_month, to_month \
         FROM dependent WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| AppError::not_found("người phụ thuộc"))?;
    Ok(SavedDependent {
        employee: col(&r, "employee_id")?,
        name: col(&r, "name")?,
        relation: col(&r, "relation")?,
        tax_code: col(&r, "tax_code")?,
        birth: col(&r, "birth_date")?,
        id_type: col(&r, "id_type")?,
        id_number: col(&r, "id_number")?,
        from: col(&r, "from_month")?,
        to: col(&r, "to_month")?,
    })
}

async fn posted_months(
    c: &mut SqliteConnection,
    employee: i64,
    from: &str,
    to: Option<&str>,
) -> Result<Vec<String>, AppError> {
    sqlx::query_scalar(
        "SELECT r.month FROM payroll_line l JOIN payroll_run r ON r.id = l.run_id \
         WHERE l.employee_id = ?1 AND r.status = 'posted' AND l.pit_mode = 'progressive' AND l.dependents > 0 \
           AND r.month >= ?2 AND (?3 IS NULL OR r.month <= ?3) ORDER BY r.month",
    )
    .bind(employee)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *c)
    .await
    .map_err(db)
}

fn months_text(months: &[String]) -> Result<String, AppError> {
    let list = months
        .iter()
        .map(|m| Ok(vn_month(month_arg(m)?)))
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(list.join(", "))
}

fn elsewhere_arg(raw: Option<&str>) -> Result<Option<Option<Month>>, AppError> {
    raw.map(|s| {
        let s = s.trim();
        if s.is_empty() {
            Ok(None)
        } else {
            month_arg(s).map(Some)
        }
    })
    .transpose()
}

async fn set_elsewhere(
    c: &mut SqliteConnection,
    id: i64,
    from: Option<&Option<Month>>,
) -> Result<(), AppError> {
    let Some(from) = from else {
        return Ok(());
    };
    sqlx::query("UPDATE employee SET deduct_elsewhere_from = ?2 WHERE id = ?1")
        .bind(id)
        .bind(from.map(|m| m.to_string()))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

const SALARY_FIELDS: [&str; 17] = [
    "base_salary",
    "insurance_salary",
    "salary",
    "taxable_other",
    "exempt_other",
    "advance",
    "income_elsewhere",
    "tax_elsewhere",
    "emp_bhxh",
    "emp_bhyt",
    "emp_bhtn",
    "union_due",
    "er_bhxh",
    "er_tnld",
    "er_bhyt",
    "er_bhtn",
    "er_kpcd",
];

const ID_FIELDS: [&str; 3] = ["tax_code", "id_number", "bhxh_no"];

pub(crate) fn mask_salary_audit(actor: &Actor, kind: &str, detail: String) -> String {
    use vab_domain::permission::{Action, Function};
    let pay = actor.has(Function::Payroll, Action::USE);
    let people = actor.has(Function::Employees, Action::USE);
    match kind {
        "employee_updated"
        | "payroll_line_saved"
        | "payroll_insurance_set"
        | "pit_months_set"
        | "dependent_updated"
            if !(pay && people) =>
        {
            let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&detail) else {
                return detail;
            };
            let hidden = SALARY_FIELDS
                .iter()
                .filter(|_| !pay)
                .chain(ID_FIELDS.iter().filter(|_| !people));
            for field in hidden {
                if let Some(change) = v.get_mut(field).and_then(|x| x.as_object_mut()) {
                    for side in change.values_mut() {
                        *side = "***".into();
                    }
                }
            }
            v.to_string()
        }
        "tax_override_pit" if !(pay && people) => {
            let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&detail) else {
                return detail;
            };
            if let Some(change) = v.get_mut("value").and_then(|x| x.as_object_mut()) {
                for side in change.values_mut() {
                    *side = "***".into();
                }
            }
            v.to_string()
        }
        "payroll_deductions_set" if !pay => match detail.rsplit_once(' ') {
            Some((code, _)) => format!("{code} ***"),
            None => detail,
        },
        _ => detail,
    }
}
