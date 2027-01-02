use crate::codec::*;
use crate::{Db, db};
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::partners::*;
use vab_domain::aging::{self, Item};
use vab_domain::permission::{Action, Actor, Function};

mod due;
pub(crate) use due::{term_days_of, terms};
mod offset;
pub(crate) use offset::{docs, over_offset};
mod by_group;
mod foreign;

pub(crate) fn like(account: &str) -> Result<String, AppError> {
    let a = account.trim();
    if a.is_empty() || a.len() > 12 || !a.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(AppError::bad_request(
            "invalid_account_code",
            "Số tài khoản không hợp lệ.",
        ));
    }
    Ok(format!("{a}%"))
}

pub(crate) fn pay_guard(actor: &Actor, account: &str) -> Result<(), AppError> {
    let a = account.trim();
    let covers = a.starts_with("334") || "334".starts_with(a);
    if covers && !actor.has(Function::Payroll, Action::USE) {
        return Err(crate::ledger_read::payroll::payroll_restricted());
    }
    Ok(())
}

fn split(net: i64) -> (i64, i64) {
    if net >= 0 { (net, 0) } else { (0, -net) }
}

fn add_into(total: &mut PartnerBalanceRow, r: &PartnerBalanceRow) {
    total.opening_debit += r.opening_debit;
    total.opening_credit += r.opening_credit;
    total.debit += r.debit;
    total.credit += r.credit;
    total.closing_debit += r.closing_debit;
    total.closing_credit += r.closing_credit;
}

fn owed_side(account: &str, given: Option<&str>) -> Result<&'static str, AppError> {
    match given.map(str::trim).filter(|s| !s.is_empty()) {
        Some("debit") => Ok("debit"),
        Some("credit") => Ok("credit"),
        Some(_) => Err(AppError::bad_request(
            "invalid_input",
            "owed_side phải là debit hoặc credit.",
        )),
        None => match account.trim().chars().next() {
            Some('1') => Ok("debit"),
            Some('3') => Ok("credit"),
            _ => Err(AppError::bad_request(
                "invalid_input",
                "Không suy ra được bên phát sinh nợ của tài khoản này; hãy truyền owed_side.",
            )),
        },
    }
}

type DueRow = (Date, bool, i64, Option<Date>);

pub(crate) async fn due_items(
    c: &mut sqlx::SqliteConnection,
    pattern: &str,
    side: &'static str,
    as_of: Date,
) -> Result<Vec<(String, String, Vec<vab_domain::aging::DueItem>)>, AppError> {
    let rows = sqlx::query(
        "SELECT o.code AS ocode, o.name AS oname, e.posting_date AS d, e.kind AS k, l.side AS side, l.amount AS amount, \
         COALESCE((SELECT vd.due_date FROM voucher_due vd WHERE vd.voucher_id = e.voucher_id), '') AS due \
         FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         WHERE a.code LIKE ?1 AND e.posting_date <= ?2 AND e.voided = 0 \
         ORDER BY o.code, e.posting_date, e.entry_no, l.line_no",
    )
    .bind(pattern)
    .bind(d2s(as_of))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut by: BTreeMap<String, (String, Vec<DueRow>)> = BTreeMap::new();
    for x in &rows {
        let code: String = col(x, "ocode")?;
        let entry = by
            .entry(code)
            .or_insert_with(|| (String::new(), Vec::new()));
        entry.0 = col(x, "oname")?;
        let amount: i64 = col(x, "amount")?;
        let s: String = col(x, "side")?;
        let increases = (s == "D") == (side == "debit");
        let date: String = col(x, "d")?;
        let kind: String = col(x, "k")?;
        let due: String = col(x, "due")?;
        entry.1.push((
            s2d(&date)?,
            kind == "opening",
            if increases { amount } else { -amount },
            if due.is_empty() {
                None
            } else {
                Some(s2d(&due)?)
            },
        ));
    }
    let terms = due::terms(c).await?;
    let invoices = due::opening_invoices(c, pattern).await?;
    let with_offset: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT object_code FROM debt_offset WHERE account LIKE ?1 AND offset_date <= ?2",
    )
    .bind(pattern)
    .bind(d2s(as_of))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut with_offset: std::collections::BTreeSet<String> =
        with_offset.into_iter().map(|x| x.0).collect();
    let with_foreign: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT o.code FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id \
         WHERE a.code LIKE ?1 AND e.posting_date <= ?2 AND e.voided = 0 AND l.fc_currency IS NOT NULL",
    )
    .bind(pattern)
    .bind(d2s(as_of))
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    with_offset.extend(with_foreign.into_iter().map(|x| x.0));
    let mut by_doc: BTreeMap<String, Vec<(Date, Option<Date>, i64)>> = BTreeMap::new();
    if !with_offset.is_empty() {
        for (raise, d) in offset::docs(c, pattern, "", &d2s(as_of), Some(side)).await? {
            if d.open == 0 || !with_offset.contains(&d.object_code) {
                continue;
            }
            let due = if d.due_date.is_empty() {
                None
            } else {
                Some(s2d(&d.due_date)?)
            };
            by_doc.entry(d.object_code.clone()).or_default().push((
                s2d(&d.date)?,
                due,
                if raise { d.open } else { -d.open },
            ));
        }
    }
    let mut out = Vec::with_capacity(by.len());
    for (code, (name, moves)) in by {
        let items = if with_offset.contains(&code) {
            let days = terms.days(&code);
            let mut v: Vec<vab_domain::aging::DueItem> = by_doc
                .remove(&code)
                .unwrap_or_default()
                .into_iter()
                .map(|(date, due, amount)| vab_domain::aging::DueItem {
                    date,
                    due: due.unwrap_or_else(|| {
                        date.checked_add(time::Duration::days(days)).unwrap_or(date)
                    }),
                    amount,
                })
                .collect();
            v.sort_by_key(|i| i.date);
            v
        } else {
            due::items(
                &moves,
                invoices.get(&code).map(Vec::as_slice),
                terms.days(&code),
            )
        };
        out.push((code, name, items));
    }
    Ok(out)
}

