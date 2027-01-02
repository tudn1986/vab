use super::*;
use std::collections::{HashMap, HashSet};

pub(crate) const MEMO: &str = "Lương, thưởng";

#[derive(Default)]
pub(crate) struct PayEntries {
    whole: HashSet<i64>,
    part: HashSet<i64>,
    opening: HashSet<i64>,
}

pub(crate) struct PayKey<'a> {
    pub entry_no: i64,
    pub account: &'a str,
    pub contra: Option<&'a str>,
    pub debit_side: bool,
    pub currency: Option<&'a str>,
}

fn key_of(r: &ObjectLine) -> PayKey<'_> {
    PayKey {
        entry_no: r.entry_no,
        account: &r.account_code,
        contra: r.contra_code.as_deref(),
        debit_side: r.debit_side,
        currency: r.fc_currency.as_deref(),
    }
}

impl PayEntries {
    pub(crate) async fn read(c: &mut sqlx::SqliteConnection) -> Result<PayEntries, AppError> {
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT e.entry_no, 0 FROM ledger_entry e WHERE e.voucher_id IN ( \
                 SELECT voucher_id FROM payroll_run WHERE voucher_id IS NOT NULL \
                 UNION SELECT voucher_id FROM payroll_payment) \
             UNION ALL \
             SELECT DISTINCT e.entry_no, CASE e.kind WHEN 'opening' THEN 2 ELSE 1 END \
             FROM ledger_line l JOIN account a ON a.id = l.account_id JOIN ledger_entry e ON e.id = l.entry_id \
             WHERE a.code LIKE '334%' AND l.object_id IS NOT NULL",
        )
        .fetch_all(c)
        .await
        .map_err(db)?;
        let mut out = PayEntries::default();
        for (no, kind) in rows {
            match kind {
                0 => out.whole.insert(no),
                1 => out.part.insert(no),
                _ => out.opening.insert(no),
            };
        }
        Ok(out)
    }

    pub(crate) fn touches(&self, entry_no: i64) -> bool {
        [&self.whole, &self.part, &self.opening]
            .iter()
            .any(|s| s.contains(&entry_no))
    }

    fn hides(&self, k: &PayKey<'_>) -> bool {
        let own = k.account.starts_with("334");
        if self.whole.contains(&k.entry_no) {
            return !k.account.starts_with("141");
        }
        if self.opening.contains(&k.entry_no) {
            return own;
        }
        self.part.contains(&k.entry_no)
            && !k.account.starts_with("141")
            && (own || k.contra.is_none_or(|c| c.starts_with("334")))
    }

    pub(crate) fn fold<T>(
        &self,
        rows: Vec<T>,
        key: impl Fn(&T) -> PayKey<'_>,
        blank: impl Fn(&mut T),
        add: impl Fn(&mut T, &T),
    ) -> Vec<T> {
        type Group = (i64, String, Option<String>, bool, Option<String>);
        let mut out: Vec<T> = Vec::with_capacity(rows.len());
        let mut seen: HashMap<Group, usize> = HashMap::new();
        for mut r in rows {
            let k = key(&r);
            if !self.hides(&k) {
                out.push(r);
                continue;
            }
            let group = (
                k.entry_no,
                k.account.to_owned(),
                k.contra.map(str::to_owned),
                k.debit_side,
                k.currency.map(str::to_owned),
            );
            match seen.get(&group) {
                Some(&i) => add(&mut out[i], &r),
                None => {
                    blank(&mut r);
                    seen.insert(group, out.len());
                    out.push(r);
                }
            }
        }
        out
    }

    pub(crate) fn object_lines(
        &self,
        rows: Vec<ObjectLine>,
        one: bool,
        by_object: bool,
    ) -> Vec<ObjectLine> {
        if one {
            return rows
                .into_iter()
                .filter(|r| !self.hides(&key_of(r)))
                .collect();
        }
        let mut out = self.fold(
            rows,
            key_of,
            |r| {
                r.object_code.clear();
                MEMO.clone_into(&mut r.object_name);
                MEMO.clone_into(&mut r.memo);
            },
            |a, b| {
                a.amount += b.amount;
                a.fc_amount += b.fc_amount;
            },
        );
        if by_object {
            out.sort_by(|a, b| {
                (&a.object_code, &a.posting_date, a.entry_no).cmp(&(
                    &b.object_code,
                    &b.posting_date,
                    b.entry_no,
                ))
            });
        }
        out
    }
}

