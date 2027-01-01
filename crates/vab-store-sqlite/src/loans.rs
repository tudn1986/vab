use crate::assets::{account_ok, account_ok_soft};
use crate::codec::*;
use crate::pairs::soft::{Side, class};
use crate::stock::{bad, clean_code};
use crate::{Db, audit, db, in_tx};
use sqlx::SqliteConnection;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::loans::*;
use vab_domain::ObjectId;
use vab_domain::permission::Actor;

mod interest;
mod khoa;
pub(crate) use interest::future_flows;
pub(crate) use khoa::check_version;
mod check;
mod fx;
mod voucher;
use check::{Checked, checked, clear_terms, interest_accounts, save_terms};

vab_app::loan_ops!(impl_port);

impl Db {
    pub fn loans(&self) -> vab_app::service::LoanService<'_, Db> {
        vab_app::service::LoanService::new(self)
    }
}

struct Item {
    id: i64,
    code: String,
    name: String,
    lender_code: String,
    account: String,
    amount: i64,
    rate: String,
    start: Date,
    maturity: Date,
    purpose: String,
    status: String,
    note: String,
    installments: Vec<(Date, i64)>,
    lend: bool,
    day_basis: i64,
    day_rule: String,
    interest_account: String,
    accrual_account: String,
    rates: Vec<(Date, String)>,
    version: i64,
    currency: String,
    amount_fc: Option<i64>,
    installments_fc: Vec<(Date, i64)>,
}

fn rate_at<'a>(first: &'a str, rates: &'a [(Date, String)], d: Date) -> &'a str {
    rates
        .iter()
        .rev()
        .find(|(from, _)| *from <= d)
        .map_or(first, |(_, r)| r.as_str())
}

fn side_of(lend: bool) -> &'static str {
    if lend { "lend" } else { "borrow" }
}

impl Item {
    fn active(&self) -> bool {
        self.status == "active"
    }

    fn rate_on(&self, d: Date) -> &str {
        rate_at(&self.rate, &self.rates, d)
    }

    fn foreign(&self) -> bool {
        !self.currency.is_empty()
    }

    fn units(&self) -> i64 {
        if self.foreign() {
            self.amount_fc.unwrap_or(0)
        } else {
            self.amount
        }
    }

    fn plan(&self) -> LoanPlan {
        let schedule = if self.foreign() {
            &self.installments_fc
        } else {
            &self.installments
        };
        LoanPlan {
            amount: self.units(),
            maturity: self.maturity,
            schedule: if schedule.is_empty() {
                vec![(self.maturity, self.units())]
            } else {
                schedule.clone()
            },
        }
    }
}

fn cur_filter<'a>(items: &'a [Item], it: &'a Item) -> Option<&'a str> {
    if it.foreign() {
        return Some(&it.currency);
    }
    items
        .iter()
        .any(|x| x.foreign() && x.account == it.account && x.lender_code == it.lender_code)
        .then_some("")
}

