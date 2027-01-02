use super::*;

async fn preview_run(db_: &Db, month: &str, catch_up: bool) -> Result<AssetRunView, AppError> {
    let month = month_arg(month)?;
    let mut r = db_.read().await?;
    let plan = plan_run(&mut r, month, catch_up).await?;
    Ok(run_view(month, &plan, vec![]))
}

async fn post_run(
    db_: &Db,
    actor: &Actor,
    month: &str,
    catch_up: bool,
) -> Result<AssetRunView, AppError> {
    let month = month_arg(month)?;
    in_tx!(db_, |tx| {
        let c = tx.c();
        let plan = plan_run(c, month, catch_up).await?;
        let entries = &plan.entries;
        let mut numbers = Vec::new();
        for (kind, label) in [
            ("fixed", "Khấu hao tài sản cố định"),
            ("prepaid", "Phân bổ chi phí trả trước, công cụ dụng cụ"),
        ] {
            let mine: Vec<&Entry> = entries.iter().filter(|e| e.card.kind == kind).collect();
            if mine.is_empty() {
                continue;
            }
            let mut per_pair: BTreeMap<(Month, String, String), i64> = BTreeMap::new();
            for e in &mine {
                *per_pair
                    .entry((e.month, e.expense.clone(), e.card.credit_account.clone()))
                    .or_default() += e.amount;
            }
            let memo = format!("{label} tháng {}", vn_month(month));
            let lines: Vec<VoucherLineInput> = per_pair
                .into_iter()
                .map(|((of, exp, cr), v)| VoucherLineInput {
                    debit_code: Some(exp),
                    credit_code: Some(cr),
                    amount: Some(v),
                    memo: if of == month {
                        memo.clone()
                    } else {
                        format!("{label} tháng {}, ghi bù", vn_month(of))
                    },
                    ..Default::default()
                })
                .collect();
            let saved =
                save_in_tx(c, actor, None, &pks(month.last_day(), memo, lines), None).await?;
            if saved.voucher.status != VoucherStatus::Posted {
                act_in_tx(
                    c,
                    actor,
                    saved.voucher.id,
                    WorkflowAction::SelfPost,
                    "",
                    None,
                )
                .await?;
            }
            for e in &mine {
                sqlx::query("INSERT INTO asset_run (asset_id, month, amount, voucher_id) VALUES (?1,?2,?3,?4)")
                .bind(e.card.id)
                .bind(e.month.to_string())
                .bind(e.amount)
                .bind(id_bytes(saved.voucher.id))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            numbers.push(saved.voucher.voucher_no.as_str().to_owned());
        }
        if !entries.is_empty() {
            audit::append(
                c,
                &actor.username,
                "asset_run",
                &month.to_string(),
                &entries.len().to_string(),
            )
            .await?;
        }
        Ok::<AssetRunView, AppError>(run_view(month, &plan, numbers))
    })
}

impl Db {
    pub(crate) async fn assets_run_preview(
        &self,
        _actor: &Actor,
        month: &str,
    ) -> Result<AssetRunView, AppError> {
        preview_run(self, month, false).await
    }

    pub(crate) async fn assets_catch_up_preview(
        &self,
        _actor: &Actor,
        month: &str,
    ) -> Result<AssetRunView, AppError> {
        preview_run(self, month, true).await
    }

    pub(crate) async fn assets_run_post(
        &self,
        actor: &Actor,
        month: &str,
    ) -> Result<AssetRunView, AppError> {
        post_run(self, actor, month, false).await
    }

    pub(crate) async fn assets_catch_up_post(
        &self,
        actor: &Actor,
        month: &str,
    ) -> Result<AssetRunView, AppError> {
        post_run(self, actor, month, true).await
    }
    pub(crate) async fn assets_runs(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<AssetRunRecord>, AppError> {
        let mut r = self.read().await?;
        let rows: Vec<(String, i64, i64, String)> = sqlx::query_as(
            "SELECT r.month, COUNT(*), SUM(r.amount), GROUP_CONCAT(DISTINCT v.voucher_no) \
             FROM asset_run r JOIN voucher v ON v.id = r.voucher_id GROUP BY r.month ORDER BY r.month DESC",
        )
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(month, n, total, v)| AssetRunRecord {
                month,
                assets: u32::try_from(n).unwrap_or(0),
                total,
                vouchers: v.split(',').map(str::to_owned).collect(),
            })
            .collect())
    }

    pub(crate) async fn assets_run_cancel(
        &self,
        actor: &Actor,
        month: &str,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        let month = month_arg(month)?;
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let latest: Option<String> = sqlx::query_scalar("SELECT MAX(month) FROM asset_run")
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if latest.as_deref() != Some(month.to_string().as_str()) {
                return Err(AppError::conflict(
                    "not_latest_run",
                    "Chỉ hủy được tháng khấu hao, phân bổ gần nhất đã ghi sổ.",
                ));
            }
            let disposed: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM asset a JOIN asset_run r ON r.asset_id = a.id WHERE a.disposed_on IS NOT NULL \
                 AND r.voucher_id IN (SELECT voucher_id FROM asset_run WHERE month = ?1)",
            )
            .bind(month.to_string())
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if disposed > 0 {
                return Err(AppError::conflict(
                    "disposal_uses_run",
                    "Có tài sản đã thanh lý dựa trên tháng này. Hãy hủy thanh lý trước.",
                ));
            }
            let vouchers: Vec<Vec<u8>> =
                sqlx::query_scalar("SELECT DISTINCT voucher_id FROM asset_run WHERE month = ?1")
                    .bind(month.to_string())
                    .fetch_all(&mut *c)
                    .await
                    .map_err(db)?;
            for v in vouchers {
                sqlx::query("DELETE FROM asset_run WHERE voucher_id = ?1")
                    .bind(&v)
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                let vid = VoucherId::from_uuid(uuid_of(&v)?);
                act_in_tx(
                    c,
                    actor,
                    vid,
                    WorkflowAction::Cancel,
                    &input.reason,
                    input.date,
                )
                .await?;
            }
            audit::append(
                c,
                &actor.username,
                "asset_run_cancelled",
                &month.to_string(),
                &input.reason,
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}
