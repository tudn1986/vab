use super::*;

impl Db {
    pub(crate) async fn upgrade_asset(
        &self,
        actor: &Actor,
        id: i64,
        input: &AssetUpgradeInput,
    ) -> Result<AssetView, AppError> {
        if input.added_cost <= 0 {
            return Err(bad("Chi phí nâng cấp phải lớn hơn 0."));
        }
        if !(1..=1200).contains(&input.months) {
            return Err(bad("Số tháng khấu hao sau nâng cấp phải từ 1 đến 1200."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            if card.kind != "fixed" {
                return Err(bad(
                    "Chỉ nâng cấp được tài sản cố định. Chi phí trả trước, công cụ dụng cụ không nâng cấp.",
                ));
            }
            if card.method == "units" {
                return Err(bad(
                    "Thẻ khấu hao theo sản lượng không nâng cấp được: hãy đánh giá lại hoặc đổi sản lượng theo công suất.",
                ));
            }
            if card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "asset_disposed",
                    "Thẻ đã thanh lý, không nâng cấp được.",
                ));
            }
            let (booked, last): (i64, Option<String>) = sqlx::query_as(
                "SELECT COALESCE(SUM(amount), 0), MAX(month) FROM asset_run WHERE asset_id = ?1",
            )
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            let floor = match last.as_deref() {
                Some(m) => month_of(m)?.plus(1),
                None => card.first,
            };
            let start = books_start(c).await?;
            let mut effective = floor;
            if let Some(last_seg) = card.segs.last() {
                effective = effective.max(last_seg.start);
            }
            let date = match input.date {
                Some(d) => {
                    if d < s2d(&card.in_service)? {
                        return Err(bad("Ngày nâng cấp không được trước ngày đưa vào sử dụng."));
                    }
                    effective = effective.max(Month::of(d).plus(1));
                    d
                }
                None => floor.plus(-1).last_day().max(start.first_day()),
            };
            if effective.since(floor) > 1200 {
                return Err(bad(
                    "Ngày nâng cấp quá xa tháng khấu hao gần nhất. Hãy kiểm tra lại ngày.",
                ));
            }
            let mut accumulated = card.before + booked;
            let mut m = floor;
            while m < effective {
                accumulated += card.amount_in(m).unwrap_or(0);
                m = m.plus(1);
            }
            let new_cost = card.cost + input.added_cost;
            let base = new_cost - card.salvage - accumulated;
            if base <= 0 {
                return Err(bad(
                    "Sau nâng cấp không còn giá trị phải khấu hao. Hãy kiểm tra nguyên giá và hao mòn của thẻ.",
                ));
            }
            let source = input.source_account.trim();
            let mut voucher: Option<Vec<u8>> = None;
            if !source.is_empty() {
                if source == card.cost_account {
                    return Err(bad(
                        "Tài khoản ghi có không được trùng tài khoản nguyên giá.",
                    ));
                }
                account_ok_soft(
                    c,
                    0,
                    "credit",
                    crate::pairs::soft::Side::Credit,
                    source,
                    "nguồn chi phí nâng cấp",
                    &["asset", "liability"],
                )
                .await?;
                let memo = format!(
                    "Nâng cấp TSCĐ {} {}{}",
                    card.code,
                    card.name,
                    if input.note.trim().is_empty() {
                        String::new()
                    } else {
                        format!(": {}", input.note.trim())
                    }
                );
                let credit_object = if input.object_code.trim().is_empty() {
                    None
                } else {
                    let b: Vec<u8> = sqlx::query_scalar(
                        "SELECT id FROM accounting_object WHERE code = ?1 AND active = 1",
                    )
                    .bind(input.object_code.trim())
                    .fetch_optional(&mut *c)
                    .await
                    .map_err(db)?
                    .ok_or_else(|| AppError::not_found("đối tượng"))?;
                    Some(vab_domain::ObjectId::from_uuid(uuid_of(&b)?))
                };
                let lines = vec![VoucherLineInput {
                    debit_code: Some(card.cost_account.clone()),
                    credit_code: Some(source.to_owned()),
                    credit_object,
                    amount: Some(input.added_cost),
                    memo: memo.clone(),
                    ..Default::default()
                }];
                let saved = save_in_tx(c, actor, None, &pks(date, memo, lines), None).await?;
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
            let fm = amortization::first_month(
                s2d(&card.in_service)?,
                StartRule::parse(&card.start_rule).unwrap_or(StartRule::NextMonth),
            );
            let new_life = effective.since(fm) + i64::from(input.months);
            sqlx::query(
                "INSERT INTO asset_upgrade (asset_id, effective_month, upgrade_date, added_cost, months, base, \
                 source_account, voucher_id, prev_cost, prev_life_months, note, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            )
            .bind(id)
            .bind(effective.to_string())
            .bind(d2s(date))
            .bind(input.added_cost)
            .bind(i64::from(input.months))
            .bind(base)
            .bind(source)
            .bind(voucher)
            .bind(card.cost)
            .bind(card.life_months)
            .bind(input.note.trim())
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE asset SET cost = ?2, life_months = ?3 WHERE id = ?1")
                .bind(id)
                .bind(new_cost)
                .bind(new_life.max(1))
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_upgraded",
                &card.code,
                &input.added_cost.to_string(),
            )
            .await?;
            view_by_id(c, id).await
        })
    }

    pub(crate) async fn cancel_asset_upgrade(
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
            if card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "asset_disposed",
                    "Thẻ đã thanh lý. Hãy hoàn tác thanh lý trước.",
                ));
            }
            let up: Option<LastUpgrade> = sqlx::query_as(
                "SELECT id, effective_month, added_cost, voucher_id, prev_cost, prev_life_months \
                 FROM asset_upgrade WHERE asset_id = ?1 ORDER BY id DESC LIMIT 1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let Some((up_id, effective, _added, voucher, prev_cost, prev_life)) = up else {
                return Err(AppError::conflict(
                    "no_upgrade",
                    "Thẻ chưa nâng cấp lần nào.",
                ));
            };
            let later: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM asset_revalue WHERE asset_id = ?1 \
                 AND created_at > (SELECT created_at FROM asset_upgrade WHERE id = ?2)",
            )
            .bind(id)
            .bind(up_id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if later > 0 {
                return Err(AppError::conflict(
                    "revalued_after",
                    "Thẻ đã đánh giá lại sau lần nâng cấp này. Hãy hủy lần đánh giá lại trước.",
                ));
            }
            let used: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM asset_run WHERE asset_id = ?1 AND month >= ?2",
            )
            .bind(id)
            .bind(&effective)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if used > 0 {
                return Err(AppError::conflict(
                    "upgrade_in_use",
                    format!(
                        "Đã chạy khấu hao theo lịch mới từ tháng {}. Hãy hủy các tháng đó trước khi hủy nâng cấp.",
                        vn_month(month_of(&effective)?)
                    ),
                ));
            }
            if let Some(v) = &voucher {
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
            sqlx::query("DELETE FROM asset_upgrade WHERE id = ?1")
                .bind(up_id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE asset SET cost = ?2, life_months = ?3 WHERE id = ?1")
                .bind(id)
                .bind(prev_cost)
                .bind(prev_life)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_upgrade_cancelled",
                &card.code,
                &input.reason,
            )
            .await?;
            view_by_id(c, id).await
        })
    }
}
