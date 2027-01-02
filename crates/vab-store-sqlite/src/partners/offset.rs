mod over;
pub(crate) use over::over_offset;

use super::owed_side;
use crate::codec::*;
use crate::vouchers::{act_in_tx, save_in_tx};
use crate::{Db, audit, db, in_tx};
use std::collections::{BTreeSet, HashMap};
use time::Date;
use vab_app::AppError;
use vab_app::partners::*;
use vab_domain::VoucherStatus;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::workflow::WorkflowAction;

fn bad(msg: impl Into<String>) -> AppError {
    AppError::bad_request("invalid_input", msg)
}

type Key = (String, String, String);

pub(crate) async fn docs(
    c: &mut sqlx::SqliteConnection,
    pattern: &str,
    object: &str,
    as_of: &str,
    owed: Option<&str>,
) -> Result<Vec<(bool, DebtDoc)>, AppError> {
    let rows = sqlx::query(
        "SELECT o.code AS ocode, a.code AS acode, lower(hex(e.id)) AS eid, e.kind AS k, e.posting_date AS d, \
         l.side AS side, CASE WHEN e.kind = 'opening' THEN COALESCE(l.fc_currency, '') ELSE '' END AS part, \
         SUM(l.amount) AS amt, \
         CASE WHEN COUNT(l.fc_currency) = COUNT(*) AND MIN(l.fc_currency) = MAX(l.fc_currency) THEN MIN(l.fc_currency) END AS cur, \
         SUM(l.fc_original) AS fco, \
         COALESCE(v.voucher_no, e.voucher_no, '') AS vno, \
         COALESCE(v.voucher_type, '') AS vtype, COALESCE(v.memo, '') AS memo, e.voucher_id AS vid, COALESCE(t.invoice_no, '') AS inv, \
         COALESCE((SELECT vd.due_date FROM voucher_due vd WHERE vd.voucher_id = e.voucher_id), '') AS due \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         LEFT JOIN voucher v ON v.id = e.voucher_id LEFT JOIN trade_doc t ON t.voucher_id = e.voucher_id \
         WHERE a.code LIKE ?1 AND e.voided = 0 AND e.posting_date <= ?2 AND (?3 = '' OR o.code = ?3) \
         GROUP BY o.code, a.code, e.id, l.side, part \
         ORDER BY o.code, a.code, e.posting_date, MIN(e.entry_no), l.side, part",
    )
    .bind(pattern)
    .bind(as_of)
    .bind(object)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let raises_on = |account: &str, side: &str| -> bool {
        let debit_owed = match owed {
            Some(s) => s == "debit",
            None => owed_side(account, None)
                .map(|s| s == "debit")
                .unwrap_or(true),
        };
        (side == "D") == debit_owed
    };
    let mut out: Vec<(bool, DebtDoc)> = Vec::new();
    let mut book: HashMap<Key, i64> = HashMap::new();
    let mut revalued: BTreeSet<Key> = BTreeSet::new();
    let mut refs: BTreeSet<String> = BTreeSet::new();
    for x in &rows {
        let account: String = col(x, "acode")?;
        let object_code: String = col(x, "ocode")?;
        let side: String = col(x, "side")?;
        let kind: String = col(x, "k")?;
        let memo: String = col(x, "memo")?;
        let eid: String = col(x, "eid")?;
        let currency: Option<String> = col(x, "cur")?;
        let amount: i64 = col(x, "amt")?;
        let original: Option<i64> = col(x, "fco")?;
        let raise = raises_on(&account, &side);
        if let Some(cur) = &currency {
            let key = (account.clone(), object_code.clone(), cur.clone());
            *book.entry(key.clone()).or_default() += if raise { amount } else { -amount };
            if kind == "fx_adjust" {
                revalued.insert(key);
                continue;
            }
        }
        let mut doc_ref = format!("e:{eid}:{side}");
        if !refs.insert(doc_ref.clone()) {
            doc_ref = format!("{doc_ref}:{}", currency.as_deref().unwrap_or_default());
        }
        let doc = DebtDoc {
            doc_ref,
            account,
            object_code,
            date: col(x, "d")?,
            due_date: col(x, "due")?,
            voucher_no: col(x, "vno")?,
            voucher_id: opt_blob_id(x, "vid", vab_domain::VoucherId::from_uuid)?
                .map(|v| v.to_string()),
            voucher_type: col(x, "vtype")?,
            invoice_no: col(x, "inv")?,
            memo: if kind == "opening" && memo.is_empty() {
                "Số dư đầu kỳ".into()
            } else {
                memo
            },
            amount,
            offset: 0,
            open: 0,
            original: currency.as_ref().and(original),
            open_original: None,
            currency,
        };
        if kind == "opening" && raise {
            out.extend(
                split_by_invoices(c, doc)
                    .await?
                    .into_iter()
                    .map(|d| (true, d)),
            );
        } else {
            out.push((raise, doc));
        }
    }
    apply_offsets(c, &mut out, pattern, object, as_of).await?;
    spread_revaluation(&mut out, &book, &revalued);
    Ok(out)
}

