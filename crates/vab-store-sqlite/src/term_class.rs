use crate::codec::*;
use crate::db;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::CodeTurnover;
use vab_domain::ObjectId;
use vab_domain::dates::format_date;

pub(crate) async fn long_term(r: &mut sqlx::SqliteConnection) -> Result<Vec<ObjectId>, AppError> {
    let rows = sqlx::query(
        "SELECT o.id AS id FROM catalog_ext x JOIN accounting_object o ON o.code = x.key \
         WHERE x.kind = 'object' AND json_valid(x.data) AND json_extract(x.data, '$.term_class') = 'long'",
    )
    .fetch_all(&mut *r)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|x| {
            let b: Vec<u8> = col(x, "id")?;
            Ok(ObjectId::from_uuid(uuid_of(&b)?))
        })
        .collect()
}

pub(crate) async fn account_classes(
    r: &mut sqlx::SqliteConnection,
) -> Result<Vec<(String, String)>, AppError> {
    let rows = sqlx::query(
        "SELECT a.code AS code, json_extract(x.data, '$.term_class') AS class FROM catalog_ext x \
         JOIN account a ON a.code = x.key WHERE x.kind = 'account' AND json_valid(x.data) \
         AND json_extract(x.data, '$.term_class') IN ('long', 'cash_eq') ORDER BY a.code",
    )
    .fetch_all(&mut *r)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|x| Ok((col(x, "code")?, col(x, "class")?)))
        .collect()
}

pub(crate) async fn disposal_turnover(
    r: &mut sqlx::SqliteConnection,
    from: Date,
    to: Date,
) -> Result<Vec<CodeTurnover>, AppError> {
    let rows = sqlx::query(
        "SELECT a.code AS code, ca.code AS contra, \
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS d, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS c \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN account ca ON ca.id = l.contra_account_id \
         WHERE e.posting_date BETWEEN ?1 AND ?2 AND e.voided = 0 AND e.kind NOT IN ('opening','closing') \
         AND e.voucher_id IN (SELECT voucher_id FROM asset_disposal_voucher) GROUP BY 1, 2",
    )
    .bind(format_date(from))
    .bind(format_date(to))
    .fetch_all(&mut *r)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(CodeTurnover {
                code: col(r, "code")?,
                contra: col(r, "contra")?,
                debit: col(r, "d")?,
                credit: col(r, "c")?,
            })
        })
        .collect()
}

pub(crate) async fn fx_turnover(
    r: &mut sqlx::SqliteConnection,
    from: Date,
    to: Date,
) -> Result<Vec<CodeTurnover>, AppError> {
    let rows = sqlx::query(
        "SELECT a.code AS code, ca.code AS contra, \
         SUM(CASE l.side WHEN 'D' THEN l.amount ELSE 0 END) AS d, SUM(CASE l.side WHEN 'C' THEN l.amount ELSE 0 END) AS c \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         LEFT JOIN account ca ON ca.id = l.contra_account_id \
         WHERE e.posting_date BETWEEN ?1 AND ?2 AND e.voided = 0 AND e.kind = 'fx_adjust' GROUP BY 1, 2",
    )
    .bind(format_date(from))
    .bind(format_date(to))
    .fetch_all(&mut *r)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok(CodeTurnover {
                code: col(r, "code")?,
                contra: col(r, "contra")?,
                debit: col(r, "d")?,
                credit: col(r, "c")?,
            })
        })
        .collect()
}