async fn load(c: &mut SqliteConnection) -> Result<Vec<Item>, AppError> {
    let rows = sqlx::query(
        "SELECT id, code, name, lender_code, account, amount, rate, start_date, maturity_date, purpose, status, note, side, \
         day_basis, day_rule, interest_account, accrual_account, version, currency, amount_fc FROM loan_contract ORDER BY code",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let inst: Vec<(i64, String, i64, Option<i64>)> = sqlx::query_as(
        "SELECT contract_id, due_date, principal, principal_fc FROM loan_installment ORDER BY contract_id, due_date",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut by: BTreeMap<i64, Vec<(Date, i64)>> = BTreeMap::new();
    let mut by_fc: BTreeMap<i64, Vec<(Date, i64)>> = BTreeMap::new();
    for (cid, d, a, fc) in inst {
        let d = s2d(&d)?;
        by.entry(cid).or_default().push((d, a));
        if let Some(fc) = fc {
            by_fc.entry(cid).or_default().push((d, fc));
        }
    }
    let changes: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT contract_id, from_date, rate FROM loan_rate ORDER BY contract_id, from_date",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut rates: BTreeMap<i64, Vec<(Date, String)>> = BTreeMap::new();
    for (cid, d, r) in changes {
        rates.entry(cid).or_default().push((s2d(&d)?, r));
    }
    rows.iter()
        .map(|r| {
            let id: i64 = col(r, "id")?;
            Ok(Item {
                installments: by.remove(&id).unwrap_or_default(),
                installments_fc: by_fc.remove(&id).unwrap_or_default(),
                currency: col(r, "currency")?,
                amount_fc: col(r, "amount_fc")?,
                rates: rates.remove(&id).unwrap_or_default(),
                id,
                code: col(r, "code")?,
                name: col(r, "name")?,
                lender_code: col(r, "lender_code")?,
                account: col(r, "account")?,
                amount: col(r, "amount")?,
                rate: col(r, "rate")?,
                start: s2d(&col::<String>(r, "start_date")?)?,
                maturity: s2d(&col::<String>(r, "maturity_date")?)?,
                purpose: col(r, "purpose")?,
                status: col(r, "status")?,
                note: col(r, "note")?,
                lend: col::<String>(r, "side")? == "lend",
                day_basis: col(r, "day_basis")?,
                day_rule: col(r, "day_rule")?,
                interest_account: col(r, "interest_account")?,
                accrual_account: col(r, "accrual_account")?,
                version: col(r, "version")?,
            })
        })
        .collect()
}

async fn pair_balance(
    c: &mut SqliteConnection,
    account: &str,
    lender: &str,
    lend: bool,
    as_of: Date,
    (currency, units): (Option<&str>, bool),
) -> Result<i64, AppError> {
    let signed: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM((CASE l.side WHEN 'D' THEN 1 ELSE -1 END) * (CASE WHEN ?5 THEN COALESCE(l.fc_original, 0) ELSE l.amount END)), 0) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         WHERE e.voided = 0 AND e.posting_date <= ?3 AND a.code = ?1 AND o.code = ?2 AND (?4 IS NULL OR COALESCE(l.fc_currency, '') = ?4)",
    )
    .bind(account)
    .bind(lender)
    .bind(d2s(as_of))
    .bind(currency)
    .bind(units)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(if lend { signed } else { -signed })
}

async fn balances_from(
    c: &mut SqliteConnection,
    account: &str,
    lender: &str,
    lend: bool,
    from: Date,
    (currency, units): (Option<&str>, bool),
) -> Result<Vec<(Date, i64)>, AppError> {
    let mut run = pair_balance(c, account, lender, lend, from, (currency, units)).await?;
    let mut out = vec![(from, run)];
    let later: Vec<(String, i64)> = sqlx::query_as(
        "SELECT e.posting_date, SUM((CASE l.side WHEN 'D' THEN 1 ELSE -1 END) * (CASE WHEN ?5 THEN COALESCE(l.fc_original, 0) ELSE l.amount END)) \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         WHERE e.voided = 0 AND e.posting_date > ?3 AND a.code = ?1 AND o.code = ?2 AND (?4 IS NULL OR COALESCE(l.fc_currency, '') = ?4) \
         GROUP BY e.posting_date ORDER BY e.posting_date",
    )
    .bind(account)
    .bind(lender)
    .bind(d2s(from))
    .bind(currency)
    .bind(units)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for (d, n) in later {
        run += if lend { n } else { -n };
        out.push((s2d(&d)?, run));
    }
    Ok(out)
}

#[derive(Clone, Copy, Default)]
struct Per {
    balance: i64,
    short: i64,
    long: i64,
    shared: u32,
    balance_fc: Option<i64>,
}

struct Split {
    per: BTreeMap<i64, Per>,
    pairs: Vec<LoanPairCheck>,
}

fn groups(items: &[Item]) -> BTreeMap<(String, String, String), Vec<&Item>> {
    let mut out: BTreeMap<(String, String, String), Vec<&Item>> = BTreeMap::new();
    for it in items.iter().filter(|it| it.active()) {
        out.entry((
            it.account.clone(),
            it.lender_code.clone(),
            it.currency.clone(),
        ))
        .or_default()
        .push(it);
    }
    out
}