async fn split_by_invoices(
    c: &mut sqlx::SqliteConnection,
    doc: DebtDoc,
) -> Result<Vec<DebtDoc>, AppError> {
    let inv = sqlx::query(
        "SELECT id, invoice_no, invoice_date, due_date, amount, note, fc_original FROM opening_invoice \
         WHERE account = ?1 AND object_code = ?2 AND COALESCE(fc_currency, '') = ?3 ORDER BY invoice_date, id",
    )
    .bind(&doc.account)
    .bind(&doc.object_code)
    .bind(doc.currency.as_deref().unwrap_or_default())
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    if inv.is_empty() {
        return Ok(vec![doc]);
    }
    let mut out = Vec::with_capacity(inv.len() + 1);
    let (mut used, mut used_fc) = (0, 0);
    for i in &inv {
        let id: i64 = col(i, "id")?;
        let amount: i64 = col(i, "amount")?;
        let original: Option<i64> = col(i, "fc_original")?;
        let note: String = col(i, "note")?;
        used += amount;
        used_fc += original.unwrap_or(0);
        out.push(DebtDoc {
            doc_ref: format!("i:{id}"),
            date: col(i, "invoice_date")?,
            due_date: col(i, "due_date")?,
            voucher_no: String::new(),
            voucher_id: None,
            voucher_type: String::new(),
            invoice_no: col(i, "invoice_no")?,
            memo: if note.is_empty() {
                "Hóa đơn công nợ đầu kỳ".into()
            } else {
                note
            },
            amount,
            original,
            ..doc.clone()
        });
    }
    let rest_fc = doc.original.map(|o| o - used_fc);
    match rest_fc {
        Some(fc) if fc <= 0 => {
            if let Some(last) = out.last_mut() {
                last.amount += (doc.amount - used).max(1 - last.amount);
            }
        }
        Some(fc) => {
            let amount = (doc.amount - used).max(share(doc.amount, fc, doc.original.unwrap_or(0)));
            out.push(DebtDoc {
                amount,
                original: rest_fc,
                ..doc
            });
        }
        None => {
            if doc.amount > used {
                out.push(DebtDoc {
                    amount: doc.amount - used,
                    original: None,
                    ..doc
                });
            }
        }
    }
    Ok(out)
}

fn share(a: i64, b: i64, c: i64) -> i64 {
    if c == 0 {
        return 0;
    }
    let v = (i128::from(a) * i128::from(b) + i128::from(c) / 2) / i128::from(c);
    i64::try_from(v).unwrap_or(a)
}