impl LedgerSnapshot {
    pub(crate) async fn pay_entries(
        &self,
        c: &mut sqlx::SqliteConnection,
    ) -> Result<Option<&PayEntries>, AppError> {
        if self.sees_payroll {
            return Ok(None);
        }
        self.pay
            .get_or_try_init(|| PayEntries::read(c))
            .await
            .map(Some)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PayVoucher {
    Module,
    Manual,
}

pub(crate) fn payroll_restricted() -> AppError {
    AppError::new(
        vab_app::ErrorKind::Forbidden,
        "payroll_restricted",
        "Chứng từ lương: bạn cần quyền Tiền lương để xem từng người.",
    )
}

type Hidden = HashMap<Vec<u8>, PayVoucher>;

pub(crate) async fn hidden_vouchers(
    c: &mut sqlx::SqliteConnection,
    actor: &Actor,
    ids: Option<&[Vec<u8>]>,
) -> Result<Hidden, AppError> {
    if actor.has(Function::Payroll, Action::USE) {
        return Ok(Hidden::new());
    }
    let list = match ids {
        Some(v) => Some(
            serde_json::to_string(&v.iter().map(hex::encode_upper).collect::<Vec<_>>())
                .map_err(AppError::internal)?,
        ),
        None => None,
    };
    let rows: Vec<(Vec<u8>, i64)> = sqlx::query_as(
        "SELECT x.id, MAX(x.module) FROM ( \
             SELECT voucher_id AS id, 1 AS module FROM payroll_run WHERE voucher_id IS NOT NULL \
             UNION ALL SELECT voucher_id, 1 FROM payroll_payment \
             UNION ALL SELECT l.voucher_id, 0 FROM voucher_line l \
                 JOIN account da ON da.id = l.debit_account JOIN account ca ON ca.id = l.credit_account \
                 JOIN voucher v ON v.id = l.voucher_id \
                 WHERE v.created_by <> ?1 AND ((da.code LIKE '334%' AND l.debit_object IS NOT NULL) \
                    OR (ca.code LIKE '334%' AND l.credit_object IS NOT NULL))) x \
         WHERE ?2 IS NULL OR hex(x.id) IN (SELECT value FROM json_each(?2)) GROUP BY x.id",
    )
    .bind(actor.user_id.blob())
    .bind(list)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(id, module)| {
            let why = if module == 1 {
                PayVoucher::Module
            } else {
                PayVoucher::Manual
            };
            (id, why)
        })
        .collect())
}

fn manual_ids(hidden: &Hidden) -> HashSet<String> {
    hidden
        .iter()
        .filter(|(_, w)| **w == PayVoucher::Manual)
        .filter_map(|(id, _)| uuid::Uuid::from_slice(id).ok())
        .map(|u| vab_domain::VoucherId::from_uuid(u).to_string())
        .collect()
}

