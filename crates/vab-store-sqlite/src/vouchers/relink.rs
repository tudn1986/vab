use super::*;
use crate::pairs::soft::vnd;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Offset {
    account: String,
    object: String,
    raise_ref: String,
    settle_ref: String,
    amount: i64,
    original: Option<i64>,
    date: String,
    by: String,
    at: String,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
struct OwnLine {
    account: String,
    side: String,
    amount: i64,
    object: Option<String>,
    currency: Option<String>,
    original: Option<i64>,
}

#[derive(Serialize, Deserialize)]
struct Group {
    account: String,
    by: String,
    at: String,
    stmts: Vec<i64>,
    others: Vec<(i64, i64)>,
    own: Vec<OwnLine>,
}

#[derive(Serialize, Deserialize)]
struct Links {
    voucher: String,
    entry: String,
    offsets: Vec<Offset>,
    groups: Vec<Group>,
}

#[derive(Serialize, Deserialize)]
struct Note {
    voucher: String,
    text: String,
}

async fn stash<T: Serialize + Sync>(
    c: &mut SqliteConnection,
    kind: &str,
    value: &T,
) -> Result<(), AppError> {
    sqlx::query("INSERT INTO temp.tx_touch (kind, voucher) VALUES (?1, ?2)")
        .bind(kind)
        .bind(serde_json::to_vec(value).map_err(AppError::internal)?)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

async fn stashed<T: DeserializeOwned>(
    c: &mut SqliteConnection,
    kind: &str,
) -> Result<Vec<(i64, T)>, AppError> {
    let rows: Vec<(i64, Vec<u8>)> =
        sqlx::query_as("SELECT rowid, voucher FROM temp.tx_touch WHERE kind = ?1 ORDER BY rowid")
            .bind(kind)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    rows.into_iter()
        .map(|(id, b)| Ok((id, serde_json::from_slice(&b).map_err(AppError::internal)?)))
        .collect()
}

async fn own_lines(
    c: &mut SqliteConnection,
    entry_no: i64,
) -> Result<Vec<(i64, OwnLine)>, AppError> {
    let rows = sqlx::query(
        "SELECT l.line_no, a.code, l.side, l.amount, lower(hex(l.object_id)) AS object, l.fc_currency, l.fc_original \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         WHERE e.entry_no = ?1 ORDER BY l.line_no",
    )
    .bind(entry_no)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            Ok((
                col(r, "line_no")?,
                OwnLine {
                    account: col(r, "code")?,
                    side: col(r, "side")?,
                    amount: col(r, "amount")?,
                    object: col(r, "object")?,
                    currency: col(r, "fc_currency")?,
                    original: col(r, "fc_original")?,
                },
            ))
        })
        .collect()
}

async fn entry_no(c: &mut SqliteConnection, id: LedgerEntryId) -> Result<i64, AppError> {
    sqlx::query_scalar("SELECT entry_no FROM ledger_entry WHERE id = ?1")
        .bind(id.blob())
        .fetch_one(&mut *c)
        .await
        .map_err(db)
}

fn hex_of(id: LedgerEntryId) -> String {
    hex::encode(id.as_uuid().as_bytes())
}

pub(super) async fn keep(c: &mut SqliteConnection, v: &Voucher) -> Result<(), AppError> {
    let Some(entry) = v.entry_id else {
        return Ok(());
    };
    let no = entry_no(c, entry).await?;
    let hex = hex_of(entry);
    let rows = sqlx::query(
        "SELECT account, object_code, raise_ref, settle_ref, amount, fc_original, offset_date, created_by, created_at FROM debt_offset \
         WHERE raise_ref LIKE ?1 OR settle_ref LIKE ?1 ORDER BY offset_date, id",
    )
    .bind(format!("e:{hex}:%"))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut offsets = Vec::with_capacity(rows.len());
    for r in &rows {
        offsets.push(Offset {
            account: col(r, "account")?,
            object: col(r, "object_code")?,
            raise_ref: col(r, "raise_ref")?,
            settle_ref: col(r, "settle_ref")?,
            amount: col(r, "amount")?,
            original: col(r, "fc_original")?,
            date: col(r, "offset_date")?,
            by: col(r, "created_by")?,
            at: col(r, "created_at")?,
        });
    }
    let own = own_lines(c, no).await?;
    let matches = sqlx::query(
        "SELECT id, account, matched_by, matched_at FROM bank_match \
         WHERE id IN (SELECT match_id FROM bank_match_book WHERE entry_no = ?1) ORDER BY id",
    )
    .bind(no)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut groups = Vec::with_capacity(matches.len());
    for m in &matches {
        let id: i64 = col(m, "id")?;
        let stmts: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM bank_stmt WHERE match_id = ?1 ORDER BY id")
                .bind(id)
                .fetch_all(&mut *c)
                .await
                .map_err(db)?;
        let book: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT entry_no, line_no FROM bank_match_book WHERE match_id = ?1 ORDER BY 1, 2",
        )
        .bind(id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        groups.push(Group {
            account: col(m, "account")?,
            by: col(m, "matched_by")?,
            at: col(m, "matched_at")?,
            stmts,
            others: book.iter().copied().filter(|b| b.0 != no).collect(),
            own: own
                .iter()
                .filter(|(n, _)| book.contains(&(no, *n)))
                .map(|(_, l)| l.clone())
                .collect(),
        });
    }
    if offsets.is_empty() && groups.is_empty() {
        return Ok(());
    }
    let links = Links {
        voucher: v.id.to_string(),
        entry: hex,
        offsets,
        groups,
    };
    stash(c, "relink", &links).await
}

