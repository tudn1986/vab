use super::*;

impl Db {
    pub(crate) async fn stock_stocktake(
        &self,
        actor: &Actor,
        input: &StocktakeInput,
    ) -> Result<StocktakeView, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            stocktake_in(c, actor, input, false).await
        })
    }

    pub(crate) async fn stock_stocktake_batch(
        &self,
        actor: &Actor,
        input: &StocktakeBatchInput,
    ) -> Result<Vec<StocktakeView>, AppError> {
        let Some(first) = input.lines.first() else {
            return Err(bad("Biên bản kiểm kê chưa có dòng nào."));
        };
        if input.lines.len() > 2000 {
            return Err(bad("Một biên bản kiểm kê tối đa 2000 dòng."));
        }
        let mut seen = std::collections::BTreeSet::new();
        for l in &input.lines {
            if l.warehouse.trim() != first.warehouse.trim() || l.date != first.date {
                return Err(bad(
                    "Các dòng của một biên bản kiểm kê phải cùng kho và cùng ngày.",
                ));
            }
            let key = (
                l.item.trim().to_owned(),
                l.inventory_account
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_owned(),
            );
            if !seen.insert(key) {
                return Err(bad(format!(
                    "Mặt hàng {} có hai dòng trong biên bản kiểm kê.",
                    l.item.trim()
                )));
            }
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let mut out = Vec::with_capacity(input.lines.len());
            for (i, l) in input.lines.iter().enumerate() {
                let v = stocktake_in(c, actor, l, false).await.map_err(|mut e| {
                    e.message_vi = format!("Dòng {} ({}): {}", i + 1, l.item.trim(), e.message_vi);
                    e
                })?;
                out.push(v);
            }
            Ok::<_, AppError>(out)
        })
    }

    pub(crate) async fn stock_stocktakes(
        &self,
        _actor: &Actor,
    ) -> Result<Vec<StocktakeView>, AppError> {
        let mut r = self.read().await?;
        let ids: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM stocktake WHERE id NOT IN (SELECT stocktake_id FROM stock_count_line WHERE stocktake_id IS NOT NULL) \
                 ORDER BY stocktake_date DESC, id DESC")
                .fetch_all(&mut *r)
                .await
                .map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            out.push(stocktake_by_id(&mut r, id).await?);
        }
        Ok(out)
    }

    pub(crate) async fn stock_cancel_stocktake_extra(
        &self,
        _actor: &Actor,
        id: i64,
        _input: &StockCancelInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        let mut r = self.read().await?;
        let move_id: Option<i64> =
            sqlx::query_scalar("SELECT move_id FROM stocktake WHERE id = ?1")
                .bind(id)
                .fetch_optional(&mut *r)
                .await
                .map_err(db)?
                .flatten();
        let Some(mid) = move_id else {
            return Ok(Vec::new());
        };
        let m = find_move(&mut r, mid).await?;
        Ok(if m.kind == "issue" {
            Vec::new()
        } else {
            vec![(Function::Stock, Action::UNPOST)]
        })
    }

    pub(crate) async fn stock_cancel_stocktake(
        &self,
        actor: &Actor,
        id: i64,
        input: &StockCancelInput,
    ) -> Result<(), AppError> {
        if input.reason.trim().is_empty() {
            return Err(AppError::bad_request(
                "reason_required",
                "Phải nhập lý do hủy biên bản kiểm kê.",
            ));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let owner: Option<String> = sqlx::query_scalar(
                "SELECT k.doc_no FROM stock_count_line l JOIN stock_count k ON k.id = l.count_id WHERE l.stocktake_id = ?1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            if let Some(no) = owner {
                return Err(AppError::conflict(
                    "owned_by_count",
                    format!("Dòng này thuộc biên bản kiểm kê {no}. Hãy mở lại biên bản đó."),
                ));
            }
            stocktake_cancel_in_tx(c, actor, id, input).await
        })
    }
}

