use crate::closing_ops::{BALANCING_MEMO, has_postings};
use crate::codec::*;
use crate::{db, load};
use sqlx::SqliteConnection;
use vab_app::AppError;
use vab_app::closing::{OpeningCheck, OpeningStockLine, OpeningView, OpeningViewLine};

pub(crate) async fn opening_version(c: &mut SqliteConnection) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_entry WHERE source IN ('opening', 'opening_redo')",
    )
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

pub(crate) async fn opening_view(c: &mut SqliteConnection) -> Result<OpeningView, AppError> {
    let settings = load::settings(c).await?;
    let rows = sqlx::query(
        "SELECT e.entry_no AS entry_no, l.account_id AS account_id, a.code AS acode, a.name AS aname, \
         a.object_kind AS object_kind, l.side AS side, l.amount AS amount, l.object_id AS object_id, \
         o.code AS ocode, o.name AS oname, l.memo AS memo, l.fc_currency AS fc_currency, \
         l.fc_original AS fc_original, l.fc_rate AS fc_rate \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN accounting_object o ON o.id = l.object_id \
         WHERE e.kind = 'opening' AND e.voided = 0 ORDER BY a.code, o.code, l.line_no",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut v = OpeningView {
        date: d2s(settings.books_start_date),
        has_postings: has_postings(c).await?,
        version: opening_version(c).await?,
        ..OpeningView::default()
    };
    let mut by_object: std::collections::BTreeMap<String, (i64, i64)> = Default::default();
    let mut net_by_code: Vec<(String, i64)> = Vec::new();
    for r in &rows {
        v.entry_no = Some(col(r, "entry_no")?);
        let side: String = col(r, "side")?;
        let amount: i64 = col(r, "amount")?;
        let memo: String = col(r, "memo")?;
        let code: String = col(r, "acode")?;
        let obj: Option<Vec<u8>> = col(r, "object_id")?;
        let object_kind: Option<String> = col(r, "object_kind")?;
        let balancing = memo == BALANCING_MEMO;
        let signed = if side == "D" { amount } else { -amount };
        if !balancing {
            if side == "D" {
                v.debit_total += amount;
            } else {
                v.credit_total += amount;
            }
        }
        if object_kind.is_some() {
            let e = by_object.entry(code.clone()).or_default();
            if obj.is_some() {
                e.0 += signed;
            }
            e.1 += signed;
        }
        net_by_code.push((code.clone(), signed));
        v.lines.push(OpeningViewLine {
            account_id: get_account_id(r, "account_id")?.to_string(),
            account_code: code,
            account_name: col(r, "aname")?,
            side: if side == "D" { "debit" } else { "credit" }.into(),
            amount,
            object_id: match obj {
                Some(b) => Some(uuid_of(&b)?.to_string()),
                None => None,
            },
            object_code: col(r, "ocode")?,
            object_name: col(r, "oname")?,
            currency: col(r, "fc_currency")?,
            original: col(r, "fc_original")?,
            rate: col(r, "fc_rate")?,
            balancing,
        });
    }
    v.unbalanced = v.debit_total - v.credit_total;
    for (code, (detail, total)) in by_object {
        v.checks.push(OpeningCheck {
            key: format!("object_detail:{code}"),
            label: format!("TK {code}: chi tiết theo đối tượng so với số dư tài khoản"),
            left: detail,
            right: total,
            difference: detail - total,
        });
    }
    let stock = sqlx::query(
        "SELECT m.id AS id, i.code AS icode, i.name AS iname, i.method AS method, w.code AS wcode, \
         m.qty AS qty, COALESCE(m.amount, 0) AS amount, COALESCE(m.inventory_account_was, m.inventory_account, i.inventory_account) AS acct \
         FROM stock_move m JOIN stock_item i ON i.id = m.item_id JOIN warehouse w ON w.id = m.warehouse_id \
         WHERE m.kind = 'opening' ORDER BY i.code, w.code, m.id",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut by_inv: std::collections::BTreeMap<String, i64> = Default::default();
    for r in &stock {
        let id: i64 = col(r, "id")?;
        let method: String = col(r, "method")?;
        let acct: String = col(r, "acct")?;
        let amount: i64 = col(r, "amount")?;
        *by_inv.entry(acct.clone()).or_default() += amount;
        v.stock.push(OpeningStockLine {
            move_id: id.to_string(),
            item_code: col(r, "icode")?,
            item_name: col(r, "iname")?,
            warehouse_code: col(r, "wcode")?,
            lot: (method == "specific").then(|| format!("Lô {id}")),
            qty: col(r, "qty")?,
            amount,
            account_code: acct,
        });
    }
    for (acct, stock_total) in by_inv {
        let ledger: i64 = net_by_code
            .iter()
            .filter(|(code, _)| code.starts_with(acct.as_str()))
            .map(|(_, n)| n)
            .sum();
        v.checks.push(OpeningCheck {
            key: format!("stock:{acct}"),
            label: format!("Tồn kho đầu kỳ so với số dư TK {acct}"),
            left: stock_total,
            right: ledger,
            difference: stock_total - ledger,
        });
    }
    Ok(v)
}