impl Db {
    pub async fn hide_pay(
        &self,
        actor: &Actor,
        v: &mut vab_app::ports::VoucherView,
    ) -> Result<Option<i64>, AppError> {
        let id = v.voucher.id.blob();
        let mut r = self.read().await?;
        let hidden = hidden_vouchers(&mut r, actor, Some(std::slice::from_ref(&id))).await?;
        let Some(why) = hidden.get(&id) else {
            return Ok(None);
        };
        let total = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount), 0) FROM voucher_line WHERE voucher_id = ?1",
        )
        .bind(&id)
        .fetch_one(&mut *r)
        .await
        .map_err(db)?;
        v.voucher.lines.clear();
        v.voucher.object_id = None;
        if *why == PayVoucher::Manual {
            MEMO.clone_into(&mut v.voucher.memo);
        }
        Ok(Some(total))
    }

    pub async fn hides_pay(
        &self,
        actor: &Actor,
        id: vab_domain::VoucherId,
    ) -> Result<bool, AppError> {
        let mut r = self.read().await?;
        Ok(!hidden_vouchers(&mut r, actor, Some(&[id.blob()]))
            .await?
            .is_empty())
    }

    pub async fn refuse_pay(
        &self,
        actor: &Actor,
        id: vab_domain::VoucherId,
    ) -> Result<(), AppError> {
        if self.hides_pay(actor, id).await? {
            return Err(payroll_restricted());
        }
        Ok(())
    }

    pub async fn hide_cancelled(
        &self,
        actor: &Actor,
        rows: &mut [vab_app::cancel::CancelledRow],
    ) -> Result<(), AppError> {
        let hidden = {
            let mut r = self.read().await?;
            hidden_vouchers(&mut r, actor, None).await?
        };
        let manual = manual_ids(&hidden);
        for r in rows.iter_mut().filter(|r| manual.contains(&r.id)) {
            MEMO.clone_into(&mut r.memo);
            r.object_code.clear();
            r.object_name.clear();
        }
        Ok(())
    }

    pub async fn list_vouchers_for(
        &self,
        actor: &Actor,
        f: &crate::VoucherFilter,
    ) -> Result<Vec<vab_app::ports::VoucherRow>, AppError> {
        let mut rows = self.list_vouchers(actor, f).await?;
        let hidden = {
            let mut r = self.read().await?;
            hidden_vouchers(&mut r, actor, None).await?
        };
        if hidden.is_empty() {
            return Ok(rows);
        }
        let manual = manual_ids(&hidden);
        let find = f.q.as_deref().map(|q| q.trim().to_lowercase());
        rows.retain_mut(|r| {
            if !manual.contains(&r.id) {
                return true;
            }
            MEMO.clone_into(&mut r.memo);
            find.as_deref()
                .is_none_or(|q| r.voucher_no.to_lowercase().contains(q))
        });
        Ok(rows)
    }

    pub async fn refuse_pay_opening(
        &self,
        actor: &Actor,
        all: bool,
        accounts: &[AccountId],
    ) -> Result<(), AppError> {
        if actor.has(Function::Payroll, Action::USE) {
            return Ok(());
        }
        let list = serde_json::to_string(
            &accounts
                .iter()
                .map(|a| hex::encode_upper(a.blob()))
                .collect::<Vec<_>>(),
        )
        .map_err(AppError::internal)?;
        let mut r = self.read().await?;
        let lost: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id \
             JOIN account a ON a.id = l.account_id WHERE e.kind = 'opening' AND e.voided = 0 AND a.code LIKE '334%' \
             AND l.object_id IS NOT NULL AND (?1 OR hex(l.account_id) IN (SELECT value FROM json_each(?2))))",
        )
        .bind(all)
        .bind(list)
        .fetch_one(&mut *r)
        .await
        .map_err(db)?;
        if lost {
            return Err(payroll_restricted());
        }
        Ok(())
    }

    pub fn hide_pay_opening(&self, actor: &Actor, view: &mut vab_app::closing::OpeningView) {
        if !actor.has(Function::Payroll, Action::USE) {
            hide_opening(view);
        }
    }
}

fn hide_opening(view: &mut vab_app::closing::OpeningView) {
    let mut out: Vec<vab_app::closing::OpeningViewLine> = Vec::with_capacity(view.lines.len());
    for mut l in std::mem::take(&mut view.lines) {
        if !(l.account_code.starts_with("334") && l.object_id.is_some()) {
            out.push(l);
            continue;
        }
        l.object_id = None;
        l.object_code = None;
        l.object_name = Some(MEMO.to_owned());
        let same = out.iter_mut().find(|o| {
            o.object_name.as_deref() == Some(MEMO)
                && (&o.account_id, &o.side, &o.currency) == (&l.account_id, &l.side, &l.currency)
        });
        match same {
            Some(o) => {
                o.amount += l.amount;
                o.original = o.original.zip(l.original).map(|(a, b)| a + b);
            }
            None => out.push(l),
        }
    }
    view.lines = out;
}
