use crate::codec::*;
use crate::db;
use crate::stock::pks;
use crate::vouchers::{act_in_tx, save_in_tx};
use serde_json::Value;
use sqlx::SqliteConnection;
use time::Date;
use vab_app::AppError;
use vab_app::input::{ObjectSplitInput, ObjectSplitView, VoucherLineInput};
use vab_domain::permission::Actor;
use vab_domain::workflow::WorkflowAction;
use vab_domain::{AccountId, ObjectId, VoucherStatus};

pub(crate) async fn nets(
    c: &mut SqliteConnection,
    account: AccountId,
) -> Result<Vec<(Option<ObjectId>, i64)>, AppError> {
    let rows = sqlx::query(
        "SELECT l.object_id AS o, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS n \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         WHERE l.account_id = ?1 AND e.voided = 0 GROUP BY l.object_id",
    )
    .bind(account.blob())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for r in &rows {
        let n: i64 = col(r, "n")?;
        if n == 0 {
            continue;
        }
        let o: Option<Vec<u8>> = col(r, "o")?;
        let o = match o {
            Some(b) => Some(ObjectId::from_uuid(uuid_of(&b)?)),
            None => None,
        };
        out.push((o, n));
    }
    Ok(out)
}

pub(crate) async fn is_leaf(
    c: &mut SqliteConnection,
    account: AccountId,
) -> Result<bool, AppError> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM account WHERE parent_id = ?1")
        .bind(account.blob())
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    Ok(n == 0)
}

