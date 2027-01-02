use crate::codec::*;
use crate::{Db, db};
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::ext101h::OrderProfitRow;
use vab_domain::dates::format_date;
use vab_domain::permission::Actor;

impl Db {
    pub(crate) async fn order_profit(
        &self,
        _actor: &Actor,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Vec<OrderProfitRow>, AppError> {
        let mut r = self.read().await?;
        let rows = sqlx::query(
            "SELECT o.id, o.doc_no, o.doc_date, o.status, o.net_amount, \
             COALESCE(a.code, '') AS partner, COALESCE(a.name, '') AS partner_name, \
             COALESCE((SELECT SUM(t.net_amount) FROM order_link l JOIN trade_doc t ON t.voucher_id = l.voucher_id \
               JOIN voucher v ON v.id = l.voucher_id \
               WHERE l.order_id = o.id AND t.kind = 'sale' AND v.status = 'posted' AND v.reversed_by IS NULL), 0) AS revenue, \
             COALESCE((SELECT SUM(m.amount) FROM stock_move m JOIN order_link l ON l.voucher_id = m.voucher_id \
               JOIN voucher v ON v.id = m.voucher_id \
               WHERE l.order_id = o.id AND m.kind = 'issue' AND m.amount IS NOT NULL \
               AND v.status = 'posted' AND v.reversed_by IS NULL), 0) AS cogs, \
             (SELECT COUNT(*) FROM stock_move m JOIN order_link l ON l.voucher_id = m.voucher_id \
               JOIN voucher v ON v.id = m.voucher_id \
               WHERE l.order_id = o.id AND m.kind = 'issue' AND m.amount IS NULL \
               AND v.status = 'posted' AND v.reversed_by IS NULL) AS uncosted, \
             (SELECT COUNT(*) FROM order_link l JOIN voucher v ON v.id = l.voucher_id \
               WHERE l.order_id = o.id AND v.status = 'posted' AND v.reversed_by IS NULL) AS documents \
             FROM order_doc o LEFT JOIN accounting_object a ON a.id = o.partner_id \
             WHERE o.kind = 'sales_order' AND o.status <> 'cancelled' \
             AND (?1 IS NULL OR o.doc_date >= ?1) AND (?2 IS NULL OR o.doc_date <= ?2) \
             ORDER BY o.doc_date, o.doc_no",
        )
        .bind(from.map(format_date))
        .bind(to.map(format_date))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut back: BTreeMap<i64, (i64, i64, i64)> = BTreeMap::new();
        for b in crate::orders::returned(&mut r, None).await? {
            if !b.kind.starts_with("sale") {
                continue;
            }
            let e = back.entry(b.order_id).or_default();
            e.0 += b.net;
            for (_, _, amount) in b.moves(&mut r).await? {
                match amount {
                    Some(a) => e.1 += a,
                    None => e.2 += 1,
                }
            }
        }
        rows.iter()
            .map(|x| {
                let id: i64 = col(x, "id")?;
                let (returns, cost_back, unpriced) = back.get(&id).copied().unwrap_or_default();
                let revenue = col::<i64>(x, "revenue")? - returns;
                let cogs = col::<i64>(x, "cogs")? - cost_back;
                Ok(OrderProfitRow {
                    returns,
                    order_id: id,
                    order_no: col(x, "doc_no")?,
                    date: col(x, "doc_date")?,
                    status: col(x, "status")?,
                    partner: col(x, "partner")?,
                    partner_name: col(x, "partner_name")?,
                    order_net: col(x, "net_amount")?,
                    revenue,
                    cogs,
                    profit: revenue - cogs,
                    uncosted: col::<i64>(x, "uncosted")? + unpriced,
                    documents: col(x, "documents")?,
                })
            })
            .collect()
    }
}
