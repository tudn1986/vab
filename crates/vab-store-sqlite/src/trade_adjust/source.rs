use super::*;
use uuid::Uuid;

const ROUNDING: i64 = 10;

pub(super) struct SourceDoc {
    pub(super) id: Vec<u8>,
    pub(super) voucher_no: String,
    pub(super) currency: String,
    pub(super) rate: Option<String>,
    invoice_no: String,
    net: i64,
    vat: i64,
    settle_account: String,
}

pub(super) struct Source {
    pub(super) docs: Vec<SourceDoc>,
    pub(super) warning: Option<String>,
}

impl Source {
    pub(super) fn single_id(&self) -> Option<&[u8]> {
        match self.docs.as_slice() {
            [d] => Some(&d.id),
            _ => None,
        }
    }

    pub(super) fn numbers(&self) -> String {
        self.docs
            .iter()
            .map(|d| d.voucher_no.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn number_key(n: &str) -> String {
    n.trim().trim_start_matches('0').to_uppercase()
}

fn same_invoice(stored: &str, series: &str, number: &str) -> bool {
    let parts: Vec<&str> = stored.split_whitespace().collect();
    let Some(last) = parts.last() else {
        return false;
    };
    if number_key(number).is_empty() || number_key(last) != number_key(number) {
        return false;
    }
    let series = series.trim();
    let stored_series = match parts.len() {
        0 | 1 => None,
        2 => Some(parts[0]).filter(|s| !s.chars().all(|c| c.is_ascii_digit())),
        n => Some(parts[n - 2]),
    };
    series.is_empty() || stored_series.is_none_or(|s| s.eq_ignore_ascii_case(series))
}

pub(crate) fn refers_to(reference: &str, invoice_no: &str) -> bool {
    let (series, number) = split_invoice(invoice_no);
    same_invoice(reference, &series, &number)
}

fn split_invoice(stored: &str) -> (String, String) {
    let mut parts = stored.split_whitespace().rev();
    let number = parts.next().unwrap_or_default().to_owned();
    let series = parts
        .next()
        .filter(|s| !s.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or_default()
        .to_owned();
    (series, number)
}

async fn partner_docs(
    c: &mut SqliteConnection,
    base: Kind,
    partner: &Partner,
) -> Result<Vec<(SourceDoc, String)>, AppError> {
    let rows = sqlx::query(
        "SELECT t.voucher_id, v.voucher_no, t.doc_date, t.invoice_no, t.net_amount, t.vat_amount, t.currency, \
         CAST(v.exchange_rate AS TEXT) AS rate, t.settle_account \
         FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id \
         WHERE t.partner_id = ?1 AND t.kind = ?2 AND v.status = 'posted' AND v.reversed_by IS NULL",
    )
    .bind(partner.id.as_uuid().as_bytes().to_vec())
    .bind(if base == Kind::Sale { "sale" } else { "purchase" })
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let date: String = col(r, "doc_date")?;
        out.push((
            SourceDoc {
                id: col(r, "voucher_id")?,
                voucher_no: col(r, "voucher_no")?,
                currency: col(r, "currency")?,
                rate: col(r, "rate")?,
                invoice_no: col(r, "invoice_no")?,
                net: col(r, "net_amount")?,
                vat: col(r, "vat_amount")?,
                settle_account: col(r, "settle_account")?,
            },
            date,
        ));
    }
    Ok(out)
}

pub(super) async fn find(
    c: &mut SqliteConnection,
    kind: AdjustKind,
    input: &AdjustInput,
    partner: &Partner,
) -> Result<Source, AppError> {
    let day = d2s(input.date);
    let asked = input
        .source_voucher_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let original = input
        .original_invoice
        .as_ref()
        .filter(|i| !i.number.trim().is_empty());
    let what = if kind.base() == Kind::Sale {
        "bán"
    } else {
        "mua"
    };
    let found: Vec<(SourceDoc, String)> = match (asked, original) {
        (Some(id), _) => {
            let id = Uuid::parse_str(id)
                .map_err(|_| bad("Mã chứng từ gốc không hợp lệ."))?
                .as_bytes()
                .to_vec();
            let one: Vec<_> = partner_docs(c, kind.base(), partner)
                .await?
                .into_iter()
                .filter(|(d, _)| d.id == id)
                .collect();
            if one.is_empty() {
                return Err(bad(format!(
                    "Chứng từ gốc phải là chứng từ {what} đang ghi sổ của {}. Chọn lại chứng từ gốc.",
                    partner.name
                )));
            }
            one
        }
        (None, Some(inv)) => partner_docs(c, kind.base(), partner)
            .await?
            .into_iter()
            .filter(|(d, _)| same_invoice(&d.invoice_no, &inv.series, &inv.number))
            .collect(),
        (None, None) => {
            return Ok(Source {
                docs: Vec::new(),
                warning: Some(format!(
                    "Phiếu chưa ghi hóa đơn gốc nên VAB không đối chiếu số lượng, số tiền với chứng từ {what}."
                )),
            });
        }
    };
    if found.is_empty() {
        let number = original.map(|i| i.number.trim()).unwrap_or_default();
        return Ok(Source {
            docs: Vec::new(),
            warning: Some(format!(
                "Không có chứng từ {what} nào của {} ghi hóa đơn số {number} nên VAB không đối chiếu số lượng, số tiền.",
                partner.name
            )),
        });
    }
    let first_later = found
        .first()
        .map(|(d, date)| (d.voucher_no.clone(), date.clone()));
    let docs: Vec<SourceDoc> = found
        .into_iter()
        .filter(|(_, date)| *date <= day)
        .map(|(d, _)| d)
        .collect();
    if docs.is_empty()
        && let Some((no, date)) = first_later
    {
        return Err(AppError::conflict(
            "offset_exceeds_balance",
            format!(
                "Chứng từ gốc {no} ghi ngày {date}, sau ngày {day} của phiếu này. Sửa ngày phiếu hoặc chọn lại hóa đơn gốc."
            ),
        ));
    }
    Ok(Source {
        docs,
        warning: None,
    })
}

pub(crate) async fn live_returns_of(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<Vec<String>, AppError> {
    let key = id.as_uuid().as_bytes().to_vec();
    let doc: Option<(Vec<u8>, String, String)> =
        sqlx::query_as("SELECT partner_id, kind, invoice_no FROM trade_doc WHERE voucher_id = ?1")
            .bind(&key)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let Some((partner, kind, invoice_no)) = doc else {
        return Ok(Vec::new());
    };
    let others: Vec<String> = sqlx::query_scalar(
        "SELECT t.invoice_no FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id WHERE t.partner_id = ?1 \
         AND t.kind = ?2 AND t.voucher_id <> ?3 AND v.status = 'posted' AND v.reversed_by IS NULL",
    )
    .bind(&partner)
    .bind(&kind)
    .bind(&key)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let (series, number) = split_invoice(&invoice_no);
    let shared = others.iter().any(|o| same_invoice(o, &series, &number));
    let rows: Vec<(String, Option<Vec<u8>>, String)> = sqlx::query_as(
        "SELECT v.voucher_no, t.source_voucher_id, t.original_ref FROM trade_adjust_doc t \
         JOIN voucher v ON v.id = t.voucher_id WHERE t.partner_id = ?1 AND t.kind LIKE ?2 || '%' \
         AND v.status = 'posted' AND v.reversed_by IS NULL ORDER BY v.voucher_no",
    )
    .bind(&partner)
    .bind(&kind)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .filter(|(_, linked, reference)| match linked {
            Some(l) => *l == key,
            None => !shared && same_invoice(reference, &series, &number),
        })
        .map(|(no, ..)| no)
        .collect())
}

struct Prior {
    id: Vec<u8>,
    net: i64,
    vat: i64,
    original: i64,
}

async fn priors(
    c: &mut SqliteConnection,
    base: Kind,
    partner: &Partner,
    source: &Source,
) -> Result<Vec<Prior>, AppError> {
    let rows = sqlx::query(
        "SELECT t.voucher_id, t.source_voucher_id, t.original_ref, t.net_amount, t.vat_amount, t.original_amount \
         FROM trade_adjust_doc t JOIN voucher v ON v.id = t.voucher_id \
         WHERE t.partner_id = ?1 AND t.kind LIKE ?2 AND v.status = 'posted' AND v.reversed_by IS NULL",
    )
    .bind(partner.id.as_uuid().as_bytes().to_vec())
    .bind(if base == Kind::Sale {
        "sale%"
    } else {
        "purchase%"
    })
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for r in &rows {
        let linked: Option<Vec<u8>> = col(r, "source_voucher_id")?;
        let reference: String = col(r, "original_ref")?;
        let ours = match &linked {
            Some(id) => source.docs.iter().any(|d| d.id == *id),
            None => source.docs.iter().any(|d| {
                let (series, number) = split_invoice(&d.invoice_no);
                same_invoice(&reference, &series, &number)
            }),
        };
        if ours {
            out.push(Prior {
                id: col(r, "voucher_id")?,
                net: col(r, "net_amount")?,
                vat: col(r, "vat_amount")?,
                original: col::<Option<i64>>(r, "original_amount")?.unwrap_or(0),
            });
        }
    }
    Ok(out)
}

async fn source_original(
    c: &mut SqliteConnection,
    base: Kind,
    doc: &SourceDoc,
) -> Result<i64, AppError> {
    let account = if doc.settle_account.is_empty() {
        base.partner_account()
    } else {
        doc.settle_account.as_str()
    };
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(l.fc_original), 0) FROM voucher_line l JOIN account a \
         ON a.id = CASE WHEN ?2 THEN l.debit_account ELSE l.credit_account END \
         WHERE l.voucher_id = ?1 AND a.code LIKE ?3 || '%'",
    )
    .bind(&doc.id)
    .bind(base == Kind::Sale)
    .bind(account)
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

fn qty_of(s: &str) -> Result<Decimal, AppError> {
    if s.trim().is_empty() {
        return Ok(Decimal::ZERO);
    }
    Decimal::from_str(s.trim()).map_err(AppError::internal)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn check_limits(
    c: &mut SqliteConnection,
    kind: AdjustKind,
    partner: &Partner,
    source: &Source,
    net: i64,
    vat: i64,
    original: Option<i64>,
    returned: &[(String, Decimal)],
) -> Result<Option<String>, AppError> {
    if source.docs.is_empty() {
        return Ok(None);
    }
    let base = kind.base();
    let before = priors(c, base, partner, source).await?;
    let numbers = source.numbers();
    let over = |msg: String| Err(AppError::conflict("offset_exceeds_balance", msg));
    if let Some(original) = original {
        let mut limit = 0i64;
        for d in &source.docs {
            limit += source_original(c, base, d).await?;
        }
        let done: i64 = before.iter().map(|p| p.original).sum();
        if done + original > limit + ROUNDING {
            return over(format!(
                "Chứng từ gốc {numbers} còn trả lại, giảm giá được {} đơn vị nhỏ nhất của nguyên tệ, phiếu này ghi {original}. Giảm số tiền của phiếu.",
                (limit - done).max(0)
            ));
        }
    } else {
        let gross: i64 = source.docs.iter().map(|d| d.net + d.vat).sum();
        let done: i64 = before.iter().map(|p| p.net + p.vat).sum();
        if done + net + vat > gross + ROUNDING {
            return over(format!(
                "Chứng từ gốc {numbers} còn trả lại, giảm giá được {} đồng gồm thuế, phiếu này ghi {}. Giảm số tiền hoặc kiểm tra lại hóa đơn gốc.",
                (gross - done).max(0),
                net + vat
            ));
        }
    }
    if returned.is_empty() {
        return Ok(None);
    }
    let mut bought: BTreeMap<String, Decimal> = BTreeMap::new();
    let mut listed = false;
    for d in &source.docs {
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT item_code, qty FROM trade_line WHERE voucher_id = ?1")
                .bind(&d.id)
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        listed |= !rows.is_empty();
        for (code, qty) in rows {
            if !code.is_empty() {
                *bought.entry(code.to_uppercase()).or_default() += qty_of(&qty)?;
            }
        }
    }
    if !listed {
        return Ok(Some(format!(
            "Chứng từ gốc {numbers} không lưu dòng hàng nên VAB không đối chiếu số lượng."
        )));
    }
    let stock_kind = if base == Kind::Sale {
        "receipt"
    } else {
        "issue"
    };
    let mut done: BTreeMap<String, Decimal> = BTreeMap::new();
    for p in &before {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT i.code, m.qty FROM stock_move m JOIN stock_item i ON i.id = m.item_id \
             WHERE m.voucher_id = ?1 AND m.kind = ?2 AND m.adjust_of IS NULL",
        )
        .bind(&p.id)
        .bind(stock_kind)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for (code, qty) in rows {
            *done.entry(code.to_uppercase()).or_default() += qty_of(&qty)?;
        }
    }
    let mut now: BTreeMap<String, Decimal> = BTreeMap::new();
    for (code, qty) in returned {
        *now.entry(code.to_uppercase()).or_default() += *qty;
    }
    for (code, qty) in now {
        let Some(limit) = bought.get(&code) else {
            return over(format!(
                "Mặt hàng {code} không có trên chứng từ gốc {numbers}. Chọn lại mặt hàng hoặc hóa đơn gốc."
            ));
        };
        let before = done.get(&code).copied().unwrap_or_default();
        if before + qty > *limit {
            return over(format!(
                "Chứng từ gốc {numbers} có {} {code}, đã trả lại {}; không trả thêm {} được.",
                limit.normalize(),
                before.normalize(),
                qty.normalize()
            ));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trade_010_invoice_numbers_match_without_leading_zeros() {
        assert!(same_invoice("1 C26TBB 0000201", "C26TBB", "201"));
        assert!(same_invoice("1 C26TBB 0000201", "", "0000201"));
        assert!(same_invoice("1 C26TBB 0000201", "c26tbb", "0000201"));
        assert!(!same_invoice("1 C26TBB 0000201", "C26TAA", "201"));
        assert!(!same_invoice("1 C26TBB 0000201", "", "20"));
        assert!(!same_invoice("", "", "201"));
        assert_eq!(
            split_invoice("1 C26TBB 0000201"),
            ("C26TBB".to_owned(), "0000201".to_owned())
        );
    }
}
