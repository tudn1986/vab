use super::*;

pub(super) struct Master {
    pub(super) id: i64,
    pub(super) object: Vec<u8>,
    pub(super) code: String,
    pub(super) name: String,
    pub(super) tax_code: String,
    pub(super) id_number: String,
    pub(super) bhxh_no: String,
    pub(super) group: String,
    pub(super) pit_mode: String,
    pub(super) insured: bool,
    pub(super) unemployment: bool,
    pub(super) union_member: bool,
    pub(super) base_salary: i64,
    pub(super) insurance_salary: i64,
    pub(super) start: String,
    pub(super) end: Option<String>,
    pub(super) note: String,
    pub(super) deduct_elsewhere_from: Option<String>,
    pub(super) position: String,
    pub(super) dept: String,
    pub(super) dept_name: String,
    pub(super) catalog_active: bool,
    pub(super) suspended: Option<&'static str>,
    pub(super) fixed_insurance: Option<pr::Insurance>,
}

fn text_of(r: &SqliteRow, n: &str) -> Result<String, AppError> {
    use sqlx::Row;
    Ok(r.try_get::<Option<String>, _>(n)
        .unwrap_or_default()
        .unwrap_or_default())
}

pub(super) fn master_of(r: &SqliteRow) -> Result<Master, AppError> {
    let flag = |n: &str| -> Result<bool, AppError> { Ok(col::<i64>(r, n)? != 0) };
    Ok(Master {
        id: col(r, "id")?,
        object: col(r, "object_id")?,
        code: col(r, "code")?,
        name: col(r, "name")?,
        tax_code: col(r, "tax_code")?,
        id_number: col(r, "id_number")?,
        bhxh_no: col(r, "bhxh_no")?,
        group: col(r, "group_code")?,
        pit_mode: col(r, "pit_mode")?,
        insured: flag("insured")?,
        unemployment: flag("unemployment")?,
        union_member: flag("union_member")?,
        base_salary: col(r, "base_salary")?,
        insurance_salary: col(r, "insurance_salary")?,
        start: col(r, "start_date")?,
        end: col(r, "end_date")?,
        note: col(r, "note")?,
        deduct_elsewhere_from: col(r, "deduct_elsewhere_from")?,
        position: text_of(r, "position")?,
        dept: text_of(r, "dept")?,
        dept_name: text_of(r, "dept_name")?,
        catalog_active: flag("catalog_active")?,
        suspended: None,
        fixed_insurance: None,
    })
}

pub(super) async fn master_by_id(c: &mut SqliteConnection, id: i64) -> Result<Master, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[EMP_SELECT, " WHERE e.id = ?1"]))
        .bind(id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("nhân viên"))?;
    master_of(&r)
}

pub(super) async fn master_by_code(
    c: &mut SqliteConnection,
    code: &str,
) -> Result<Master, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[EMP_SELECT, " WHERE o.code = ?1"]))
        .bind(code)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| bad(format!("Không có nhân viên mã {code}.")))?;
    master_of(&r)
}

pub(super) struct DependentFields {
    pub(super) from: Month,
    pub(super) to: Option<Month>,
    pub(super) birth: String,
    pub(super) id_type: String,
    pub(super) id_number: String,
}

pub(super) fn dependent_fields(input: &DependentInput) -> Result<DependentFields, AppError> {
    if input.name.trim().is_empty() {
        return Err(bad("Phải nhập họ tên người phụ thuộc."));
    }
    let from = month_arg(&input.from_month)?;
    let to = input
        .to_month
        .as_deref()
        .filter(|m| !m.is_empty())
        .map(month_arg)
        .transpose()?;
    if to.is_some_and(|t| t < from) {
        return Err(bad("Tháng kết thúc không được trước tháng bắt đầu."));
    }
    let birth = input.birth_date.trim();
    if !birth.is_empty() && s2d(birth).is_err() {
        return Err(bad("Ngày sinh người phụ thuộc phải có dạng yyyy-MM-dd."));
    }
    let id_type = input.id_type.trim();
    if !id_type.is_empty() && !ID_TYPES.contains(&id_type) {
        return Err(bad(
            "Loại giấy tờ phải là cccd (căn cước công dân), passport (hộ chiếu), birth_cert (giấy khai sinh) hoặc để trống.",
        ));
    }
    Ok(DependentFields {
        from,
        to,
        birth: birth.to_owned(),
        id_type: id_type.to_owned(),
        id_number: id_number_arg(&input.id_number)?,
    })
}

pub(super) fn span_text(from: Month, to: Option<Month>) -> String {
    match to {
        Some(t) => format!("từ {} đến {}", vn_month(from), vn_month(t)),
        None => format!("từ {}", vn_month(from)),
    }
}

