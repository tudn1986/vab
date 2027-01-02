use super::*;
use vab_app::payroll::{PitMonthsInput, PitMonthsRow, PitMonthsView, QttInputs, QttPerson, QttSum};

impl Db {
    pub(crate) async fn payroll_pit_year(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<Vec<PitYearRow>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<PitYearRaw> = sqlx::query_as(
            "SELECT o.code, o.name, o.tax_code, e.id_number, COUNT(*), SUM(l.gross), SUM(l.pit_income), SUM(l.deduction), \
                    SUM(l.taxable), SUM(l.pit) \
             FROM payroll_line l JOIN payroll_run r ON r.id = l.run_id AND r.status = 'posted' \
             JOIN employee e ON e.id = l.employee_id JOIN accounting_object o ON o.id = e.object_id \
             WHERE r.month LIKE ?1 GROUP BY l.employee_id ORDER BY o.code",
        )
        .bind(format!("{year:04}-%"))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    code,
                    name,
                    tax_code,
                    id_number,
                    n,
                    gross,
                    pit_income,
                    deduction,
                    taxable,
                    pit,
                )| {
                    PitYearRow {
                        code,
                        name,
                        tax_code: pr::personal_tax_code(&tax_code, &id_number).to_owned(),
                        months: u32::try_from(n).unwrap_or(0),
                        gross,
                        pit_income,
                        deduction,
                        taxable,
                        pit,
                    }
                },
            )
            .collect())
    }

    pub(crate) async fn payroll_pit_settlement(
        &self,
        actor: &Actor,
        year: i32,
    ) -> Result<PitSettlementView, AppError> {
        let inp = self.payroll_qtt_inputs(actor, year).await?;
        Ok(settle(&inp))
    }

    pub(crate) async fn pit_months(
        &self,
        _actor: &Actor,
        year: i32,
    ) -> Result<PitMonthsView, AppError> {
        qtt::year_arg(year)?;
        let mut c = self.read().await?;
        months_view(&mut c, year).await
    }

    pub(crate) async fn set_pit_months(
        &self,
        actor: &Actor,
        input: &PitMonthsInput,
    ) -> Result<PitMonthsView, AppError> {
        qtt::year_arg(input.year)?;
        if input.months_elsewhere > 12 || input.confirmed_months.is_some_and(|m| m > 12) {
            return Err(bad("Số tháng giảm trừ phải từ 0 đến 12."));
        }
        if input.income_elsewhere < 0 || input.tax_elsewhere < 0 {
            return Err(bad("Thu nhập và thuế ở nơi khác không được âm."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let m = master_by_id(c, input.employee_id).await?;
            let before = saved_months(c, input.employee_id, input.year).await?;
            let by = input.confirmed_months.map(|_| actor.username.as_str());
            sqlx::query(
                "INSERT INTO employee_pit_year (employee_id, year, months_elsewhere, income_elsewhere, tax_elsewhere, \
                   confirmed_months, confirmed_by, confirmed_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8) \
                 ON CONFLICT (employee_id, year) DO UPDATE SET months_elsewhere = excluded.months_elsewhere, \
                   income_elsewhere = excluded.income_elsewhere, tax_elsewhere = excluded.tax_elsewhere, \
                   confirmed_months = excluded.confirmed_months, confirmed_by = excluded.confirmed_by, \
                   confirmed_at = excluded.confirmed_at",
            )
            .bind(input.employee_id)
            .bind(input.year)
            .bind(input.months_elsewhere)
            .bind(input.income_elsewhere)
            .bind(input.tax_elsewhere)
            .bind(input.confirmed_months)
            .bind(by)
            .bind(by.map(|_| t2s(now())))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            let after = saved_months(c, input.employee_id, input.year).await?;
            audit::append_change(
                c,
                &actor.username,
                "pit_months_set",
                &format!("{}:{}", m.code, input.year),
                &before,
                &after,
            )
            .await?;
            months_view(c, input.year).await
        })
    }

    pub(crate) async fn payroll_insurance_report(
        &self,
        _actor: &Actor,
        month: &str,
    ) -> Result<InsuranceReport, AppError> {
        let month = month_arg(month)?;
        let mut c = self.read().await?;
        let run: Option<(i64, String)> = sqlx::query_as(
            "SELECT id, status FROM payroll_run WHERE month = ?1 AND status <> 'cancelled'",
        )
        .bind(month.to_string())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
        let Some((run_id, run_status)) = run else {
            return Ok(InsuranceReport {
                month: month.to_string(),
                run_status: String::new(),
                rows: Vec::new(),
                totals: InsuranceTotals::default(),
            });
        };
        let lines = sqlx::query(
            "SELECT o.code, o.name, o.tax_code, l.insurance_salary, l.base_social, l.base_unemployment, \
                    l.emp_bhxh, l.emp_bhyt, l.emp_bhtn, l.er_bhxh, l.er_tnld, l.er_bhyt, l.er_bhtn, l.er_kpcd, \
                    l.union_due \
             FROM payroll_line l JOIN employee e ON e.id = l.employee_id \
             JOIN accounting_object o ON o.id = e.object_id \
             WHERE l.run_id = ?1 AND l.insured = 1 ORDER BY o.code",
        )
        .bind(run_id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut totals = InsuranceTotals::default();
        let mut rows = Vec::new();
        for r in &lines {
            let g = |n: &str| -> Result<i64, AppError> { col(r, n) };
            let row = InsuranceRow {
                code: col(r, "code")?,
                name: col(r, "name")?,
                tax_code: col(r, "tax_code")?,
                insurance_salary: g("insurance_salary")?,
                base_social: g("base_social")?,
                base_unemployment: g("base_unemployment")?,
                emp_bhxh: g("emp_bhxh")?,
                emp_bhyt: g("emp_bhyt")?,
                emp_bhtn: g("emp_bhtn")?,
                er_bhxh: g("er_bhxh")?,
                er_tnld: g("er_tnld")?,
                er_bhyt: g("er_bhyt")?,
                er_bhtn: g("er_bhtn")?,
                total: g("emp_bhxh")?
                    + g("emp_bhyt")?
                    + g("emp_bhtn")?
                    + g("er_bhxh")?
                    + g("er_tnld")?
                    + g("er_bhyt")?
                    + g("er_bhtn")?,
                er_kpcd: g("er_kpcd")?,
                union_due: g("union_due")?,
            };
            totals.people += 1;
            totals.base_social += row.base_social;
            totals.emp_bhxh += row.emp_bhxh;
            totals.emp_bhyt += row.emp_bhyt;
            totals.emp_bhtn += row.emp_bhtn;
            totals.er_bhxh += row.er_bhxh;
            totals.er_tnld += row.er_tnld;
            totals.er_bhyt += row.er_bhyt;
            totals.er_bhtn += row.er_bhtn;
            totals.total += row.total;
            totals.er_kpcd += row.er_kpcd;
            totals.union_due += row.union_due;
            rows.push(row);
        }
        Ok(InsuranceReport {
            month: month.to_string(),
            run_status,
            rows,
            totals,
        })
    }
}

fn settle(inp: &QttInputs) -> PitSettlementView {
    let mut totals = PitSettlementTotals::default();
    let (mut rows, mut flat) = (Vec::new(), Vec::new());
    let settled_here =
        |s: &QttSum| inp.authorized.contains(&s.employee_id) && !s.tax_code.is_empty();
    let has_progressive = |id: i64| {
        inp.sums
            .iter()
            .any(|s| s.employee_id == id && s.pit_mode == "progressive")
    };
    for s in &inp.sums {
        if s.pit_mode != "progressive" {
            if !(s.pit_mode == "flat" && settled_here(s) && has_progressive(s.employee_id)) {
                flat.push(PitFlatRow {
                    code: s.code.clone(),
                    name: s.name.clone(),
                    tax_code: s.tax_code.clone(),
                    pit_mode: s.pit_mode.clone(),
                    months: s.months,
                    income: s.income,
                    withheld: s.withheld,
                });
            }
            continue;
        }
        let also = inp
            .sums
            .iter()
            .find(|f| f.employee_id == s.employee_id && f.pit_mode == "flat" && settled_here(s));
        let with = |of: fn(&QttSum) -> i64| of(s) + also.map_or(0, of);
        let (income, insurance) = (with(|x| x.income), with(|x| x.insurance));
        let withheld = with(|x| x.withheld);
        let year = inp.deduction_of(s);
        let taxable = (income - insurance - year.amount).max(0);
        let tax_due = pr::progressive_year(taxable, &inp.brackets);
        let balance = tax_due - withheld;
        let row = PitSettlementRow {
            code: s.code.clone(),
            name: s.name.clone(),
            tax_code: s.tax_code.clone(),
            months: s.months,
            income,
            exempt: with(|x| x.exempt),
            insurance,
            deduction: year.amount,
            own_months: year.months,
            confirmed: year.confirmed,
            taxable,
            tax_due,
            withheld,
            balance,
        };
        totals.people += 1;
        totals.income += row.income;
        totals.exempt += row.exempt;
        totals.insurance += row.insurance;
        totals.deduction += row.deduction;
        totals.taxable += row.taxable;
        totals.tax_due += row.tax_due;
        totals.withheld += row.withheld;
        totals.payable += balance.max(0);
        totals.overpaid += (-balance).max(0);
        rows.push(row);
    }
    PitSettlementView {
        year: inp.year,
        params_from: inp.params_from.clone(),
        params_changed: inp.params_changed,
        rows,
        flat,
        totals,
    }
}

pub(super) async fn pit_people(
    c: &mut SqliteConnection,
    year: i32,
) -> Result<Vec<QttPerson>, AppError> {
    let lines: Vec<(i64, String, i64, i64)> = sqlx::query_as(
        "SELECT l.employee_id, r.month, l.deduction, l.dependents \
         FROM payroll_line l JOIN payroll_run r ON r.id = l.run_id AND r.status = 'posted' \
         WHERE r.month LIKE ?1 AND l.pit_mode = 'progressive' ORDER BY l.employee_id, r.month",
    )
    .bind(format!("{year:04}-%"))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut per_dependent: BTreeMap<String, i64> = BTreeMap::new();
    let mut out: Vec<QttPerson> = Vec::new();
    for (employee_id, month, deduction, dependents) in lines {
        let rate = match per_dependent.get(&month) {
            Some(r) => *r,
            None => {
                let (set, _, _) = rules_for(c, month_arg(&month)?).await?;
                per_dependent.insert(month.clone(), set.params.dependent_deduction);
                set.params.dependent_deduction
            }
        };
        if out.last().is_none_or(|p| p.employee_id != employee_id) {
            out.push(QttPerson {
                employee_id,
                ..QttPerson::default()
            });
        }
        let p = out.last_mut().expect("just pushed");
        p.months.push(month);
        p.dependent_months += u32::try_from(dependents).unwrap_or(0);
        let own = (deduction - dependents * rate).max(0);
        if own > 0 {
            p.own_months += 1;
            p.own_deduction += own;
        }
    }
    type Saved = (i64, u32, i64, i64, Option<u32>);
    let saved: Vec<Saved> = sqlx::query_as(
        "SELECT employee_id, months_elsewhere, income_elsewhere, tax_elsewhere, confirmed_months \
         FROM employee_pit_year WHERE year = ?1",
    )
    .bind(year)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (id, months, income, tax, confirmed) in saved {
        if let Some(p) = out.iter_mut().find(|p| p.employee_id == id) {
            p.months_elsewhere = months;
            p.income_elsewhere = income;
            p.tax_elsewhere = tax;
            p.confirmed_months = confirmed;
        }
    }
    Ok(out)
}

async fn saved_months(
    c: &mut SqliteConnection,
    employee: i64,
    year: i32,
) -> Result<serde_json::Value, AppError> {
    let row: Option<(u32, i64, i64, Option<u32>)> = sqlx::query_as(
        "SELECT months_elsewhere, income_elsewhere, tax_elsewhere, confirmed_months \
         FROM employee_pit_year WHERE employee_id = ?1 AND year = ?2",
    )
    .bind(employee)
    .bind(year)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let (months, income, tax, confirmed) = row.unwrap_or_default();
    Ok(serde_json::json!({
        "months_elsewhere": months, "income_elsewhere": income, "tax_elsewhere": tax, "confirmed_months": confirmed,
    }))
}

async fn months_view(c: &mut SqliteConnection, year: i32) -> Result<PitMonthsView, AppError> {
    let people = pit_people(c, year).await?;
    type Raw = (
        i64,
        String,
        String,
        i64,
        u32,
        i64,
        i64,
        Option<u32>,
        Option<String>,
        Option<String>,
    );
    let raw: Vec<Raw> = sqlx::query_as(
        "SELECT e.id, o.code, o.name, EXISTS (SELECT 1 FROM pit_authorization a WHERE a.year = ?1 AND a.employee_id = e.id), \
                COALESCE(y.months_elsewhere, 0), COALESCE(y.income_elsewhere, 0), COALESCE(y.tax_elsewhere, 0), \
                y.confirmed_months, y.confirmed_by, y.confirmed_at \
         FROM employee e JOIN accounting_object o ON o.id = e.object_id \
         LEFT JOIN employee_pit_year y ON y.employee_id = e.id AND y.year = ?1 ORDER BY o.code",
    )
    .bind(year)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut rows = Vec::new();
    for (employee_id, code, name, authorized, elsewhere, income, tax, confirmed, by, at) in raw {
        let p = people.iter().find(|p| p.employee_id == employee_id);
        if p.is_none() && authorized == 0 && elsewhere == 0 && confirmed.is_none() {
            continue;
        }
        let deducted = p.map_or(0, |p| p.own_months);
        let mut warnings = Vec::new();
        if elsewhere + confirmed.unwrap_or(deducted) > 12 {
            warnings.push("over_12".to_owned());
        }
        if authorized != 0 && confirmed.is_none() {
            warnings.push("unconfirmed".to_owned());
        }
        rows.push(PitMonthsRow {
            employee_id,
            code,
            name,
            authorized: authorized != 0,
            paid_months: p.map_or(0, |p| u32::try_from(p.months.len()).unwrap_or(0)),
            deducted_months: deducted,
            months_elsewhere: elsewhere,
            income_elsewhere: income,
            tax_elsewhere: tax,
            confirmed_months: confirmed,
            confirmed_by: by,
            confirmed_at: at,
            warnings,
        });
    }
    Ok(PitMonthsView { year, rows })
}
