use super::*;
use serde::{Deserialize, Serialize};

pub(crate) const MISSING: &str = "account_missing";
const CLASS: &str = "account_class";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Debit,
    Credit,
}

pub(super) fn mode_now(kind: &str, stored: String) -> String {
    if kind == MISSING && stored != "block" {
        "ask".into()
    } else {
        stored
    }
}

async fn rule(c: &mut SqliteConnection, kind: &str) -> Result<(i64, String), AppError> {
    let (id, mode): (i64, String) =
        sqlx::query_as("SELECT id, mode FROM account_pair_rule WHERE kind = ?1 AND doc_type = '' ORDER BY builtin DESC, id LIMIT 1")
            .bind(kind)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?
            .unwrap_or((0, "warn".into()));
    Ok((id, mode_now(kind, mode)))
}

fn remind(
    (rule_id, mode): (i64, String),
    kind: &str,
    line: usize,
    field: &str,
    side: Side,
    account: &str,
    message: &str,
) {
    let (debit, credit) = if side == Side::Debit {
        (account, "")
    } else {
        ("", account)
    };
    note(PairFinding {
        rule_id,
        kind: kind.to_owned(),
        mode,
        message: at(line, message),
        voucher_id: String::new(),
        voucher_no: String::new(),
        date: String::new(),
        doc_type: String::new(),
        item: String::new(),
        debit: debit.to_owned(),
        credit: credit.to_owned(),
        amount: 0,
        memo: String::new(),
        line: i64::try_from(line).unwrap_or(0),
        field: field.to_owned(),
    });
}

fn at(line: usize, message: &str) -> String {
    if line == 0 {
        message.to_owned()
    } else {
        format!("Dòng {line}: {message}")
    }
}

pub(crate) async fn class(
    c: &mut SqliteConnection,
    line: usize,
    field: &str,
    side: Side,
    account: &str,
    message: impl Into<String>,
) -> Result<(), AppError> {
    let (rule_id, mode) = rule(c, CLASS).await?;
    let message = message.into();
    if mode == "block" && !previewing() {
        return Err(AppError::bad_request("invalid_input", at(line, &message)));
    }
    if mode != "allow" {
        remind((rule_id, mode), CLASS, line, field, side, account, &message);
    }
    Ok(())
}