pub(super) async fn no_double_dependent(
    c: &mut SqliteConnection,
    m: &Master,
    except: Option<i64>,
    input: &DependentInput,
    f: &DependentFields,
) -> Result<(), AppError> {
    let name = input
        .name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    type Raw = (
        i64,
        i64,
        String,
        String,
        String,
        String,
        Option<String>,
        String,
    );
    let rows: Vec<Raw> = sqlx::query_as(
        "SELECT d.id, d.employee_id, d.name, d.tax_code, d.id_number, d.from_month, d.to_month, o.code \
         FROM dependent d JOIN employee e ON e.id = d.employee_id JOIN accounting_object o ON o.id = e.object_id \
         WHERE (d.to_month IS NULL OR d.to_month >= ?1) AND (?2 IS NULL OR d.from_month <= ?2) ORDER BY d.id",
    )
    .bind(f.from.to_string())
    .bind(f.to.map(|t| t.to_string()))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (id, employee, other, tax_code, id_number, from, to, code) in rows {
        if except == Some(id) {
            continue;
        }
        let same_id = (!input.tax_code.is_empty() && tax_code == input.tax_code)
            || (!f.id_number.is_empty() && id_number.eq_ignore_ascii_case(&f.id_number));
        let same_name = other
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
            == name;
        if !(same_id || (employee == m.id && same_name)) {
            continue;
        }
        let to = to.as_deref().map(month_arg).transpose()?;
        let span = span_text(month_arg(&from)?, to);
        return Err(AppError::conflict(
            "object_exists",
            if employee == m.id {
                format!(
                    "{} đã có người phụ thuộc {other} {span}. Không thêm lần hai: hãy sửa dòng đã có, hoặc chọn khoảng tháng không trùng.",
                    m.code
                )
            } else {
                format!(
                    "Người phụ thuộc {other} đang được giảm trừ ở nhân viên {code} {span}. Mỗi người phụ thuộc chỉ giảm trừ cho một người trong cùng tháng: hãy kết thúc giảm trừ ở {code} trước, hoặc chọn khoảng tháng không trùng."
                )
            },
        ));
    }
    Ok(())
}

pub(super) async fn add_dependent_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    employee: i64,
    input: &DependentInput,
) -> Result<(), AppError> {
    let f = dependent_fields(input)?;
    let m = master_by_id(c, employee).await?;
    no_double_dependent(c, &m, None, input, &f).await?;
    sqlx::query(
        "INSERT INTO dependent (employee_id, name, relation, tax_code, from_month, to_month, created_by, created_at, \
         birth_date, id_type, id_number) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
    )
    .bind(employee)
    .bind(input.name.trim())
    .bind(input.relation.trim())
    .bind(&input.tax_code)
    .bind(f.from.to_string())
    .bind(f.to.map(|t| t.to_string()))
    .bind(&actor.username)
    .bind(t2s(now()))
    .bind(&f.birth)
    .bind(&f.id_type)
    .bind(&f.id_number)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        "dependent_added",
        &m.code,
        &format!("{} {}", input.name.trim(), span_text(f.from, f.to)),
    )
    .await?;
    Ok(())
}

pub(super) async fn one_dependent(
    c: &mut SqliteConnection,
    actor: &Actor,
    r: &DependentImportRow,
) -> Result<(), AppError> {
    let m = master_by_code(c, &r.employee_code).await?;
    let from = month_arg(&r.dependent.from_month)?;
    let dup: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dependent WHERE employee_id = ?1 AND name = ?2 AND from_month = ?3",
    )
    .bind(m.id)
    .bind(r.dependent.name.trim())
    .bind(from.to_string())
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if dup > 0 {
        return Err(bad(format!(
            "{} đã có người phụ thuộc {} từ tháng {}.",
            m.code,
            r.dependent.name.trim(),
            vn_month(from)
        )));
    }
    add_dependent_in_tx(c, actor, m.id, &r.dependent).await
}

pub(super) async fn dependents_in(
    c: &mut SqliteConnection,
    emp: i64,
    month: Month,
) -> Result<u32, AppError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dependent WHERE employee_id = ?1 AND from_month <= ?2 \
         AND (to_month IS NULL OR to_month >= ?2)",
    )
    .bind(emp)
    .bind(month.to_string())
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(u32::try_from(n).unwrap_or(0))
}

pub(super) fn today_month() -> Month {
    Month::of(vab_domain::dates::business_today())
}

impl Master {
    pub(super) fn view(&self, dependents: u32) -> Result<EmployeeView, AppError> {
        let active = match &self.end {
            None => true,
            Some(e) => s2d(e)? >= vab_domain::dates::business_today(),
        };
        Ok(EmployeeView {
            id: self.id,
            code: self.code.clone(),
            name: self.name.clone(),
            tax_code: self.tax_code.clone(),
            id_number: self.id_number.clone(),
            bhxh_no: self.bhxh_no.clone(),
            group: self.group.clone(),
            pit_mode: self.pit_mode.clone(),
            insured: self.insured,
            unemployment: self.unemployment,
            union_member: self.union_member,
            base_salary: self.base_salary,
            insurance_salary: self.insurance_salary,
            start_date: self.start.clone(),
            end_date: self.end.clone(),
            active,
            note: self.note.clone(),
            dependents,
            position: self.position.clone(),
            department: self.dept.clone(),
            department_name: self.dept_name.clone(),
            catalog_active: self.catalog_active,
            deduct_elsewhere_from: self.deduct_elsewhere_from.clone(),
        })
    }

