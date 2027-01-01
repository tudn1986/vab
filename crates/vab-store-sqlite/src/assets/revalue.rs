use super::*;

type RevalueRow = (
    i64,
    String,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    String,
    Option<String>,
    String,
    String,
    String,
);

pub(super) async fn revalues_of(
    r: &mut SqliteConnection,
    id: i64,
) -> Result<Vec<AssetRevalue>, AppError> {
    let rows = sqlx::query_as::<_, RevalueRow>(
        "SELECT x.id, x.effective_month, x.revalue_date, x.old_cost, x.new_cost, x.old_accumulated, x.new_accumulated, \
         x.months, x.base, x.reserve_account, v.voucher_no, x.note, x.created_by, x.created_at FROM asset_revalue x \
         LEFT JOIN voucher v ON v.id = x.voucher_id WHERE x.asset_id = ?1 ORDER BY x.id",
    )
    .bind(id)
    .fetch_all(&mut *r)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|x| AssetRevalue {
            id: x.0,
            effective_month: x.1,
            date: x.2,
            old_cost: x.3,
            new_cost: x.4,
            old_accumulated: x.5,
            new_accumulated: x.6,
            months: u32::try_from(x.7).unwrap_or(0),
            base: x.8,
            reserve_account: x.9,
            voucher_no: x.10,
            note: x.11,
            by: x.12,
            at: x.13,
        })
        .collect())
}

