use super::*;
use time::macros::offset;
use vab_domain::tax::{TaxRules, TaxWarning, VAT_RATE_EXPIRED};

pub(crate) struct Returned {
    pub(crate) order_id: i64,
    pub(crate) voucher_id: Vec<u8>,
    pub(crate) kind: String,
    pub(crate) net: i64,
}

type Loose = (Vec<u8>, String, i64, String, Vec<u8>, String);
type Sold = (String, String, Option<i64>);

impl Returned {
    pub(crate) fn is_goods(&self) -> bool {
        self.kind.ends_with("_return")
    }

    pub(crate) async fn moves(
        &self,
        c: &mut SqliteConnection,
    ) -> Result<Vec<(Vec<u8>, String, Option<i64>)>, AppError> {
        if !self.is_goods() {
            return Ok(Vec::new());
        }
        sqlx::query_as(
            "SELECT item_id, qty, amount FROM stock_move WHERE voucher_id = ?1 AND kind = ?2 AND adjust_of IS NULL",
        )
        .bind(&self.voucher_id)
        .bind(if self.kind == "sale_return" {
            "receipt"
        } else {
            "issue"
        })
        .fetch_all(&mut *c)
        .await
        .map_err(db)
    }
}

pub(crate) async fn returned(
    c: &mut SqliteConnection,
    order: Option<i64>,
) -> Result<Vec<Returned>, AppError> {
    let direct: Vec<(i64, Vec<u8>, String, i64)> = sqlx::query_as(
        "SELECT k.order_id, d.voucher_id, d.kind, d.net_amount FROM trade_adjust_doc d \
         JOIN voucher v ON v.id = d.voucher_id JOIN order_link k ON k.voucher_id = d.source_voucher_id \
         JOIN voucher s ON s.id = d.source_voucher_id \
         WHERE v.status = 'posted' AND v.reversed_by IS NULL AND s.status = 'posted' AND s.reversed_by IS NULL \
         AND (?1 IS NULL OR k.order_id = ?1)",
    )
    .bind(order)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out: Vec<Returned> = direct
        .into_iter()
        .map(|(order_id, voucher_id, kind, net)| Returned {
            order_id,
            voucher_id,
            kind,
            net,
        })
        .collect();
    let loose: Vec<Loose> = sqlx::query_as(
        "SELECT d.voucher_id, d.kind, d.net_amount, d.original_ref, d.partner_id, d.doc_date FROM trade_adjust_doc d \
         JOIN voucher v ON v.id = d.voucher_id WHERE v.status = 'posted' AND v.reversed_by IS NULL \
         AND d.source_voucher_id IS NULL AND d.original_ref <> '' AND d.partner_id IN \
         (SELECT t.partner_id FROM order_link k JOIN trade_doc t ON t.voucher_id = k.voucher_id \
          WHERE (?1 IS NULL OR k.order_id = ?1))",
    )
    .bind(order)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut docs: BTreeMap<(Vec<u8>, bool), Vec<Sold>> = BTreeMap::new();
    for (voucher_id, kind, net, reference, partner, date) in loose {
        let sale = kind.starts_with("sale");
        let key = (partner, sale);
        if !docs.contains_key(&key) {
            let rows = sqlx::query_as(
                "SELECT t.invoice_no, t.doc_date, k.order_id FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id \
                 LEFT JOIN order_link k ON k.voucher_id = t.voucher_id \
                 WHERE t.partner_id = ?1 AND t.kind = ?2 AND v.status = 'posted' AND v.reversed_by IS NULL",
            )
            .bind(&key.0)
            .bind(if sale { "sale" } else { "purchase" })
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            docs.insert(key.clone(), rows);
        }
        let found: Vec<Option<i64>> = docs
            .get(&key)
            .into_iter()
            .flatten()
            .filter(|(no, day, _)| *day <= date && crate::trade_adjust::refers_to(&reference, no))
            .map(|(_, _, o)| *o)
            .collect();
        if let Some(Some(order_id)) = found.first().copied()
            && found.iter().all(|o| *o == Some(order_id))
            && order.is_none_or(|want| want == order_id)
        {
            out.push(Returned {
                order_id,
                voucher_id,
                kind,
                net,
            });
        }
    }
    Ok(out)
}