async fn apply_offsets(
    c: &mut sqlx::SqliteConnection,
    out: &mut [(bool, DebtDoc)],
    pattern: &str,
    object: &str,
    as_of: &str,
) -> Result<(), AppError> {
    let offs = sqlx::query(
        "SELECT account, object_code, raise_ref, settle_ref, amount, fc_original FROM debt_offset \
         WHERE account LIKE ?1 AND (?2 = '' OR object_code = ?2) AND offset_date <= ?3",
    )
    .bind(pattern)
    .bind(object)
    .bind(as_of)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let at: HashMap<Key, usize> = out
        .iter()
        .enumerate()
        .map(|(i, (_, d))| {
            (
                (d.account.clone(), d.object_code.clone(), d.doc_ref.clone()),
                i,
            )
        })
        .collect();
    let mut done: HashMap<usize, (i64, i64)> = HashMap::new();
    for x in &offs {
        let account: String = col(x, "account")?;
        let object: String = col(x, "object_code")?;
        let rk = (account.clone(), object.clone(), col(x, "raise_ref")?);
        let sk = (account, object, col(x, "settle_ref")?);
        let (Some(&r), Some(&s)) = (at.get(&rk), at.get(&sk)) else {
            continue;
        };
        if !out[r].0 || out[s].0 {
            continue;
        }
        let amount: i64 = col(x, "amount")?;
        let original: Option<i64> = col(x, "fc_original")?;
        for i in [r, s] {
            let d = &out[i].1;
            let e = done.entry(i).or_default();
            e.0 += amount;
            if let Some(total) = d.original {
                e.1 += original.unwrap_or_else(|| share(total, amount, d.amount));
            }
        }
    }
    for (i, (_, d)) in out.iter_mut().enumerate() {
        let (amount, original) = done.get(&i).copied().unwrap_or_default();
        match d.original {
            Some(total) => {
                let left = (total - original).max(0);
                d.open = if left == 0 {
                    0
                } else {
                    d.amount - share(d.amount, total - left, total)
                };
                d.open_original = Some(left);
                d.offset = d.amount - d.open;
            }
            None => {
                d.offset = amount.min(d.amount);
                d.open = d.amount - d.offset;
            }
        }
    }
    Ok(())
}

fn spread_revaluation(out: &mut [(bool, DebtDoc)], book: &HashMap<Key, i64>, keys: &BTreeSet<Key>) {
    for key in keys {
        let same = |d: &DebtDoc| {
            d.account == key.0 && d.object_code == key.1 && d.currency.as_deref() == Some(&key.2)
        };
        let unapplied: i64 = out
            .iter()
            .filter(|(raise, d)| !*raise && same(d))
            .map(|(_, d)| d.open)
            .sum();
        let mut left_fc: i64 = out
            .iter()
            .filter(|(raise, d)| *raise && same(d))
            .map(|(_, d)| d.open_original.unwrap_or(0))
            .sum();
        let mut left = book.get(key).copied().unwrap_or(0) + unapplied;
        if left_fc <= 0 || left <= 0 {
            continue;
        }
        for (raise, d) in out.iter_mut() {
            let fc = d.open_original.unwrap_or(0);
            if !*raise || fc <= 0 || !same(d) {
                continue;
            }
            let part = share(left, fc, left_fc);
            left -= part;
            left_fc -= fc;
            d.open = part;
            d.amount = part + d.offset;
        }
    }
}

fn clean_account(account: &str) -> Result<String, AppError> {
    let a = account.trim();
    if a.is_empty() || a.len() > 20 || !a.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(bad("Số tài khoản công nợ không hợp lệ."));
    }
    Ok(a.to_owned())
}

struct Left {
    raise: bool,
    label: String,
    currency: Option<String>,
    dong: i64,
    fc: Option<i64>,
    later: bool,
}

type Pair = (String, String, i64, Option<i64>);

impl Left {
    fn of(raise: bool, d: &DebtDoc) -> Self {
        Self {
            raise,
            label: label(d),
            currency: d.currency.clone(),
            dong: d.open,
            fc: d.open_original,
            later: false,
        }
    }
    fn cap(&mut self, all: &DebtDoc) {
        match (self.fc, all.open_original) {
            (Some(now), Some(left)) if left < now => {
                self.dong = share(self.dong, left, now);
                self.fc = Some(left);
                self.later = true;
            }
            (None, _) if all.open < self.dong => {
                self.dong = all.open;
                self.later = true;
            }
            _ => {}
        }
    }
    fn used_up_later(&self) -> bool {
        self.later && self.dong == 0 && self.fc.unwrap_or(0) == 0
    }
    fn dong_of(&self, fc: i64) -> i64 {
        match self.fc {
            Some(left) if fc < left => share(self.dong, fc, left),
            _ => self.dong,
        }
    }
    fn fc_of(&self, dong: i64) -> i64 {
        let left = self.fc.unwrap_or(0);
        if dong == self.dong {
            left
        } else {
            share(left, dong, self.dong)
        }
    }
}