async fn group_balance(
    c: &mut SqliteConnection,
    items: &[Item],
    first: &Item,
    as_of: Date,
) -> Result<(i64, i64), AppError> {
    let filter = cur_filter(items, first);
    let (a, l, lend) = (&first.account, &first.lender_code, first.lend);
    let dong = pair_balance(c, a, l, lend, as_of, (filter, false)).await?;
    let units = if first.foreign() {
        pair_balance(c, a, l, lend, as_of, (filter, true)).await?
    } else {
        dong
    };
    Ok((dong, units))
}

async fn split(c: &mut SqliteConnection, items: &[Item], as_of: Date) -> Result<Split, AppError> {
    let cut = plus_year(as_of);
    let mut per = BTreeMap::new();
    let mut pairs: Vec<LoanPairCheck> = Vec::new();
    for ((account, lender, _), list) in groups(items) {
        let (dong, units) = group_balance(c, items, list[0], as_of).await?;
        let plans: Vec<LoanPlan> = list.iter().map(|it| it.plan()).collect();
        let parts = allocate(units, &plans);
        let n = u32::try_from(list.len()).unwrap_or(u32::MAX);
        let (mut left, mut left_units) = (
            fx::share(dong, parts.iter().sum(), units),
            parts.iter().sum::<i64>(),
        );
        let mut contracts = 0;
        for ((it, plan), bal) in list.iter().zip(&plans).zip(&parts) {
            let long_units = long_part(*bal, plan, cut);
            let (balance, long) = if it.foreign() {
                let balance = fx::share(left, *bal, left_units);
                left -= balance;
                left_units -= bal;
                (balance, fx::share(balance, long_units, *bal))
            } else {
                (*bal, long_units)
            };
            contracts += balance;
            per.insert(
                it.id,
                Per {
                    balance,
                    short: balance - long,
                    long,
                    shared: n,
                    balance_fc: it.foreign().then_some(*bal),
                },
            );
        }
        let total: i64 = list.iter().map(|it| it.units()).sum();
        let over = (units - total).max(0);
        let uncovered = if list[0].foreign() {
            fx::share(dong, over, units)
        } else {
            over
        };
        match pairs
            .iter_mut()
            .find(|p| p.account == account && p.lender_code == lender)
        {
            Some(p) => {
                p.ledger += dong;
                p.contracts += contracts;
                p.uncovered += uncovered;
            }
            None => pairs.push(LoanPairCheck {
                account,
                lender_code: lender,
                ledger: dong,
                contracts,
                uncovered,
            }),
        }
    }
    Ok(Split { per, pairs })
}

async fn lender_names(c: &mut SqliteConnection) -> Result<BTreeMap<String, String>, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT o.code, o.name FROM accounting_object o WHERE o.code IN (SELECT lender_code FROM loan_contract)",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().collect())
}

async fn accruals(c: &mut SqliteConnection) -> Result<BTreeMap<i64, (i64, String)>, AppError> {
    let rows: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT k.id, COALESCE((SELECT SUM(i.amount) FROM loan_interest i WHERE i.contract_id = k.id), 0) \
         - COALESCE((SELECT SUM(v.accrued) FROM loan_voucher v WHERE v.contract_id = k.id), 0), \
         COALESCE((SELECT MAX(i.to_date) FROM loan_interest i WHERE i.contract_id = k.id), '') FROM loan_contract k",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().map(|(id, a, to)| (id, (a, to))).collect())
}

async fn accruals_fc(c: &mut SqliteConnection) -> Result<BTreeMap<i64, i64>, AppError> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT k.id, COALESCE((SELECT SUM(i.amount_fc) FROM loan_interest i WHERE i.contract_id = k.id), 0) \
         - COALESCE((SELECT SUM(v.accrued_fc) FROM loan_voucher v WHERE v.contract_id = k.id), 0) \
         FROM loan_contract k WHERE k.currency <> ''",
    )
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().collect())
}

