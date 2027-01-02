use super::*;

const COSTED: &str = " FROM stock_move m WHERE m.kind IN ('issue','transfer_out') AND m.amount IS NOT NULL AND m.transit_of IS NULL \
     AND NOT EXISTS (SELECT 1 FROM trade_adjust_doc t WHERE t.voucher_id = m.voucher_id) \
     AND (m.move_date >= ?1 OR m.costed_voucher_id IN (SELECT id FROM voucher WHERE voucher_date >= ?1))";

struct Before {
    id: i64,
    cost: i64,
}

async fn undo_from(
    c: &mut SqliteConnection,
    actor: &Actor,
    from: Date,
    reason: &str,
) -> Result<(usize, Vec<Before>), AppError> {
    let sql = crate::sqlsafe::sql(&[
        "SELECT m.id, m.amount",
        COSTED,
        " ORDER BY m.move_date, m.id",
    ]);
    let rows: Vec<(i64, i64)> = sqlx::query_as(sql)
        .bind(d2s(from))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let days: Vec<String> = sqlx::query_scalar(crate::sqlsafe::sql(&[
        "SELECT DISTINCT m.move_date",
        COSTED,
    ]))
    .bind(d2s(from))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let days = days.iter().map(|d| s2d(d)).collect::<Result<Vec<_>, _>>()?;
    ensure_days_open(c, days).await?;
    let vouchers: Vec<Vec<u8>> = sqlx::query_scalar(
        "SELECT DISTINCT v.id FROM stock_move m JOIN voucher v ON v.id = m.costed_voucher_id WHERE v.voucher_date >= ?1 \
         ORDER BY v.voucher_date DESC, v.id DESC",
    )
    .bind(d2s(from))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let input = StockCancelInput {
        reason: reason.to_owned(),
        date: None,
    };
    for v in &vouchers {
        costing_cancel_in_tx(c, actor, VoucherId::from_uuid(uuid_of(v)?), &input).await?;
    }
    let left: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM stock_move WHERE kind IN ('issue','transfer_out','transfer_in') \
         AND amount IS NOT NULL AND transit_of IS NULL AND move_date >= ?1 \
         AND NOT EXISTS (SELECT 1 FROM trade_adjust_doc t WHERE t.voucher_id = stock_move.voucher_id)",
    )
    .bind(d2s(from))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for id in left {
        update_move(c, id, MoveChange::Uncost).await?;
    }
    audit::append(
        c,
        &actor.username,
        "stock_costing_undone",
        &d2s(from),
        &format!("{} chứng từ, {} dòng: {reason}", vouchers.len(), rows.len()),
    )
    .await?;
    Ok((
        vouchers.len(),
        rows.into_iter()
            .map(|(id, cost)| Before { id, cost })
            .collect(),
    ))
}

async fn redo_in_tx(
    c: &mut SqliteConnection,
    actor: &Actor,
    from: Date,
    to: Option<Date>,
    reason: &str,
) -> Result<CostingRedoView, AppError> {
    let (vouchers_cancelled, before) = undo_from(c, actor, from, reason).await?;
    let run = match to {
        Some(d) => Some(costing_post_in_tx(c, actor, d, &[]).await?),
        None => None,
    };
    let mut out = CostingRedoView {
        vouchers_cancelled,
        moves_reset: before.len(),
        run,
        changes: Vec::new(),
        old_total: before.iter().map(|b| b.cost).sum(),
        new_total: 0,
    };
    for b in &before {
        let m = move_by_id(c, b.id).await?;
        out.new_total += m.amount.unwrap_or(0);
        if to.is_some() && m.amount != Some(b.cost) && out.changes.len() < 500 {
            out.changes.push(CostingChange {
                doc_no: m.doc_no.clone().unwrap_or_default(),
                date: d2s(m.date),
                item: m.item.clone(),
                warehouse: m.warehouse.clone(),
                qty: m.qty.normalize().to_string(),
                old_cost: b.cost,
                new_cost: m.amount,
            });
        }
    }
    Ok(out)
}

impl Db {
    pub(crate) async fn stock_costing_redo_extra(
        &self,
        _actor: &Actor,
        input: &CostingRedoInput,
    ) -> Result<Vec<(Function, Action)>, AppError> {
        Ok(if some(input.to.as_deref()).is_some() && !input.preview {
            vec![(Function::StockCosting, Action::POST)]
        } else {
            Vec::new()
        })
    }