impl Db {
    pub(crate) async fn revalue_asset(
        &self,
        actor: &Actor,
        id: i64,
        input: &AssetRevalueInput,
    ) -> Result<AssetView, AppError> {
        if input.new_cost <= 0 {
            return Err(bad("Nguyên giá mới phải lớn hơn 0."));
        }
        if !(1..=1200).contains(&input.months) {
            return Err(bad(
                "Số tháng khấu hao sau đánh giá lại phải từ 1 đến 1200.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let card = card_by_id(c, id).await?;
            let prepaid = card.kind == "prepaid";
            if !prepaid && card.kind != "fixed" {
                return Err(bad("Chỉ đánh giá lại được tài sản cố định."));
            }
            if prepaid && input.new_cost != card.cost {
                return Err(bad(
                    "Công cụ dụng cụ, chi phí trả trước: giữ nguyên giá trị ban đầu, chỉ điều chỉnh giá trị còn lại và số kỳ phân bổ còn lại.",
                ));
            }
            if card.method == "units" {
                return Err(bad(
                    "Thẻ khấu hao theo sản lượng không đánh giá lại được: hãy lập thẻ mới.",
                ));
            }
            if card.disposed_on.is_some() {
                return Err(AppError::conflict(
                    "asset_disposed",
                    "Thẻ đã thanh lý, không đánh giá lại được.",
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
            let mut effective = floor;
            if let Some(last_seg) = card.segs.last() {
                effective = effective.max(last_seg.start);
            }
            let start = books_start(c).await?;
            let date = match input.date {
                Some(d) => {
                    if d < s2d(&card.in_service)? {
                        return Err(bad(
                            "Ngày đánh giá lại không được trước ngày đưa vào sử dụng.",
                        ));
                    }
                    effective = effective.max(Month::of(d).plus(1));
                    d
                }
                None => floor.plus(-1).last_day().max(start.first_day()),
            };
            if effective != floor {
                return Err(AppError::conflict(
                    "run_first",
                    format!(
                        "Hãy chạy khấu hao đến hết tháng {} trước khi đánh giá lại.",
                        vn_month(effective.plus(-1))
                    ),
                ));
            }
            let old_accumulated = card.before + booked;
            let new_accumulated = match input.new_accumulated {
                Some(a) => a,
                None => i64::try_from(
                    i128::from(old_accumulated) * i128::from(input.new_cost)
                        / i128::from(card.cost),
                )
                .map_err(|_| bad("Hao mòn lũy kế mới quá lớn."))?,
            };
            if new_accumulated < booked {
                return Err(bad(format!(
                    "Hao mòn lũy kế mới không được nhỏ hơn số đã khấu hao trong kỳ sổ ({booked})."
                )));
            }
            let base = input.new_cost - card.salvage - new_accumulated;
            if base <= 0 {
                return Err(bad(
                    "Sau đánh giá lại không còn giá trị phải khấu hao: hao mòn lũy kế mới phải nhỏ hơn nguyên giá mới trừ giá trị thanh lý.",
                ));
            }
            let d_cost = input.new_cost - card.cost;
            let d_acc = new_accumulated - old_accumulated;
            if d_cost == 0 && d_acc == 0 {
                return Err(bad(
                    "Nguyên giá và hao mòn lũy kế không đổi: không cần đánh giá lại.",
                ));
            }
            let waiting;
            let reserve = match input.reserve_account.trim() {
                "" if prepaid => {
                    let side = if d_acc > 0 {
                        crate::pairs::soft::Side::Debit
                    } else {
                        crate::pairs::soft::Side::Credit
                    };
                    waiting = crate::pairs::soft::missing(
                        c,
                        0,
                        "reserve",
                        side,
                        None,
                        "TK đối ứng của phần chênh lệch",
                    )
                    .await?;
                    waiting.as_str()
                }
                "" => "412",
                a => a,
            };
            if prepaid {
                account_ok(
                    c,
                    reserve,
                    "đối ứng điều chỉnh",
                    &["expense", "asset", "liability", "equity", "revenue"],
                )
                .await?;
            } else {
                account_ok_soft(
                    c,
                    0,
                    "reserve",
                    crate::pairs::soft::Side::Credit,
                    reserve,
                    "chênh lệch đánh giá lại",
                    &["equity"],
                )
                .await?;
            }
            let memo = format!(
                "{} {} {}{}",
                if prepaid {
                    "Điều chỉnh giá trị còn lại CCDC"
                } else {
                    "Đánh giá lại TSCĐ"
                },
                card.code,
                card.name,
                if input.note.trim().is_empty() {
                    String::new()
                } else {
                    format!(": {}", input.note.trim())
                }
            );
            let mut lines = Vec::new();
            if d_cost != 0 {
                let (debit, credit) = if d_cost > 0 {
                    (card.cost_account.as_str(), reserve)
                } else {
                    (reserve, card.cost_account.as_str())
                };
                lines.push(VoucherLineInput {
                    debit_code: Some(debit.to_owned()),
                    credit_code: Some(credit.to_owned()),
                    amount: Some(d_cost.abs()),
                    memo: "Điều chỉnh nguyên giá".into(),
                    ..Default::default()
                });
            }
            if d_acc != 0 {
                let (debit, credit) = if d_acc > 0 {
                    (reserve, card.credit_account.as_str())
                } else {
                    (card.credit_account.as_str(), reserve)
                };
                lines.push(VoucherLineInput {
                    debit_code: Some(debit.to_owned()),
                    credit_code: Some(credit.to_owned()),
                    amount: Some(d_acc.abs()),
                    memo: "Điều chỉnh hao mòn lũy kế".into(),
                    ..Default::default()
                });
            }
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
            let fm = amortization::first_month(
                s2d(&card.in_service)?,
                StartRule::parse(&card.start_rule).unwrap_or(StartRule::NextMonth),
            );
            let new_life = effective.since(fm) + i64::from(input.months);
            sqlx::query(
                "INSERT INTO asset_revalue (asset_id, effective_month, revalue_date, old_cost, new_cost, old_accumulated, \
                 new_accumulated, months, base, reserve_account, voucher_id, prev_life_months, note, created_by, created_at) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            )
            .bind(id)
            .bind(effective.to_string())
            .bind(d2s(date))
            .bind(card.cost)
            .bind(input.new_cost)
            .bind(old_accumulated)
            .bind(new_accumulated)
            .bind(i64::from(input.months))
            .bind(base)
            .bind(reserve)
            .bind(id_bytes(saved.voucher.id))
            .bind(card.life_months)
            .bind(input.note.trim())
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE asset SET cost = ?2, depreciated_before = depreciated_before + ?3, life_months = ?4 WHERE id = ?1",
            )
            .bind(id)
            .bind(input.new_cost)
            .bind(d_acc)
            .bind(new_life.max(1))
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_revalued",
                &card.code,
                &format!("{} → {}", card.cost, input.new_cost),
            )
            .await?;
            view_by_id(c, id).await
        })
    }

    pub(crate) async fn cancel_asset_revalue(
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
            type Last = (
                i64,
                String,
                i64,
                i64,
                i64,
                i64,
                Option<Vec<u8>>,
                i64,
                String,
            );
            let up: Option<Last> = sqlx::query_as(
                "SELECT id, effective_month, old_cost, old_accumulated, new_accumulated, new_cost, voucher_id, \
                 prev_life_months, created_at FROM asset_revalue WHERE asset_id = ?1 ORDER BY id DESC LIMIT 1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let Some((
                rid,
                effective,
                old_cost,
                old_acc,
                new_acc,
                _new_cost,
                voucher,
                prev_life,
                at,
            )) = up
            else {
                return Err(AppError::conflict(
                    "no_revalue",
                    "Thẻ chưa đánh giá lại lần nào.",
                ));
            };
            let after: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM asset_upgrade WHERE asset_id = ?1 AND created_at > ?2",
            )
            .bind(id)
            .bind(&at)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if after > 0 {
                return Err(AppError::conflict(
                    "upgraded_after",
                    "Thẻ đã nâng cấp sau lần đánh giá lại này. Hãy hủy lần nâng cấp trước.",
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
                    "revalue_in_use",
                    format!(
                        "Đã chạy khấu hao theo lịch mới từ tháng {}. Hãy hủy các tháng đó trước khi hủy đánh giá lại.",
                        vn_month(month_of(&effective)?)
                    ),
                ));
            }
            if let Some(v) = &voucher {
                act_in_tx(
                    c,
                    actor,
                    VoucherId::from_uuid(uuid_of(v)?),
                    WorkflowAction::Cancel,
                    &input.reason,
                    input.date,
                )
                .await?;
            }
            sqlx::query("DELETE FROM asset_revalue WHERE id = ?1")
                .bind(rid)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE asset SET cost = ?2, depreciated_before = depreciated_before - ?3, life_months = ?4 WHERE id = ?1",
            )
            .bind(id)
            .bind(old_cost)
            .bind(new_acc - old_acc)
            .bind(prev_life)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "asset_revalue_cancelled",
                &card.code,
                &input.reason,
            )
            .await?;
            view_by_id(c, id).await
        })
    }
}
