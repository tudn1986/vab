use crate::formula::{CallKey, Formula, FormulaError, Func, Source, evaluate, needed_calls};
use crate::restate::{balance_sides, credit_natured, effects_by, touches, turnover_sides};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use time::{Date, Duration};
use vab_app::AppError;
use vab_app::comparative::RetroEffect;
use vab_app::ledger_read::LedgerRead;
use vab_catalog::Catalog;
use vab_domain::dates::format_date;

mod nhom_tk;
mod tom_luoc;

pub use tom_luoc::run_interim_short;

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StatementRow {
    pub code: String,
    pub name: String,
    pub level: u8,
    pub values: Vec<i64>,
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub formula: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trace: Vec<StatementSource>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct StatementSource {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub func: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub account: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub code: String,
    pub values: Vec<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CheckResult {
    pub name: String,
    pub left: i64,
    pub right: i64,
    pub ok: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct StatementResult {
    pub code: String,
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<StatementRow>,
    pub checks: Vec<CheckResult>,
    pub rule_package: String,
    pub rule_package_version: String,
    pub review_status: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub interim: bool,
    #[serde(default)]
    pub short: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulated: Option<String>,
}

struct Snapshot {
    balances: Vec<(String, Option<vab_domain::ObjectId>, i64)>,
    turnover: Vec<(String, Option<String>, i64, i64)>,
    long: std::collections::BTreeSet<vab_domain::ObjectId>,
    long_accounts: Vec<String>,
    cash_eq_accounts: Vec<String>,
    loans: Vec<vab_app::loans::LoanPair>,
    asof: Date,
    fx: Vec<(String, Option<String>, i64, i64)>,
    disposal: Vec<(String, Option<String>, i64, i64)>,
    tagged: Vec<(String, Option<String>, i64, i64)>,
    tagged_b03: Vec<String>,
    entered: Option<BTreeMap<String, i64>>,
    injected: Option<Box<Snapshot>>,
}

impl Snapshot {
    fn empty(asof: Date) -> Self {
        Self {
            balances: Vec::new(),
            turnover: Vec::new(),
            long: std::collections::BTreeSet::new(),
            long_accounts: Vec::new(),
            cash_eq_accounts: Vec::new(),
            loans: Vec::new(),
            asof,
            fx: Vec::new(),
            disposal: Vec::new(),
            tagged: Vec::new(),
            tagged_b03: Vec::new(),
            entered: None,
            injected: None,
        }
    }

    fn restate(&mut self, r: &Restate, from: Date, to: Date) {
        for s in balance_sides(&r.effects, self.asof, r.fy_start_month) {
            self.balances.push((
                s.code.to_owned(),
                s.object.map(|o| o.id),
                s.debit - s.credit,
            ));
        }
        for s in turnover_sides(&r.effects, from, to) {
            self.turnover.push((
                s.code.to_owned(),
                Some(s.contra.to_owned()),
                s.debit,
                s.credit,
            ));
        }
    }

    fn values(&self, parsed: &[(String, Formula)]) -> Result<BTreeMap<String, i64>, AppError> {
        let Some(entered) = &self.entered else {
            return evaluate(parsed, self).map_err(app);
        };
        let opening = entered.contains_key("70") && !entered.contains_key("60");
        let empty = Snapshot::empty(self.asof);
        let injected = self.injected.as_deref().unwrap_or(&empty);
        let fixed: Vec<(String, Formula)> = parsed
            .iter()
            .map(|(code, f)| {
                if opening && code == "60" {
                    let f = Formula::parse("[70] - [50] - [61]").map_err(app)?;
                    return Ok((code.clone(), f));
                }
                let n = if f.refs().is_empty() {
                    let one = [(code.clone(), f.clone())];
                    let delta = evaluate(&one, injected).map_err(app)?[code];
                    Some(entered.get(code).copied().unwrap_or(0) + delta)
                } else if f.calls().is_empty() {
                    None
                } else {
                    Some(0)
                };
                Ok((
                    code.clone(),
                    match n {
                        Some(n) => Formula::parse(&n.to_string()).map_err(app)?,
                        None => f.clone(),
                    },
                ))
            })
            .collect::<Result<_, AppError>>()?;
        evaluate(&fixed, &empty).map_err(app)
    }
}

struct Restate {
    effects: Vec<RetroEffect>,
    fy_start_month: u8,
    books_start: Date,
    nhom: nhom_tk::NhomTk,
}

impl Restate {
    async fn load<R: LedgerRead>(
        ledger: &R,
        code: &str,
        to: Date,
        restated: bool,
    ) -> Result<Self, AppError> {
        let s = ledger.report_settings().await?;
        Ok(Self {
            effects: if restated {
                effects_by(ledger, to).await?
            } else {
                Vec::new()
            },
            fy_start_month: s.fy_start_month,
            books_start: s.books_start_date,
            nhom: nhom_tk::NhomTk::load(ledger, code).await?,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    All,
    Long,
    CashEq,
}

fn under(code: &str, prefix: &str) -> bool {
    code.starts_with(prefix)
}

impl Source for Snapshot {
    fn call(&self, k: &CallKey) -> Result<i64, FormulaError> {
        let net_of = |prefix: &str| -> i64 {
            self.balances
                .iter()
                .filter(|(c, _, _)| under(c, prefix))
                .map(|b| b.2)
                .sum()
        };
        let detail_of = |prefix: &str, debit: bool, class: Class| -> i64 {
            let mut per: BTreeMap<(String, Option<&vab_domain::ObjectId>), i64> = BTreeMap::new();
            for (c, o, n) in self.balances.iter().filter(|(c, o, _)| {
                under(c, prefix)
                    && match class {
                        Class::All => true,
                        Class::Long => {
                            !self
                                .loans
                                .iter()
                                .any(|(a, lo, _, _)| a == c && o.as_ref() == Some(lo))
                                && (o.as_ref().is_some_and(|o| self.long.contains(o))
                                    || self.long_accounts.iter().any(|a| under(c, a)))
                        }
                        Class::CashEq => self.cash_eq_accounts.iter().any(|a| under(c, a)),
                    }
            }) {
                let key = if o.is_some() {
                    (String::new(), o.as_ref())
                } else {
                    (c.clone(), None)
                };
                *per.entry(key).or_default() += n;
            }
            per.values()
                .map(|n| if debit { (*n).max(0) } else { (-*n).max(0) })
                .sum()
        };
        let detail = |prefix: &str, debit: bool| detail_of(prefix, debit, Class::All);
        let loan_long = |prefix: &str| -> i64 {
            let cut = vab_app::loans::plus_year(self.asof);
            self.loans
                .iter()
                .filter(|(a, _, _, _)| under(a, prefix))
                .map(|(_, _, bal, plans)| {
                    vab_app::loans::allocate(*bal, plans)
                        .iter()
                        .zip(plans)
                        .map(|(p, pl)| vab_app::loans::long_part(*p, pl, cut))
                        .sum::<i64>()
                })
                .sum()
        };
        let ps_of = |rows: &[(String, Option<String>, i64, i64)], debit: bool| -> i64 {
            rows.iter()
                .filter(|(c, contra, _, _)| {
                    under(c, &k.account)
                        && !contra
                            .as_ref()
                            .is_some_and(|x| k.exclude.iter().any(|e| under(x, e)))
                        && (k.only.is_empty()
                            || contra
                                .as_ref()
                                .is_some_and(|x| k.only.iter().any(|e| under(x, e))))
                })
                .map(|(_, _, d, cr)| if debit { *d } else { *cr })
                .sum()
        };
        let tagged = |debit: bool| -> i64 {
            if k.only.is_empty() && k.exclude.is_empty() {
                0
            } else {
                ps_of(&self.tagged, debit)
            }
        };
        Ok(match k.func {
            Func::DuNo => net_of(&k.account).max(0),
            Func::DuCo => (-net_of(&k.account)).max(0),
            Func::DuNoChiTiet => detail(&k.account, true),
            Func::DuCoChiTiet => detail(&k.account, false),
            Func::DuNoChiTietDH => detail_of(&k.account, true, Class::Long) + loan_long(&k.account),
            Func::DuCoChiTietDH => {
                detail_of(&k.account, false, Class::Long) + loan_long(&k.account)
            }
            Func::DuNoTDT => detail_of(&k.account, true, Class::CashEq),
            Func::PsNo => ps_of(&self.turnover, true) - tagged(true),
            Func::PsCo => ps_of(&self.turnover, false) - tagged(false),
            Func::MucThuChi => self
                .tagged
                .iter()
                .zip(&self.tagged_b03)
                .filter(|(_, b)| **b == k.account)
                .map(|(t, _)| t.2 - t.3)
                .sum(),
            Func::PsNoDGTG => ps_of(&self.fx, true),
            Func::PsCoDGTG => ps_of(&self.fx, false),
            Func::PsNoTL => ps_of(&self.disposal, true),
            Func::PsCoTL => ps_of(&self.disposal, false),
            Func::KqChuaKetChuyen => -self
                .balances
                .iter()
                .filter(|(c, _, _)| matches!(c.as_bytes().first(), Some(b'5'..=b'9')))
                .map(|b| b.2)
                .sum::<i64>(),
        })
    }
}

async fn snapshot<R: LedgerRead>(
    ledger: &R,
    restate: &Restate,
    asof: Date,
    from: Date,
    to: Date,
) -> Result<Snapshot, AppError> {
    let balances = ledger
        .code_balances(asof)
        .await?
        .into_iter()
        .map(|b| (b.code, b.object, b.net))
        .collect();
    let turnover = ledger
        .code_turnover(from, to)
        .await?
        .into_iter()
        .map(|t| (t.code, t.contra, t.debit, t.credit))
        .collect();
    let long = ledger.long_term_objects().await?.into_iter().collect();
    let loans = ledger.loan_plans(asof).await?;
    let (mut long_accounts, mut cash_eq_accounts) = (Vec::new(), Vec::new());
    for (code, class) in ledger.account_term_classes().await? {
        match class.as_str() {
            "long" => long_accounts.push(code),
            "cash_eq" => cash_eq_accounts.push(code),
            _ => {}
        }
    }
    let fx = ledger
        .fx_turnover(from, to)
        .await?
        .into_iter()
        .map(|t| (t.code, t.contra, t.debit, t.credit))
        .collect();
    let disposal = ledger
        .disposal_turnover(from, to)
        .await?
        .into_iter()
        .map(|t| (t.code, t.contra, t.debit, t.credit))
        .collect();
    let (mut tagged, mut tagged_b03) = (Vec::new(), Vec::new());
    for t in ledger.cash_item_turnover(from, to).await? {
        tagged.push((t.code, t.contra, t.debit, t.credit));
        tagged_b03.push(t.b03);
    }
    let mut snap = Snapshot {
        balances,
        turnover,
        long,
        long_accounts,
        cash_eq_accounts,
        loans,
        asof,
        fx,
        disposal,
        tagged,
        tagged_b03,
        entered: None,
        injected: None,
    };
    snap.restate(restate, from, to);
    let lai = restate.nhom.lai_da_tra(ledger, from, to).await?;
    restate.nhom.ap_dung(&mut snap, &lai);
    Ok(snap)
}

async fn flow_column<R: LedgerRead>(
    ledger: &R,
    restate: &Restate,
    code: &str,
    from: Date,
    to: Date,
    label: String,
) -> Result<(String, Snapshot), AppError> {
    let mut snap = snapshot(ledger, restate, to, from, to).await?;
    let mut marks: Vec<&str> = Vec::new();
    if from < restate.books_start {
        let figures = ledger.comparative_figures(code, from, to).await?;
        if !figures.is_empty() {
            let mut injected = Snapshot::empty(to);
            injected.restate(restate, from, to);
            snap.injected = Some(Box::new(injected));
            snap.entered = Some(figures.into_iter().map(|f| (f.code, f.amount)).collect());
            marks.push("nhập tay");
        } else if code == "B02" {
            let accounts = ledger.comparative_figures("TK", from, to).await?;
            if !accounts.is_empty() {
                marks.push("nhập tay");
            }
            for f in accounts {
                let (d, c) = if credit_natured(&f.code) {
                    (0, f.amount)
                } else {
                    (f.amount, 0)
                };
                snap.turnover.push((f.code, None, d, c));
            }
        }
    }
    if touches(&restate.effects, from, to, false) {
        marks.push("trình bày lại");
    }
    Ok((marked(label, &marks), snap))
}

fn marked(label: String, marks: &[&str]) -> String {
    if marks.is_empty() {
        label
    } else {
        format!("{label} ({})", marks.join(", "))
    }
}

async fn year_opening_snapshot<R: LedgerRead>(
    ledger: &R,
    restate: &Restate,
    year_start: Date,
    to: Date,
) -> Result<(String, Snapshot), AppError> {
    let before = year_start
        .checked_sub(Duration::days(1))
        .ok_or_else(|| AppError::internal("ngày"))?;
    let mut snap = snapshot(ledger, restate, before, before, before).await?;
    snap.balances.extend(
        ledger
            .opening_code_balances(year_start, to)
            .await?
            .into_iter()
            .map(|b| (b.code, b.object, b.net)),
    );
    let marks: &[&str] = if touches(&restate.effects, before, before, true) {
        &["trình bày lại"]
    } else {
        &[]
    };
    let label = marked(format!("Đầu năm {}", format_date(before)), marks);
    Ok((label, snap))
}

fn app(e: FormulaError) -> AppError {
    AppError::internal(format!("công thức báo cáo: {e}"))
}

fn minus_year(d: Date) -> Date {
    vab_domain::dates::year_before_end(d)
}

pub async fn run_statement<R: LedgerRead>(
    ledger: &R,
    catalog: &Catalog,
    code: &str,
    from: Date,
    to: Date,
) -> Result<StatementResult, AppError> {
    let restate = Restate::load(ledger, code, to, true).await?;
    run_with(ledger, catalog, &restate, code, from, to).await
}

pub async fn run_statement_as_reported<R: LedgerRead>(
    ledger: &R,
    catalog: &Catalog,
    code: &str,
    from: Date,
    to: Date,
) -> Result<StatementResult, AppError> {
    let restate = Restate::load(ledger, code, to, false).await?;
    run_with(ledger, catalog, &restate, code, from, to).await
}

async fn run_with<R: LedgerRead>(
    ledger: &R,
    catalog: &Catalog,
    restate: &Restate,
    code: &str,
    from: Date,
    to: Date,
) -> Result<StatementResult, AppError> {
    let def = catalog
        .statement(code)
        .ok_or_else(|| AppError::not_found(&format!("báo cáo {code}")))?;
    let (columns, snaps) = if def.kind == "balance" {
        let year_start = fiscal_year_start(ledger, to).await?;
        let (label, opening) = year_opening_snapshot(ledger, restate, year_start, to).await?;
        (
            vec![format!("Cuối kỳ {}", format_date(to)), label],
            vec![snapshot(ledger, restate, to, from, to).await?, opening],
        )
    } else {
        let mut cols = Vec::new();
        for (name, f, t) in [
            ("Kỳ này", from, to),
            (
                "Kỳ trước",
                vab_domain::dates::year_before(from),
                minus_year(to),
            ),
        ] {
            let label = format!("{name} {}..{}", format_date(f), format_date(t));
            cols.push(flow_column(ledger, restate, code, f, t, label).await?);
        }
        cols.into_iter().unzip()
    };
    assemble(
        catalog,
        &restate.nhom,
        code,
        (from, to),
        false,
        columns,
        snaps,
    )
}

pub async fn fiscal_year_start<R: LedgerRead>(ledger: &R, d: Date) -> Result<Date, AppError> {
    let m = ledger.report_settings().await?.fy_start_month;
    let year = vab_domain::period::fiscal_year_code_for(d, m);
    let ranges = vab_domain::period::fiscal_year_ranges(year, m).map_err(AppError::internal)?;
    Ok(ranges[0].0)
}

pub async fn run_interim_statement<R: LedgerRead>(
    ledger: &R,
    catalog: &Catalog,
    code: &str,
    from: Date,
    to: Date,
) -> Result<StatementResult, AppError> {
    let def = catalog
        .statement(code)
        .ok_or_else(|| AppError::not_found(&format!("báo cáo {code}")))?;
    let year_start = fiscal_year_start(ledger, to).await?;
    if from > to || from < year_start {
        return Err(AppError::bad_request(
            "invalid_input",
            format!(
                "Báo cáo giữa niên độ: kỳ phải nằm trong năm tài chính chứa ngày kết thúc (bắt đầu {}) và ngày bắt đầu không sau ngày kết thúc.",
                format_date(year_start)
            ),
        ));
    }
    let restate = Restate::load(ledger, code, to, true).await?;
    let (columns, snaps, shown_from) = if def.kind == "balance" {
        let (label, opening) = year_opening_snapshot(ledger, &restate, year_start, to).await?;
        (
            vec![format!("Cuối kỳ {}", format_date(to)), label],
            vec![
                snapshot(ledger, &restate, to, year_start, to).await?,
                opening,
            ],
            year_start,
        )
    } else {
        let quarter = code == "B02";
        let mut ranges = Vec::new();
        if quarter {
            ranges.push(("Quý này năm nay", from, to));
            ranges.push((
                "Quý này năm trước",
                vab_domain::dates::year_before(from),
                minus_year(to),
            ));
        }
        ranges.push(("Lũy kế năm nay", year_start, to));
        ranges.push((
            "Lũy kế năm trước",
            vab_domain::dates::year_before(year_start),
            minus_year(to),
        ));
        let mut cols = Vec::new();
        for (name, f, t) in ranges {
            let label = format!("{name} {}..{}", format_date(f), format_date(t));
            cols.push(flow_column(ledger, &restate, code, f, t, label).await?);
        }
        let (columns, snaps) = cols.into_iter().unzip();
        (columns, snaps, if quarter { from } else { year_start })
    };
    assemble(
        catalog,
        &restate.nhom,
        code,
        (shown_from, to),
        true,
        columns,
        snaps,
    )
}

fn assemble(
    catalog: &Catalog,
    nhom: &nhom_tk::NhomTk,
    code: &str,
    (from, to): (Date, Date),
    interim: bool,
    columns: Vec<String>,
    snaps: Vec<Snapshot>,
) -> Result<StatementResult, AppError> {
    let def = catalog
        .statement(code)
        .ok_or_else(|| AppError::not_found(&format!("báo cáo {code}")))?;
    let parsed: Vec<(String, Formula)> = def
        .indicators
        .iter()
        .map(|i| {
            let src = if code == "B03" && vab_app::cash_item::B03_LEAVES.contains(&i.code.as_str())
            {
                format!("({}) + MucThuChi({})", i.formula, i.code)
            } else {
                i.formula.clone()
            };
            Formula::parse(&nhom.dich(&src))
                .map(|f| (i.code.clone(), f))
                .map_err(|e| AppError::internal(format!("chỉ tiêu {}: {e}", i.code)))
        })
        .collect::<Result<_, _>>()?;
    let _ = needed_calls(&parsed);
    let mut per_col: Vec<BTreeMap<String, i64>> = Vec::new();
    for s in &snaps {
        per_col.push(s.values(&parsed)?);
    }
    let formulas: HashMap<&str, &Formula> = parsed.iter().map(|(c, f)| (c.as_str(), f)).collect();
    let rows: Vec<StatementRow> = def
        .indicators
        .iter()
        .map(|i| {
            let values: Vec<i64> = per_col.iter().map(|m| m[&i.code]).collect();
            let mut trace: Vec<StatementSource> = Vec::new();
            if let Some(f) = formulas.get(i.code.as_str()) {
                let mut seen_calls: Vec<CallKey> = Vec::new();
                for k in f.calls() {
                    if seen_calls.contains(&k) {
                        continue;
                    }
                    let vals = snaps
                        .iter()
                        .map(|s| s.call(&k))
                        .collect::<Result<Vec<i64>, FormulaError>>()
                        .map_err(app)?;
                    trace.push(nhom_tk::hien(StatementSource {
                        kind: "call".into(),
                        func: k.func.name().into(),
                        account: k.account.clone(),
                        exclude: k.exclude.clone(),
                        only: k.only.clone(),
                        code: String::new(),
                        values: vals,
                    }));
                    seen_calls.push(k);
                }
                let mut seen_refs: Vec<String> = Vec::new();
                for r in f.refs() {
                    if seen_refs.contains(&r) {
                        continue;
                    }
                    trace.push(StatementSource {
                        kind: "ref".into(),
                        func: String::new(),
                        account: String::new(),
                        exclude: Vec::new(),
                        only: Vec::new(),
                        code: r.clone(),
                        values: per_col
                            .iter()
                            .map(|m| m.get(&r).copied().unwrap_or(0))
                            .collect(),
                    });
                    seen_refs.push(r);
                }
            }
            Ok(StatementRow {
                code: i.code.clone(),
                name: i.name.clone(),
                level: i.level,
                hidden: (i.level >= 2 || i.hide_when_zero) && values.iter().all(|v| *v == 0),
                values,
                formula: i.formula.clone(),
                trace,
            })
        })
        .collect::<Result<_, AppError>>()?;
    let by_code: HashMap<&str, &StatementRow> = rows.iter().map(|r| (r.code.as_str(), r)).collect();
    let mut checks: Vec<CheckResult> = def
        .checks
        .iter()
        .map(|c| {
            let l = by_code.get(c.left.as_str()).map_or(0, |r| r.values[0]);
            let r = by_code.get(c.right.as_str()).map_or(0, |r| r.values[0]);
            CheckResult {
                name: c.name.clone(),
                left: l,
                right: r,
                ok: l == r,
            }
        })
        .collect();
    if def.kind == "balance"
        && let Some(s) = snaps.first()
    {
        checks.extend(opposite_balances(&parsed, s));
    }
    checks.extend(nhom.canh_bao(code, &snaps));
    Ok(StatementResult {
        code: code.to_owned(),
        name: if interim {
            format!("{} — giữa niên độ (dạng đầy đủ)", def.name)
        } else {
            def.name.clone()
        },
        columns,
        rows,
        checks,
        rule_package: catalog.code.clone(),
        rule_package_version: catalog.version.clone(),
        review_status: catalog.review_status.clone(),
        from: format_date(from),
        to: format_date(to),
        interim,
        short: false,
        simulated: None,
    })
}

fn grouped(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut o = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            o.push('.');
        }
        o.push(ch);
    }
    if n < 0 { format!("-{o}") } else { o }
}

fn opposite_balances(parsed: &[(String, Formula)], s: &Snapshot) -> Vec<CheckResult> {
    use std::collections::BTreeSet;
    let mut used: BTreeMap<String, (bool, bool, BTreeSet<String>, bool)> = BTreeMap::new();
    for (code, f) in parsed {
        for k in f.calls() {
            let (debit, detail) = match k.func {
                Func::DuNo => (true, false),
                Func::DuCo => (false, false),
                Func::DuNoChiTiet | Func::DuNoChiTietDH | Func::DuNoTDT => (true, true),
                Func::DuCoChiTiet | Func::DuCoChiTietDH => (false, true),
                _ => continue,
            };
            let e = used.entry(k.account.clone()).or_default();
            if debit {
                e.0 = true
            } else {
                e.1 = true
            }
            e.2.insert(code.clone());
            e.3 |= detail;
        }
    }
    let mut out = Vec::new();
    for (acc, (d, c, codes, detail)) in used {
        if d == c {
            continue;
        }
        let (other, func) = if d {
            (
                "Có",
                if detail {
                    Func::DuCoChiTiet
                } else {
                    Func::DuCo
                },
            )
        } else {
            (
                "Nợ",
                if detail {
                    Func::DuNoChiTiet
                } else {
                    Func::DuNo
                },
            )
        };
        let key = crate::formula::CallKey {
            func,
            account: acc.clone(),
            exclude: vec![],
            only: vec![],
        };
        let lost = s.call(&key).unwrap_or(0);
        if lost == 0 {
            continue;
        }
        out.push(CheckResult {
            name: format!(
                "Số dư ngược chiều: TK {acc} dư {other} {} không lên chỉ tiêu nào (mã {}); kiểm tra bút toán hoặc phân loại lại",
                grouped(lost),
                codes.into_iter().collect::<Vec<_>>().join(", ")
            ),
            left: lost,
            right: 0,
            ok: false,
        });
    }
    out
}
