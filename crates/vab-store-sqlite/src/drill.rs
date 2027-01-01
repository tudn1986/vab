use crate::codec::*;
use crate::ledger_read::LedgerSnapshot;
use crate::{Db, db};
use std::collections::BTreeMap;
use time::{Date, Duration};
use vab_app::AppError;
use vab_app::drill::{DebtInvoiceRow, DebtInvoices, DebtPrepaidRow, DetailQuery, NONE};
use vab_app::ledger_read::ObjectLine;
use vab_domain::VoucherId;
use vab_domain::permission::Actor;

const SELECT: &str = "SELECT COALESCE(o.code, '') AS ocode, COALESCE(o.name, '') AS oname, e.entry_no, e.posting_date, \
     COALESCE(v.voucher_no, e.voucher_no) AS voucher_no, e.voucher_id AS vid, v.voucher_type AS vtype, v.voucher_date, e.kind, l.memo, \
     a.code, ca.code AS contra, l.side, l.amount, l.fc_currency, COALESCE(l.fc_original, 0) AS fc, l.fc_rate \
     FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
     LEFT JOIN accounting_object o ON o.id = l.object_id LEFT JOIN account ca ON ca.id = l.contra_account_id \
     LEFT JOIN voucher v ON v.id = e.voucher_id ";

const FILTER: &str = "WHERE e.voided = 0 AND e.posting_date <= ?3 \
     AND (json_array_length(?1) = 0 OR EXISTS (SELECT 1 FROM json_each(?1) j WHERE a.code LIKE j.value || '%' \
          OR (?16 <> 0 AND j.value = '627' AND a.code LIKE '154%' AND e.voucher_id IN (SELECT voucher_id FROM overhead_run WHERE status = 'posted')))) \
     AND (?4 = 0 OR (e.posting_date >= ?2 AND e.kind NOT IN ('opening', 'closing'))) \
     AND (?6 IS NULL OR COALESCE(o.code, ?5) = ?6) \
     AND (?7 IS NULL OR COALESCE((SELECT d.code FROM dimension_value d WHERE d.id = l.dim_department), ?5) = ?7) \
     AND (?8 IS NULL OR COALESCE((SELECT d.code FROM dimension_value d WHERE d.id = l.dim_expense_item), ?5) = ?8) \
     AND (?9 IS NULL OR COALESCE((SELECT d.code FROM dimension_value d WHERE d.id = l.dim_project), ?5) = ?9) \
     AND (?10 IS NULL OR COALESCE((SELECT d.code FROM dimension_value d WHERE d.id = l.dim_contract), ?5) = ?10) \
     AND (?11 IS NULL OR COALESCE((SELECT d.code FROM dimension_value d WHERE d.id = l.dim_cost_object), ?5) = ?11) \
     AND (?12 IS NULL OR COALESCE((SELECT d.code FROM dimension_value d WHERE d.id = l.dim_statistic), ?5) = ?12) \
     AND (?13 IS NULL OR COALESCE((SELECT d.doc_no FROM order_link k JOIN order_doc d ON d.id = k.order_id WHERE k.voucher_id = e.voucher_id), ?5) = ?13) \
     AND (?14 IS NULL OR COALESCE((SELECT b.code FROM trade_doc t JOIN accounting_object b ON b.id = t.buyer_id WHERE t.voucher_id = e.voucher_id), ?5) = ?14) \
     AND (?15 IS NULL OR (e.kind <> 'fx_adjust' AND NOT (COALESCE(ca.code, '') LIKE '111%' OR COALESCE(ca.code, '') LIKE '112%') \
          AND COALESCE((SELECT ci.code FROM voucher_cash_item vc JOIN cash_item ci ON ci.id = vc.item_id WHERE vc.voucher_id = e.voucher_id), ?5) = ?15)) \
     AND (?16 = 0 OR e.voucher_id IS NULL OR e.voucher_id NOT IN (SELECT voucher_id FROM jobcost_run WHERE status = 'posted' AND voucher_id IS NOT NULL \
          UNION SELECT m.voucher_id FROM jobcost_output o JOIN jobcost_run r ON r.id = o.run_id JOIN stock_move m ON m.id = o.receipt_move_id \
          WHERE r.status = 'posted' AND m.voucher_id IS NOT NULL \
          UNION SELECT voucher_id FROM stage_run WHERE status = 'posted' AND voucher_id IS NOT NULL)) \
     AND (?16 = 0 OR a.code LIKE '154%' OR e.voucher_id IS NULL OR e.voucher_id NOT IN (SELECT voucher_id FROM overhead_run)) ";

fn clean(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn prefixes(accounts: &[String]) -> Result<String, AppError> {
    let mut out = Vec::new();
    for a in accounts {
        let a = a.trim();
        if a.is_empty() {
            continue;
        }
        if a.len() > 12 || !a.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(AppError::bad_request(
                "invalid_account_code",
                "Số tài khoản không hợp lệ.",
            ));
        }
        out.push(a.to_owned());
    }
    serde_json::to_string(&out).map_err(AppError::internal)
}