impl Db {
    pub async fn partner_balances(
        &self,
        actor: &Actor,
        account: &str,
        from: Date,
        to: Date,
    ) -> Result<PartnerBalances, AppError> {
        if !actor.has(Function::DebtReports, Action::USE) {
            return Err(AppError::forbidden());
        }
        if from > to {
            return Err(AppError::bad_request(
                "invalid_input",
                "Từ ngày phải trước hoặc bằng đến ngày.",
            ));
        }
        pay_guard(actor, account)?;
        let pattern = like(account)?;
        let snap = self.ledger_snapshot().await?;
        let mut tx = snap.tx.lock().await;
        let r: &mut sqlx::SqliteConnection = &mut tx;
        let rows = sqlx::query(
            "SELECT COALESCE(o.code, '') AS ocode, COALESCE(o.name, '') AS oname, COALESCE(o.kind, '') AS okind, \
             COALESCE(SUM(CASE WHEN e.kind = 'opening' OR e.posting_date < ?2 THEN CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END ELSE 0 END), 0) AS opening, \
             COALESCE(SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?2 AND l.side = 'D' THEN l.amount ELSE 0 END), 0) AS debit, \
             COALESCE(SUM(CASE WHEN e.kind <> 'opening' AND e.posting_date >= ?2 AND l.side = 'C' THEN l.amount ELSE 0 END), 0) AS credit \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             LEFT JOIN accounting_object o ON o.id = l.object_id \
             WHERE a.code LIKE ?1 AND e.posting_date <= ?3 AND e.voided = 0 \
             GROUP BY o.id, o.code, o.name, o.kind ORDER BY ocode",
        )
        .bind(&pattern)
        .bind(d2s(from))
        .bind(d2s(to))
        .fetch_all(&mut *r)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        let mut total = PartnerBalanceRow {
            object_code: String::new(),
            object_name: "Cộng".into(),
            object_kind: String::new(),
            opening_debit: 0,
            opening_credit: 0,
            debit: 0,
            credit: 0,
            closing_debit: 0,
            closing_credit: 0,
            group_code: String::new(),
            group_name: String::new(),
            fc: None,
        };
        let (mut open_net, mut close_net) = (0i64, 0i64);
        for x in &rows {
            let opening: i64 = col(x, "opening")?;
            let debit: i64 = col(x, "debit")?;
            let credit: i64 = col(x, "credit")?;
            if opening == 0 && debit == 0 && credit == 0 {
                continue;
            }
            let (od, oc) = split(opening);
            let closing = opening + debit - credit;
            let (cd, cc) = split(closing);
            open_net += opening;
            close_net += closing;
            let row = PartnerBalanceRow {
                object_code: col(x, "ocode")?,
                object_name: col(x, "oname")?,
                object_kind: col(x, "okind")?,
                opening_debit: od,
                opening_credit: oc,
                debit,
                credit,
                closing_debit: cd,
                closing_credit: cc,
                group_code: String::new(),
                group_name: String::new(),
                fc: None,
            };
            add_into(&mut total, &row);
            out.push(row);
        }
        let (od, oc) = split(open_net);
        let (cd, cc) = split(close_net);
        total.opening_debit = od;
        total.opening_credit = oc;
        total.closing_debit = cd;
        total.closing_credit = cc;
        Ok(PartnerBalances {
            account: account.trim().to_owned(),
            from: d2s(from),
            to: d2s(to),
            rows: out,
            total,
            group_by: String::new(),
        })
    }

