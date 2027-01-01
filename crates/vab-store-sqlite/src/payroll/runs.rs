use super::*;

impl Db {
    pub(crate) async fn list_payroll_runs(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<PayrollRunRow>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<RunListRaw> = sqlx::query_as(
            "SELECT r.id, r.month, r.status, \
                    (SELECT COUNT(*) FROM payroll_line l WHERE l.run_id = r.id), \
                    COALESCE((SELECT SUM(gross) FROM payroll_line l WHERE l.run_id = r.id), 0), \
                    COALESCE((SELECT SUM(net) FROM payroll_line l WHERE l.run_id = r.id), 0), \
                    v.voucher_no \
             FROM payroll_run r LEFT JOIN voucher v ON v.id = r.voucher_id ORDER BY r.month DESC, r.id DESC",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id, month, status, n, gross, net, voucher_no) in rows {
            let paid: i64 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(pl.amount), 0) FROM payroll_payment_line pl \
                 JOIN payroll_payment p ON p.id = pl.payment_id WHERE p.run_id = ?1 AND p.active = 1",
            )
            .bind(id)
            .fetch_one(&mut *r)
            .await
            .map_err(db)?;
            out.push(PayrollRunRow {
                id,
                month,
                status,
                employees: u32::try_from(n).unwrap_or(0),
                gross,
                net,
                paid,
                voucher_no,
            });
        }
        Ok(out)
    }

    pub(crate) async fn get_payroll_run(
        &self,
        _actor: &Actor,
        id: i64,
    ) -> Result<PayrollRunView, AppError> {
        let mut r = self.read().await?;
        run_view(&mut r, id).await
    }

    pub(crate) async fn create_payroll_run(
        &self,
        actor: &Actor,
        input: &PayrollRunInput,
    ) -> Result<PayrollRunView, AppError> {
        let month = month_arg(&input.month)?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let live: Option<(i64, String)> = sqlx::query_as(
                "SELECT id, status FROM payroll_run WHERE month = ?1 AND status <> 'cancelled'",
            )
            .bind(month.to_string())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if live.is_some() {
                return Err(AppError::conflict(
                    "payroll_exists",
                    format!(
                        "Tháng {} đã có bảng lương. Hãy sửa hoặc hủy bảng lương đó.",
                        vn_month(month)
                    ),
                ));
            }
            let (set, region, _) = rules_for(c, month).await?;
            let id = sqlx::query(
                "INSERT INTO payroll_run (month, status, param_from, region, note, created_by, created_at) \
                 VALUES (?1,'draft',?2,?3,?4,?5,?6)",
            )
            .bind(month.to_string())
            .bind(d2s(set.effective_from))
            .bind(i64::from(region))
            .bind(input.note.trim())
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
            let rows = sqlx::query(crate::sqlsafe::sql(&[EMP_SELECT, " WHERE e.start_date <= ?1 AND (e.end_date IS NULL OR e.end_date >= ?2) ORDER BY o.code"]))
            .bind(d2s(month.last_day()))
            .bind(d2s(month.first_day()))
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            for r in &rows {
                let mut m = master_of(r)?;
                leave::apply(c, month, &mut m).await?;
                let deps = dependents_in(c, m.id, month).await?;
                let pay = match attendance::pay_for(c, month, &m).await? {
                    Some(p) => p,
                    None => Pay {
                        salary: m.base_salary,
                        ..Pay::default()
                    },
                };
                let k = work(&set, region, &m, deps, &pay, month)?;
                put_line(c, id, &m, deps, &pay, &k).await?;
            }
            audit::append(
                c,
                &actor.username,
                "payroll_created",
                &month.to_string(),
                &rows.len().to_string(),
            )
            .await?;
            run_view(c, id).await
        })
    }

    pub(crate) async fn put_payroll_line(
        &self,
        actor: &Actor,
        run_id: i64,
        employee: i64,
        input: &PayrollLineInput,
    ) -> Result<PayrollRunView, AppError> {
        in_tx!(self, |tx| {
            put_line_in_tx(tx.c(), actor, run_id, employee, input, None).await
        })
    }

    pub(crate) async fn put_payroll_line_as(
        &self,
        actor: &Actor,
        run_id: i64,
        employee: i64,
        input: &PayrollLineEdit,
    ) -> Result<PayrollRunView, AppError> {
        in_tx!(self, |tx| {
            let seen = Some(input.expected_version);
            put_line_in_tx(tx.c(), actor, run_id, employee, &input.line, seen).await
        })
    }

    pub(crate) async fn set_payroll_deductions(
        &self,
        actor: &Actor,
        run_id: i64,
        employee: i64,
        input: &PayrollDeductionsInput,
    ) -> Result<PayrollRunView, AppError> {
        self.deductions_checked(actor, run_id, employee, input, None)
            .await
    }

    pub(crate) async fn set_payroll_deductions_as(
        &self,
        actor: &Actor,
        run_id: i64,
        employee: i64,
        input: &PayrollDeductionsEdit,
    ) -> Result<PayrollRunView, AppError> {
        let seen = Some(input.expected_version);
        self.deductions_checked(actor, run_id, employee, &input.deductions, seen)
            .await
    }

    async fn deductions_checked(
        &self,
        actor: &Actor,
        run_id: i64,
        employee: i64,
        input: &PayrollDeductionsInput,
        seen: Option<Option<i64>>,
    ) -> Result<PayrollRunView, AppError> {
        if input.items.len() > 10 {
            return Err(bad("Tối đa 10 khoản khấu trừ cho mỗi người."));
        }
        let mut total = 0_i64;
        let mut items: Vec<DeductionInput> = Vec::new();
        for d in &input.items {
            if deduction_kind(&d.kind).is_none() {
                return Err(bad(format!("Loại khấu trừ không hợp lệ: {}.", d.kind)));
            }
            if d.amount <= 0 {
                return Err(bad("Số tiền khấu trừ phải lớn hơn 0."));
            }
            let note = d.note.trim();
            if note.chars().count() > 200 {
                return Err(bad("Ghi chú khấu trừ tối đa 200 ký tự."));
            }
            total = total
                .checked_add(d.amount)
                .ok_or_else(|| bad("Số tiền khấu trừ quá lớn."))?;
            items.push(DeductionInput {
                kind: d.kind.clone(),
                amount: d.amount,
                note: note.to_owned(),
            });
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = run_row(c, run_id).await?;
            must_be_draft(&run)?;
            let line: Option<(i64, i64, i64, i64)> = sqlx::query_as(
                "SELECT salary, taxable_other, exempt_other, advance FROM payroll_line WHERE run_id = ?1 AND employee_id = ?2",
            )
            .bind(run_id)
            .bind(employee)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let Some((salary, taxable_other, exempt_other, advance)) = line else {
                return Err(AppError::not_found("dòng lương của nhân viên"));
            };
            let mut m = master_by_id(c, employee).await?;
            if let Some(expected) = seen {
                check_line_version(c, &run, &m, expected).await?;
            }
            sqlx::query("DELETE FROM payroll_deduction WHERE run_id = ?1 AND employee_id = ?2")
                .bind(run_id)
                .bind(employee)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            for d in &items {
                sqlx::query(
                    "INSERT INTO payroll_deduction (run_id, employee_id, kind, amount, note) VALUES (?1,?2,?3,?4,?5)",
                )
                .bind(run_id)
                .bind(employee)
                .bind(&d.kind)
                .bind(d.amount)
                .bind(&d.note)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            let (set, region, _) = rules_for(c, run.month).await?;
            month_rules(c, run_id, run.month, &mut m).await?;
            let deps = dependents_in(c, employee, run.month).await?;
            let pay = Pay {
                salary,
                taxable_other,
                exempt_other,
                advance,
                other_deduction: total,
            };
            let k = work(&set, region, &m, deps, &pay, run.month)?;
            put_line(c, run_id, &m, deps, &pay, &k).await?;
            bump_line(c, run_id, employee).await?;
            audit::append(
                c,
                &actor.username,
                "payroll_deductions_set",
                &run.month.to_string(),
                &format!("{} {total}", m.code),
            )
            .await?;
            run_view(c, run_id).await
        })
    }

    pub(crate) async fn recalc_payroll_run(
        &self,
        _actor: &Actor,
        run_id: i64,
    ) -> Result<PayrollRunView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = run_row(c, run_id).await?;
            must_be_draft(&run)?;
            refresh_all(c, &run).await?;
            run_view(c, run_id).await
        })
    }

    pub(crate) async fn delete_payroll_run(
        &self,
        actor: &Actor,
        run_id: i64,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = run_row(c, run_id).await?;
            must_be_draft(&run)?;
            sqlx::query("DELETE FROM payroll_deduction WHERE run_id = ?1")
                .bind(run_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("DELETE FROM payroll_line WHERE run_id = ?1")
                .bind(run_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("DELETE FROM payroll_run WHERE id = ?1")
                .bind(run_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "payroll_deleted",
                &run.month.to_string(),
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

async fn line_inputs(
    c: &mut SqliteConnection,
    run: i64,
    employee: i64,
) -> Result<serde_json::Value, AppError> {
    let row: Option<(i64, i64, i64, i64)> = sqlx::query_as(
        "SELECT salary, taxable_other, exempt_other, advance FROM payroll_line WHERE run_id = ?1 AND employee_id = ?2",
    )
    .bind(run)
    .bind(employee)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    Ok(match row {
        Some((salary, taxable_other, exempt_other, advance)) => serde_json::json!({
            "on_sheet": true, "salary": salary, "taxable_other": taxable_other, "exempt_other": exempt_other,
            "advance": advance,
        }),
        None => serde_json::json!({ "on_sheet": false }),
    })
}

async fn put_line_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    run_id: i64,
    employee: i64,
    input: &PayrollLineInput,
    seen: Option<Option<i64>>,
) -> Result<PayrollRunView, AppError> {
    let run = run_row(c, run_id).await?;
    must_be_draft(&run)?;
    let mut m = master_by_id(c, employee).await?;
    if let Some(expected) = seen {
        check_line_version(c, &run, &m, expected).await?;
    }
    let before = line_inputs(c, run_id, employee).await?;
    if input.include {
        let (set, region, _) = rules_for(c, run.month).await?;
        month_rules(c, run_id, run.month, &mut m).await?;
        let deps = dependents_in(c, employee, run.month).await?;
        let other_deduction: i64 = sqlx::query_scalar(
            "SELECT other_deduction FROM payroll_line WHERE run_id = ?1 AND employee_id = ?2",
        )
        .bind(run_id)
        .bind(employee)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .unwrap_or(0);
        let pay = Pay {
            salary: input.salary,
            taxable_other: input.taxable_other,
            exempt_other: input.exempt_other,
            advance: input.advance,
            other_deduction,
        };
        let k = work(&set, region, &m, deps, &pay, run.month)?;
        put_line(c, run_id, &m, deps, &pay, &k).await?;
        bump_line(c, run_id, employee).await?;
    } else {
        for sql in [
            "DELETE FROM payroll_deduction WHERE run_id = ?1 AND employee_id = ?2",
            "DELETE FROM payroll_line WHERE run_id = ?1 AND employee_id = ?2",
        ] {
            sqlx::query(sql)
                .bind(run_id)
                .bind(employee)
                .execute(&mut *c)
                .await
                .map_err(db)?;
        }
    }
    let after = line_inputs(c, run_id, employee).await?;
    audit::append_change(
        c,
        &actor.username,
        "payroll_line_saved",
        &format!("{}:{}", run.month, m.code),
        &before,
        &after,
    )
    .await?;
    refresh_all(c, &run).await?;
    run_view(c, run_id).await
}