pub(crate) async fn check_move(
    c: &mut SqliteConnection,
    account: AccountId,
    code: &str,
    date: Date,
) -> Result<(), AppError> {
    let fc: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         WHERE l.account_id = ?1 AND e.voided = 0 AND l.fc_original IS NOT NULL",
    )
    .bind(account.blob())
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if fc > 0 {
        return Err(AppError::conflict(
            "account_fx_balance",
            format!(
                "TK {code} có số dư ngoại tệ. Hãy chuyển số dư sang TK con bằng chứng từ ngoại tệ rồi mở TK con."
            ),
        ));
    }
    let later: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
         WHERE l.account_id = ?1 AND e.voided = 0 AND e.posting_date > ?2",
    )
    .bind(account.blob())
    .bind(d2s(date))
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if later > 0 {
        return Err(AppError::bad_request(
            "invalid_input",
            format!(
                "TK {code} có {later} dòng ghi sổ sau ngày chuyển. Chọn ngày chuyển không sớm hơn dòng ghi sổ cuối."
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn post_move(
    c: &mut SqliteConnection,
    actor: &Actor,
    parent: &str,
    child: &str,
    date: Date,
    nets: &[(Option<ObjectId>, i64)],
) -> Result<(), AppError> {
    let memo = format!("Chuyển số dư TK {parent} sang TK con {child}");
    let lines: Vec<VoucherLineInput> = nets
        .iter()
        .map(|(o, n)| {
            let (dr, cr) = if *n > 0 {
                (child, parent)
            } else {
                (parent, child)
            };
            VoucherLineInput {
                debit_code: Some(dr.to_owned()),
                credit_code: Some(cr.to_owned()),
                debit_object: *o,
                credit_object: *o,
                amount: Some(n.abs()),
                memo: memo.clone(),
                ..Default::default()
            }
        })
        .collect();
    let saved = save_in_tx(c, actor, None, &pks(date, memo, lines), None).await?;
    if saved.voucher.status != VoucherStatus::Posted {
        act_in_tx(
            c,
            actor,
            saved.voucher.id,
            WorkflowAction::SelfPost,
            "",
            None,
        )
        .await?;
    }
    Ok(())
}

async fn opened_from(
    c: &mut SqliteConnection,
    code: &str,
) -> Result<Option<(String, Date)>, AppError> {
    let r: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT p.code, COALESCE( \
           (SELECT MIN(e.posting_date) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
            WHERE l.account_id = a.id AND l.contra_account_id = p.id AND e.voided = 0), \
           (SELECT MAX(e.posting_date) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
            WHERE l.account_id = p.id AND e.voided = 0)) \
         FROM account a JOIN account p ON p.id = a.parent_id WHERE a.code = ?1",
    )
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    match r {
        Some((parent, Some(date))) => Ok(Some((parent, s2d(&date)?))),
        _ => Ok(None),
    }
}

pub(crate) async fn code_at(
    c: &mut SqliteConnection,
    code: &str,
    was: Option<&str>,
    as_of: Date,
) -> Result<String, AppError> {
    let mut cur = code.to_owned();
    while was != Some(cur.as_str()) {
        match opened_from(c, &cur).await? {
            Some((parent, date)) if as_of < date => cur = parent,
            _ => break,
        }
    }
    Ok(cur)
}

const MOVES: &[&str] = &[
    "UPDATE stock_item SET inventory_account = ?2 WHERE inventory_account = ?1",
    "UPDATE stock_item SET cogs_account = ?2 WHERE cogs_account = ?1",
    "UPDATE stock_reason SET account = ?2 WHERE account = ?1",
    "UPDATE stock_count_line SET inventory_account = ?2 WHERE inventory_account = ?1 \
     AND count_id IN (SELECT id FROM stock_count WHERE status = 'draft')",
    "UPDATE assembly SET transit_account = ?2 WHERE transit_account = ?1 AND status = 'open'",
    "UPDATE assembly SET extra_account = ?2 WHERE extra_account = ?1 AND status = 'open'",
    "UPDATE cash_count SET gl_account = ?2 WHERE gl_account = ?1 AND status = 'draft'",
    "UPDATE cash_count SET surplus_account = ?2 WHERE surplus_account = ?1 AND status = 'draft'",
    "UPDATE cash_count SET shortage_account = ?2 WHERE shortage_account = ?1 AND status = 'draft'",
    "UPDATE opening_wip SET account = ?2 WHERE account = ?1 AND NOT EXISTS (SELECT 1 FROM jobcost_run r \
     WHERE r.dim_id = opening_wip.dim_id AND r.acct_wip = ?1 AND r.status = 'posted')",
    "UPDATE asset SET cost_account = ?2 WHERE cost_account = ?1",
    "UPDATE asset SET credit_account = ?2 WHERE credit_account = ?1",
    "UPDATE asset SET expense_account = ?2 WHERE expense_account = ?1",
    "UPDATE bank_account SET gl_account = ?2 WHERE gl_account = ?1",
    "UPDATE fx_closing_rate SET account_id = (SELECT id FROM account WHERE code = ?2) \
     WHERE account_id = (SELECT id FROM account WHERE code = ?1)",
    "UPDATE fx_reval_exclusion SET account_id = (SELECT id FROM account WHERE code = ?2) \
     WHERE account_id = (SELECT id FROM account WHERE code = ?1)",
    "UPDATE einv_item_map SET account = ?2 WHERE account = ?1",
    "UPDATE bank_stmt SET account = ?2 WHERE account = ?1",
    "UPDATE bank_stmt_balance SET account = ?2 WHERE account = ?1",
    "UPDATE bank_match SET account = ?2 WHERE account = ?1",
    "UPDATE bank_rule SET account = ?2 WHERE account = ?1",
    "UPDATE bank_rule SET contra_account = ?2 WHERE contra_account = ?1",
    "UPDATE loan_contract SET account = ?2 WHERE account = ?1",
    "UPDATE loan_contract SET interest_account = ?2 WHERE interest_account = ?1",
    "UPDATE loan_contract SET accrual_account = ?2 WHERE accrual_account = ?1",
    "UPDATE payroll_setting SET acct_direct = ?2 WHERE acct_direct = ?1",
    "UPDATE payroll_setting SET acct_production = ?2 WHERE acct_production = ?1",
    "UPDATE payroll_setting SET acct_selling = ?2 WHERE acct_selling = ?1",
    "UPDATE payroll_setting SET acct_admin = ?2 WHERE acct_admin = ?1",
    "UPDATE payroll_setting SET acct_union_due = ?2 WHERE acct_union_due = ?1",
    "UPDATE cit_setting SET acct_expense = ?2 WHERE acct_expense = ?1",
    "UPDATE cit_setting SET acct_payable = ?2 WHERE acct_payable = ?1",
    "UPDATE accounting_policy SET value = ?2 WHERE key = 'opening_unbalanced' AND value = ?1",
    "UPDATE deferred_revenue SET version = version + 1, \
     deferred_account = CASE WHEN deferred_account = ?1 THEN ?2 ELSE deferred_account END, \
     revenue_account = CASE WHEN revenue_account = ?1 THEN ?2 ELSE revenue_account END \
     WHERE deferred_account = ?1 OR revenue_account = ?1",
    "UPDATE app_setting SET value = (SELECT json_group_object(j.key, CASE WHEN j.value = ?1 THEN ?2 ELSE j.value END) \
     FROM json_each(app_setting.value) j) WHERE key = 'default_accounts' AND json_valid(value) \
     AND EXISTS (SELECT 1 FROM json_each(app_setting.value) j WHERE j.value = ?1)",
    "UPDATE catalog_list SET data = json_set(data, '$.cost_account', ?2) WHERE list = 'asset_category' \
     AND json_valid(data) AND json_extract(data, '$.cost_account') = ?1",
    "UPDATE catalog_list SET data = json_set(data, '$.dep_account', ?2) WHERE list = 'asset_category' \
     AND json_valid(data) AND json_extract(data, '$.dep_account') = ?1",
    "UPDATE catalog_list SET data = json_set(data, '$.expense_account', ?2) WHERE list IN ('asset_category', 'tool_category') \
     AND json_valid(data) AND json_extract(data, '$.expense_account') = ?1",
    "UPDATE catalog_list SET data = json_set(data, '$.account', ?2) WHERE list = 'tool_category' \
     AND json_valid(data) AND json_extract(data, '$.account') = ?1",
    "UPDATE catalog_ext SET data = json_set(data, '$.revenue_account', ?2) WHERE kind = 'item' \
     AND json_valid(data) AND json_extract(data, '$.revenue_account') = ?1",
    "UPDATE catalog_ext SET data = json_set(data, '$.discount_account', ?2) WHERE kind = 'item' \
     AND json_valid(data) AND json_extract(data, '$.discount_account') = ?1",
    "UPDATE catalog_ext SET data = json_set(data, '$.return_account', ?2) WHERE kind = 'item' \
     AND json_valid(data) AND json_extract(data, '$.return_account') = ?1",
    "UPDATE catalog_ext SET data = json_set(data, '$.account', ?2) WHERE kind = 'warehouse' \
     AND json_valid(data) AND json_extract(data, '$.account') = ?1",
];

fn swap(value: &mut Value, key: &str, from: &str, to: &str) -> bool {
    match value.get_mut(key) {
        Some(v) if v.as_str().is_some_and(|s| s.trim() == from) => {
            *v = Value::String(to.to_owned());
            true
        }
        _ => false,
    }
}

async fn move_stock_docs(
    c: &mut SqliteConnection,
    parent: &str,
    child: &str,
) -> Result<u64, AppError> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, input FROM stock_doc WHERE status = 'draft' OR (status = 'posted' \
         AND EXISTS (SELECT 1 FROM stock_move m WHERE m.doc_id = stock_doc.id AND m.amount IS NULL))",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut n = 0;
    for (id, text) in rows {
        let mut input: Value = serde_json::from_str(&text).map_err(AppError::internal)?;
        let mut changed = swap(&mut input, "account", parent, child);
        if let Some(lines) = input.get_mut("lines").and_then(Value::as_array_mut) {
            for l in lines {
                changed |= swap(l, "account", parent, child);
                changed |= swap(l, "inventory_account", parent, child);
            }
        }
        if changed {
            sqlx::query("UPDATE stock_doc SET input = ?2 WHERE id = ?1")
                .bind(id)
                .bind(input.to_string())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            n += 1;
        }
    }
    Ok(n)
}

async fn move_templates(
    c: &mut SqliteConnection,
    parent: &str,
    child: &str,
) -> Result<u64, AppError> {
    let id_of = "SELECT id FROM account WHERE code = ?1";
    let mut ids = Vec::with_capacity(2);
    for code in [parent, child] {
        let id: Vec<u8> = sqlx::query_scalar(id_of)
            .bind(code)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        ids.push(uuid_of(&id)?.to_string());
    }
    let rows: Vec<(i64, String)> = sqlx::query_as("SELECT id, template FROM recurring_voucher")
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut n = 0;
    for (id, text) in rows {
        let mut body: Value = serde_json::from_str(&text).map_err(AppError::internal)?;
        let mut changed = false;
        if let Some(lines) = body.get_mut("lines").and_then(Value::as_array_mut) {
            for l in lines {
                for key in ["debit_code", "credit_code"] {
                    changed |= swap(l, key, parent, child);
                }
                for key in ["debit_account", "credit_account"] {
                    changed |= swap(l, key, &ids[0], &ids[1]);
                }
            }
        }
        if let Some(invoice) = body.get_mut("invoice") {
            changed |= swap(invoice, "vat_account", parent, child);
        }
        if changed {
            sqlx::query("UPDATE recurring_voucher SET template = ?2 WHERE id = ?1")
                .bind(id)
                .bind(body.to_string())
                .execute(&mut *c)
                .await
                .map_err(db)?;
            n += 1;
        }
    }
    Ok(n)
}

async fn move_closing_pairs(
    c: &mut SqliteConnection,
    parent: &str,
    child: &str,
) -> Result<u64, AppError> {
    let data: Option<String> = sqlx::query_scalar(
        "SELECT data FROM catalog_ext WHERE kind = 'company' AND key = 'closing'",
    )
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(data) = data else {
        return Ok(0);
    };
    let mut rules: Value = serde_json::from_str(&data).map_err(AppError::internal)?;
    let mut changed = false;
    if let Some(pairs) = rules.get_mut("pairs").and_then(Value::as_array_mut) {
        for p in pairs {
            changed |= swap(p, "to", parent, child);
        }
    }
    if !changed {
        return Ok(0);
    }
    sqlx::query("UPDATE catalog_ext SET data = ?1 WHERE kind = 'company' AND key = 'closing'")
        .bind(rules.to_string())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(1)
}

fn dots(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(d);
    }
    out
}

async fn check_stock_matches(
    c: &mut SqliteConnection,
    parent: &str,
    child: &str,
) -> Result<(), AppError> {
    let (rows, book): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(CASE WHEN kind IN ('issue', 'transfer_out') THEN -COALESCE(amount, 0) \
         ELSE COALESCE(amount, 0) END), 0) FROM stock_move WHERE inventory_account = ?1",
    )
    .bind(child)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if rows == 0 {
        return Ok(());
    }
    let ledger: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) FROM ledger_line l \
         JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id WHERE e.voided = 0 AND a.code = ?1",
    )
    .bind(child)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if book != ledger {
        return Err(AppError::conflict(
            "account_move_stock_mismatch",
            format!(
                "Tồn kho TK {parent} lệch sổ cái {} đồng. Hãy đối chiếu kho trước khi mở tài khoản con.",
                dots(book - ledger)
            ),
        ));
    }
    Ok(())
}