    pub async fn partner_aging(
        &self,
        actor: &Actor,
        account: &str,
        as_of: Date,
        bounds: Option<&[i64]>,
        owed: Option<&str>,
    ) -> Result<PartnerAging, AppError> {
        self.partner_aging_by(actor, account, as_of, bounds, owed, None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn partner_aging_fc(
        &self,
        actor: &Actor,
        account: &str,
        as_of: Date,
        bounds: Option<&[i64]>,
        owed: Option<&str>,
        basis: Option<&str>,
        currency: &str,
    ) -> Result<PartnerAging, AppError> {
        let currency = foreign::currency_code(currency)?;
        self.aging_of(actor, account, as_of, bounds, owed, basis, Some(&currency))
            .await
    }

    pub async fn partner_aging_by(
        &self,
        actor: &Actor,
        account: &str,
        as_of: Date,
        bounds: Option<&[i64]>,
        owed: Option<&str>,
        basis: Option<&str>,
    ) -> Result<PartnerAging, AppError> {
        self.aging_of(actor, account, as_of, bounds, owed, basis, None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn aging_of(
        &self,
        actor: &Actor,
        account: &str,
        as_of: Date,
        bounds: Option<&[i64]>,
        owed: Option<&str>,
        basis: Option<&str>,
        currency: Option<&str>,
    ) -> Result<PartnerAging, AppError> {
        let by_due = match basis.map(str::trim).filter(|s| !s.is_empty()) {
            None | Some("doc") => false,
            Some("due") => true,
            Some(_) => {
                return Err(AppError::bad_request(
                    "invalid_input",
                    "basis phải là doc (theo ngày chứng từ) hoặc due (theo hạn thanh toán).",
                ));
            }
        };
        if !actor.has(Function::DebtReports, Action::USE) {
            return Err(AppError::forbidden());
        }
        let bounds: Vec<i64> =
            bounds.map_or_else(|| aging::DEFAULT_BOUNDS.to_vec(), <[i64]>::to_vec);
        if !aging::valid_bounds(&bounds) || bounds.len() > 10 {
            return Err(AppError::bad_request(
                "invalid_input",
                "Các mốc tuổi nợ phải là các số ngày dương, tăng dần (tối đa 10 mốc).",
            ));
        }
        let side = owed_side(account, owed)?;
        pay_guard(actor, account)?;
        let pattern = like(account)?;
        let snap = self.ledger_snapshot().await?;
        let mut tx = snap.tx.lock().await;
        let r: &mut sqlx::SqliteConnection = &mut tx;
        let (owed_items, originals) = match currency {
            None => (
                due_items(&mut *r, &pattern, side, as_of).await?,
                BTreeMap::new(),
            ),
            Some(cur) => foreign::due_items(&mut *r, &pattern, side, as_of, cur).await?,
        };
        let unassigned: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END), 0) \
             FROM ledger_line l JOIN ledger_entry e ON e.id = l.entry_id JOIN account a ON a.id = l.account_id \
             WHERE a.code LIKE ?1 AND e.posting_date <= ?2 AND e.voided = 0 AND l.object_id IS NULL \
             AND (?3 IS NULL OR l.fc_currency = ?3)",
        )
        .bind(&pattern)
        .bind(d2s(as_of))
        .bind(currency)
        .fetch_one(&mut *r)
        .await
        .map_err(db)?;
        drop(tx);
        let nb = bounds.len() + if by_due { 2 } else { 1 };
        let mut total = AgingRow {
            object_code: String::new(),
            object_name: "Cộng".into(),
            buckets: vec![0; nb],
            open: 0,
            unapplied: 0,
            original: currency.map(|_| originals.values().sum()),
        };
        let mut out = Vec::new();
        for (code, name, items) in owed_items {
            let a = if by_due {
                aging::age_by_due(&items, as_of, &bounds)
            } else {
                let plain: Vec<Item> = items
                    .iter()
                    .map(|i| Item {
                        date: i.date,
                        amount: i.amount,
                    })
                    .collect();
                aging::age(&plain, as_of, &bounds)
            };
            if a.open == 0 && a.unapplied == 0 {
                continue;
            }
            for (t, b) in total.buckets.iter_mut().zip(&a.buckets) {
                *t += b;
            }
            total.open += a.open;
            total.unapplied += a.unapplied;
            out.push(AgingRow {
                original: originals.get(&code).copied(),
                object_code: code,
                object_name: name,
                buckets: a.buckets,
                open: a.open,
                unapplied: a.unapplied,
            });
        }
        Ok(PartnerAging {
            account: account.trim().to_owned(),
            as_of: d2s(as_of),
            owed_side: side.into(),
            basis: if by_due { "due" } else { "doc" }.into(),
            labels: if by_due {
                aging::due_labels(&bounds)
            } else {
                aging::labels(&bounds)
            },
            rows: out,
            total,
            unassigned: if side == "debit" {
                unassigned
            } else {
                -unassigned
            },
        })
    }
}