fn view(
    it: Item,
    s: &Split,
    names: &BTreeMap<String, String>,
    accrued: &BTreeMap<i64, (i64, String)>,
    accrued_fc: &BTreeMap<i64, i64>,
    as_of: Date,
) -> LoanContract {
    let Per {
        balance,
        short: short_term,
        long: long_term,
        shared,
        balance_fc,
    } = s.per.get(&it.id).copied().unwrap_or_default();
    let (open_interest, interest_to) = accrued.get(&it.id).cloned().unwrap_or_default();
    LoanContract {
        id: it.id,
        version: it.version,
        amount_fc: it.amount_fc.filter(|_| it.foreign()),
        balance_fc: it.foreign().then_some(balance_fc.unwrap_or(0)),
        accrued_fc: accrued_fc.get(&it.id).copied(),
        lender_name: names.get(&it.lender_code).cloned().unwrap_or_default(),
        monthly_interest: monthly_interest(balance, it.rate_on(as_of)),
        side: side_of(it.lend).to_owned(),
        day_basis: it.day_basis,
        day_rule: it.day_rule,
        interest_account: it.interest_account,
        accrual_account: it.accrual_account,
        rates: it
            .rates
            .into_iter()
            .map(|(d, rate)| LoanRate {
                from_date: d2s(d),
                rate,
            })
            .collect(),
        accrued: open_interest,
        interest_to,
        code: it.code,
        name: it.name,
        lender_code: it.lender_code,
        currency: it.currency,
        account: it.account,
        amount: it.amount,
        rate: it.rate,
        start_date: d2s(it.start),
        maturity_date: d2s(it.maturity),
        purpose: it.purpose,
        status: it.status,
        note: it.note,
        installments: it
            .installments
            .into_iter()
            .map(|(d, a)| LoanInstallment {
                due_date: d2s(d),
                principal: a,
                principal_fc: it.installments_fc.iter().find(|x| x.0 == d).map(|x| x.1),
            })
            .collect(),
        as_of: d2s(as_of),
        balance,
        short_term,
        long_term,
        shared_with: shared,
    }
}

async fn read_one(
    c: &mut SqliteConnection,
    id: i64,
    as_of: Date,
) -> Result<LoanContract, AppError> {
    let all = load(c).await?;
    let s = split(c, &all, as_of).await?;
    let names = lender_names(c).await?;
    let accrued = accruals(c).await?;
    let fc = accruals_fc(c).await?;
    let it = all
        .into_iter()
        .find(|it| it.id == id)
        .ok_or_else(|| AppError::not_found("khế ước"))?;
    Ok(view(it, &s, &names, &accrued, &fc, as_of))
}

pub(crate) async fn plans(
    c: &mut SqliteConnection,
    asof: Date,
) -> Result<Vec<vab_app::loans::LoanPair>, AppError> {
    let mut by: BTreeMap<(String, String), (bool, i64, Vec<LoanPlan>)> = BTreeMap::new();
    let items = load(c).await?;
    for ((account, lender, currency), list) in groups(&items) {
        let (dong, units) = group_balance(c, &items, list[0], asof).await?;
        let plans: Vec<LoanPlan> = list.iter().map(|it| it.plan()).collect();
        let entry = by
            .entry((account, lender))
            .or_insert_with(|| (list[0].lend, 0, Vec::new()));
        entry.1 += dong;
        if currency.is_empty() {
            entry.2.extend(plans);
            continue;
        }
        let parts = allocate(units, &plans);
        for (plan, part) in plans.iter().zip(parts) {
            let in_dong = |v: i64| fx::share(dong, v, units);
            let schedule: Vec<(Date, i64)> = remaining_schedule(part, plan)
                .into_iter()
                .map(|(d, a)| (d, in_dong(a)))
                .collect();
            entry.2.push(LoanPlan {
                amount: schedule.iter().map(|x| x.1).sum(),
                maturity: plan.maturity,
                schedule,
            });
        }
    }
    let mut out = Vec::new();
    for ((account, lender), (_, bal, list)) in by {
        let id: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT id FROM accounting_object WHERE code = ?1")
                .bind(&lender)
                .fetch_optional(&mut *c)
                .await
                .map_err(db)?;
        if let Some(b) = id {
            out.push((account, ObjectId::from_uuid(uuid_of(&b)?), bal, list));
        }
    }
    Ok(out)
}