pub(crate) async fn move_settings(
    c: &mut SqliteConnection,
    parent: &str,
    child: &str,
) -> Result<u64, AppError> {
    let until = opened_from(c, child).await?.map(|(_, date)| date);
    let mut n = crate::stock::relabel_moves(c, parent, child, until).await?;
    for &sql in MOVES {
        n += sqlx::query(sql)
            .bind(parent)
            .bind(child)
            .execute(&mut *c)
            .await
            .map_err(db)?
            .rows_affected();
    }
    n += move_stock_docs(c, parent, child).await?;
    n += move_templates(c, parent, child).await?;
    n += move_closing_pairs(c, parent, child).await?;
    check_stock_matches(c, parent, child).await?;
    Ok(n)
}

pub(crate) async fn unfit_nets(
    c: &mut SqliteConnection,
    account: AccountId,
    kind: vab_domain::ObjectKind,
) -> Result<Vec<(Option<String>, i64)>, AppError> {
    let rows: Vec<(Option<String>, i64)> = sqlx::query_as(
        "SELECT o.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS n \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id LEFT JOIN accounting_object o ON o.id = l.object_id \
         WHERE l.account_id = ?1 AND e.voided = 0 AND (o.id IS NULL OR o.kind <> ?2) GROUP BY o.code HAVING n <> 0 ORDER BY o.code",
    )
    .bind(account.blob())
    .bind(kind.as_str())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows)
}

