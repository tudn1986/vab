use super::*;
use vab_app::payroll::{
    PitAuthorizationInput, PitAuthorizationView, QttDependent, QttInputs, QttSum,
};

pub(super) fn year_arg(year: i32) -> Result<(), AppError> {
    if (2000..=2100).contains(&year) {
        Ok(())
    } else {
        Err(bad("Năm không hợp lệ."))
    }
}

impl Db {
    pub(crate) async fn payroll_qtt_inputs(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<QttInputs, AppError> {
        year_arg(year)?;
        let like = format!("{year:04}-%");
        let mut c = self.write_conn().await?;
        let runs: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT month, param_from, status FROM payroll_run WHERE status <> 'cancelled' AND month LIKE ?1 \
             ORDER BY month",
        )
        .bind(&like)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let posted: Vec<&(String, String, String)> =
            runs.iter().filter(|r| r.2 == "posted").collect();
        let draft_months = runs
            .iter()
            .filter(|r| r.2 == "draft")
            .map(|r| r.0.clone())
            .collect();
        let (params_from, params_changed, brackets, personal_monthly) = match posted.last() {
            Some((last_month, params_from, _)) => {
                let (set, _, _) = rules_for(&mut c, month_arg(last_month)?).await?;
                (
                    params_from.clone(),
                    posted.iter().any(|r| r.1 != *params_from),
                    set.params.brackets.clone(),
                    set.params.personal_deduction,
                )
            }
            None => (String::new(), false, Vec::new(), 0),
        };
        type Raw = (
            i64,
            String,
            String,
            String,
            String,
            String,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        );
        let raw: Vec<Raw> = sqlx::query_as(
            "SELECT e.id, o.code, o.name, o.tax_code, e.id_number, l.pit_mode, COUNT(*), \
                    SUM(l.salary + l.taxable_other), SUM(l.exempt_other), \
                    SUM(l.emp_bhxh + l.emp_bhyt + l.emp_bhtn), SUM(l.deduction), SUM(l.pit) \
             FROM payroll_line l JOIN payroll_run r ON r.id = l.run_id AND r.status = 'posted' \
             JOIN employee e ON e.id = l.employee_id JOIN accounting_object o ON o.id = e.object_id \
             WHERE r.month LIKE ?1 GROUP BY e.id, l.pit_mode ORDER BY o.code, l.pit_mode",
        )
        .bind(&like)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let sums = raw
            .into_iter()
            .map(
                |(
                    employee_id,
                    code,
                    name,
                    tax_code,
                    id_number,
                    pit_mode,
                    n,
                    income,
                    exempt,
                    insurance,
                    deduction,
                    withheld,
                )| QttSum {
                    employee_id,
                    code,
                    name,
                    tax_code: pr::personal_tax_code(&tax_code, &id_number).to_owned(),
                    id_number,
                    pit_mode,
                    months: u32::try_from(n).unwrap_or(0),
                    income,
                    exempt,
                    insurance,
                    deduction,
                    withheld,
                },
            )
            .collect();
        type Dep = (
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
        let deps: Vec<Dep> = sqlx::query_as(
            "SELECT d.employee_id, d.name, d.relation, d.tax_code, d.birth_date, d.id_type, d.id_number, \
                    d.from_month, d.to_month \
             FROM dependent d JOIN employee e ON e.id = d.employee_id JOIN accounting_object o ON o.id = e.object_id \
             ORDER BY o.code, d.from_month, d.id",
        )
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let dependents = deps
            .into_iter()
            .map(
                |(
                    employee_id,
                    name,
                    relation,
                    tax_code,
                    birth_date,
                    id_type,
                    id_number,
                    from_month,
                    to_month,
                )| QttDependent {
                    employee_id,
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
            .collect();
        let authorized: Vec<i64> = sqlx::query_scalar(
            "SELECT employee_id FROM pit_authorization WHERE year = ?1 ORDER BY employee_id",
        )
        .bind(year)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let people = pit::pit_people(&mut c, year).await?;
        Ok(QttInputs {
            year,
            params_from,
            params_changed,
            brackets,
            posted_months: posted.iter().map(|r| r.0.clone()).collect(),
            draft_months,
            authorized,
            personal_monthly,
            people,
            sums,
            dependents,
        })
    }

    pub(crate) async fn pit_authorizations(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<PitAuthorizationView, AppError> {
        year_arg(year)?;
        let mut r = self.read().await?;
        let employee_ids = sqlx::query_scalar(
            "SELECT employee_id FROM pit_authorization WHERE year = ?1 ORDER BY employee_id",
        )
        .bind(year)
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(PitAuthorizationView { year, employee_ids })
    }

    pub(crate) async fn set_pit_authorization(
        &self,
        actor: &Actor,
        input: &PitAuthorizationInput,
    ) -> Result<PitAuthorizationView, AppError> {
        year_arg(input.year)?;
        if input.employee_ids.is_empty() {
            return Err(bad("Chưa chọn người lao động."));
        }
        if input.employee_ids.len() > 5000 {
            return Err(bad(
                "Quá nhiều người lao động trong một lần (tối đa 5.000).",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            for id in &input.employee_ids {
                let m = master_by_id(c, *id).await?;
                if input.authorized {
                    sqlx::query(
                        "INSERT OR IGNORE INTO pit_authorization (year, employee_id, created_by, created_at) \
                         VALUES (?1, ?2, ?3, ?4)",
                    )
                    .bind(input.year)
                    .bind(id)
                    .bind(&actor.username)
                    .bind(t2s(now()))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                } else {
                    sqlx::query(
                        "DELETE FROM pit_authorization WHERE year = ?1 AND employee_id = ?2",
                    )
                    .bind(input.year)
                    .bind(id)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                }
                audit::append(
                    c,
                    &actor.username,
                    if input.authorized {
                        "pit_authorized"
                    } else {
                        "pit_unauthorized"
                    },
                    &m.code,
                    &input.year.to_string(),
                )
                .await?;
            }
            let employee_ids = sqlx::query_scalar(
                "SELECT employee_id FROM pit_authorization WHERE year = ?1 ORDER BY employee_id",
            )
            .bind(input.year)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            Ok(PitAuthorizationView {
                year: input.year,
                employee_ids,
            })
        })
    }
}
