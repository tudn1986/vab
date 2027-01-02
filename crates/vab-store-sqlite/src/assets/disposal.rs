use super::*;

async fn by_output_pending(
    c: &mut SqliteConnection,
    card: &Card,
    m: Month,
    booked: i64,
) -> Result<i64, AppError> {
    let after: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM asset_run WHERE asset_id = ?1 AND month > ?2")
            .bind(card.id)
            .bind(m.to_string())
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    if after > 0 {
        return Ok(-after);
    }
    let waiting: Vec<i64> = sqlx::query_scalar(
        "SELECT o.units FROM asset_output o WHERE o.asset_id = ?1 AND o.month <= ?2 AND NOT EXISTS \
         (SELECT 1 FROM asset_run r WHERE r.asset_id = o.asset_id AND r.month = o.month)",
    )
    .bind(card.id)
    .bind(m.to_string())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let due = waiting
        .iter()
        .filter(|u| card.units_amount(card.before + booked, **u) > 0)
        .count();
    i64::try_from(due).map_err(AppError::internal)
}

impl Db {
    pub(crate) async fn dispose_asset(
        &self,
        actor: &Actor,
        id: i64,
        input: &AssetDisposeInput,
    ) -> Result<AssetView, AppError> {
        if input.reason.trim().is_empty() {
            return Err(bad("Phải nhập lý do thanh lý, xóa sổ."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            if card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "already_disposed",
                    "Tài sản đã được thanh lý.",
                ));
            }
            if input.date < s2d(&card.in_service)? {
                return Err(bad("Ngày thanh lý không được trước ngày đưa vào sử dụng."));
            }
            let m = Month::of(input.date);
            let (n, booked): (i64, i64) = sqlx::query_as(
                "SELECT COUNT(*), COALESCE(SUM(amount), 0) FROM asset_run WHERE asset_id = ?1",
            )
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            let due = if card.method == "units" {
                n + by_output_pending(c, &card, m, booked).await?
            } else {
                card.due_before(m.plus(1))
            };
            if n < due {
                return Err(AppError::conflict(
                    "run_first",
                    format!(
                        "Hãy chạy khấu hao, phân bổ đến tháng {} trước khi thanh lý.",
                        vn_month(m)
                    ),
                ));
            }
            if n > due {
                return Err(AppError::conflict(
                    "disposal_date",
                    format!(
                        "Đã chạy khấu hao, phân bổ sau tháng {}. Hãy hủy các tháng đó hoặc chọn ngày thanh lý muộn hơn.",
                        vn_month(m)
                    ),
                ));
            }
            let accumulated = card.before + booked;
            let remaining = card.cost - accumulated;
            let loss = if input.loss_account.trim().is_empty() {
                "811"
            } else {
                input.loss_account.trim()
            };
            let mut lines = Vec::new();
            if card.kind == "fixed" {
                if accumulated > 0 {
                    lines.push(VoucherLineInput {
                        debit_code: Some(card.credit_account.clone()),
                        credit_code: Some(card.cost_account.clone()),
                        amount: Some(accumulated),
                        memo: "Hao mòn lũy kế".into(),
                        ..Default::default()
                    });
                }
                if remaining > 0 {
                    account_ok_soft(
                        c,
                        0,
                        "debit",
                        crate::pairs::soft::Side::Debit,
                        loss,
                        "chi phí thanh lý",
                        &["expense"],
                    )
                    .await?;
                    lines.push(VoucherLineInput {
                        debit_code: Some(loss.to_owned()),
                        credit_code: Some(card.cost_account.clone()),
                        amount: Some(remaining),
                        memo: "Giá trị còn lại".into(),
                        ..Default::default()
                    });
                }
            } else if remaining > 0 {
                let expense = if input.loss_account.trim().is_empty() {
                    card.expense_account.clone()
                } else {
                    account_ok_soft(
                        c,
                        0,
                        "debit",
                        crate::pairs::soft::Side::Debit,
                        loss,
                        "chi phí ghi giảm",
                        &["expense"],
                    )
                    .await?;
                    loss.to_owned()
                };
                lines.push(VoucherLineInput {
                    debit_code: Some(expense),
                    credit_code: Some(card.credit_account.clone()),
                    amount: Some(remaining),
                    memo: "Chi phí còn lại".into(),
                    ..Default::default()
                });
            }
            let mut voucher: Option<Vec<u8>> = None;
            if !lines.is_empty() {
                let memo = format!(
                    "{} {} {}: {}",
                    if card.kind == "fixed" {
                        "Thanh lý TSCĐ"
                    } else {
                        "Xóa sổ chi phí trả trước"
                    },
                    card.code,
                    card.name,
                    input.reason.trim()
                );
                let saved = save_in_tx(c, actor, None, &pks(input.date, memo, lines), None).await?;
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
                voucher = Some(id_bytes(saved.voucher.id));
            }
            for (role, deal, kind) in [
                ("sale", input.sale.as_ref(), Kind::Sale),
                ("expense", input.expense.as_ref(), Kind::Purchase),
            ] {
                let Some(deal) = deal else { continue };
                let t = deal_trade(&card, input, deal, kind)?;
                let (_, vid) = post_trade_in_tx(c, actor, kind, &t, None).await?;
                sqlx::query(
                    "INSERT INTO asset_disposal_doc (asset_id, role, voucher_id) VALUES (?1, ?2, ?3)",
                )
                .bind(id)
                .bind(role)
                .bind(id_bytes(vid))
                .execute(&mut *c)
                .await
                .map_err(db)?;
                sqlx::query(
                    "INSERT OR IGNORE INTO asset_disposal_voucher (voucher_id) VALUES (?1)",
                )
                .bind(id_bytes(vid))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            }
            sqlx::query(
                "UPDATE asset SET disposed_on = ?2, disposal_voucher_id = ?3 WHERE id = ?1",
            )
            .bind(id)
            .bind(d2s(input.date))
            .bind(voucher)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_disposed",
                &card.code,
                input.reason.trim(),
            )
            .await?;
            view_by_id(c, id).await
        })
    }

    pub(crate) async fn dispose_asset_extra(
        &self,
        _actor: &Actor,
        _id: i64,
        input: &AssetDisposeInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(if input.sale.is_some() || input.expense.is_some() {
            vec![(Function::Trade, Action::CREATE)]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn undispose_asset_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _input: &StockCancelInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let n: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM asset_disposal_doc WHERE asset_id = ?1")
                .bind(id)
                .fetch_one(&mut *r)
                .await
                .map_err(db)?;
        Ok(if n > 0 {
            vec![(Function::Trade, Action::UNPOST)]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn undispose_asset(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<AssetView, AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            if card.disposed_on.is_none() {
                return Err(AppError::conflict("not_disposed", "Tài sản chưa thanh lý."));
            }
            if let Some(v) = &card.disposal_voucher {
                let vid = VoucherId::from_uuid(uuid_of(v)?);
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
            let docs: Vec<Vec<u8>> = sqlx::query_scalar(
                "SELECT voucher_id FROM asset_disposal_doc WHERE asset_id = ?1 ORDER BY role DESC",
            )
            .bind(id)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            for b in docs {
                let vid = VoucherId::from_uuid(uuid_of(&b)?);
                if trade_view(c, vid).await?.active {
                    cancel_trade_in_tx(c, actor, vid, input).await?;
                }
            }
            sqlx::query("DELETE FROM asset_disposal_doc WHERE asset_id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE asset SET disposed_on = NULL, disposal_voucher_id = NULL WHERE id = ?1",
            )
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_undisposed",
                &card.code,
                &input.reason,
            )
            .await?;
            view_by_id(c, id).await
        })
    }
}
