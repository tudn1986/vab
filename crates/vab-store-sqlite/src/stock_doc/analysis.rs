use super::*;

const EDGES: [i64; 4] = [30, 90, 180, 365];

fn age_buckets(receipts: &[(Date, Decimal)], closing: Decimal, as_of: Date) -> Vec<Decimal> {
    let mut left = closing;
    let mut out = vec![Decimal::ZERO; EDGES.len() + 1];
    for (d, q) in receipts.iter().rev() {
        if left <= Decimal::ZERO {
            break;
        }
        let take = left.min(*q);
        let age = (as_of - *d).whole_days();
        let i = EDGES.iter().position(|e| age <= *e).unwrap_or(EDGES.len());
        out[i] += take;
        left -= take;
    }
    out
}

impl Db {
    pub(crate) async fn stock_aging(
        &self,
        _actor: &Actor,
        as_of: Date,
        warehouse: Option<&str>,
    ) -> Result<Vec<StockAgingRow>, AppError> {
        let mut c = self.read().await?;
        type Row = (Vec<u8>, Vec<u8>, String, String, String, String, String);
        let pools: Vec<Row> = sqlx::query_as(
            "SELECT DISTINCT m.item_id, m.warehouse_id, i.code, i.name, i.unit, w.code, COALESCE(m.inventory_account, i.inventory_account) \
             FROM stock_move m JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id \
             WHERE m.move_date <= ?1 AND (?2 IS NULL OR w.code = ?2) ORDER BY i.code, w.code, 7",
        )
        .bind(d2s(as_of))
        .bind(some(warehouse))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out: Vec<StockAgingRow> = Vec::new();
        let keys: Vec<Pool> = pools
            .iter()
            .map(|p| (p.0.clone(), p.1.clone(), p.6.clone()))
            .collect();
        let closing = pools_closing(&mut c, &keys, as_of).await?;
        for ((item, wh, code, name, unit, wcode, account), (qty, amount)) in
            pools.into_iter().zip(closing)
        {
            let (amount, error) = amount.map_or_else(|e| (0, e.message_vi), |v| (v, String::new()));
            if qty <= Decimal::ZERO {
                continue;
            }
            let rows: Vec<(String, String, String)> = sqlx::query_as(
                "SELECT m.move_date, m.kind, m.qty FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
                 WHERE m.item_id = ?1 AND m.warehouse_id = ?2 AND COALESCE(m.inventory_account, i.inventory_account) = ?3 \
                 AND m.move_date <= ?4 AND m.adjust_of IS NULL ORDER BY m.move_date, COALESCE(m.ord, m.id), m.id",
            )
            .bind(&item)
            .bind(&wh)
            .bind(&account)
            .bind(d2s(as_of))
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let mut receipts = Vec::new();
            let (mut last_out, mut first_in) = (None, None);
            for (d, kind, q) in rows {
                let d = s2d(&d)?;
                if is_outflow(&kind) {
                    last_out = Some(d);
                } else {
                    first_in.get_or_insert(d);
                    receipts.push((d, dec(&q)?));
                }
            }
            let last_in = receipts.last().map(|r| r.0);
            let since = last_out.or(first_in).unwrap_or(as_of);
            out.push(StockAgingRow {
                item: code,
                item_name: name,
                unit,
                warehouse: wcode,
                qty: qty.normalize().to_string(),
                amount,
                last_in: last_in.map(d2s).unwrap_or_default(),
                last_out: last_out.map(d2s).unwrap_or_default(),
                idle_days: (as_of - since).whole_days(),
                buckets: age_buckets(&receipts, qty, as_of)
                    .into_iter()
                    .map(|q| q.normalize().to_string())
                    .collect(),
                error,
            });
        }
        Ok(out)
    }

    pub(crate) async fn stock_lot_balance(
        &self,
        _actor: &Actor,
        as_of: Date,
        warehouse: Option<&str>,
    ) -> Result<Vec<StockLotBalance>, AppError> {
        let mut c = self.read().await?;
        type Row = (
            String,
            String,
            String,
            String,
            String,
            Option<String>,
            String,
            String,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT i.code, i.name, i.unit, w.code, m.lot_no, m.expiry, m.kind, m.qty FROM stock_move m \
             JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id \
             WHERE m.lot_no <> '' AND m.move_date <= ?1 AND (?2 IS NULL OR w.code = ?2)",
        )
        .bind(d2s(as_of))
        .bind(some(warehouse))
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut per: BTreeMap<(String, String, String), StockLotBalance> = BTreeMap::new();
        let mut qty: BTreeMap<(String, String, String), Decimal> = BTreeMap::new();
        for (item, item_name, unit, wh, lot, expiry, kind, q) in rows {
            let k = (item.clone(), wh.clone(), lot.clone());
            let e = per.entry(k.clone()).or_insert_with(|| StockLotBalance {
                item,
                item_name,
                unit,
                warehouse: wh,
                lot_no: lot,
                expiry: None,
                qty: String::new(),
                days_left: None,
            });
            if expiry.is_some() {
                e.expiry = expiry;
            }
            let v = qty.entry(k).or_insert(Decimal::ZERO);
            if is_outflow(&kind) {
                *v -= dec(&q)?;
            } else {
                *v += dec(&q)?;
            }
        }
        let mut out = Vec::new();
        for (k, mut row) in per {
            let q = qty[&k];
            if q.is_zero() {
                continue;
            }
            row.qty = q.normalize().to_string();
            row.days_left = match &row.expiry {
                Some(d) => Some((s2d(d)? - as_of).whole_days()),
                None => None,
            };
            out.push(row);
        }
        out.sort_by(|a, b| {
            (a.days_left.unwrap_or(i64::MAX), &a.item, &a.lot_no).cmp(&(
                b.days_left.unwrap_or(i64::MAX),
                &b.item,
                &b.lot_no,
            ))
        });
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn closing_stock_is_split_by_age_from_the_newest_receipts() {
        let r = [
            (date!(2026 - 01 - 01), Decimal::from(10)),
            (date!(2026 - 05 - 01), Decimal::from(4)),
            (date!(2026 - 06 - 20), Decimal::from(3)),
        ];
        let b = age_buckets(&r, Decimal::from(9), date!(2026 - 06 - 30));
        let want: Vec<Decimal> = [3, 4, 2, 0, 0].into_iter().map(Decimal::from).collect();
        assert_eq!(b, want);
    }
}