fn take(open: &mut HashMap<String, Left>, p: &Pair) -> Result<(), AppError> {
    let (raise, settle, amount, original) = p;
    for k in [raise, settle] {
        let e = open.get_mut(k).expect("checked above");
        match (original, e.fc) {
            (Some(fc), Some(left)) => {
                if *fc > left {
                    if e.later {
                        return Err(exceeds(&e.label));
                    }
                    return Err(bad(format!(
                        "Số nguyên tệ đối trừ của {} lớn hơn số còn lại.",
                        e.label
                    )));
                }
                e.dong = e.dong_of(left - fc);
                if left == *fc {
                    e.dong = 0;
                }
                e.fc = Some(left - fc);
            }
            _ => {
                if *amount > e.dong {
                    if e.later {
                        return Err(exceeds(&e.label));
                    }
                    return Err(bad(format!(
                        "Số đối trừ {amount} của {} lớn hơn số còn lại {}.",
                        e.label, e.dong
                    )));
                }
                e.dong -= amount;
            }
        }
    }
    Ok(())
}

fn exceeds(label: &str) -> AppError {
    AppError::conflict(
        "offset_exceeds_balance",
        format!(
            "{label} đã được đối trừ bằng dòng ghi ngày sau ngày đang chọn, phần còn lại không đủ. Bỏ đối trừ dòng đó ở mục Đối trừ chứng từ, hoặc nhập số nhỏ hơn."
        ),
    )
}

async fn require_open(
    c: &mut sqlx::SqliteConnection,
    date: &str,
    next: &str,
) -> Result<(), AppError> {
    let day = s2d(date).map_err(AppError::internal)?;
    let ctx = crate::posting::context_for(c, day, None).await?;
    vab_domain::posting::check_period(&ctx, day).map_err(|e| {
        let mut e = AppError::from(e);
        e.message_vi = format!("{} {next}", e.message_vi);
        e
    })?;
    Ok(())
}

async fn check(
    c: &mut sqlx::SqliteConnection,
    account: &str,
    object: &str,
) -> Result<String, AppError> {
    let acc: Option<(Option<String>,)> =
        sqlx::query_as("SELECT object_kind FROM account WHERE code = ?1")
            .bind(account)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    match acc {
        None => return Err(bad(format!("Tài khoản {account} không có."))),
        Some((None,)) => {
            return Err(bad(format!(
                "Tài khoản {account} không theo dõi theo đối tượng, không đối trừ chứng từ được."
            )));
        }
        _ => {}
    }
    let name: Option<(String,)> =
        sqlx::query_as("SELECT name FROM accounting_object WHERE code = ?1")
            .bind(object.trim())
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    name.map(|n| n.0)
        .ok_or_else(|| bad(format!("Không có đối tượng {}.", object.trim())))
}

fn label(d: &DebtDoc) -> String {
    if !d.invoice_no.is_empty() && !d.voucher_no.is_empty() {
        format!("{} (HĐ {})", d.voucher_no, d.invoice_no)
    } else if !d.invoice_no.is_empty() {
        format!("HĐ {}", d.invoice_no)
    } else if !d.voucher_no.is_empty() {
        d.voucher_no.clone()
    } else {
        d.memo.clone()
    }
}

async fn rows(
    c: &mut sqlx::SqliteConnection,
    account: &str,
    object: &str,
    ids: Option<&[i64]>,
) -> Result<Vec<DebtOffsetRow>, AppError> {
    let all = docs(c, account, object, "9999-12-31", None).await?;
    let by: HashMap<Key, (bool, DebtDoc)> = all
        .into_iter()
        .map(|(r, d)| {
            (
                (d.account.clone(), d.object_code.clone(), d.doc_ref.clone()),
                (r, d),
            )
        })
        .collect();
    let list = sqlx::query(
        "SELECT id, account, object_code, raise_ref, settle_ref, amount, fc_original, offset_date, created_by FROM debt_offset \
         WHERE account = ?1 AND (?2 = '' OR object_code = ?2) ORDER BY offset_date, id",
    )
    .bind(account)
    .bind(object)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for x in &list {
        let id: i64 = col(x, "id")?;
        if ids.is_some_and(|ids| !ids.contains(&id)) {
            continue;
        }
        let account: String = col(x, "account")?;
        let object: String = col(x, "object_code")?;
        let raise_ref: String = col(x, "raise_ref")?;
        let settle_ref: String = col(x, "settle_ref")?;
        let r = by.get(&(account.clone(), object.clone(), raise_ref.clone()));
        let s = by.get(&(account.clone(), object.clone(), settle_ref.clone()));
        let valid = matches!((r, s), (Some((true, _)), Some((false, _))));
        let (raise_no, raise_date) = r
            .map(|(_, d)| (label(d), d.date.clone()))
            .unwrap_or_default();
        let (settle_no, settle_date) = s
            .map(|(_, d)| (label(d), d.date.clone()))
            .unwrap_or_default();
        out.push(DebtOffsetRow {
            id,
            account,
            object_code: object,
            date: col(x, "offset_date")?,
            raise_ref,
            raise_no,
            raise_date,
            settle_ref,
            settle_no,
            settle_date,
            amount: col(x, "amount")?,
            original: col(x, "fc_original")?,
            valid,
            created_by: col(x, "created_by")?,
        });
    }
    Ok(out)
}

