use super::*;

pub(super) type Foreign = Option<(String, i64, String)>;
pub(super) type InvoiceLine = (String, String, String, String, i64, String, Foreign);

pub(super) fn invoice_currency(n: usize, l: &OpeningInvoiceLine) -> Result<Foreign, AppError> {
    let currency = l
        .currency
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_uppercase();
    if currency.is_empty() || currency == "VND" {
        return Ok(None);
    }
    let currency = vab_domain::CurrencyCode::new(&currency)?.to_string();
    let original = l
        .original
        .filter(|x| *x > 0)
        .ok_or_else(|| bad(format!("Dòng {n}: nhập số còn nợ theo {currency}.")))?;
    let rate = vab_domain::ExchangeRate::parse(l.rate.as_deref().unwrap_or_default())
        .map_err(|_| bad(format!("Dòng {n}: nhập tỷ giá {currency}.")))?;
    Ok(Some((currency, original, rate.to_string())))
}

pub(super) async fn check_foreign_totals(
    c: &mut SqliteConnection,
    account: &str,
    lines: &[InvoiceLine],
) -> Result<(), AppError> {
    let mut sums: std::collections::BTreeMap<(&str, &str), i64> = std::collections::BTreeMap::new();
    for l in lines {
        if let Some((currency, original, _)) = &l.6 {
            *sums.entry((l.0.as_str(), currency.as_str())).or_default() += original;
        }
    }
    let owed_side = if account.starts_with('1') { "D" } else { "C" };
    for ((object, currency), total) in sums {
        let owed: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE l.side WHEN ?4 THEN l.fc_original ELSE 0 END), 0) \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             JOIN accounting_object o ON o.id = l.object_id \
             WHERE a.code = ?1 AND o.code = ?2 AND l.fc_currency = ?3 AND e.kind = 'opening' AND e.voided = 0",
        )
        .bind(account)
        .bind(object)
        .bind(currency)
        .bind(owed_side)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        if total > owed {
            return Err(bad(format!(
                "Tổng hóa đơn {currency} của {object} vượt số dư nguyên tệ đầu kỳ trên TK {account}. Nhập số dư đầu kỳ của đối tượng trước, hoặc sửa số hóa đơn."
            )));
        }
    }
    Ok(())
}

pub(super) async fn opening_invoices(
    c: &mut SqliteConnection,
) -> Result<Vec<OpeningInvoiceRow>, AppError> {
    let rows = sqlx::query(
        "SELECT i.id, i.account, i.object_code, COALESCE(o.name, '') AS object_name, i.invoice_no, i.invoice_date, \
         i.due_date, i.amount, i.note, i.fc_currency, i.fc_original, i.fc_rate FROM opening_invoice i LEFT JOIN accounting_object o ON o.code = i.object_code \
         ORDER BY i.account, i.object_code, i.invoice_date, i.id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(OpeningInvoiceRow {
                id: col(r, "id")?,
                account: col(r, "account")?,
                object_code: col(r, "object_code")?,
                object_name: col(r, "object_name")?,
                invoice_no: col(r, "invoice_no")?,
                invoice_date: col(r, "invoice_date")?,
                due_date: col(r, "due_date")?,
                amount: col(r, "amount")?,
                note: col(r, "note")?,
                currency: col(r, "fc_currency")?,
                original: col(r, "fc_original")?,
                rate: col(r, "fc_rate")?,
            })
        })
        .collect()
}