async fn lines_of(
    snap: &LedgerSnapshot,
    q: &DetailQuery,
    by_object: bool,
) -> Result<Vec<ObjectLine>, AppError> {
    if q.from > q.to {
        return Err(AppError::bad_request(
            "invalid_input",
            "Từ ngày phải trước hoặc bằng đến ngày.",
        ));
    }
    let accounts = prefixes(&q.accounts)?;
    let mut tx = snap.tx.lock().await;
    let order = if by_object {
        "ORDER BY ocode = '', ocode, e.posting_date, e.entry_no, l.line_no"
    } else {
        "ORDER BY e.posting_date, e.entry_no, l.line_no"
    };
    let rows = sqlx::query(crate::sqlsafe::sql(&[SELECT, FILTER, order]))
        .bind(accounts)
        .bind(d2s(q.from))
        .bind(d2s(q.to))
        .bind(i64::from(q.turnover_only))
        .bind(NONE)
        .bind(clean(&q.object))
        .bind(clean(&q.department))
        .bind(clean(&q.expense_item))
        .bind(clean(&q.project))
        .bind(clean(&q.contract))
        .bind(clean(&q.cost_object))
        .bind(clean(&q.statistic))
        .bind(clean(&q.order))
        .bind(clean(&q.buyer))
        .bind(clean(&q.cash_item))
        .bind(i64::from(q.cost_incurred))
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    let list = rows
        .iter()
        .map(|r| {
            Ok(ObjectLine {
                object_code: col(r, "ocode")?,
                object_name: col(r, "oname")?,
                entry_no: col(r, "entry_no")?,
                posting_date: col(r, "posting_date")?,
                voucher_date: col(r, "voucher_date")?,
                voucher_no: col(r, "voucher_no")?,
                voucher_id: opt_blob_id(r, "vid", VoucherId::from_uuid)?.map(|v| v.to_string()),
                voucher_type: col(r, "vtype")?,
                entry_kind: col(r, "kind")?,
                memo: col(r, "memo")?,
                account_code: col(r, "code")?,
                contra_code: col(r, "contra")?,
                debit_side: col::<String>(r, "side")? == "D",
                amount: col(r, "amount")?,
                fc_currency: col(r, "fc_currency")?,
                fc_amount: col(r, "fc")?,
                fc_rate: col(r, "fc_rate")?,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(match snap.pay_entries(&mut tx).await? {
        None => list,
        Some(p) => p.object_lines(list, clean(&q.object).is_some(), by_object),
    })
}

impl Db {
    pub async fn detail_lines(
        &self,
        q: &DetailQuery,
        by_object: bool,
    ) -> Result<Vec<ObjectLine>, AppError> {
        lines_of(&self.ledger_snapshot().await?, q, by_object).await
    }

    pub async fn detail_lines_for(
        &self,
        actor: &Actor,
        q: &DetailQuery,
        by_object: bool,
    ) -> Result<Vec<ObjectLine>, AppError> {
        lines_of(&self.ledger_snapshot_for(actor).await?, q, by_object).await
    }

    pub async fn debt_invoices(
        &self,
        account: &str,
        as_of: Date,
        object: Option<&str>,
    ) -> Result<DebtInvoices, AppError> {
        let account = account.trim();
        if !account.starts_with("131") && !account.starts_with("331") {
            return Err(AppError::bad_request(
                "invalid_input",
                "Chi tiết theo hóa đơn chỉ có cho tài khoản 131 và 331.",
            ));
        }
        let pattern = crate::partners::like(account)?;
        let owed = if account.starts_with('1') {
            "debit"
        } else {
            "credit"
        };
        let object = object.map(str::trim).unwrap_or("");
        let snap = self.ledger_snapshot().await?;
        let mut tx = snap.tx.lock().await;
        let docs =
            crate::partners::docs(&mut tx, &pattern, object, &d2s(as_of), Some(owed)).await?;
        let terms = crate::partners::terms(&mut tx).await?;
        let names: BTreeMap<String, String> =
            sqlx::query_as::<_, (String, String)>("SELECT code, name FROM accounting_object")
                .fetch_all(&mut **tx)
                .await
                .map_err(db)?
                .into_iter()
                .collect();
        let mut by: BTreeMap<String, (Vec<vab_app::partners::DebtDoc>, i64)> = BTreeMap::new();
        for (raise, d) in docs {
            let e = by.entry(d.object_code.clone()).or_default();
            if raise && d.open > 0 {
                e.0.push(d);
            } else {
                e.1 += if raise { -d.open } else { d.open };
            }
        }
        let mut out = DebtInvoices {
            account: account.to_owned(),
            as_of: d2s(as_of),
            rows: Vec::new(),
            prepaid: Vec::new(),
            total_open: 0,
            total_prepaid: 0,
        };
        for (code, (mut raises, mut pool)) in by {
            let name = names.get(&code).cloned().unwrap_or_default();
            let days = terms.days(&code);
            raises.sort_by(|a, b| a.date.cmp(&b.date));
            for d in raises {
                let used = pool.clamp(0, d.open);
                pool -= used;
                let open = d.open - used;
                if open == 0 {
                    continue;
                }
                let due = if d.due_date.trim().is_empty() {
                    let day = s2d(&d.date)?;
                    d2s(day.checked_add(Duration::days(days)).unwrap_or(day))
                } else {
                    d.due_date.clone()
                };
                let overdue_days = (as_of - s2d(&due)?).whole_days().max(0);
                out.total_open += open;
                out.rows.push(DebtInvoiceRow {
                    partner: code.clone(),
                    partner_name: name.clone(),
                    account: d.account,
                    date: d.date,
                    voucher_no: d.voucher_no,
                    voucher_id: d.voucher_id,
                    voucher_type: d.voucher_type,
                    invoice_no: d.invoice_no,
                    memo: d.memo,
                    due_date: due,
                    amount: d.amount,
                    paid: d.amount - open,
                    open,
                    overdue_days,
                });
            }
            if pool > 0 {
                out.total_prepaid += pool;
                out.prepaid.push(DebtPrepaidRow {
                    partner: code,
                    partner_name: name,
                    amount: pool,
                });
            }
        }
        Ok(out)
    }
}