pub(crate) async fn class_blocks(c: &mut SqliteConnection) -> Result<bool, AppError> {
    Ok(rule(c, CLASS).await?.1 == "block" && !previewing())
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Gap {
    line: usize,
    field: String,
    side: String,
    what: String,
    account: String,
    account_name: String,
}

const GAP: &str = "gap";
const GAP_OK: &str = "gap_ok";
const GAP_DONE: &str = "gap_done";
const NO_CONFIRM: &str = "no_confirm";

pub(crate) async fn missing(
    c: &mut SqliteConnection,
    line: usize,
    field: &str,
    side: Side,
    other: Option<&str>,
    what: &str,
) -> Result<String, AppError> {
    let mut code = pending(c, side).await?;
    if other == Some(code.as_str()) {
        code = pending(
            c,
            if side == Side::Debit {
                Side::Credit
            } else {
                Side::Debit
            },
        )
        .await?;
    }
    let name: Option<String> = sqlx::query_scalar(
        "SELECT name FROM account a WHERE code = ?1 AND active = 1 AND NOT EXISTS (SELECT 1 FROM account ch WHERE ch.parent_id = a.id AND ch.active = 1)",
    )
    .bind(&code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(name) = name else {
        return Err(bad(at(
            line,
            &format!(
                "chưa chọn {what}, và chưa có TK chờ xử lý để ghi tạm. Chọn tài khoản, hoặc khai TK chờ xử lý ở Danh mục, Tài khoản ngầm định."
            ),
        )));
    };
    if previewing() {
        let (rule_id, mode) = rule(c, MISSING).await?;
        let (mode, then) = if mode == "block" {
            (mode, "Phải chọn tài khoản mới ghi được.".to_owned())
        } else {
            (
                "warn".to_owned(),
                format!(
                    "Bỏ trống thì khi ghi phải xác nhận để dòng tạm vào TK {code} ({name}), sau này sửa lại chứng từ để chuyển đi."
                ),
            )
        };
        let msg = format!("chưa chọn {what}. {then}");
        remind((rule_id, mode), MISSING, line, field, side, &code, &msg);
        return Ok(code);
    }
    let writing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM temp.sqlite_master WHERE type = 'table' AND name = 'tx_touch'",
    )
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    if writing == 0 {
        return Ok(code);
    }
    let gap = Gap {
        line,
        field: field.to_owned(),
        side: if side == Side::Debit {
            "debit"
        } else {
            "credit"
        }
        .to_owned(),
        what: what.to_owned(),
        account: code.clone(),
        account_name: name,
    };
    if !gaps(c, GAP).await?.contains(&gap) {
        sqlx::query("INSERT INTO temp.tx_touch (kind, voucher) VALUES (?1, ?2)")
            .bind(GAP)
            .bind(serde_json::to_vec(&gap).map_err(AppError::internal)?)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(code)
}

async fn gaps(c: &mut SqliteConnection, kind: &str) -> Result<Vec<Gap>, AppError> {
    let rows: Vec<Vec<u8>> =
        sqlx::query_scalar("SELECT voucher FROM temp.tx_touch WHERE kind = ?1 ORDER BY rowid")
            .bind(kind)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    rows.iter()
        .map(|b| serde_json::from_slice(b).map_err(AppError::internal))
        .collect()
}

async fn move_gaps(c: &mut SqliteConnection, from: &str, to: &str) -> Result<(), AppError> {
    sqlx::query("UPDATE temp.tx_touch SET kind = ?2 WHERE kind = ?1")
        .bind(from)
        .bind(to)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

pub(crate) async fn never_confirm(c: &mut SqliteConnection) -> Result<(), AppError> {
    sqlx::query("INSERT INTO temp.tx_touch (kind) VALUES (?1)")
        .bind(NO_CONFIRM)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

pub(crate) type Built = (String, String, i64);

pub(crate) async fn settle(c: &mut SqliteConnection, lines: &[Built]) -> Result<(), AppError> {
    if previewing() {
        return Ok(());
    }
    let open = gaps(c, GAP).await?;
    if open.is_empty() {
        return Ok(());
    }
    let can = may_confirm(c).await?;
    if can && crate::request_log::pending_confirmed() {
        return move_gaps(c, GAP, GAP_OK).await;
    }
    Err(refuse(&open, lines, can))
}

async fn may_confirm(c: &mut SqliteConnection) -> Result<bool, AppError> {
    let barred: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM temp.tx_touch WHERE kind = ?1")
        .bind(NO_CONFIRM)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    Ok(barred == 0 && rule(c, MISSING).await?.1 != "block")
}

pub(super) async fn leftover(c: &mut SqliteConnection) -> Result<(), AppError> {
    let mut open = gaps(c, GAP).await?;
    open.extend(gaps(c, GAP_OK).await?);
    if open.is_empty() {
        return Ok(());
    }
    let done = gaps(c, GAP_DONE).await?;
    open.retain(|g| !done.contains(g));
    if open.is_empty() {
        return Ok(());
    }
    Err(refuse(&open, &[], false))
}

fn amounts(open: &[Gap], lines: &[Built]) -> Vec<Option<i64>> {
    let on = |g: &Gap| -> Vec<i64> {
        lines
            .iter()
            .filter(|(d, k, _)| *(if g.side == "debit" { d } else { k }) == g.account)
            .map(|l| l.2)
            .collect()
    };
    let peers = |g: &Gap| {
        open.iter()
            .filter(|x| x.side == g.side && x.account == g.account)
            .count()
    };
    open.iter()
        .enumerate()
        .map(|(i, g)| {
            let (at, n) = (on(g), peers(g));
            if n == 1 && !at.is_empty() {
                return Some(at.iter().sum());
            }
            let before = open[..i]
                .iter()
                .filter(|x| x.side == g.side && x.account == g.account)
                .count();
            (at.len() == n).then(|| at.get(before).copied()).flatten()
        })
        .collect()
}

fn refuse(open: &[Gap], lines: &[Built], can: bool) -> AppError {
    let amounts = amounts(open, lines);
    let place = |g: &Gap| {
        if g.line == 0 {
            g.what.clone()
        } else {
            format!("dòng {} ({})", g.line, g.what)
        }
    };
    let message = if let [g] = open {
        let head = if g.line == 0 {
            format!("Chưa chọn {}.", g.what)
        } else {
            format!("Dòng {} chưa chọn {}.", g.line, g.what)
        };
        if can {
            let much = amounts[0]
                .map(|a| format!(" {}", vnd(a)))
                .unwrap_or_default();
            format!(
                "{head} Chọn tài khoản, hoặc xác nhận ghi tạm{much} vào TK {}.",
                g.account
            )
        } else {
            format!("{head} Chọn tài khoản rồi lưu lại.")
        }
    } else {
        let mut list = open
            .iter()
            .take(10)
            .map(place)
            .collect::<Vec<_>>()
            .join(", ");
        if open.len() > 10 {
            list.push('…');
        }
        let mut to: Vec<&str> = open.iter().map(|g| g.account.as_str()).collect();
        to.sort_unstable();
        to.dedup();
        let then = if can {
            format!(
                "Chọn tài khoản, hoặc xác nhận ghi tạm vào TK {}.",
                to.join(", ")
            )
        } else {
            "Chọn tài khoản rồi lưu lại.".into()
        };
        format!("Còn {} ô chưa chọn tài khoản: {list}. {then}", open.len())
    };
    let rows: Vec<serde_json::Value> = open
        .iter()
        .zip(&amounts)
        .map(|(g, amount)| {
            serde_json::json!({ "line": g.line, "field": g.field, "side": g.side, "what": g.what,
                "account": g.account, "account_name": g.account_name, "amount": amount })
        })
        .collect();
    AppError::new(vab_app::ErrorKind::Invariant, MISSING, message)
        .with_details(serde_json::json!({ "can_confirm": can, "lines": rows }))
}

pub(crate) async fn mark(
    c: &mut SqliteConnection,
    actor: &Actor,
    v: &vab_domain::Voucher,
) -> Result<(), AppError> {
    let mine = gaps(c, GAP_OK).await?;
    let old = flag_of(c, v.id).await?;
    if mine.is_empty() && old.is_none() {
        return Ok(());
    }
    let id = v.id.blob();
    let used: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT a.code FROM voucher_line l JOIN account a ON a.id IN (l.debit_account, l.credit_account) WHERE l.voucher_id = ?1",
    )
    .bind(&id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mine: Vec<Gap> = mine
        .into_iter()
        .filter(|g| used.contains(&g.account))
        .collect();
    let confirmed = !mine.is_empty();
    if !confirmed && old.is_none() {
        return Ok(());
    }
    let detail = if mine.is_empty() {
        let held = old.as_deref().unwrap_or_default();
        if held
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .any(|w| used.iter().any(|a| a == w))
        {
            return Ok(());
        }
        None
    } else {
        Some(
            mine.iter()
                .map(|g| {
                    if g.line == 0 {
                        format!("{}: TK {}", g.what, g.account)
                    } else {
                        format!("Dòng {}: TK {}", g.line, g.account)
                    }
                })
                .collect::<Vec<_>>()
                .join("; "),
        )
    };
    audit::flag_voucher(
        c,
        &actor.username,
        &id,
        v.voucher_no.as_str(),
        "pending_account",
        detail.as_deref(),
    )
    .await?;
    if confirmed {
        move_gaps(c, GAP_OK, GAP_DONE).await?;
    }
    Ok(())
}

pub(crate) async fn flag_of(
    c: &mut SqliteConnection,
    id: VoucherId,
) -> Result<Option<String>, AppError> {
    sqlx::query_scalar(
        "SELECT detail FROM voucher_flag WHERE voucher_id = ?1 AND kind = 'pending_account'",
    )
    .bind(id.blob())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)
}

pub(crate) fn vnd(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

pub(crate) async fn unsure(
    c: &mut SqliteConnection,
    base: &str,
    first: &str,
    what: &str,
    refuse: AppError,
) -> Result<String, AppError> {
    if !previewing() {
        return Err(refuse);
    }
    let side = if base.starts_with(['3', '4', '5', '7']) {
        Side::Credit
    } else {
        Side::Debit
    };
    let (rule_id, _) = rule(c, MISSING).await?;
    let msg = format!(
        "Chưa chọn {what}: TK {base} có nhiều tài khoản chi tiết, phải chọn một tài khoản."
    );
    remind((rule_id, "block".into()), MISSING, 0, "", side, first, &msg);
    Ok(first.to_owned())
}

pub(crate) async fn pool(
    c: &mut SqliteConnection,
    account: &str,
    message: String,
    refuse: AppError,
) -> Result<(), AppError> {
    if !previewing() {
        return Err(refuse);
    }
    let (rule_id, _) = rule(c, MISSING).await?;
    let mode = "block".to_owned();
    remind(
        (rule_id, mode),
        MISSING,
        0,
        "stock",
        Side::Credit,
        account,
        &message,
    );
    Ok(())
}

pub(crate) fn locate(line: usize, field: &str) {
    let _ = PREVIEW.try_with(|slot| {
        if let Ok(mut g) = slot.lock() {
            for x in g.notes.iter_mut().filter(|x| x.field.is_empty()) {
                x.line = i64::try_from(line).unwrap_or(0);
                field.clone_into(&mut x.field);
                if line > 0 {
                    x.message = format!("Dòng {line}: {}", lower_first(&x.message));
                }
            }
            let mut seen = std::collections::HashSet::new();
            g.notes.retain(|x| {
                seen.insert((
                    x.kind.clone(),
                    x.line,
                    x.field.clone(),
                    x.debit.clone(),
                    x.credit.clone(),
                ))
            });
        }
    });
}

fn lower_first(s: &str) -> String {
    let mut it = s.chars();
    it.next()
        .map(|f| f.to_lowercase().collect::<String>() + it.as_str())
        .unwrap_or_default()
}

pub(crate) fn blocked_object(line: usize, message: &str) {
    note(PairFinding {
        rule_id: 0,
        kind: "object_missing".into(),
        mode: "block".into(),
        message: at(line, message),
        voucher_id: String::new(),
        voucher_no: String::new(),
        date: String::new(),
        doc_type: String::new(),
        item: String::new(),
        debit: String::new(),
        credit: String::new(),
        amount: 0,
        memo: String::new(),
        line: i64::try_from(line).unwrap_or(0),
        field: "object".into(),
    });
}

pub(crate) async fn of_type(
    c: &mut SqliteConnection,
    vt: &str,
    (debit_ps, credit_ps): (&[String], &[String]),
    line: usize,
    (debit, credit): (&str, &str),
) -> Result<bool, AppError> {
    let mut other = false;
    for (ps, a, field, side, name) in [
        (debit_ps, debit, "debit", Side::Debit, "Nợ"),
        (credit_ps, credit, "credit", Side::Credit, "Có"),
    ] {
        if !ps.is_empty() && !ps.iter().any(|p| a.starts_with(p.as_str())) {
            other = true;
            let msg = format!(
                "phiếu {vt} thường ghi {name} {}, đang chọn {a}.",
                ps.join(", ")
            );
            class(c, line, field, side, a, msg).await?;
        }
    }
    Ok(other)
}

pub(super) async fn entered(
    c: &mut SqliteConnection,
    input: &PairCheckInput,
) -> Result<(), AppError> {
    let vt = input.voucher_type.trim();
    let rule = if vt.is_empty() {
        None
    } else {
        crate::load::type_rule(c, vt).await?
    };
    for (i, l) in input.lines.iter().enumerate() {
        let n = i + 1;
        let given = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
        let (mut debit, mut credit) = (given(&l.debit), given(&l.credit));
        if debit.is_none() {
            debit = Some(missing(c, n, "debit", Side::Debit, credit.as_deref(), "TK Nợ").await?);
        }
        if credit.is_none() {
            credit = Some(missing(c, n, "credit", Side::Credit, debit.as_deref(), "TK Có").await?);
        }
        if let (Some(r), Some(d), Some(k)) = (&rule, &debit, &credit) {
            of_type(c, vt, (&r.debit_prefixes, &r.credit_prefixes), n, (d, k)).await?;
        }
    }
    Ok(())
}

async fn pending(c: &mut SqliteConnection, side: Side) -> Result<String, AppError> {
    let (key, own) = if side == Side::Debit {
        ("pending_debit", "1381")
    } else {
        ("pending_credit", "3381")
    };
    Ok(crate::leafpick::default_of(c, key)
        .await?
        .unwrap_or_else(|| own.to_owned()))
}

pub(super) async fn pending_accounts(c: &mut SqliteConnection) -> Result<[String; 2], AppError> {
    Ok([
        pending(c, Side::Debit).await?,
        pending(c, Side::Credit).await?,
    ])
}
