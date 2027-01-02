use super::*;

async fn split_accounts(
    c: &mut SqliteConnection,
    entry: &LedgerEntry,
    label: &str,
) -> Result<(), AppError> {
    let split: Option<(String, String)> = sqlx::query_as(
        "SELECT a.code, (SELECT group_concat(ch.code, ', ') FROM account ch WHERE ch.parent_id = a.id AND ch.active = 1) AS kids \
         FROM ledger_line l JOIN account a ON a.id = l.account_id WHERE l.entry_id = ?1 AND kids IS NOT NULL ORDER BY a.code LIMIT 1",
    )
    .bind(entry.id.blob())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((code, kids)) = split else {
        return Ok(());
    };
    Err(AppError::new(
        vab_app::ErrorKind::Invariant,
        "account_not_postable",
        format!(
            "Không bỏ ghi, không hủy được chứng từ {label}: TK {code} đã mở tài khoản con ({kids}), gỡ chứng từ này sẽ để lại số dư ở TK {code}. Hãy lập chứng từ điều chỉnh ở tài khoản con."
        ),
    )
    .with_details(serde_json::json!({ "account": code })))
}

async fn salary_advance(
    c: &mut SqliteConnection,
    entry: &LedgerEntry,
    label: &str,
) -> Result<(), AppError> {
    let low: Option<(String, i64)> = sqlx::query_as(
        "WITH d AS (SELECT s.employee_id AS emp, s.doc_date AS day FROM salary_advance_doc s \
           JOIN ledger_entry x ON x.voucher_id = s.voucher_id WHERE x.id = ?1 AND s.kind = 'advance'), \
         t AS (SELECT e.posting_date AS day, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) AS amount \
           FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
           JOIN employee m ON m.object_id = l.object_id JOIN d ON d.emp = m.id \
           WHERE a.code LIKE '141%' AND e.voided = 0 AND e.id <> ?1 GROUP BY e.posting_date), \
         r AS (SELECT day, SUM(amount) OVER (ORDER BY day) AS bal FROM t) \
         SELECT (SELECT o.code FROM accounting_object o JOIN employee m ON m.object_id = o.id JOIN d ON d.emp = m.id), MIN(r.bal) FROM r JOIN d WHERE r.day >= d.day \
         HAVING MIN(r.bal) < 0",
    )
    .bind(entry.id.blob())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((who, bal)) = low else {
        return Ok(());
    };
    Err(AppError::conflict(
        "advance_over_balance",
        format!(
            "Phiếu tạm ứng {label} của {who} đã được trừ lương hoặc hoàn ứng: gỡ phiếu này thì số dư tạm ứng âm {} đồng. Hãy hủy phiếu hoàn ứng hoặc bỏ ghi bảng lương đã trừ trước.",
            crate::pairs::soft::vnd(-bal)
        ),
    ))
}

pub(crate) async fn check(
    c: &mut SqliteConnection,
    entry: &LedgerEntry,
    label: &str,
) -> Result<(), AppError> {
    split_accounts(c, entry, label).await?;
    salary_advance(c, entry, label).await
}
