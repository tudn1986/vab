use super::*;

impl Db {
    pub(crate) async fn stock_summary(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
        item: Option<&str>,
        warehouse: Option<&str>,
    ) -> Result<Vec<StockSummaryRow>, AppError> {
        if from > to {
            return Err(bad("Từ ngày phải trước hoặc bằng đến ngày."));
        }
        let mut r = self.read().await?;
        let pairs: Vec<PairRow> = sqlx::query_as(
            "SELECT DISTINCT m.item_id, m.warehouse_id, i.code, i.name, i.unit, i.method, w.code, COALESCE(m.inventory_account, i.inventory_account) \
             FROM stock_move m JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id \
             WHERE m.move_date <= ?1 AND (?2 IS NULL OR i.code = ?2) AND (?3 IS NULL OR w.code = ?3) \
             ORDER BY i.code, w.code, 8",
        )
        .bind(d2s(to))
        .bind(item.map(str::trim).filter(|s| !s.is_empty()))
        .bind(warehouse.map(str::trim).filter(|s| !s.is_empty()))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let month_end = to == last_day_of_month(to);
        let keys: Vec<Pool> = pairs
            .iter()
            .map(|p| (p.0.clone(), p.1.clone(), p.7.clone()))
            .collect();
        let settled = settle(&mut r, keys.iter().cloned(), to).await?;
        let mut out = Vec::new();
        for ((_, _, icode, iname, unit, method_s, wcode, pool), key) in pairs.into_iter().zip(&keys)
        {
            let method = CostMethod::parse(&method_s)?;
            let moves = &settled.books[key].moves;
            let has_uncosted_transfer_in = moves
                .iter()
                .any(|m| m.kind == "transfer_in" && m.amount.is_none());
            let (costs, error) = match &settled.costs[key] {
                Ok(v) => (Some(v), String::new()),
                Err(e) => (None, e.message_vi.clone()),
            };
            let (mut oq, mut oa, mut iq, mut ia, mut xq, mut xa) = (
                Decimal::ZERO,
                0i64,
                Decimal::ZERO,
                0i64,
                Decimal::ZERO,
                0i64,
            );
            for m in moves {
                let before = m.date < from || m.kind == "opening";
                if is_outflow(&m.kind) {
                    let cost = m
                        .amount
                        .or_else(|| costs.and_then(|c| c.get(&(m.id as u64)).copied()))
                        .unwrap_or(0);
                    if before {
                        oq -= m.qty;
                        oa -= cost;
                    } else {
                        xq += m.qty;
                        xa += cost;
                    }
                } else {
                    let amt = settled.inflow(m);
                    if before {
                        oq += m.qty;
                        oa += amt;
                    } else {
                        iq += m.qty;
                        ia += amt;
                    }
                }
            }
            let was: Option<String> = sqlx::query_scalar(
                "SELECT inventory_account_was FROM stock_move WHERE item_id = ?1 AND warehouse_id = ?2 \
                 AND inventory_account = ?3 AND inventory_account_was IS NOT NULL AND move_date <= ?4 ORDER BY id LIMIT 1",
            )
            .bind(&key.0)
            .bind(&key.1)
            .bind(&pool)
            .bind(d2s(to))
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?;
            let account = match was {
                Some(was) => code_at(&mut r, &pool, Some(&was), to).await?,
                None => pool,
            };
            out.push(StockSummaryRow {
                account,
                item: icode,
                item_name: iname,
                unit,
                warehouse: wcode,
                method: method_s,
                opening_qty: oq.normalize().to_string(),
                opening_amount: oa,
                in_qty: iq.normalize().to_string(),
                in_amount: ia,
                out_qty: xq.normalize().to_string(),
                out_amount: xa,
                closing_qty: (oq + iq - xq).normalize().to_string(),
                closing_amount: oa + ia - xa,
                provisional: (method == CostMethod::PeriodAverage && !month_end)
                    || has_uncosted_transfer_in
                    || !error.is_empty(),
                error,
            });
        }
        Ok(out)
    }
}
