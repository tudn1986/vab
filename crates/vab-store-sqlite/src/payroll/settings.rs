use super::*;

impl Db {
    pub(crate) async fn payroll_setting(&self, _actor: &Actor) -> Result<PayrollSetting, AppError> {
        let mut r = self.read().await?;
        setting(&mut r).await
    }

    pub(crate) async fn set_payroll_setting(
        &self,
        actor: &Actor,
        input: &PayrollSetting,
    ) -> Result<PayrollSetting, AppError> {
        if !(1..=4).contains(&input.region) {
            return Err(bad("Vùng lương tối thiểu phải từ 1 đến 4."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            for (code, what, kinds) in [
                (
                    &input.acct_direct,
                    "chi phí nhân công trực tiếp",
                    &["expense"][..],
                ),
                (
                    &input.acct_production,
                    "chi phí nhân viên phân xưởng",
                    &["expense"][..],
                ),
                (
                    &input.acct_selling,
                    "chi phí nhân viên bán hàng",
                    &["expense"][..],
                ),
                (
                    &input.acct_admin,
                    "chi phí nhân viên quản lý",
                    &["expense"][..],
                ),
                (&input.acct_union_due, "đoàn phí", &["liability"][..]),
            ] {
                account_ok(c, code.trim(), what, kinds).await?;
            }
            sqlx::query(
                "UPDATE payroll_setting SET region = ?1, acct_direct = ?2, acct_production = ?3, acct_selling = ?4, \
                 acct_admin = ?5, acct_union_due = ?6 WHERE id = 1",
            )
            .bind(i64::from(input.region))
            .bind(input.acct_direct.trim())
            .bind(input.acct_production.trim())
            .bind(input.acct_selling.trim())
            .bind(input.acct_admin.trim())
            .bind(input.acct_union_due.trim())
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "payroll_setting",
                &input.region.to_string(),
                "",
            )
            .await?;
            setting(c).await
        })
    }

    pub(crate) async fn list_payroll_params(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<ParamSetView>, AppError> {
        let mut r = self.read().await?;
        let (sets, origins) = all_sets(&mut r).await?;
        Ok(sets
            .into_iter()
            .map(|s| ParamSetView {
                effective_from: d2s(s.effective_from),
                origin: origins
                    .get(&s.effective_from)
                    .copied()
                    .unwrap_or("entered")
                    .to_owned(),
                params: s.params,
            })
            .collect())
    }

    pub(crate) async fn add_payroll_param(
        &self,
        actor: &Actor,
        input: &ParamSetInput,
    ) -> Result<Vec<ParamSetView>, AppError> {
        if input.effective_from.day() != 1 {
            return Err(bad(
                "Bộ tham số phải có hiệu lực từ ngày đầu tiên của một tháng.",
            ));
        }
        input.params.validate().map_err(bad)?;
        let body = serde_json::to_string(&input.params).map_err(AppError::internal)?;
        {
            let mut tx = self.begin().await?;
            let r: Result<(), AppError> = async {
                let c = tx.c();
                sqlx::query(
                    "INSERT OR REPLACE INTO payroll_param (effective_from, body, created_by, created_at) VALUES (?1,?2,?3,?4)",
                )
                .bind(d2s(input.effective_from))
                .bind(&body)
                .bind(&actor.username)
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
                audit::append(
                    c,
                    &actor.username,
                    "payroll_param",
                    &d2s(input.effective_from),
                    &input.params.source,
                )
                .await?;
                Ok(())
            }
            .await;
            match r {
                Ok(()) => tx.commit().await?,
                Err(e) => {
                    tx.rollback().await;
                    return Err(e);
                }
            }
        }
        self.list_payroll_params(actor).await
    }
}
