use super::*;
use vab_domain::payroll::Insurance;

pub(super) async fn month_rules(
    c: &mut SqliteConnection,
    run: i64,
    month: Month,
    m: &mut Master,
) -> Result<(), AppError> {
    leave::apply(c, month, m).await?;
    let sql = crate::sqlsafe::sql(&[LINE_SELECT, " WHERE l.run_id = ?1 AND l.employee_id = ?2"]);
    let row = sqlx::query(sql)
        .bind(run)
        .bind(m.id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    if let Some(l) = row.as_ref().map(line_of).transpose()?
        && l.warnings.iter().any(|w| w == INSURANCE_MANUAL)
    {
        let fixed = Insurance {
            base_social: l.base_social,
            base_unemployment: l.base_unemployment,
            emp_bhxh: l.emp_bhxh,
            emp_bhyt: l.emp_bhyt,
            emp_bhtn: l.emp_bhtn,
            er_bhxh: l.er_bhxh,
            er_tnld: l.er_tnld,
            er_bhyt: l.er_bhyt,
            er_bhtn: l.er_bhtn,
            er_kpcd: l.er_kpcd,
            union_due: l.union_due,
        };
        set(m, l.insured, l.unemployment, l.insurance_salary, fixed);
    }
    Ok(())
}

fn set(m: &mut Master, insured: bool, unemployment: bool, salary: i64, fixed: Insurance) {
    m.insured = insured;
    m.unemployment = unemployment;
    m.insurance_salary = salary;
    m.fixed_insurance = Some(fixed);
    if insured {
        m.suspended = None;
    }
}

fn entered(
    params: &Params,
    region: u8,
    m: &mut Master,
    x: &LineInsuranceInput,
) -> Result<(), AppError> {
    if !x.insured {
        let salary = m.insurance_salary;
        set(m, false, false, salary, Insurance::default());
        return Ok(());
    }
    if x.insurance_salary < 0 {
        return Err(bad("Mức lương đóng bảo hiểm không được âm."));
    }
    let auto = pr::insurance(
        params,
        region,
        x.insurance_salary,
        x.unemployment,
        m.union_member,
    );
    let mut v = auto;
    for (slot, given) in [
        (&mut v.base_social, x.base_social),
        (&mut v.base_unemployment, x.base_unemployment),
        (&mut v.emp_bhxh, x.emp_bhxh),
        (&mut v.emp_bhyt, x.emp_bhyt),
        (&mut v.emp_bhtn, x.emp_bhtn),
        (&mut v.er_bhxh, x.er_bhxh),
        (&mut v.er_tnld, x.er_tnld),
        (&mut v.er_bhyt, x.er_bhyt),
        (&mut v.er_bhtn, x.er_bhtn),
        (&mut v.er_kpcd, x.er_kpcd),
        (&mut v.union_due, x.union_due),
    ] {
        if let Some(n) = given {
            if n < 0 {
                return Err(bad("Số tiền bảo hiểm không được âm."));
            }
            *slot = n;
        }
    }
    if v == Insurance::default() {
        return Err(bad(
            "Nhập mức lương đóng bảo hiểm hoặc số tiền phải đóng, hoặc chọn không tính bảo hiểm tháng này.",
        ));
    }
    set(m, true, x.unemployment, x.insurance_salary, v);
    Ok(())
}

impl Db {
    pub(crate) async fn set_line_insurance(
        &self,
        actor: &Actor,
        run_id: i64,
        employee: i64,
        input: &LineInsuranceEdit,
    ) -> Result<PayrollRunView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let run = run_row(c, run_id).await?;
            must_be_draft(&run)?;
            let mut m = master_by_id(c, employee).await?;
            check_line_version(c, &run, &m, input.expected_version).await?;
            let old: Option<(i64, i64, i64, i64, i64)> = sqlx::query_as(
                "SELECT salary, taxable_other, exempt_other, advance, other_deduction FROM payroll_line \
                 WHERE run_id = ?1 AND employee_id = ?2",
            )
            .bind(run_id)
            .bind(employee)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let Some((salary, taxable_other, exempt_other, advance, other_deduction)) = old else {
                return Err(AppError::not_found("dòng lương của nhân viên"));
            };
            let before = logged(c, run_id, employee).await?;
            let (rules, region, _) = rules_for(c, run.month).await?;
            leave::apply(c, run.month, &mut m).await?;
            if let Some(x) = &input.manual {
                entered(&rules.params, region, &mut m, x)?;
            }
            let deps = dependents_in(c, employee, run.month).await?;
            let pay = Pay {
                salary,
                taxable_other,
                exempt_other,
                advance,
                other_deduction,
            };
            let k = work(&rules, region, &m, deps, &pay, run.month)?;
            put_line(c, run_id, &m, deps, &pay, &k).await?;
            bump_line(c, run_id, employee).await?;
            let after = logged(c, run_id, employee).await?;
            audit::append_change(
                c,
                &actor.username,
                "payroll_insurance_set",
                &format!("{}:{}", run.month, m.code),
                &before,
                &after,
            )
            .await?;
            run_view(c, run_id).await
        })
    }
}

async fn logged(
    c: &mut SqliteConnection,
    run: i64,
    employee: i64,
) -> Result<serde_json::Value, AppError> {
    let r = sqlx::query(crate::sqlsafe::sql(&[
        LINE_SELECT,
        " WHERE l.run_id = ?1 AND l.employee_id = ?2",
    ]))
    .bind(run)
    .bind(employee)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let l = line_of(&r)?;
    Ok(serde_json::json!({
        "manual": l.warnings.iter().any(|w| w == INSURANCE_MANUAL), "insured": l.insured,
        "unemployment": l.unemployment, "insurance_salary": l.insurance_salary,
        "emp_bhxh": l.emp_bhxh, "emp_bhyt": l.emp_bhyt, "emp_bhtn": l.emp_bhtn, "union_due": l.union_due,
        "er_bhxh": l.er_bhxh, "er_tnld": l.er_tnld, "er_bhyt": l.er_bhyt, "er_bhtn": l.er_bhtn, "er_kpcd": l.er_kpcd,
    }))
}