fn text(label: &str, s: &str, max: usize, required: bool) -> Result<String, AppError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if required && t.is_empty() {
        return Err(bad(format!("{label} là bắt buộc.")));
    }
    if t.chars().count() > max {
        return Err(bad(format!("{label}: tối đa {max} ký tự.")));
    }
    Ok(t)
}

fn date_arg(label: &str, s: &str) -> Result<Date, AppError> {
    s2d(s.trim()).map_err(|_| bad(format!("{label} phải có dạng yyyy-MM-dd.")))
}

impl Db {
    pub(crate) async fn list_loans(
        &self,
        _actor: &Actor,
        as_of: Date,
    ) -> Result<LoanTermView, AppError> {
        let mut r = self.read().await?;
        let items = load(&mut r).await?;
        let s = split(&mut r, &items, as_of).await?;
        let names = lender_names(&mut r).await?;
        let accrued = accruals(&mut r).await?;
        let fc = accruals_fc(&mut r).await?;
        let contracts: Vec<LoanContract> = items
            .into_iter()
            .map(|it| view(it, &s, &names, &accrued, &fc, as_of))
            .collect();
        let sum = |side: &str, f: fn(&LoanContract) -> i64| -> i64 {
            contracts.iter().filter(|x| x.side == side).map(f).sum()
        };
        Ok(LoanTermView {
            as_of: d2s(as_of),
            short_total: sum("borrow", |x| x.short_term),
            long_total: sum("borrow", |x| x.long_term),
            lend_short_total: sum("lend", |x| x.short_term),
            lend_long_total: sum("lend", |x| x.long_term),
            contracts,
            pairs: s.pairs,
        })
    }

    pub(crate) async fn loan(
        &self,
        _actor: &Actor,
        id: i64,
        as_of: Date,
    ) -> Result<LoanContract, AppError> {
        let mut r = self.read().await?;
        read_one(&mut r, id, as_of).await
    }