pub(crate) async fn rebuild_object_balance(
    c: &mut SqliteConnection,
    account: AccountId,
) -> Result<(), AppError> {
    for sql in [
        "DELETE FROM object_balance WHERE account_id = ?1",
        "INSERT INTO object_balance (account_id, object_id, period_id, currency, debit, credit, debit_fc, credit_fc) \
         SELECT l.account_id, l.object_id, e.period_id, COALESCE(l.fc_currency, ''), \
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END), SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END), \
         SUM(CASE l.side WHEN 'D' THEN COALESCE(l.fc_original, 0) ELSE 0 END), SUM(CASE l.side WHEN 'C' THEN COALESCE(l.fc_original, 0) ELSE 0 END) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE l.account_id = ?1 AND a.object_kind IS NOT NULL AND l.object_id IS NOT NULL GROUP BY 1, 2, 3, 4",
    ] {
        sqlx::query(sql)
            .bind(account.blob())
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(())
}

tokio::task_local! {
    static SPLITTING: ();
}

pub(crate) fn splitting() -> bool {
    SPLITTING.try_with(|()| ()).is_ok()
}

pub(crate) async fn split_view(
    c: &mut SqliteConnection,
    account: &vab_domain::Account,
    kind: vab_domain::ObjectKind,
) -> Result<ObjectSplitView, AppError> {
    let (lines, last_date, fc): (i64, Option<String>, i64) = sqlx::query_as(
        "SELECT COUNT(*), MAX(e.posting_date), COALESCE(SUM(l.fc_original IS NOT NULL), 0) FROM ledger_line l \
         JOIN ledger_entry e ON e.id = l.entry_id WHERE l.account_id = ?1 AND e.voided = 0 AND l.object_id IS NULL",
    )
    .bind(account.id.blob())
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let nets = unfit_nets(c, account.id, kind).await?;
    let balance = nets
        .iter()
        .find(|(o, _)| o.is_none())
        .map_or(0, |(_, n)| *n);
    let other: Vec<String> = nets.iter().filter_map(|(o, _)| o.clone()).collect();
    let code = &account.code;
    let blocked = if !is_leaf(c, account.id).await? {
        format!("TK {code} có tài khoản con: bật theo dõi ở tài khoản con.")
    } else if !other.is_empty() {
        format!(
            "TK {code} còn số dư của đối tượng không thuộc loại đã chọn: {}. Bù trừ các số dư này về 0 trước.",
            other
                .iter()
                .take(10)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )
    } else if balance != 0 && account.object_kind.is_some() {
        format!(
            "TK {code} đang theo dõi theo đối tượng khác. Đổi về Không theo dõi trước, rồi chia."
        )
    } else if balance != 0 && fc > 0 {
        format!("TK {code} có số dư ngoại tệ chưa gắn đối tượng: chuyển bằng chứng từ ngoại tệ.")
    } else {
        String::new()
    };
    Ok(ObjectSplitView {
        account: code.to_string(),
        balance,
        lines,
        last_date,
        blocked,
    })
}

pub(crate) async fn post_split(
    c: &mut SqliteConnection,
    actor: &Actor,
    account: &vab_domain::Account,
    kind: vab_domain::ObjectKind,
    input: &ObjectSplitInput,
) -> Result<(), AppError> {
    let v = split_view(c, account, kind).await?;
    let bad = |m: String| AppError::bad_request("invalid_input", m);
    if !v.blocked.is_empty() {
        return Err(AppError::conflict("object_split_blocked", v.blocked));
    }
    if v.balance == 0 {
        return if input.parts.is_empty() {
            Ok(())
        } else {
            Err(bad(format!("TK {} không còn số dư phải chia.", v.account)))
        };
    }
    let total: i64 = input.parts.iter().map(|p| p.amount).sum();
    if input.parts.iter().any(|p| p.amount == 0) || total != v.balance {
        return Err(bad(format!(
            "Tổng chia cho các đối tượng là {total}, phải bằng đúng số dư chưa gắn đối tượng {} của TK {}.",
            v.balance, v.account
        )));
    }
    let mut seen = std::collections::HashSet::new();
    for p in &input.parts {
        let o: Option<(String, String, i64)> =
            sqlx::query_as("SELECT code, kind, active FROM accounting_object WHERE id = ?1")
                .bind(p.object.blob())
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
        let Some((code, k, active)) = o else {
            return Err(AppError::not_found("đối tượng"));
        };
        if k != kind.as_str() || active == 0 {
            return Err(bad(format!(
                "Đối tượng {code} không thuộc loại đã chọn hoặc đã ngừng theo dõi."
            )));
        }
        if !seen.insert(p.object) {
            return Err(bad(format!(
                "Đối tượng {code} có hai dòng: gộp lại một dòng."
            )));
        }
    }
    if v.last_date
        .as_deref()
        .is_some_and(|d| d > d2s(input.date).as_str())
    {
        return Err(bad(format!(
            "TK {} có dòng chưa gắn đối tượng ghi sổ sau ngày chia. Chọn ngày không sớm hơn {}.",
            v.account,
            v.last_date.unwrap_or_default()
        )));
    }
    let code = account.code.to_string();
    let memo = format!("Chia số dư TK {code} cho từng đối tượng khi bật theo dõi theo đối tượng");
    let lines: Vec<VoucherLineInput> = input
        .parts
        .iter()
        .map(|p| {
            let (debit_object, credit_object) = if p.amount > 0 {
                (Some(p.object), None)
            } else {
                (None, Some(p.object))
            };
            VoucherLineInput {
                debit_code: Some(code.clone()),
                credit_code: Some(code.clone()),
                debit_object,
                credit_object,
                amount: Some(p.amount.abs()),
                memo: memo.clone(),
                ..Default::default()
            }
        })
        .collect();
    let saved = SPLITTING
        .scope(
            (),
            save_in_tx(c, actor, None, &pks(input.date, memo, lines), None),
        )
        .await?;
    act_in_tx(
        c,
        actor,
        saved.voucher.id,
        WorkflowAction::SelfPost,
        "",
        None,
    )
    .await?;
    Ok(())
}

pub(crate) async fn check_split_undo(
    c: &mut SqliteConnection,
    v: &vab_domain::Voucher,
) -> Result<(), AppError> {
    if v.source != vab_domain::posting::OBJECT_SPLIT_SOURCE {
        return Ok(());
    }
    let Some(l) = v.lines.first() else {
        return Ok(());
    };
    let on: Option<String> =
        sqlx::query_scalar("SELECT code FROM account WHERE id = ?1 AND object_kind IS NOT NULL")
            .bind(l.debit_account.blob())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    match on {
        None => Ok(()),
        Some(code) => Err(AppError::conflict(
            "object_split_in_use",
            format!(
                "Chứng từ {} chia số dư TK {code} cho đối tượng. Đổi TK {code} về Không theo dõi đối tượng trước, rồi bỏ ghi hoặc hủy.",
                v.voucher_no
            ),
        )),
    }
}
