use super::*;

type Raw = (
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
    i64,
);

impl Db {
    pub(crate) async fn payroll_pit_return_inputs(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<PitReturnInputs, AppError> {
        if to < from {
            return Err(bad("Kỳ khai thuế không hợp lệ: đến ngày trước từ ngày."));
        }
        let first = format!("{:04}-{:02}", from.year(), u8::from(from.month()));
        let last = format!("{:04}-{:02}", to.year(), u8::from(to.month()));
        let mut c = self.read().await?;
        let runs: Vec<(String, String)> = sqlx::query_as(
            "SELECT month, status FROM payroll_run WHERE status <> 'cancelled' AND month BETWEEN ?1 AND ?2 \
             ORDER BY month",
        )
        .bind(&first)
        .bind(&last)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let raw: Vec<Raw> = sqlx::query_as(
            "SELECT o.code, o.name, o.tax_code, l.pit_mode, COUNT(*), SUM(l.salary + l.taxable_other), \
                    SUM(l.exempt_other), SUM(l.emp_bhxh + l.emp_bhyt + l.emp_bhtn), SUM(l.deduction), \
                    SUM(l.taxable), SUM(l.pit) \
             FROM payroll_line l JOIN payroll_run r ON r.id = l.run_id AND r.status = 'posted' \
             JOIN employee e ON e.id = l.employee_id JOIN accounting_object o ON o.id = e.object_id \
             WHERE r.month BETWEEN ?1 AND ?2 GROUP BY l.employee_id, l.pit_mode ORDER BY o.code, l.pit_mode",
        )
        .bind(&first)
        .bind(&last)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let people = raw
            .into_iter()
            .map(
                |(
                    code,
                    name,
                    tax_code,
                    pit_mode,
                    months,
                    income,
                    exempt,
                    insurance,
                    deduction,
                    taxable,
                    withheld,
                )| PitReturnPerson {
                    code,
                    name,
                    tax_code,
                    pit_mode,
                    months: u32::try_from(months).unwrap_or(0),
                    income,
                    exempt,
                    insurance,
                    deduction,
                    taxable,
                    withheld,
                },
            )
            .collect();
        Ok(PitReturnInputs {
            from: vab_domain::dates::format_date(from),
            to: vab_domain::dates::format_date(to),
            runs,
            people,
        })
    }
}