    pub(crate) async fn create_loan(
        &self,
        actor: &Actor,
        input: &LoanInput,
    ) -> Result<LoanContract, AppError> {
        let code = clean_code(&input.code, "khế ước vay")?;
        in_tx!(self, |tx| {
            let c = tx.c();
            let k = checked(c, input, None).await?;
            let dup: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM loan_contract WHERE code = ?1")
                .bind(&code)
                .fetch_one(&mut *c)
                .await
                .map_err(db)?;
            if dup > 0 {
                return Err(AppError::conflict(
                    "loan_exists",
                    format!("Đã có khế ước {code}."),
                ));
            }
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO loan_contract (code, name, lender_code, account, amount, rate, start_date, maturity_date, \
                 purpose, note, created_by, created_at, side, day_basis, day_rule, interest_account, accrual_account, currency, amount_fc) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19) RETURNING id",
            )
            .bind(&code)
            .bind(&k.name)
            .bind(&k.lender_code)
            .bind(&k.account)
            .bind(k.amount)
            .bind(&k.rate)
            .bind(d2s(k.start))
            .bind(d2s(k.maturity))
            .bind(&k.purpose)
            .bind(&k.note)
            .bind(&actor.username)
            .bind(t2s(now()))
            .bind(side_of(k.lend))
            .bind(k.day_basis)
            .bind(&k.day_rule)
            .bind(&k.interest_account)
            .bind(&k.accrual_account)
            .bind(&k.currency)
            .bind(k.amount_fc)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            save_terms(c, id, &k).await?;
            audit::append(
                c,
                &actor.username,
                "loan_created",
                &code,
                &k.amount.to_string(),
            )
            .await?;
            read_one(c, id, vab_domain::dates::business_today()).await
        })
    }

    pub(crate) async fn update_loan(
        &self,
        actor: &Actor,
        id: i64,
        input: &LoanInput,
    ) -> Result<LoanContract, AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let today = vab_domain::dates::business_today();
            let old = load(c)
                .await?
                .into_iter()
                .find(|x| x.id == id)
                .ok_or_else(|| AppError::not_found("khế ước"))?;
            check_version(
                c,
                "loan_%",
                &old.code,
                "Khế ước",
                old.version,
                input.expected_version,
            )
            .await?;
            let u = khoa::used(c, id).await?;
            let k = if u.runs + u.vouchers > 0 {
                let k = checked(c, &khoa::keep_blank(input, &old), Some(old.lend)).await?;
                khoa::check_locked(c, &old, &k, &u).await?;
                k
            } else {
                checked(c, input, Some(old.lend)).await?
            };
            sqlx::query(
                "UPDATE loan_contract SET name = ?2, lender_code = ?3, account = ?4, amount = ?5, rate = ?6, \
                 start_date = ?7, maturity_date = ?8, purpose = ?9, note = ?10, day_basis = ?11, day_rule = ?12, \
                 interest_account = ?13, accrual_account = ?14, currency = ?15, amount_fc = ?16, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(&k.name)
            .bind(&k.lender_code)
            .bind(&k.account)
            .bind(k.amount)
            .bind(&k.rate)
            .bind(d2s(k.start))
            .bind(d2s(k.maturity))
            .bind(&k.purpose)
            .bind(&k.note)
            .bind(k.day_basis)
            .bind(&k.day_rule)
            .bind(&k.interest_account)
            .bind(&k.accrual_account)
            .bind(&k.currency)
            .bind(k.amount_fc)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            save_terms(c, id, &k).await?;
            audit::append(
                c,
                &actor.username,
                "loan_updated",
                &old.code,
                &k.amount.to_string(),
            )
            .await?;
            read_one(c, id, today).await
        })
    }

    pub(crate) async fn set_loan_status(
        &self,
        actor: &Actor,
        id: i64,
        input: &LoanStatusInput,
    ) -> Result<LoanContract, AppError> {
        let status = match input.status.trim() {
            s @ ("active" | "closed") => s.to_owned(),
            _ => return Err(bad("Trạng thái phải là active hoặc closed.")),
        };
        in_tx!(self, |tx| {
            let c = tx.c();
            let today = vab_domain::dates::business_today();
            let old = read_one(c, id, today).await?;
            sqlx::query(
                "UPDATE loan_contract SET status = ?2, version = version + 1 WHERE id = ?1",
            )
            .bind(id)
            .bind(&status)
            .execute(&mut *c)
            .await
            .map_err(db)?;
            audit::append(c, &actor.username, "loan_status", &old.code, &status).await?;
            read_one(c, id, today).await
        })
    }

    pub(crate) async fn delete_loan(&self, actor: &Actor, id: i64) -> Result<(), AppError> {
        in_tx!(self, |tx| {
            let c = tx.c();
            let old = read_one(c, id, vab_domain::dates::business_today()).await?;
            let used: i64 = sqlx::query_scalar(
                "SELECT (SELECT COUNT(*) FROM loan_interest WHERE contract_id = ?1) + (SELECT COUNT(*) FROM loan_voucher WHERE contract_id = ?1)",
            )
            .bind(id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
            if used > 0 {
                return Err(AppError::conflict(
                    "loan_in_use",
                    format!(
                        "Khế ước {} đã có {used} lần tính lãi hoặc chứng từ nhận nợ, trả nợ: hủy các chứng từ đó trước, hoặc đánh dấu đã tất toán.",
                        old.code
                    ),
                ));
            }
            clear_terms(c, id).await?;
            sqlx::query("DELETE FROM loan_contract WHERE id = ?1")
                .bind(id)
                .execute(&mut *c)
                .await
                .map_err(db)?;
            audit::append(c, &actor.username, "loan_deleted", &old.code, "").await?;
            Ok::<(), AppError>(())
        })
    }
}