    pub(super) fn audit_fields(&self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name, "tax_code": self.tax_code, "id_number": self.id_number, "bhxh_no": self.bhxh_no,
            "group": self.group, "pit_mode": self.pit_mode, "insured": self.insured, "unemployment": self.unemployment,
            "union_member": self.union_member, "base_salary": self.base_salary, "insurance_salary": self.insurance_salary,
            "start_date": self.start, "end_date": self.end, "note": self.note,
            "deduct_elsewhere_from": self.deduct_elsewhere_from,
        })
    }

    pub(super) fn person(&self, dependents: u32, month: Month) -> Result<Person, AppError> {
        Ok(Person {
            insured: self.insured,
            unemployment: self.unemployment,
            union_member: self.union_member,
            pit_mode: PitMode::parse(&self.pit_mode)
                .ok_or_else(|| AppError::internal(format!("bad pit_mode {}", self.pit_mode)))?,
            insurance_salary: self.insurance_salary,
            dependents,
            fixed_insurance: self.fixed_insurance,
            deducted_elsewhere: self
                .deduct_elsewhere_from
                .as_deref()
                .is_some_and(|from| from <= month.to_string().as_str()),
        })
    }
}

pub(super) fn id_number_arg(raw: &str) -> Result<String, AppError> {
    let v = raw.trim();
    if v.chars().count() > 30
        || !v
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '/' | '.' | '_'))
    {
        return Err(bad(
            "Số giấy tờ chỉ gồm chữ, số và các dấu - / . _, tối đa 30 ký tự.",
        ));
    }
    Ok(v.to_owned())
}

pub(super) fn bhxh_no_arg(raw: &str) -> Result<String, AppError> {
    let v = raw.trim();
    if !v.is_empty() && (v.len() != 10 || !v.chars().all(|c| c.is_ascii_digit())) {
        return Err(bad("Mã số BHXH gồm đúng 10 chữ số (để trống nếu chưa có)."));
    }
    Ok(v.to_owned())
}

pub(super) const ID_TYPES: [&str; 3] = ["cccd", "passport", "birth_cert"];

pub(super) struct EmployeeFields {
    pub(super) id_number: String,
    pub(super) bhxh_no: String,
    pub(super) group: String,
    pub(super) pit_mode: String,
    pub(super) insured: bool,
    pub(super) unemployment: bool,
    pub(super) union_member: bool,
    pub(super) base_salary: i64,
    pub(super) insurance_salary: i64,
}

pub(super) fn employee_fields(input: &EmployeeInput) -> Result<EmployeeFields, AppError> {
    if input.name.trim().is_empty() {
        return Err(bad("Phải nhập họ tên nhân viên."));
    }
    let group = input.group.trim();
    if !GROUPS.contains(&group) {
        return Err(bad(
            "Nhóm chi phí phải là direct (trực tiếp), production (phân xưởng), selling (bán hàng) hoặc admin (quản lý).",
        ));
    }
    let pit_mode = if input.pit_mode.trim().is_empty() {
        "progressive"
    } else {
        input.pit_mode.trim()
    };
    if PitMode::parse(pit_mode).is_none() {
        return Err(bad(
            "Cách tính thuế phải là progressive (lũy tiến), flat (10% tại nguồn) hoặc nonresident (20%).",
        ));
    }
    if input.unemployment && !input.insured {
        return Err(bad(
            "Đóng bảo hiểm thất nghiệp thì phải đóng bảo hiểm xã hội, y tế.",
        ));
    }
    if input.insured && input.insurance_salary <= 0 {
        return Err(bad("Phải nhập mức lương đóng bảo hiểm."));
    }
    if input.base_salary < 0 || input.insurance_salary < 0 {
        return Err(bad("Mức lương không được âm."));
    }
    if input.end_date.is_some_and(|e| e < input.start_date) {
        return Err(bad("Ngày nghỉ việc không được trước ngày bắt đầu."));
    }
    Ok(EmployeeFields {
        id_number: id_number_arg(&input.id_number)?,
        bhxh_no: bhxh_no_arg(&input.bhxh_no)?,
        group: group.to_owned(),
        pit_mode: pit_mode.to_owned(),
        insured: input.insured,
        unemployment: input.unemployment,
        union_member: input.union_member,
        base_salary: input.base_salary,
        insurance_salary: input.insurance_salary,
    })
}
