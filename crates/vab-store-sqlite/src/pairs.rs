use crate::codec::*;
use crate::stock::bad;
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use time::Date;
use vab_app::AppError;
use vab_app::pairs::*;
use vab_domain::VoucherId;
use vab_domain::permission::{Action, Actor, Function};

mod find;
mod rules;
pub(crate) mod soft;
pub(crate) use find::summary;
use find::{Scope, findings};
use rules::load_rules;

tokio::task_local! {
    static PREVIEW: Arc<Mutex<Slot>>;
}

#[derive(Default)]
struct Slot {
    out: Option<PostingPreview>,
    notes: Vec<PairFinding>,
}

fn note(f: PairFinding) {
    let _ = PREVIEW.try_with(|slot| {
        if let Ok(mut g) = slot.lock()
            && !g.notes.iter().any(|x| {
                x.kind == f.kind
                    && x.line == f.line
                    && x.field == f.field
                    && x.debit == f.debit
                    && x.credit == f.credit
            })
        {
            g.notes.push(f);
        }
    });
}

pub async fn preview<F: Future>(f: F) -> (F::Output, Option<PostingPreview>) {
    let slot = Arc::new(Mutex::new(Slot::default()));
    let out = PREVIEW.scope(slot.clone(), f).await;
    let got = slot.lock().ok().and_then(|mut g| g.out.take());
    (out, got)
}

pub(crate) async fn pending_pair(c: &mut SqliteConnection) -> Result<[String; 2], AppError> {
    soft::pending_accounts(c).await
}

pub(crate) fn previewing() -> bool {
    PREVIEW.try_with(|_| ()).is_ok()
}

