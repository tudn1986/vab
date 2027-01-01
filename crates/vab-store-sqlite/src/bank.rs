use crate::assets::account_ok;
use crate::codec::*;
use crate::ledger_read::payroll::{MEMO, PayEntries};
use crate::stock::bad;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use sqlx::sqlite::SqliteRow;
use std::collections::{BTreeMap, BTreeSet};
use time::Date;
use vab_app::AppError;
use vab_app::bank::*;
use vab_domain::ObjectId;
use vab_domain::permission::{Action, Actor, Function};

mod rules;
mod voucher;

struct StmtCurrency {
    code: String,
    minor: u8,
}

async fn stmt_currency(c: &mut SqliteConnection, code: &str) -> Result<StmtCurrency, AppError> {
    let code = code.trim().to_uppercase();
    let row: Option<(String, i64, i64, i64)> = sqlx::query_as(
        "SELECT s.functional_currency, s.foreign_enabled, k.minor_units, k.active FROM accounting_settings s \
         JOIN currency k ON k.code = CASE ?1 WHEN '' THEN s.functional_currency ELSE ?1 END WHERE s.id = 1",
    )
    .bind(&code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((functional, foreign, minor, active)) = row else {
        return Err(bad(format!("Không có loại tiền {code} trong danh mục.")));
    };
    let minor = u8::try_from(minor).map_err(AppError::internal)?;
    if code.is_empty() || code == functional {
        return Ok(StmtCurrency {
            code: String::new(),
            minor,
        });
    }
    if foreign == 0 || active == 0 {
        return Err(bad(format!(
            "Loại tiền {code} đang ngừng theo dõi hoặc dữ liệu chưa bật ngoại tệ."
        )));
    }
    Ok(StmtCurrency { code, minor })
}

async fn check_account(
    c: &mut SqliteConnection,
    account: &str,
    cur: &StmtCurrency,
) -> Result<(), AppError> {
    account_ok(c, account, "ngân hàng", &["asset"]).await?;
    if cur.code.is_empty() {
        return Ok(());
    }
    let fx: i64 = sqlx::query_scalar("SELECT track_fx FROM account WHERE code = ?1")
        .bind(account)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    if fx == 0 {
        return Err(bad(format!(
            "TK {account} không theo dõi ngoại tệ: bật Theo dõi ngoại tệ ở hệ thống tài khoản trước khi nhập sao kê {}.",
            cur.code
        )));
    }
    Ok(())
}

const BOOK_HEAD: &str = "SELECT e.entry_no AS entry_no, l.line_no AS line_no, e.posting_date AS d, \
    COALESCE((SELECT vv.voucher_no FROM voucher vv WHERE vv.id = e.voucher_id), e.voucher_no) AS voucher_no, l.memo AS memo, \
    k.match_id AS match_id, (SELECT MIN(b.id) FROM bank_stmt b WHERE b.match_id = k.match_id) AS stmt_id, ";
const VALUE: &str = "CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END";
const ORIGINAL: &str =
    "CASE l.side WHEN 'D' THEN COALESCE(l.fc_original, 0) ELSE -COALESCE(l.fc_original, 0) END";
const BOOK_FROM: &str = " AS amt FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
    LEFT JOIN bank_match_book k ON k.entry_no = e.entry_no AND k.line_no = l.line_no \
    WHERE a.code = ?1 AND e.voided = 0 AND e.kind <> 'opening' AND e.posting_date BETWEEN ?2 AND ?3";
const BOOK_FC: &str = " AND l.fc_currency = ?4 AND COALESCE(l.fc_original, 0) <> 0";
const BOOK_ORDER: &str = " ORDER BY e.posting_date, e.entry_no, l.line_no";

fn book_row(r: &SqliteRow) -> Result<BankBookLine, AppError> {
    Ok(BankBookLine {
        entry_no: col(r, "entry_no")?,
        line_no: col(r, "line_no")?,
        date: col(r, "d")?,
        voucher_no: col(r, "voucher_no")?,
        memo: col(r, "memo")?,
        amount: col(r, "amt")?,
        stmt_id: col(r, "stmt_id")?,
        match_id: col(r, "match_id")?,
    })
}

async fn book_lines(
    c: &mut SqliteConnection,
    account: &str,
    cur: &StmtCurrency,
    from: Date,
    to: Date,
) -> Result<Vec<BankBookLine>, AppError> {
    let sql = if cur.code.is_empty() {
        crate::sqlsafe::sql(&[BOOK_HEAD, VALUE, BOOK_FROM, BOOK_ORDER])
    } else {
        crate::sqlsafe::sql(&[BOOK_HEAD, ORIGINAL, BOOK_FROM, BOOK_FC, BOOK_ORDER])
    };
    let mut q = sqlx::query(sql)
        .bind(account.to_owned())
        .bind(d2s(from))
        .bind(d2s(to));
    if !cur.code.is_empty() {
        q = q.bind(cur.code.clone());
    }
    q.fetch_all(&mut *c)
        .await
        .map_err(db)?
        .iter()
        .map(book_row)
        .collect()
}

fn days_between(a: &str, b: &str) -> i64 {
    match (s2d(a), s2d(b)) {
        (Ok(x), Ok(y)) => (x - y).whole_days().abs(),
        _ => i64::MAX,
    }
}

struct Stmt {
    id: i64,
    account: String,
    currency: String,
    date: String,
    description: String,
    reference: String,
    amount: i64,
    match_id: Option<i64>,
}

const STMT: &str = "SELECT id, account, currency, stmt_date, description, reference, amount, match_id FROM bank_stmt";

fn stmt_row(r: &SqliteRow) -> Result<Stmt, AppError> {
    Ok(Stmt {
        id: col(r, "id")?,
        account: col(r, "account")?,
        currency: col(r, "currency")?,
        date: col(r, "stmt_date")?,
        description: col(r, "description")?,
        reference: col(r, "reference")?,
        amount: col(r, "amount")?,
        match_id: col(r, "match_id")?,
    })
}

async fn open_stmts(c: &mut SqliteConnection, ids: &[i64]) -> Result<Vec<Stmt>, AppError> {
    if ids.is_empty() {
        return Err(bad("Chọn ít nhất một dòng sao kê."));
    }
    let mut out: Vec<Stmt> = Vec::with_capacity(ids.len());
    for id in ids {
        if out.iter().any(|s| s.id == *id) {
            continue;
        }
        let r = sqlx::query(crate::sqlsafe::sql(&[STMT, " WHERE id = ?1"]))
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .ok_or_else(|| AppError::not_found("dòng sao kê"))?;
        let s = stmt_row(&r)?;
        if s.match_id.is_some() {
            return Err(AppError::conflict(
                "bank_already_matched",
                "Dòng sao kê này đã khớp; hãy bỏ khớp trước.",
            ));
        }
        if let Some(f) = out.first()
            && (f.account != s.account || f.currency != s.currency)
        {
            return Err(bad(
                "Các dòng sao kê phải cùng một tài khoản ngân hàng và một loại tiền.",
            ));
        }
        out.push(s);
    }
    Ok(out)
}

async fn write_match(
    c: &mut SqliteConnection,
    actor: &Actor,
    account: &str,
    stmts: &[i64],
    book: &[BankBookRef],
) -> Result<i64, AppError> {
    let id =
        sqlx::query("INSERT INTO bank_match (account, matched_by, matched_at) VALUES (?1,?2,?3)")
            .bind(account)
            .bind(&actor.username)
            .bind(t2s(now()))
            .execute(&mut *c)
            .await
            .map_err(db)?
            .last_insert_rowid();
    for b in book {
        sqlx::query("INSERT INTO bank_match_book (entry_no, line_no, match_id) VALUES (?1,?2,?3)")
            .bind(b.entry_no)
            .bind(b.line_no)
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    for s in stmts {
        sqlx::query("UPDATE bank_stmt SET match_id = ?1 WHERE id = ?2")
            .bind(id)
            .bind(s)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(id)
}

async fn drop_match(c: &mut SqliteConnection, id: i64) -> Result<u64, AppError> {
    let n = sqlx::query("UPDATE bank_stmt SET match_id = NULL WHERE match_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?
        .rows_affected();
    sqlx::query("DELETE FROM bank_match_book WHERE match_id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    sqlx::query("DELETE FROM bank_match WHERE id = ?1")
        .bind(id)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(n)
}

pub(crate) async fn release_entry(
    c: &mut SqliteConnection,
    entry_no: i64,
) -> Result<u64, AppError> {
    let groups: Vec<i64> =
        sqlx::query_scalar("SELECT DISTINCT match_id FROM bank_match_book WHERE entry_no = ?1")
            .bind(entry_no)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let mut n = 0;
    for g in groups {
        n += drop_match(c, g).await?;
    }
    Ok(n)
}

pub(crate) async fn matched_count(
    c: &mut SqliteConnection,
    entry_no: i64,
) -> Result<i64, AppError> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM bank_stmt WHERE match_id IN (SELECT match_id FROM bank_match_book WHERE entry_no = ?1)",
    )
    .bind(entry_no)
    .fetch_one(&mut *c)
    .await
    .map_err(db)
}

async fn match_group(
    c: &mut SqliteConnection,
    actor: &Actor,
    stmt_ids: &[i64],
    book: &[BankBookRef],
) -> Result<(), AppError> {
    let stmts = open_stmts(c, stmt_ids).await?;
    let book: BTreeSet<BankBookRef> = book.iter().copied().collect();
    if book.is_empty() {
        return Err(bad("Chọn ít nhất một dòng sổ."));
    }
    let (account, currency) = (stmts[0].account.clone(), stmts[0].currency.clone());
    let mut total = 0i64;
    for b in &book {
        let sql = if currency.is_empty() {
            crate::sqlsafe::sql(&["SELECT ", VALUE, BOOK_ONE])
        } else {
            crate::sqlsafe::sql(&["SELECT ", ORIGINAL, BOOK_ONE, " AND l.fc_currency = ?4"])
        };
        let mut q = sqlx::query_as::<_, (i64, Option<i64>)>(sql)
            .bind(b.entry_no)
            .bind(b.line_no)
            .bind(account.clone());
        if !currency.is_empty() {
            q = q.bind(currency.clone());
        }
        let Some((amount, taken)) = q.fetch_optional(&mut *c).await.map_err(db)? else {
            return Err(AppError::not_found("dòng sổ cái của tài khoản này"));
        };
        if taken.is_some() {
            return Err(AppError::conflict(
                "bank_book_matched",
                "Dòng sổ này đã khớp với một dòng sao kê khác.",
            ));
        }
        total += amount;
    }
    let want: i64 = stmts.iter().map(|s| s.amount).sum();
    if total != want {
        return Err(AppError::conflict(
            "bank_amount_mismatch",
            format!(
                "Tổng các dòng sổ khác tổng các dòng sao kê (lệch {}); chỉ khớp được khi hai bên bằng nhau.",
                total - want
            ),
        ));
    }
    let ids: Vec<i64> = stmts.iter().map(|s| s.id).collect();
    let book: Vec<BankBookRef> = book.into_iter().collect();
    write_match(c, actor, &account, &ids, &book).await?;
    audit::append(
        c,
        &actor.username,
        "bank_match",
        &account,
        &format!(
            "{} ↔ {}",
            ids.iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            book.iter()
                .map(|b| format!("bút toán {} dòng {}", b.entry_no, b.line_no))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )
    .await?;
    Ok(())
}

const BOOK_ONE: &str = ", (SELECT k.match_id FROM bank_match_book k WHERE k.entry_no = e.entry_no AND k.line_no = l.line_no) \
    FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
    WHERE e.entry_no = ?1 AND l.line_no = ?2 AND a.code = ?3 AND e.voided = 0";

async fn matched_before(
    c: &mut SqliteConnection,
    account: &str,
    first: &str,
) -> Result<BTreeSet<i64>, AppError> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT k.match_id FROM bank_match_book k JOIN bank_match m ON m.id = k.match_id \
         JOIN ledger_entry e ON e.entry_no = k.entry_no WHERE m.account = ?1 AND e.posting_date < ?2",
    )
    .bind(account)
    .bind(first)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(ids.into_iter().collect())
}

impl Db {
    pub async fn currency_minor(&self, code: &str) -> Result<Option<u8>, AppError> {
        let mut r = self.read().await?;
        let n: Option<i64> = sqlx::query_scalar("SELECT minor_units FROM currency WHERE code = ?1")
            .bind(code)
            .fetch_optional(&mut *r)
            .await
            .map_err(db)?;
        n.map(|n| u8::try_from(n).map_err(AppError::internal))
            .transpose()
    }

    pub(crate) async fn bank_import(
        &self,
        actor: &Actor,
        input: &BankImportInput,
    ) -> Result<BankImportResult, AppError> {
        if input.lines.is_empty() {
            return Err(bad("Sao kê không có dòng nào."));
        }
        if input.lines.iter().any(|l| l.amount == 0) {
            return Err(bad("Số tiền của dòng sao kê không được bằng 0."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let cur = stmt_currency(c, &input.currency).await?;
            check_account(c, &input.account, &cur).await?;
            let (mut imported, mut skipped) = (0usize, 0usize);
            for l in &input.lines {
                let same: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM bank_stmt WHERE account = ?1 AND stmt_date = ?2 AND amount = ?3 \
                     AND reference = ?4 AND description = ?5 AND currency = ?6",
                )
                .bind(&input.account)
                .bind(d2s(l.date))
                .bind(l.amount)
                .bind(l.reference.trim())
                .bind(l.description.trim())
                .bind(&cur.code)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
                if same > 0 {
                    skipped += 1;
                    continue;
                }
                sqlx::query(
                    "INSERT INTO bank_stmt (account, stmt_date, description, reference, amount, currency, created_by, created_at) \
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                )
                .bind(&input.account)
                .bind(d2s(l.date))
                .bind(l.description.trim())
                .bind(l.reference.trim())
                .bind(l.amount)
                .bind(&cur.code)
                .bind(&actor.username)
                .bind(t2s(now()))
                .execute(&mut *c)
                .await
                .map_err(db)?;
                imported += 1;
            }
            audit::append(
                c,
                &actor.username,
                "bank_statement_imported",
                &input.account,
                &format!("{imported} dòng, bỏ qua {skipped}"),
            )
            .await?;
            Ok::<BankImportResult, AppError>(BankImportResult { imported, skipped })
        })
    }

    pub(crate) async fn bank_view(
        &self,
        actor: &Actor,
        account: &str,
        currency: &str,
        from: Date,
        to: Date,
    ) -> Result<BankRecView, AppError> {
        crate::partners::pay_guard(actor, account)?;
        let mut c = self.read().await?;
        let c = &mut *c;
        let cur = stmt_currency(c, currency).await?;
        let rules = rules::rules(c).await?;
        let rows = sqlx::query(crate::sqlsafe::sql(&[
            STMT,
            " WHERE account = ?1 AND currency = ?4 AND stmt_date BETWEEN ?2 AND ?3 ORDER BY stmt_date, id",
        ]))
        .bind(account)
        .bind(d2s(from))
        .bind(d2s(to))
        .bind(&cur.code)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let books: Vec<(i64, i64, i64, Option<String>)> = sqlx::query_as(
            "SELECT k.match_id, k.entry_no, k.line_no, COALESCE(vv.voucher_no, e.voucher_no) FROM bank_match_book k \
             JOIN bank_match m ON m.id = k.match_id JOIN ledger_entry e ON e.entry_no = k.entry_no \
             LEFT JOIN voucher vv ON vv.id = e.voucher_id WHERE m.account = ?1 ORDER BY k.match_id, k.entry_no, k.line_no",
        )
        .bind(account)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut groups: BTreeMap<i64, (i64, i64, Vec<String>)> = BTreeMap::new();
        for (g, entry, line, no) in books {
            let e = groups.entry(g).or_insert_with(|| (entry, line, Vec::new()));
            if let Some(no) = no
                && !e.2.contains(&no)
            {
                e.2.push(no);
            }
        }
        let mut statement = Vec::with_capacity(rows.len());
        for r in &rows {
            let s = stmt_row(r)?;
            let g = s.match_id.and_then(|m| groups.get(&m));
            statement.push(BankStmtView {
                suggestion: if s.match_id.is_none() {
                    rules::suggest(&rules, &s)
                } else {
                    None
                },
                id: s.id,
                date: s.date,
                description: s.description,
                reference: s.reference,
                amount: s.amount,
                entry_no: g.map(|x| x.0),
                line_no: g.map(|x| x.1),
                voucher_no: g.filter(|x| !x.2.is_empty()).map(|x| x.2.join(", ")),
                match_id: s.match_id,
            });
        }
        let mut book = book_lines(c, account, &cur, from, to).await?;
        if !actor.has(Function::Payroll, Action::USE) {
            let pay = PayEntries::read(c).await?;
            for l in book.iter_mut().filter(|l| pay.touches(l.entry_no)) {
                MEMO.clone_into(&mut l.memo);
            }
        }
        let sql = crate::sqlsafe::sql(&[
            "SELECT COALESCE(SUM(",
            if cur.code.is_empty() { VALUE } else { ORIGINAL },
            "), 0) FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE a.code = ?1 AND e.voided = 0 AND e.posting_date <= ?2 AND (?3 = '' OR l.fc_currency = ?3)",
        ]);
        let book_balance: i64 = sqlx::query_scalar(sql)
            .bind(account)
            .bind(d2s(to))
            .bind(&cur.code)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
        let first: Option<String> = sqlx::query_scalar(
            "SELECT MIN(stmt_date) FROM bank_stmt WHERE account = ?1 AND currency = ?2",
        )
        .bind(account)
        .bind(&cur.code)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        let mut expected_balance = book_balance;
        if let Some(first) = first {
            let end = d2s(to);
            let stmts: Vec<(String, i64, Option<i64>)> = sqlx::query_as(
                "SELECT stmt_date, amount, match_id FROM bank_stmt WHERE account = ?1 AND currency = ?2",
            )
            .bind(account)
            .bind(&cur.code)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let all = book_lines(c, account, &cur, s2d(&first)?, Date::MAX).await?;
            let stmt_in: BTreeSet<i64> = stmts
                .iter()
                .filter(|s| s.0 <= end)
                .filter_map(|s| s.2)
                .collect();
            let book_in: BTreeSet<i64> = all
                .iter()
                .filter(|b| b.date <= end)
                .filter_map(|b| b.match_id)
                .collect();
            let book_out: i64 = all
                .iter()
                .filter(|b| b.date <= end && b.match_id.is_none_or(|m| !stmt_in.contains(&m)))
                .map(|b| b.amount)
                .sum();
            let early = matched_before(c, account, &first).await?;
            let stmt_out: i64 = stmts
                .iter()
                .filter(|s| {
                    s.0 <= end
                        && s.2
                            .is_none_or(|m| !book_in.contains(&m) && !early.contains(&m))
                })
                .map(|s| s.1)
                .sum();
            expected_balance = book_balance - book_out + stmt_out;
        }
        let stmt_balance: Option<BankStmtBalance> = sqlx::query_as::<_, (String, i64, String, String)>(
            "SELECT as_of, balance, updated_by, updated_at FROM bank_stmt_balance WHERE account = ?1 AND currency = ?2 AND as_of = ?3",
        )
        .bind(account)
        .bind(&cur.code)
        .bind(d2s(to))
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .map(|(as_of, balance, updated_by, updated_at)| BankStmtBalance { as_of, balance, updated_by, updated_at });
        Ok(BankRecView {
            expected_balance,
            balance_difference: stmt_balance.as_ref().map(|s| s.balance - expected_balance),
            stmt_balance,
            account: account.to_owned(),
            currency: cur.code,
            minor_units: cur.minor,
            from: d2s(from),
            to: d2s(to),
            stmt_unmatched: statement
                .iter()
                .filter(|s| s.match_id.is_none())
                .map(|s| s.amount)
                .sum(),
            book_unmatched: book
                .iter()
                .filter(|b| b.match_id.is_none())
                .map(|b| b.amount)
                .sum(),
            statement,
            book,
            book_balance,
        })
    }

    pub(crate) async fn bank_set_balance(
        &self,
        actor: &Actor,
        input: &BankStmtBalanceInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let cur = stmt_currency(c, &input.currency).await?;
            let day = d2s(input.as_of);
            let n: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM account WHERE code = ?1 AND substr(code, 1, 3) = '112'",
            )
            .bind(&input.account)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if n == 0 {
                return Err(bad(format!(
                    "TK {} không phải tài khoản tiền gửi ngân hàng (112).",
                    input.account
                )));
            }
            match input.balance {
                Some(b) => {
                    sqlx::query(
                        "INSERT INTO bank_stmt_balance (account, currency, as_of, balance, updated_by, updated_at) VALUES (?1,?2,?3,?4,?5,?6) \
                         ON CONFLICT (account, currency, as_of) DO UPDATE SET balance = excluded.balance, updated_by = excluded.updated_by, \
                         updated_at = excluded.updated_at",
                    )
                    .bind(&input.account)
                    .bind(&cur.code)
                    .bind(&day)
                    .bind(b)
                    .bind(&actor.username)
                    .bind(t2s(now()))
                    .execute(&mut *c)
                    .await
                    .map_err(db)?;
                }
                None => {
                    sqlx::query("DELETE FROM bank_stmt_balance WHERE account = ?1 AND currency = ?2 AND as_of = ?3")
                        .bind(&input.account)
                        .bind(&cur.code)
                        .bind(&day)
                        .execute(&mut *c)
                        .await
                        .map_err(db)?;
                }
            }
            let what = input
                .balance
                .map_or_else(|| "xóa".to_owned(), |b| b.to_string());
            audit::append(
                c,
                &actor.username,
                "bank_stmt_balance",
                &input.account,
                &format!("{day} {} {what}", cur.code),
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn bank_auto_match(
        &self,
        actor: &Actor,
        input: &BankAutoInput,
    ) -> Result<usize, AppError> {
        let days = i64::from(input.days.unwrap_or(3));
        in_tx!(self, |tx| {
            let c = tx.c();
            let cur = stmt_currency(c, &input.currency).await?;
            let stmts: Vec<(i64, String, i64)> = sqlx::query_as(
                "SELECT id, stmt_date, amount FROM bank_stmt WHERE account = ?1 AND match_id IS NULL AND currency = ?4 \
                 AND stmt_date BETWEEN ?2 AND ?3 ORDER BY stmt_date, id",
            )
            .bind(&input.account)
            .bind(d2s(input.from))
            .bind(d2s(input.to))
            .bind(&cur.code)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
            let pad = time::Duration::days(days);
            let mut book: Vec<BankBookLine> = book_lines(
                c,
                &input.account,
                &cur,
                input.from.saturating_sub(pad),
                input.to.saturating_add(pad),
            )
            .await?
            .into_iter()
            .filter(|b| b.match_id.is_none())
            .collect();
            let mut matched = 0usize;
            for (id, date, amount) in stmts {
                let one = book
                    .iter()
                    .filter(|b| b.amount == amount && days_between(&b.date, &date) <= days)
                    .min_by_key(|b| (days_between(&b.date, &date), b.entry_no, b.line_no))
                    .map(|b| (b.entry_no, Some(b.line_no)));
                let pick = one.or_else(|| {
                    let mut by_entry: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
                    for b in book.iter().filter(|b| days_between(&b.date, &date) <= days) {
                        let e = by_entry
                            .entry(b.entry_no)
                            .or_insert((days_between(&b.date, &date), 0));
                        e.1 += b.amount;
                    }
                    by_entry
                        .into_iter()
                        .filter(|(_, (_, sum))| *sum == amount)
                        .min_by_key(|(entry, (d, _))| (*d, *entry))
                        .map(|(entry, _)| (entry, None))
                });
                let Some((entry, line)) = pick else { continue };
                let (take, rest): (Vec<_>, Vec<_>) = book
                    .into_iter()
                    .partition(|b| b.entry_no == entry && line.is_none_or(|l| l == b.line_no));
                book = rest;
                let refs: Vec<BankBookRef> = take
                    .iter()
                    .map(|b| BankBookRef {
                        entry_no: b.entry_no,
                        line_no: b.line_no,
                    })
                    .collect();
                write_match(c, actor, &input.account, &[id], &refs).await?;
                matched += 1;
            }
            audit::append(
                c,
                &actor.username,
                "bank_auto_match",
                &input.account,
                &format!("{matched} dòng"),
            )
            .await?;
            Ok::<usize, AppError>(matched)
        })
    }

    pub(crate) async fn bank_match(
        &self,
        actor: &Actor,
        input: &BankMatchInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let b = BankBookRef {
                entry_no: input.entry_no,
                line_no: input.line_no,
            };
            match_group(c, actor, &[input.stmt_id], &[b]).await
        })
    }

    pub(crate) async fn bank_match_group(
        &self,
        actor: &Actor,
        input: &BankGroupInput,
    ) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            match_group(c, actor, &input.stmt_ids, &input.book).await
        })
    }

    pub(crate) async fn bank_unmatch(&self, actor: &Actor, stmt_id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let g: Option<i64> = sqlx::query_scalar(
                "SELECT match_id FROM bank_stmt WHERE id = ?1 AND match_id IS NOT NULL",
            )
            .bind(stmt_id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let Some(g) = g else {
                return Err(AppError::not_found("dòng sao kê đã khớp"));
            };
            drop_match(c, g).await?;
            audit::append(c, &actor.username, "bank_unmatch", &stmt_id.to_string(), "").await?;
            Ok::<(), AppError>(())
        })
    }

    pub(crate) async fn bank_delete(&self, actor: &Actor, stmt_id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let n = sqlx::query("DELETE FROM bank_stmt WHERE id = ?1 AND match_id IS NULL")
                .bind(stmt_id)
                .execute(&mut *c)
                .await
                .map_err(db)?
                .rows_affected();
            if n == 0 {
                return Err(AppError::conflict(
                    "bank_delete_refused",
                    "Không có dòng sao kê chưa khớp này để xóa (dòng đã khớp phải bỏ khớp trước).",
                ));
            }
            audit::append(
                c,
                &actor.username,
                "bank_stmt_deleted",
                &stmt_id.to_string(),
                "",
            )
            .await?;
            Ok::<(), AppError>(())
        })
    }
}

vab_app::bank_ops!(impl_port);

impl Db {
    pub fn bank(&self) -> vab_app::service::BankService<'_, Db> {
        vab_app::service::BankService::new(self)
    }
}
