use crate::codec::*;
use crate::db;
use crate::load;
use sqlx::{Row, SqliteConnection};
use std::collections::HashSet;
use vab_app::{AppError, ErrorKind};
use vab_domain::ledger::{EntryDraft, EntryKind, LedgerEntry, LedgerFx, LedgerLine};
use vab_domain::*;

#[derive(Clone, Copy, Debug)]
pub struct PostedEntry {
    pub id: LedgerEntryId,
    pub entry_no: i64,
}

pub(crate) async fn post_draft(
    c: &mut SqliteConnection,
    draft: &EntryDraft,
    by: UserId,
    reason: &str,
) -> Result<PostedEntry, AppError> {
    let found =
        sqlx::query("SELECT id, entry_no FROM ledger_entry WHERE source = ?1 AND source_key = ?2")
            .bind(&draft.source)
            .bind(&draft.source_key)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    if let Some(r) = found {
        return Ok(PostedEntry {
            id: get_entry_id(&r, "id")?,
            entry_no: col(&r, "entry_no")?,
        });
    }
    draft.check_balanced()?;
    let (no,): (i64,) =
        sqlx::query_as("UPDATE entry_counter SET next = next + 1 WHERE id = 1 RETURNING next - 1")
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    let id = LedgerEntryId::new();
    sqlx::query(
        "INSERT INTO ledger_entry (id, entry_no, kind, voucher_id, voucher_no, period_id, posting_date, source, source_key, \
         reverses, reason, voided, posted_by, posted_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,0,?12,?13)",
    )
    .bind(id.blob())
    .bind(no)
    .bind(draft.kind.as_str())
    .bind(draft.voucher_id.map(|v| v.blob()))
    .bind(draft.voucher_no.clone())
    .bind(draft.period_id.blob())
    .bind(d2s(draft.posting_date))
    .bind(&draft.source)
    .bind(&draft.source_key)
    .bind(draft.reverses.map(|v| v.blob()))
    .bind(reason)
    .bind(by.blob())
    .bind(t2s(now()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    for (i, l) in draft.lines.iter().enumerate() {
        let (cur, orig, rate) = match &l.fx {
            Some(f) => (
                Some(f.currency.to_string()),
                Some(f.original),
                f.rate.map(|r| r.to_string()),
            ),
            None => (None, None, None),
        };
        let dims = dim_blobs(&l.dims);
        sqlx::query(
            "INSERT INTO ledger_line (entry_id, line_no, account_id, side, amount, contra_account_id, object_id, memo, \
             fc_currency, fc_original, fc_rate, dim_department, dim_expense_item, dim_project, dim_contract, dim_cost_object, \
             dim_statistic) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
        )
        .bind(id.blob())
        .bind(i64::try_from(i + 1).map_err(AppError::internal)?)
        .bind(l.account_id.blob())
        .bind(l.side.as_char().to_string())
        .bind(l.amount.get())
        .bind(l.contra_account_id.map(|v| v.blob()))
        .bind(l.object_id.map(|v| v.blob()))
        .bind(&l.memo)
        .bind(cur)
        .bind(orig)
        .bind(rate)
        .bind(dims[0].clone())
        .bind(dims[1].clone())
        .bind(dims[2].clone())
        .bind(dims[3].clone())
        .bind(dims[4].clone())
        .bind(dims[5].clone())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    sqlx::query("UPDATE ledger_entry SET sealed = 1 WHERE id = ?1")
        .bind(id.blob())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    apply_balances(c, draft).await?;
    crate::cashctl::record(c, draft).await?;
    Ok(PostedEntry { id, entry_no: no })
}

pub(crate) fn refused(e: &sqlx::Error) -> Option<AppError> {
    let sqlx::Error::Database(d) = e else {
        return None;
    };
    match d.message() {
        "period_closed" => Some(AppError::new(
            ErrorKind::Invariant,
            "period_closed",
            "Kỳ kế toán không cho phép ghi sổ: ngày này thuộc kỳ hoặc năm đã khóa sổ. Ghi vào ngày của kỳ còn mở, hoặc nhờ kế toán trưởng mở khóa.",
        )),
        "ledger_unbalanced" => Some(AppError::new(
            ErrorKind::Invariant,
            "unbalanced",
            "Bút toán lệch Nợ, Có. Không ghi gì vào sổ. Hãy kiểm tra lại các dòng định khoản.",
        )),
        _ => None,
    }
}

pub(crate) async fn ensure_all_balanced(c: &mut SqliteConnection) -> Result<(), AppError> {
    let bad: Vec<i64> = sqlx::query_scalar(
        "SELECT e.entry_no FROM ledger_entry e JOIN ledger_line l ON l.entry_id = e.id GROUP BY e.id \
         HAVING SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) <> 0 ORDER BY e.entry_no",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    if bad.is_empty() {
        return Ok(());
    }
    let shown: Vec<String> = bad.iter().take(20).map(ToString::to_string).collect();
    let more = if bad.len() > shown.len() { ", …" } else { "" };
    Err(AppError::new(
        ErrorKind::Invariant,
        "unbalanced",
        format!(
            "Chưa nâng cấp được dữ liệu: có {} bút toán lệch Nợ, Có (bút toán số {}{more}). Tệp được giữ nguyên. Hãy dùng tiếp bản VAB đang dùng và gửi các số bút toán này cho người hỗ trợ.",
            bad.len(),
            shown.join(", ")
        ),
    ))
}

async fn apply_balances(c: &mut SqliteConnection, draft: &EntryDraft) -> Result<(), AppError> {
    for d in draft.balance_deltas() {
        sqlx::query(
            "INSERT INTO account_balance (account_id, period_id, currency, debit, credit, debit_fc, credit_fc) \
             VALUES (?1,?2,?3,?4,?5,?6,?7) \
             ON CONFLICT (account_id, period_id, currency) DO UPDATE SET \
             debit = debit + excluded.debit, credit = credit + excluded.credit, \
             debit_fc = debit_fc + excluded.debit_fc, credit_fc = credit_fc + excluded.credit_fc",
        )
        .bind(d.account_id.blob())
        .bind(draft.period_id.blob())
        .bind(d.currency.map(|c| c.to_string()).unwrap_or_default())
        .bind(d.debit)
        .bind(d.credit)
        .bind(d.debit_fc)
        .bind(d.credit_fc)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    let object_accounts: HashSet<Vec<u8>> =
        sqlx::query("SELECT id FROM account WHERE object_kind IS NOT NULL")
            .fetch_all(&mut *c)
            .await
            .map_err(db)?
            .iter()
            .map(|r| r.try_get::<Vec<u8>, _>("id").map_err(AppError::internal))
            .collect::<Result<_, _>>()?;
    for d in draft.object_deltas() {
        if !object_accounts.contains(&d.account_id.blob()) {
            continue;
        }
        sqlx::query(
            "INSERT INTO object_balance (account_id, object_id, period_id, currency, debit, credit, debit_fc, credit_fc) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8) \
             ON CONFLICT (account_id, object_id, period_id, currency) DO UPDATE SET \
             debit = debit + excluded.debit, credit = credit + excluded.credit, \
             debit_fc = debit_fc + excluded.debit_fc, credit_fc = credit_fc + excluded.credit_fc",
        )
        .bind(d.account_id.blob())
        .bind(d.object_id.blob())
        .bind(draft.period_id.blob())
        .bind(d.currency.map(|c| c.to_string()).unwrap_or_default())
        .bind(d.debit)
        .bind(d.credit)
        .bind(d.debit_fc)
        .bind(d.credit_fc)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn void_pair(
    c: &mut SqliteConnection,
    a: LedgerEntryId,
    b: LedgerEntryId,
) -> Result<(), AppError> {
    for id in [a, b] {
        sqlx::query("UPDATE ledger_entry SET voided = 1 WHERE id = ?1 AND voided = 0")
            .bind(id.blob())
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn load_entry(
    c: &mut SqliteConnection,
    id: LedgerEntryId,
) -> Result<LedgerEntry, AppError> {
    let r = sqlx::query("SELECT * FROM ledger_entry WHERE id = ?1")
        .bind(id.blob())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| AppError::not_found("bút toán"))?;
    let rows = sqlx::query("SELECT * FROM ledger_line WHERE entry_id = ?1 ORDER BY line_no")
        .bind(id.blob())
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let mut lines = Vec::with_capacity(rows.len());
    for l in &rows {
        let side: String = col(l, "side")?;
        let cur: Option<String> = col(l, "fc_currency")?;
        let fx = match cur {
            Some(cur) => {
                let rate: Option<String> = col(l, "fc_rate")?;
                Some(LedgerFx {
                    currency: CurrencyCode::new(&cur)?,
                    original: col::<Option<i64>>(l, "fc_original")?.unwrap_or(0),
                    rate: rate.as_deref().map(ExchangeRate::parse).transpose()?,
                })
            }
            None => None,
        };
        lines.push(LedgerLine {
            line_no: i32::try_from(col::<i64>(l, "line_no")?).map_err(AppError::internal)?,
            account_id: get_account_id(l, "account_id")?,
            side: Side::from_char(side.chars().next().unwrap_or('?'))?,
            amount: Money::line_amount(col(l, "amount")?)?,
            contra_account_id: opt_blob_id(l, "contra_account_id", AccountId::from_uuid)?,
            object_id: opt_blob_id(l, "object_id", ObjectId::from_uuid)?,
            memo: col(l, "memo")?,
            fx,
            dims: dims_of(l)?,
        });
    }
    let kind: String = col(&r, "kind")?;
    let date: String = col(&r, "posting_date")?;
    let at: String = col(&r, "posted_at")?;
    Ok(LedgerEntry {
        id,
        entry_no: col(&r, "entry_no")?,
        draft: EntryDraft {
            kind: EntryKind::parse(&kind)?,
            voucher_id: opt_blob_id(&r, "voucher_id", VoucherId::from_uuid)?,
            voucher_no: col(&r, "voucher_no")?,
            period_id: get_period_id(&r, "period_id")?,
            posting_date: s2d(&date)?,
            source: col(&r, "source")?,
            source_key: col(&r, "source_key")?,
            reverses: opt_blob_id(&r, "reverses", LedgerEntryId::from_uuid)?,
            lines,
        },
        voided: col::<i64>(&r, "voided")? != 0,
        posted_by: get_user_id(&r, "posted_by")?,
        posted_at: s2t(&at)?,
    })
}

pub(crate) async fn context_for(
    c: &mut SqliteConnection,
    date: time::Date,
    vt: Option<&str>,
) -> Result<vab_domain::posting::PostingContext, AppError> {
    load::posting_context(c, date, vt).await
}