pub(crate) async fn begin(c: &mut SqliteConnection) -> Result<(), AppError> {
    for sql in [
        "CREATE TEMP TABLE IF NOT EXISTS tx_touch (kind TEXT NOT NULL, voucher BLOB, move_id INTEGER, may_override INTEGER)",
        "DELETE FROM temp.tx_touch",
    ] {
        sqlx::query(sql).execute(&mut *c).await.map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn touch_voucher(
    c: &mut SqliteConnection,
    actor: &Actor,
    id: VoucherId,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO temp.tx_touch (kind, voucher, may_override) VALUES ('voucher', ?1, ?2)",
    )
    .bind(id.blob())
    .bind(i64::from(
        actor.has(Function::AccountOverride, Action::EDIT),
    ))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

pub(crate) fn need_override(actor: &Actor, what: &str) -> Result<(), AppError> {
    if actor.has(Function::AccountOverride, Action::EDIT) {
        return Ok(());
    }
    Err(no_override(what))
}

fn no_override(what: &str) -> AppError {
    AppError::new(
        vab_app::ErrorKind::Forbidden,
        "account_override",
        format!(
            "{what} Bạn chưa có quyền đổi tài khoản khác mặc định trên chứng từ. Hãy dùng tài khoản mặc định hoặc đề nghị kế toán trưởng cấp quyền."
        ),
    )
}

pub(crate) async fn touch_move(c: &mut SqliteConnection, id: i64) -> Result<(), AppError> {
    if previewing() {
        sqlx::query("INSERT INTO temp.tx_touch (kind, move_id) VALUES ('move', ?1)")
            .bind(id)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(())
}

pub async fn before_commit(c: &mut SqliteConnection) -> Result<bool, AppError> {
    let slot = PREVIEW.try_with(Clone::clone).ok();
    if slot.is_none() {
        soft::leftover(c).await?;
    }
    let touched: Vec<(Vec<u8>, i64)> = sqlx::query_as(
        "SELECT t.voucher, MIN(t.may_override) FROM temp.tx_touch t JOIN voucher v ON v.id = t.voucher \
         WHERE t.kind = 'voucher' AND v.status = 'posted' GROUP BY t.voucher ORDER BY MIN(t.rowid)",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    if touched.is_empty() && slot.is_none() {
        return Ok(true);
    }
    let rules = load_rules(c).await?;
    let mut found = Vec::new();
    for (v, may_override) in &touched {
        if *may_override == 0
            && let Some(what) = find::override_of(c, v).await?
        {
            return Err(no_override(&what));
        }
        found.extend(findings(c, &rules, Scope::Voucher(v)).await?);
    }
    let Some(slot) = slot else {
        let blocked: Vec<&PairFinding> = found.iter().filter(|f| f.mode == "block").collect();
        if let Some(first) = blocked.first() {
            return Err(AppError::conflict(
                "pair_blocked",
                format!(
                    "Không ghi sổ: Nợ {} / Có {}. {}",
                    dash(&first.debit),
                    dash(&first.credit),
                    first.message
                ),
            )
            .with_details(serde_json::json!({ "findings": found })));
        }
        return Ok(true);
    };
    let mut add = PostingPreview {
        findings: found,
        ..Default::default()
    };
    for (v, _) in &touched {
        add.lines.extend(find::lines_of(c, v).await?);
    }
    add.later = find::later(c).await?;
    if let Ok(mut g) = slot.lock() {
        let notes = std::mem::take(&mut g.notes);
        let p = g.out.get_or_insert_with(PostingPreview::default);
        p.lines.extend(add.lines);
        p.later.extend(add.later);
        p.findings.extend(notes);
        p.findings.extend(add.findings);
    }
    Ok(false)
}

fn dash(s: &str) -> &str {
    if s.is_empty() { "…" } else { s }
}

impl Db {
    pub(crate) async fn pair_rules(&self, _actor: &Actor) -> Result<Vec<PairRule>, AppError> {
        let mut r = self.read().await?;
        load_rules(&mut r).await
    }

    pub(crate) async fn pair_rule_add(
        &self,
        actor: &Actor,
        input: &PairRuleInput,
    ) -> Result<PairRule, AppError> {
        in_tx!(self, |tx| rules::save(tx.c(), actor, None, input).await)
    }

    pub(crate) async fn pair_rule_update(
        &self,
        actor: &Actor,
        id: i64,
        input: &PairRuleInput,
    ) -> Result<PairRule, AppError> {
        in_tx!(self, |tx| rules::save(tx.c(), actor, Some(id), input).await)
    }

    pub(crate) async fn pair_rule_delete(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| rules::delete(tx.c(), actor, id).await)
    }

    pub(crate) async fn pair_check(
        &self,
        _actor: &Actor,
        input: &PairCheckInput,
    ) -> Result<Vec<PairFinding>, AppError> {
        let mut r = self.read().await?;
        let rules = load_rules(&mut r).await?;
        let slot = Arc::new(Mutex::new(Slot::default()));
        PREVIEW
            .scope(slot.clone(), soft::entered(&mut r, input))
            .await?;
        let mut out = slot
            .lock()
            .map(|mut g| std::mem::take(&mut g.notes))
            .unwrap_or_default();
        for (i, l) in input.lines.iter().enumerate() {
            let (debit, credit) = (l.debit.trim(), l.credit.trim());
            if debit.is_empty() || credit.is_empty() {
                continue;
            }
            let Some(rule) = rules::pair_rule_for(&rules, &input.doc_type, debit, credit) else {
                continue;
            };
            out.push(PairFinding {
                rule_id: rule.id,
                kind: rule.kind.clone(),
                mode: rule.mode.clone(),
                message: rule.message.clone(),
                voucher_id: String::new(),
                voucher_no: String::new(),
                date: String::new(),
                doc_type: input.doc_type.clone(),
                item: String::new(),
                debit: debit.to_owned(),
                credit: credit.to_owned(),
                amount: l.amount,
                memo: String::new(),
                line: i64::try_from(i + 1).unwrap_or(0),
                field: String::new(),
            });
        }
        Ok(out)
    }

    pub(crate) async fn pair_scan(
        &self,
        _actor: &Actor,
        from: Date,
        to: Date,
    ) -> Result<Vec<PairFinding>, AppError> {
        if to < from {
            return Err(bad("Đến ngày phải không trước từ ngày."));
        }
        let mut r = self.read().await?;
        let rules = load_rules(&mut r).await?;
        let mut out = find::items(&mut r, &rules).await?;
        out.extend(findings(&mut r, &rules, Scope::Period(&d2s(from), &d2s(to))).await?);
        Ok(out)
    }
}

vab_app::pairs_ops!(impl_port);

impl Db {
    pub fn pairs(&self) -> vab_app::service::PairsService<'_, Db> {
        vab_app::service::PairsService::new(self)
    }
}

type Groups = HashMap<Vec<u8>, String>;
async fn audit_rule(
    c: &mut SqliteConnection,
    actor: &Actor,
    what: &str,
    r: &PairRule,
) -> Result<(), AppError> {
    let scope = if r.doc_type.is_empty() {
        "mọi loại"
    } else {
        r.doc_type.as_str()
    };
    audit::append(
        c,
        &actor.username,
        what,
        &format!("{} {}", r.kind, r.id),
        &format!(
            "{scope}; Nợ {} / Có {}; {}; {}",
            dash(&r.debit),
            dash(&r.credit),
            r.mode,
            r.message
        ),
    )
    .await?;
    Ok(())
}

pub(crate) async fn change_note(
    c: &mut SqliteConnection,
    vid: VoucherId,
    before: &str,
) -> Result<String, AppError> {
    let after = crate::pairs::summary(c, vid).await?;
    Ok(if before == after {
        String::new()
    } else {
        format!("Trước: {before}. Sau: {after}.")
    })
}