pub(crate) async fn drop_stale_link(
    c: &mut SqliteConnection,
    actor: &Actor,
    vid: VoucherId,
) -> Result<Option<String>, AppError> {
    let vb = vid.as_uuid().as_bytes().to_vec();
    let link: Option<(i64, String, String, bool)> = sqlx::query_as(
        "SELECT o.id, o.doc_no, o.status, o.partner_id = t.partner_id FROM order_link l \
         JOIN order_doc o ON o.id = l.order_id JOIN trade_doc t ON t.voucher_id = l.voucher_id WHERE l.voucher_id = ?1",
    )
    .bind(&vb)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((order_id, no, status, same_partner)) = link else {
        return Ok(None);
    };
    let why = if status == "cancelled" {
        "đơn đã hủy"
    } else if !same_partner {
        "chứng từ đã đổi sang đối tượng khác"
    } else {
        return Ok(None);
    };
    sqlx::query("DELETE FROM order_link WHERE order_id = ?1 AND voucher_id = ?2")
        .bind(order_id)
        .bind(&vb)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    audit::append(
        c,
        &actor.username,
        "order_unlinked",
        &no,
        &format!("{vid}: {why}"),
    )
    .await?;
    Ok(Some(format!(
        "Đã gỡ chứng từ khỏi đơn {no} vì {why}. Gắn lại vào đơn đúng nếu cần."
    )))
}

pub(super) async fn release_links(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: i64,
    no: &str,
) -> Result<(), AppError> {
    let n = sqlx::query("DELETE FROM order_link WHERE order_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?
        .rows_affected();
    if n > 0 {
        audit::append(
            c,
            &actor.username,
            "order_unlinked",
            no,
            &format!("Hủy đơn: gỡ {n} chứng từ đang bỏ ghi hoặc đã hủy"),
        )
        .await?;
    }
    Ok(())
}

pub(super) fn vat_warnings<'a>(
    rules: &TaxRules,
    kind: &str,
    date: Date,
    codes: impl Iterator<Item = &'a str>,
) -> Vec<TaxWarning> {
    codes
        .enumerate()
        .filter_map(|(i, code)| {
            let dated = rules.rate_or_expired(code, date)?;
            dated.expired.then(|| TaxWarning {
                code: VAT_RATE_EXPIRED,
                message: format!(
                    "Dòng {}: {} {} lập ngày {:02}/{:02}/{:04}. Người lập kiểm tra căn cứ pháp lý trước khi áp dụng.",
                    i + 1,
                    dated.validity(),
                    if kind == "quote" { "Báo giá" } else { "Đơn" },
                    date.day(),
                    u8::from(date.month()),
                    date.year()
                ),
            })
        })
        .collect()
}

pub(super) async fn note_expired(
    c: &mut SqliteConnection,
    actor: &Actor,
    no: &str,
    rules: &TaxRules,
    kind: &str,
    date: Date,
    lines: &[PLine],
) -> Result<(), AppError> {
    let w = vat_warnings(rules, kind, date, lines.iter().map(|l| l.vat_code.as_str()));
    if !w.is_empty() {
        let detail: Vec<&str> = w.iter().map(|w| w.message.as_str()).collect();
        audit::append(
            c,
            &actor.username,
            "order_vat_rate_expired",
            no,
            &detail.join(" "),
        )
        .await?;
    }
    Ok(())
}

pub(super) async fn ensure_version(
    c: &mut SqliteConnection,
    id: i64,
    kind: &str,
    expected: Option<i64>,
) -> Result<(), AppError> {
    let Some(want) = expected else {
        return Ok(());
    };
    let (version, by, at): (i64, Option<String>, Option<String>) =
        sqlx::query_as("SELECT version, updated_by, updated_at FROM order_doc WHERE id = ?1")
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    if version == want {
        return Ok(());
    }
    let when = at
        .as_deref()
        .and_then(|t| s2t(t).ok())
        .map(|t| {
            let t = t.to_offset(offset!(+7));
            format!(
                ", {:02}:{:02} {:02}/{:02}/{:04}",
                t.hour(),
                t.minute(),
                t.day(),
                u8::from(t.month()),
                t.year()
            )
        })
        .unwrap_or_default();
    let who = by
        .as_deref()
        .map(|b| format!(" ({b}{when})"))
        .unwrap_or_default();
    Err(conflict(
        "version_conflict",
        format!(
            "{} này vừa được người khác sửa{who}. Tải bản mới rồi sửa tiếp.",
            capitalize(label(kind))
        ),
    ))
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|f| f.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}