pub(crate) async fn stocktake_in(
    c: &mut SqliteConnection,
    actor: &Actor,
    input: &StocktakeInput,
    late: bool,
) -> Result<StocktakeView, AppError> {
    let counted = Decimal::from_str(input.counted_qty.trim())
        .map_err(|_| bad(format!("Số lượng đếm không hợp lệ: {}", input.counted_qty)))?;
    if counted < Decimal::ZERO || counted.scale() > 4 {
        return Err(bad(
            "Số lượng đếm phải từ 0 trở lên và có tối đa 4 chữ số thập phân.",
        ));
    }
    let counted = counted.normalize();
    crate::load::ensure_period_open(c, input.date).await?;
    let item = any_item_by_code(c, &input.item).await?;
    let (wh, wh_code) = any_warehouse_by_code(c, &input.warehouse).await?;
    let later: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 AND move_date > ?3",
            )
            .bind(&item.id)
            .bind(&wh)
            .bind(d2s(input.date))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    if later > 0 && !late {
        return Err(AppError::conflict(
            "stocktake_not_latest",
            format!(
                "Kho {wh_code} còn phiếu của {} phát sinh sau ngày {}. Chỉ kiểm kê được đến ngày của phiếu cuối cùng trở đi.",
                item.code,
                d2s(input.date)
            ),
        ));
    }
    let (pool, mut book) = resolve_pool(
        c,
        &item.id,
        &item.code,
        &item.inventory_account,
        &wh,
        input.inventory_account.as_deref(),
    )
    .await?;
    if late {
        book = available_at(c, &item.id, &wh, &pool, input.date).await?.1;
        ensure_uncosted_after(c, &item, &wh, &wh_code, &pool, input.date).await?;
        if counted < book {
            ensure_available(
                c,
                &item.id,
                &item.code,
                &wh,
                &wh_code,
                &pool,
                input.date,
                book - counted,
            )
            .await?;
        }
    }
    let diff = counted - book;
    let mut move_id: Option<i64> = None;
    if diff < Decimal::ZERO {
        refuse_specific(&item, "kiểm kê thiếu")?;
        let loss = input
            .loss_account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("1381")
            .to_owned();
        check_postable(c, &loss, "tài sản thiếu").await?;
        let memo = if input.memo.trim().is_empty() {
            format!("Kiểm kê thiếu {} — {} {}", wh_code, item.code, -diff)
        } else {
            input.memo.clone()
        };
        let id = insert_move(
            c,
            actor,
            NewMove {
                item: &item.id,
                warehouse: &wh,
                date: input.date,
                kind: "issue",
                qty: -diff,
                amount: None,
                voucher: None,
                memo: &memo,
                account: Some(&pool),
            },
        )
        .await?;
        update_move(c, id, MoveChange::Debit(&loss)).await?;
        move_id = Some(id);
    } else if diff > Decimal::ZERO {
        let amount = input.gain_amount.unwrap_or(0);
        if amount <= 0 {
            return Err(bad(
                "Kiểm kê thừa: phải nhập giá trị của số lượng thừa (gain_amount) lớn hơn 0.",
            ));
        }
        let gain = input
            .gain_account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("3381")
            .to_owned();
        let memo = if input.memo.trim().is_empty() {
            format!("Kiểm kê thừa {} — {} {}", wh_code, item.code, diff)
        } else {
            input.memo.clone()
        };
        let line = VoucherLineInput {
            debit_code: Some(pool.clone()),
            credit_code: Some(gain),
            amount: Some(amount),
            memo: memo.clone(),
            ..Default::default()
        };
        let saved = save_in_tx(
            c,
            actor,
            None,
            &pks(input.date, memo.clone(), vec![line]),
            None,
        )
        .await?;
        let vid = saved.voucher.id;
        if saved.voucher.status != VoucherStatus::Posted {
            act_in_tx(c, actor, vid, WorkflowAction::SelfPost, "", None).await?;
        }
        move_id = Some(
            insert_move(
                c,
                actor,
                NewMove {
                    item: &item.id,
                    warehouse: &wh,
                    date: input.date,
                    kind: "receipt",
                    qty: diff,
                    amount: Some(amount),
                    voucher: Some(vid),
                    memo: &memo,
                    account: Some(&pool),
                },
            )
            .await?,
        );
    }
    let r = sqlx::query(
                "INSERT INTO stocktake (stocktake_date, item_id, warehouse_id, book_qty, counted_qty, diff_qty, move_id, memo, created_by, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )
            .bind(d2s(input.date))
            .bind(&item.id)
            .bind(&wh)
            .bind(book.normalize().to_string())
            .bind(counted.to_string())
            .bind(diff.normalize().to_string())
            .bind(move_id)
            .bind(&input.memo)
            .bind(actor.user_id.as_uuid().as_bytes().to_vec())
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        "stock_stocktake",
        &item.code,
        &diff.normalize().to_string(),
    )
    .await?;
    stocktake_by_id(c, r.last_insert_rowid()).await
}

async fn ensure_uncosted_after(
    c: &mut SqliteConnection,
    item: &Item,
    wh: &[u8],
    wh_code: &str,
    pool: &str,
    date: Date,
) -> Result<(), AppError> {
    let from = if item.method == "period_average" {
        Date::from_calendar_date(date.year(), date.month(), 1).map_err(AppError::internal)?
    } else {
        date.next_day().unwrap_or(date)
    };
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 AND inventory_account = ?3 \
         AND kind IN ('issue','transfer_out') AND costed_voucher_id IS NOT NULL AND move_date >= ?4",
    )
    .bind(&item.id)
    .bind(wh)
    .bind(pool)
    .bind(d2s(from))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if n > 0 {
        return Err(AppError::conflict(
            "issue_costed",
            format!(
                "Từ ngày {} kho {wh_code} đã có phiếu xuất {} tính giá. Hãy bỏ tính giá từ ngày này, xử lý kiểm kê rồi tính lại.",
                d2s(from),
                item.code
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn stocktake_cancel_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: i64,
    input: &StockCancelInput,
) -> Result<(), AppError> {
    let (move_id, date): (Option<i64>, String) =
        sqlx::query_as("SELECT move_id, stocktake_date FROM stocktake WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("biên bản kiểm kê"))?;
    crate::load::ensure_period_open(c, s2d(&date)?).await?;
    let mut item_code = String::new();
    if let Some(mid) = move_id {
        let m = find_move(c, mid).await?;
        item_code = m.item.clone();
        if m.kind == "issue" {
            if m.amount.is_some() {
                return Err(AppError::conflict(
                    "issue_costed",
                    "Phiếu xuất của kiểm kê đã tính giá vốn. Hãy hủy lần tính giá vốn chứa nó trước.",
                ));
            }
            sqlx::query("DELETE FROM stocktake WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            delete_moves(c, &[mid]).await?;
        } else {
            let vid = m
                .voucher_id
                .ok_or_else(|| AppError::internal("phiếu nhập của kiểm kê thiếu chứng từ"))?;
            ensure_receipt_removable(c, &m).await?;
            act_in_tx(
                c,
                actor,
                vid,
                WorkflowAction::Cancel,
                &input.reason,
                input.date,
            )
            .await?;
            sqlx::query("DELETE FROM stocktake WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            delete_moves(c, &[mid]).await?;
        }
    } else {
        sqlx::query("DELETE FROM stocktake WHERE id = ?1")
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    audit::append(
        c,
        &actor.username,
        "stock_stocktake_cancelled",
        &item_code,
        &input.reason,
    )
    .await?;
    Ok(())
}
