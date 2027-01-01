use crate::codec::*;
use crate::stock::bad;
use crate::{Db, db};
use rust_decimal::Decimal;
use sqlx::SqliteConnection;
use std::str::FromStr;
use time::Date;
use vab_app::AppError;
use vab_app::trade::{TradeInput, TradeLineRow};
use vab_domain::VoucherId;

pub(crate) fn parse_dec4(s: &str, n: usize, what: &str) -> Result<Option<Decimal>, AppError> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let d = Decimal::from_str(t).map_err(|_| {
        bad(format!(
            "Dòng {n}: {what} không hợp lệ ({t}); dùng dấu chấm cho phần lẻ."
        ))
    })?;
    let d = d.normalize();
    if d.is_sign_negative() || d.scale() > 4 {
        return Err(bad(format!(
            "Dòng {n}: {what} phải không âm và có tối đa 4 chữ số lẻ."
        )));
    }
    Ok(Some(d))
}

pub(crate) fn unseen_of(l: &vab_app::trade::TradeLine) -> i64 {
    l.filled.iter().filter(|c| c.state == "new").count() as i64
}

pub(crate) async fn insert_lines(
    c: &mut SqliteConnection,
    vid: VoucherId,
    input: &TradeInput,
) -> Result<(), AppError> {
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let item = l.item.as_deref().map(str::trim).unwrap_or("");
        let given = l.unit.as_deref().map(str::trim).unwrap_or("");
        let unit: String = if !given.is_empty() {
            given.to_owned()
        } else if !item.is_empty() {
            sqlx::query_scalar::<_, String>("SELECT unit FROM stock_item WHERE code = ?1")
                .bind(item)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?
                .unwrap_or_default()
        } else {
            String::new()
        };
        let qty = parse_dec4(l.qty.as_deref().unwrap_or(""), n, "số lượng")?;
        let entered = parse_dec4(l.unit_price.as_deref().unwrap_or(""), n, "đơn giá")?;
        let (price, derived) = match (entered, qty) {
            (Some(p), _) => (p.to_string(), 0i64),
            (None, Some(q)) if !q.is_zero() => (
                (Decimal::from(l.amount) / q)
                    .round_dp(4)
                    .normalize()
                    .to_string(),
                1,
            ),
            _ => (String::new(), 0),
        };
        sqlx::query(
            "INSERT INTO trade_line (voucher_id, line_no, item_code, description, unit, qty, unit_price, price_derived, amount, vat_code, discount, \
             seller_code, seller_name, seller_unit, unseen) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
        )
        .bind(vid.as_uuid().as_bytes().to_vec())
        .bind(i64::try_from(n).unwrap_or(0))
        .bind(item)
        .bind(l.description.trim())
        .bind(&unit)
        .bind(qty.map(|q| q.to_string()).unwrap_or_default())
        .bind(&price)
        .bind(derived)
        .bind(l.amount)
        .bind(l.vat_code.as_deref().map(str::trim).unwrap_or(""))
        .bind(l.discount.unwrap_or(0))
        .bind(l.seller.as_ref().map(|s| s.code.trim()).unwrap_or(""))
        .bind(l.seller.as_ref().map(|s| s.name.trim()).unwrap_or(""))
        .bind(l.seller.as_ref().map(|s| s.unit.trim()).unwrap_or(""))
        .bind(unseen_of(l))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

impl Db {
    #[allow(clippy::too_many_arguments)]
    pub async fn trade_line_report(
        &self,
        kind: Option<&str>,
        from: Date,
        to: Date,
        partner: Option<&str>,
        item: Option<&str>,
        posted: bool,
        order: Option<&str>,
    ) -> Result<Vec<TradeLineRow>, AppError> {
        let snap = self.ledger_snapshot().await?;
        let mut tx = snap.tx.lock().await;
        let rows = sqlx::query(
            "SELECT t.kind, t.doc_date, t.invoice_no, o.code AS pcode, o.name AS pname, v.voucher_no, v.status, v.reversed_by, \
             l.voucher_id, l.line_no, l.item_code, l.description, l.unit, l.qty, l.unit_price, l.price_derived, l.amount, l.vat_code \
             FROM trade_line l JOIN trade_doc t ON t.voucher_id = l.voucher_id JOIN voucher v ON v.id = l.voucher_id \
             JOIN accounting_object o ON o.id = t.partner_id \
             WHERE t.doc_date BETWEEN ?1 AND ?2 AND (?3 IS NULL OR t.kind = ?3) AND (?4 IS NULL OR o.code = ?4) \
             AND (?5 IS NULL OR l.item_code = ?5) \
             AND (?6 = 0 OR (v.status = 'posted' AND v.reversed_by IS NULL \
               AND EXISTS (SELECT 1 FROM ledger_entry e WHERE e.voucher_id = l.voucher_id AND e.voided = 0))) \
             AND (?7 IS NULL OR EXISTS (SELECT 1 FROM order_link k JOIN order_doc d ON d.id = k.order_id \
               WHERE k.voucher_id = l.voucher_id AND d.doc_no = ?7)) \
             ORDER BY t.doc_date DESC, v.voucher_no DESC, l.line_no",
        )
        .bind(d2s(from))
        .bind(d2s(to))
        .bind(kind.map(str::trim).filter(|s| !s.is_empty()))
        .bind(partner.map(str::trim).filter(|s| !s.is_empty()))
        .bind(item.map(str::trim).filter(|s| !s.is_empty()))
        .bind(i64::from(posted))
        .bind(order.map(str::trim).filter(|s| !s.is_empty()))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let vb: Vec<u8> = col(&row, "voucher_id")?;
            let status: String = col(&row, "status")?;
            let reversed: Option<Vec<u8>> = col(&row, "reversed_by")?;
            let kind: String = col(&row, "kind")?;
            let item_code: String = col(&row, "item_code")?;
            let qty: String = col(&row, "qty")?;
            let amount: i64 = col(&row, "amount")?;
            let cost_price = if kind == "purchase" && !item_code.is_empty() {
                match Decimal::from_str(&qty) {
                    Ok(q) if !q.is_zero() => (Decimal::from(amount) / q)
                        .round_dp(4)
                        .normalize()
                        .to_string(),
                    _ => String::new(),
                }
            } else {
                String::new()
            };
            let derived: i64 = col(&row, "price_derived")?;
            out.push(TradeLineRow {
                voucher_id: VoucherId::from_uuid(uuid_of(&vb)?).to_string(),
                voucher_no: col(&row, "voucher_no")?,
                kind,
                date: col(&row, "doc_date")?,
                partner: col(&row, "pcode")?,
                partner_name: col(&row, "pname")?,
                invoice_no: col(&row, "invoice_no")?,
                line_no: col(&row, "line_no")?,
                item: item_code,
                description: col(&row, "description")?,
                unit: col(&row, "unit")?,
                qty,
                unit_price: col(&row, "unit_price")?,
                price_derived: derived == 1,
                cost_price,
                amount,
                vat_code: col(&row, "vat_code")?,
                active: status == "posted" && reversed.is_none(),
            });
        }
        Ok(out)
    }
}