pub(super) async fn restore(
    c: &mut SqliteConnection,
    actor: &Actor,
    v: &Voucher,
    entry: LedgerEntryId,
) -> Result<(), AppError> {
    let me = v.id.to_string();
    let found = stashed::<Links>(c, "relink").await?;
    let Some((row, links)) = found.into_iter().find(|(_, l)| l.voucher == me) else {
        return Ok(());
    };
    sqlx::query("DELETE FROM temp.tx_touch WHERE rowid = ?1")
        .bind(row)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    let (mut kept, mut lost) = (Vec::new(), Vec::new());
    for o in &links.offsets {
        offset_again(c, v, entry, &links.entry, o, &mut kept, &mut lost).await?;
    }
    let no = entry_no(c, entry).await?;
    for g in &links.groups {
        group_again(c, no, g, &mut kept, &mut lost).await?;
    }
    for text in &lost {
        let note = Note {
            voucher: me.clone(),
            text: text.clone(),
        };
        stash(c, "link_note", &note).await?;
    }
    kept.extend(lost);
    audit::append(
        c,
        &actor.username,
        "voucher_links_kept",
        v.voucher_no.as_str(),
        &kept.join(" "),
    )
    .await?;
    Ok(())
}

#[allow(dead_code)]
pub(crate) async fn released_links(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<Vec<String>, AppError> {
    let me = id.to_string();
    Ok(stashed::<Note>(c, "link_note")
        .await?
        .into_iter()
        .filter(|(_, n)| n.voucher == me)
        .map(|(_, n)| n.text)
        .collect())
}

async fn other_no(c: &mut SqliteConnection, doc_ref: &str) -> Result<String, AppError> {
    let no: Option<String> = if let Some(id) = doc_ref.strip_prefix("i:") {
        sqlx::query_scalar("SELECT 'hóa đơn ' || invoice_no FROM opening_invoice WHERE id = ?1")
            .bind(id.parse::<i64>().unwrap_or(0))
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
    } else {
        let hex = doc_ref.split(':').nth(1).unwrap_or_default();
        sqlx::query_scalar(
            "SELECT COALESCE(v.voucher_no, e.voucher_no, 'số dư đầu kỳ') FROM ledger_entry e \
             LEFT JOIN voucher v ON v.id = e.voucher_id WHERE e.id = ?1",
        )
        .bind(hex::decode(hex).unwrap_or_default())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
    };
    Ok(no.unwrap_or_else(|| "chứng từ khác".into()))
}

async fn why(
    c: &mut SqliteConnection,
    entry: LedgerEntryId,
    o: &Offset,
    side: &str,
) -> Result<String, AppError> {
    let same: Option<String> = sqlx::query_scalar(
        "SELECT o.code FROM ledger_line l JOIN account a ON a.id = l.account_id JOIN accounting_object o ON o.id = l.object_id \
         WHERE l.entry_id = ?1 AND a.code = ?2 AND l.side = ?3 ORDER BY (o.code = ?4) DESC LIMIT 1",
    )
    .bind(entry.blob())
    .bind(&o.account)
    .bind(side)
    .bind(&o.object)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let who = if o.account.starts_with("131") {
        "khách hàng"
    } else if o.account.starts_with("331") {
        "nhà cung cấp"
    } else {
        "đối tượng"
    };
    Ok(match same {
        Some(code) if code == o.object => "số tiền đã giảm".into(),
        Some(_) => format!("{who} đã đổi"),
        None => format!("chứng từ không còn ghi TK {}", o.account),
    })
}

async fn offset_again(
    c: &mut SqliteConnection,
    v: &Voucher,
    entry: LedgerEntryId,
    old: &str,
    o: &Offset,
    kept: &mut Vec<String>,
    lost: &mut Vec<String>,
) -> Result<(), AppError> {
    let mine = |r: &str| {
        r.strip_prefix("e:")
            .and_then(|r| r.strip_prefix(old))
            .and_then(|r| r.strip_prefix(':'))
            .map(str::to_owned)
    };
    let (raise, settle) = (mine(&o.raise_ref), mine(&o.settle_ref));
    let new_ref = |side: &str| format!("e:{}:{side}", hex_of(entry));
    let mut amount = o.amount;
    let mut original = o.original;
    let mut own_side = String::new();
    for side in [&raise, &settle].into_iter().flatten() {
        let column = if o.original.is_some() {
            "fc_original"
        } else {
            "amount"
        };
        let query = crate::sqlsafe::sql(&[
            "SELECT COALESCE((SELECT SUM(l.",
            column,
            ") FROM ledger_line l JOIN account a ON a.id = l.account_id \
             JOIN accounting_object o ON o.id = l.object_id WHERE l.entry_id = ?1 AND a.code = ?2 AND o.code = ?3 AND l.side = ?4), 0) \
             - COALESCE((SELECT SUM(d.",
            column,
            ") FROM debt_offset d WHERE d.account = ?2 AND d.object_code = ?3 \
             AND (d.raise_ref = ?5 OR d.settle_ref = ?5)), 0)",
        ]);
        let room: i64 = sqlx::query_scalar(query)
            .bind(entry.blob())
            .bind(&o.account)
            .bind(&o.object)
            .bind(side)
            .bind(new_ref(side))
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        match (original, o.original) {
            (Some(now), Some(before)) if room < now && before > 0 => {
                let fc = room.max(0);
                original = Some(fc);
                amount = i64::try_from(i128::from(o.amount) * i128::from(fc) / i128::from(before))
                    .unwrap_or(0);
            }
            (Some(_), _) => {}
            _ => amount = amount.min(room),
        }
        own_side.clone_from(side);
    }
    let with = other_no(
        c,
        if raise.is_some() {
            &o.settle_ref
        } else {
            &o.raise_ref
        },
    )
    .await?;
    if amount <= 0 {
        let why = why(c, entry, o, &own_side).await?;
        lost.push(format!(
            "Đã gỡ 1 đối trừ công nợ {} đồng với {with} vì {why}.",
            vnd(o.amount)
        ));
        return Ok(());
    }
    let refer =
        |own: &Option<String>, r: &str| own.as_deref().map_or_else(|| r.to_owned(), new_ref);
    sqlx::query(
        "INSERT INTO debt_offset (account, object_code, raise_ref, settle_ref, amount, offset_date, created_by, created_at, fc_original) \
         VALUES (?1,?2,?3,?4,?5,MAX(?6, ?7),?8,?9,?10)",
    )
    .bind(&o.account)
    .bind(&o.object)
    .bind(refer(&raise, &o.raise_ref))
    .bind(refer(&settle, &o.settle_ref))
    .bind(amount)
    .bind(&o.date)
    .bind(d2s(v.posting_date))
    .bind(&o.by)
    .bind(&o.at)
    .bind(original)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    if amount == o.amount {
        kept.push(format!(
            "Giữ đối trừ công nợ {} đồng với {with}.",
            vnd(amount)
        ));
    } else {
        lost.push(format!(
            "Đối trừ công nợ với {with} giảm từ {} xuống {} đồng theo số tiền mới.",
            vnd(o.amount),
            vnd(amount)
        ));
    }
    Ok(())
}

async fn group_again(
    c: &mut SqliteConnection,
    entry_no: i64,
    g: &Group,
    kept: &mut Vec<String>,
    lost: &mut Vec<String>,
) -> Result<(), AppError> {
    let taken: Vec<i64> =
        sqlx::query_scalar("SELECT line_no FROM bank_match_book WHERE entry_no = ?1")
            .bind(entry_no)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let mut free: Vec<(i64, OwnLine)> = own_lines(c, entry_no)
        .await?
        .into_iter()
        .filter(|(n, _)| !taken.contains(n))
        .collect();
    let mut book = g.others.clone();
    let mut same = true;
    for l in &g.own {
        match free.iter().position(|(_, x)| x == l) {
            Some(i) => book.push((entry_no, free.remove(i).0)),
            None => same = false,
        }
    }
    let n = g.stmts.len();
    if !same {
        lost.push(format!(
            "Đã gỡ khớp {n} dòng sao kê TK {} vì dòng tiền của chứng từ đã đổi.",
            g.account
        ));
        return Ok(());
    }
    let id =
        sqlx::query("INSERT INTO bank_match (account, matched_by, matched_at) VALUES (?1,?2,?3)")
            .bind(&g.account)
            .bind(&g.by)
            .bind(&g.at)
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
    for (no, line) in book {
        sqlx::query("INSERT INTO bank_match_book (entry_no, line_no, match_id) VALUES (?1,?2,?3)")
            .bind(no)
            .bind(line)
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    for s in &g.stmts {
        sqlx::query("UPDATE bank_stmt SET match_id = ?1 WHERE id = ?2")
            .bind(id)
            .bind(s)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    kept.push(format!("Giữ khớp {n} dòng sao kê TK {}.", g.account));
    Ok(())
}