    pub(crate) async fn stock_costing_redo(
        &self,
        actor: &Actor,
        input: &CostingRedoInput,
    ) -> Result<CostingRedoView, AppError> {
        let to = opt_date(input.to.as_deref(), "Ngày tính lại")?;
        if to.is_some_and(|t| t < input.from) {
            return Err(bad("Đến ngày phải từ ngày bắt đầu tính lại trở đi."));
        }
        let reason = if input.preview {
            "Xem trước tính lại giá xuất".to_owned()
        } else {
            need_reason(&input.reason, "bỏ hoặc tính lại giá xuất")?
        };
        let mut tx = self.begin().await?;
        let mut r = redo_in_tx(tx.c(), actor, input.from, to, &reason).await;
        if r.is_ok()
            && !input.preview
            && let Err(e) = crate::pairs::before_commit(tx.c()).await
        {
            r = Err(e);
        }
        if r.is_ok() && !input.preview {
            tx.commit().await?;
        } else {
            tx.rollback().await;
        }
        r
    }

    pub(crate) async fn stock_costing_lines(
        &self,
        _actor: &Actor,
        to: Date,
        items: &[String],
    ) -> Result<Vec<CostingLine>, AppError> {
        let mut c = self.read().await?;
        let CostingPlan { lines, errors, .. } = plan_costing(&mut c, to, items).await?.visible()?;
        let names: Vec<(String, String, String)> =
            sqlx::query_as("SELECT code, name, unit FROM stock_item")
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        let names: BTreeMap<String, (String, String)> =
            names.into_iter().map(|(k, n, u)| (k, (n, u))).collect();
        let mut out: Vec<CostingLine> = lines
            .into_iter()
            .map(|p| {
                let (item_name, unit) = names.get(&p.item).cloned().unwrap_or_default();
                CostingLine {
                    move_id: p.move_id,
                    doc_no: p.doc_no.unwrap_or_default(),
                    date: d2s(p.date),
                    item_name,
                    unit,
                    warehouse: p.warehouse,
                    qty: p.qty.normalize().to_string(),
                    cost: p.cost,
                    debit_account: if p.cogs_account == p.inventory_account {
                        String::new()
                    } else {
                        p.cogs_account
                    },
                    credit_account: p.inventory_account,
                    transfer: p.is_transfer,
                    item: p.item,
                    error: String::new(),
                }
            })
            .collect();
        out.sort_by(|a, b| (&a.date, a.move_id).cmp(&(&b.date, b.move_id)));
        for (i, (item, e)) in errors.into_iter().enumerate() {
            let (item_name, unit) = names.get(&item).cloned().unwrap_or_default();
            out.push(CostingLine {
                move_id: -(i as i64) - 1,
                doc_no: String::new(),
                date: d2s(to),
                item,
                item_name,
                unit,
                warehouse: String::new(),
                qty: "0".into(),
                cost: 0,
                debit_account: String::new(),
                credit_account: String::new(),
                transfer: false,
                error: e.message_vi,
            });
        }
        Ok(out)
    }

    pub(crate) async fn stock_costing_post_items(
        &self,
        actor: &Actor,
        to: Date,
        items: &[String],
    ) -> Result<CostingRun, AppError> {
        in_tx!(self, |tx| {
            costing_post_in_tx(tx.c(), actor, to, items).await
        })
    }

    pub(crate) async fn stock_on_hand(
        &self,
        _actor: &Actor,
        date: Date,
        warehouse: Option<&str>,
    ) -> Result<Vec<StockOnHandRow>, AppError> {
        let mut c = self.read().await?;
        type Row = (Vec<u8>, Vec<u8>, String, String, String, String, String);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT DISTINCT m.item_id, m.warehouse_id, i.code, i.name, i.unit, w.code, COALESCE(m.inventory_account, i.inventory_account) \
             FROM stock_move m JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id \
             WHERE ?1 IS NULL OR w.code = ?1 ORDER BY i.code, w.code, 7",
        )
        .bind(some(warehouse))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for (item, wh, code, name, unit, wcode, account) in rows {
            let (free, at) = available_at(&mut c, &item, &wh, &account, date).await?;
            if at.is_zero() && free.is_zero() {
                continue;
            }
            out.push(StockOnHandRow {
                item: code,
                item_name: name,
                unit,
                warehouse: wcode,
                account,
                qty: at.normalize().to_string(),
                available: free.max(Decimal::ZERO).normalize().to_string(),
            });
        }
        Ok(out)
    }
}