async fn insert_offsets(
    c: &mut sqlx::SqliteConnection,
    actor: &Actor,
    account: &str,
    object: &str,
    date: &str,
    wanted: &[DebtOffsetPair],
) -> Result<Vec<DebtOffsetRow>, AppError> {
    let all = docs(c, account, object, date, None).await?;
    let ever: HashMap<String, DebtDoc> = docs(c, account, object, "9999-12-31", None)
        .await?
        .into_iter()
        .filter(|(_, d)| d.account == account)
        .map(|(_, d)| (d.doc_ref.clone(), d))
        .collect();
    let mut open: HashMap<String, Left> = HashMap::new();
    for (r, d) in &all {
        if d.account == account {
            let mut left = Left::of(*r, d);
            if let Some(e) = ever.get(&d.doc_ref) {
                left.cap(e);
            }
            open.insert(d.doc_ref.clone(), left);
        }
    }
    let mut pairs: Vec<Pair> = Vec::new();
    if wanted.is_empty() {
        for (_, s) in all
            .iter()
            .filter(|(r, d)| !*r && d.open > 0 && d.account == account)
        {
            for (_, x) in all
                .iter()
                .filter(|(r, d)| *r && d.account == account && d.currency == s.currency)
            {
                let have = &open[&s.doc_ref];
                let need = &open[&x.doc_ref];
                if have.dong == 0 {
                    break;
                }
                if need.dong == 0 {
                    continue;
                }
                let (amount, original) = match (need.fc, have.fc) {
                    (Some(n), Some(h)) => {
                        let fc = n.min(h);
                        (need.dong_of(fc), Some(fc))
                    }
                    _ => (need.dong.min(have.dong), None),
                };
                let pair = (x.doc_ref.clone(), s.doc_ref.clone(), amount, original);
                take(&mut open, &pair)?;
                pairs.push(pair);
            }
        }
        if pairs.is_empty() {
            return Err(bad(format!(
                "Không còn chứng từ nào của {object} trên TK {account} để đối trừ đến ngày {date}."
            )));
        }
    } else {
        for (n, p) in wanted.iter().enumerate() {
            let n = n + 1;
            if p.amount <= 0 {
                return Err(bad(format!("Cặp {n}: số đối trừ phải lớn hơn 0.")));
            }
            let need = open.get(p.raise_ref.trim()).ok_or_else(|| {
                bad(format!(
                    "Cặp {n}: không có chứng từ phát sinh nợ {} đến ngày {date}.",
                    p.raise_ref.trim()
                ))
            })?;
            let have = open.get(p.settle_ref.trim()).ok_or_else(|| {
                bad(format!(
                    "Cặp {n}: không có chứng từ thanh toán {} đến ngày {date}.",
                    p.settle_ref.trim()
                ))
            })?;
            if !need.raise || have.raise {
                return Err(bad(format!(
                    "Cặp {n}: phải là một chứng từ phát sinh nợ với một chứng từ thanh toán."
                )));
            }
            if need.currency.is_some() && have.currency.is_some() && need.currency != have.currency
            {
                return Err(bad(format!(
                    "Cặp {n}: hai chứng từ khác loại tiền, không đối trừ với nhau được."
                )));
            }
            if let Some(x) = [need, have].into_iter().find(|x| x.used_up_later()) {
                return Err(exceeds(&x.label));
            }
            let (amount, original) = match (need.fc, have.fc) {
                (Some(_), Some(_)) => {
                    let fc = p.original.unwrap_or_else(|| need.fc_of(p.amount));
                    if fc <= 0 {
                        return Err(bad(format!(
                            "Cặp {n}: số nguyên tệ đối trừ phải lớn hơn 0."
                        )));
                    }
                    (need.dong_of(fc), Some(fc))
                }
                _ => (p.amount, None),
            };
            let pair = (
                p.raise_ref.trim().to_owned(),
                p.settle_ref.trim().to_owned(),
                amount,
                original,
            );
            take(&mut open, &pair)?;
            pairs.push(pair);
        }
    }
    let at = t2s(now());
    let mut ids = Vec::new();
    for (r, s, amount, original) in &pairs {
        let id = sqlx::query(
            "INSERT INTO debt_offset (account, object_code, raise_ref, settle_ref, amount, offset_date, created_by, created_at, fc_original) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        )
        .bind(account)
        .bind(object)
        .bind(r)
        .bind(s)
        .bind(amount)
        .bind(date)
        .bind(&actor.username)
        .bind(&at)
        .bind(original)
        .execute(&mut *c)
        .await
        .map_err(db)?
        .last_insert_rowid();
        ids.push(id);
    }
    let total: i64 = pairs.iter().map(|p| p.2).sum();
    audit::append(
        c,
        &actor.username,
        "debt_offset_saved",
        &format!("{account}/{object}"),
        &format!("{} cặp, tổng {total}, ngày {date}", pairs.len()),
    )
    .await?;
    rows(c, account, object, Some(&ids)).await
}

impl Db {
    pub async fn debt_docs(
        &self,
        actor: &Actor,
        account: &str,
        object: &str,
        as_of: Date,
    ) -> Result<DebtDocs, AppError> {
        if !actor.has(Function::DebtReports, Action::USE) {
            return Err(AppError::forbidden());
        }
        let account = clean_account(account)?;
        let mut r = self.read().await?;
        let object_name = check(&mut r, &account, object).await?;
        let all = docs(&mut r, &account, object.trim(), &d2s(as_of), None).await?;
        let (raises, settles): (Vec<_>, Vec<_>) = all.into_iter().partition(|(r, _)| *r);
        Ok(DebtDocs {
            owed_side: owed_side(&account, None).unwrap_or("debit").into(),
            account,
            object_code: object.trim().to_owned(),
            object_name,
            as_of: d2s(as_of),
            raises: raises.into_iter().map(|x| x.1).collect(),
            settles: settles.into_iter().map(|x| x.1).collect(),
        })
    }

    pub async fn debt_offsets(
        &self,
        actor: &Actor,
        account: &str,
        object: &str,
    ) -> Result<Vec<DebtOffsetRow>, AppError> {
        if !actor.has(Function::DebtReports, Action::USE) {
            return Err(AppError::forbidden());
        }
        let account = clean_account(account)?;
        let mut r = self.read().await?;
        rows(&mut r, &account, object.trim(), None).await
    }

    pub async fn save_offsets(
        &self,
        actor: &Actor,
        input: &DebtOffsetInput,
    ) -> Result<Vec<DebtOffsetRow>, AppError> {
        if !actor.has(Function::Trade, Action::CREATE) {
            return Err(AppError::forbidden());
        }
        let account = clean_account(&input.account)?;
        let object = input.object_code.trim().to_owned();
        let date = d2s(s2d(input.date.trim()).map_err(|_| bad("Ngày đối trừ không hợp lệ."))?);
        if input.pairs.len() > 1000 {
            return Err(bad("Tối đa 1000 cặp mỗi lần đối trừ."));
        }
        if input.pairs.is_empty() && !input.auto {
            return Err(bad("Chưa chọn chứng từ để đối trừ."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            check(c, &account, &object).await?;
            require_open(
                c,
                &date,
                "Chọn ngày đối trừ thuộc kỳ còn mở, hoặc mở khóa kỳ rồi làm lại.",
            )
            .await?;
            insert_offsets(c, actor, &account, &object, &date, &input.pairs).await
        })
    }

    pub async fn settle_by_invoice(
        &self,
        actor: &Actor,
        input: &SettlementInput,
        request_id: Option<&str>,
    ) -> Result<SettlementView, AppError> {
        if !actor.has(Function::Trade, Action::CREATE) {
            return Err(AppError::forbidden());
        }
        let account = clean_account(&input.account)?;
        let object = input.object_code.trim().to_owned();
        let (side, types) = if account.starts_with("131") {
            ("C", ["PT", "BC"])
        } else if account.starts_with("331") {
            ("D", ["PC", "BN"])
        } else {
            return Err(bad(
                "Thu, trả tiền theo hóa đơn chỉ dùng tài khoản thuộc 131 hoặc 331.",
            ));
        };
        if !types.contains(&input.voucher.voucher_type.as_str()) {
            return Err(bad(format!(
                "Với TK {account} chọn loại phiếu {} hoặc {}.",
                types[0], types[1]
            )));
        }
        if input.pairs.is_empty() || input.pairs.len() > 1000 {
            return Err(bad("Chọn từ 1 đến 1000 hóa đơn cần thu, trả."));
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            check(c, &account, &object).await?;
            let saved = save_in_tx(c, actor, None, &input.voucher, request_id).await?;
            let again = saved.voucher.status == VoucherStatus::Posted;
            let posted = if again {
                saved
            } else {
                let mut v = act_in_tx(
                    c,
                    actor,
                    saved.voucher.id,
                    WorkflowAction::SelfPost,
                    "",
                    None,
                )
                .await?;
                v.warnings.extend(
                    saved
                        .warnings
                        .into_iter()
                        .filter(|w| w.code.starts_with("fx_")),
                );
                v
            };
            let entry = posted
                .voucher
                .entry_id
                .ok_or_else(|| AppError::internal("phiếu đã ghi sổ không có bút toán"))?;
            let settle_ref = format!("e:{}:{side}", hex::encode(entry.as_uuid().as_bytes()));
            let offsets: Vec<DebtOffsetRow> = if again {
                rows(c, &account, &object, None)
                    .await?
                    .into_iter()
                    .filter(|r| r.settle_ref == settle_ref)
                    .collect()
            } else {
                let date = d2s(posted.voucher.posting_date);
                if !docs(c, &account, &object, &date, None)
                    .await?
                    .iter()
                    .any(|(raise, d)| !*raise && d.doc_ref == settle_ref)
                {
                    return Err(bad(format!(
                        "Phiếu không có dòng {} TK {account} của đối tượng {object}. Kiểm tra lại tài khoản công nợ và đối tượng.",
                        if side == "C" { "ghi Có" } else { "ghi Nợ" }
                    )));
                }
                let wanted: Vec<DebtOffsetPair> = input
                    .pairs
                    .iter()
                    .map(|p| DebtOffsetPair {
                        raise_ref: p.raise_ref.clone(),
                        settle_ref: settle_ref.clone(),
                        amount: p.amount,
                        original: p.original,
                    })
                    .collect();
                insert_offsets(c, actor, &account, &object, &date, &wanted).await?
            };
            Ok(SettlementView {
                saved: posted,
                offsets,
            })
        })
    }

    pub async fn delete_offset(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        if !actor.has(Function::Trade, Action::DELETE) {
            return Err(AppError::forbidden());
        }
        in_tx!(self, |tx| {
            let c = tx.c();
            let row: Option<(String, String, i64, String)> = sqlx::query_as(
                "SELECT account, object_code, amount, offset_date FROM debt_offset WHERE id = ?1",
            )
            .bind(id)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
            let (account, object, amount, date) =
                row.ok_or_else(|| AppError::not_found("dòng đối trừ"))?;
            require_open(
                c,
                &date,
                "Dòng đối trừ này thuộc kỳ đã chốt: mở khóa kỳ rồi mới bỏ được.",
            )
            .await?;
            sqlx::query("DELETE FROM debt_offset WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(
                c,
                &actor.username,
                "debt_offset_deleted",
                &format!("{account}/{object}"),
                &format!("dòng {id}, số {amount}"),
            )
            .await?;
            Ok(())
        })
    }
}
