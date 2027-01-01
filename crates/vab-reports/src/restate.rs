use crate::statements::{StatementResult, run_statement, run_statement_as_reported};
use serde::Serialize;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::comparative::{RetroEffect, RetroLine, RetroObject, posted_account};
use vab_app::ledger_read::LedgerRead;
use vab_catalog::Catalog;
use vab_domain::dates::format_date;
use vab_domain::period::fiscal_year_code_for;

pub(crate) async fn effects_by<R: LedgerRead>(
    ledger: &R,
    to: Date,
) -> Result<Vec<RetroEffect>, AppError> {
    let mut e = ledger.retro_effects().await?;
    e.retain(|x| x.posting_date <= to);
    Ok(e)
}

pub(crate) struct Side<'a> {
    pub(crate) code: &'a str,
    pub(crate) object: Option<&'a RetroObject>,
    pub(crate) contra: &'a str,
    pub(crate) debit: i64,
    pub(crate) credit: i64,
}

fn account(code: &str, keep_result: bool) -> &str {
    if keep_result {
        code
    } else {
        posted_account(code)
    }
}

fn sides(lines: &[RetroLine], sign: i64, keep_result: bool) -> Vec<Side<'_>> {
    let mut out = Vec::with_capacity(lines.len() * 2);
    for l in lines {
        let (d, k) = (
            account(&l.debit, keep_result),
            account(&l.credit, keep_result),
        );
        out.push(Side {
            code: d,
            object: l.debit_object.as_ref(),
            contra: k,
            debit: sign * l.amount,
            credit: 0,
        });
        out.push(Side {
            code: k,
            object: l.credit_object.as_ref(),
            contra: d,
            debit: 0,
            credit: sign * l.amount,
        });
    }
    out
}

pub(crate) fn balance_sides(
    effects: &[RetroEffect],
    asof: Date,
    fy_start_month: u8,
) -> Vec<Side<'_>> {
    effects
        .iter()
        .filter(|e| e.error_date <= asof && e.posting_date > asof)
        .flat_map(|e| {
            let same = fiscal_year_code_for(e.error_date, fy_start_month)
                == fiscal_year_code_for(asof, fy_start_month);
            sides(&e.original, 1, same)
        })
        .collect()
}

pub(crate) fn turnover_sides(effects: &[RetroEffect], from: Date, to: Date) -> Vec<Side<'_>> {
    let within = |d: Date| from <= d && d <= to;
    let mut out = Vec::new();
    for e in effects {
        if within(e.error_date) {
            out.extend(sides(&e.original, 1, true));
        }
        if within(e.posting_date) {
            out.extend(sides(&e.posted, -1, true));
        }
    }
    out
}

pub(crate) fn touches(effects: &[RetroEffect], from: Date, to: Date, balance: bool) -> bool {
    effects.iter().any(|e| {
        if balance {
            e.error_date <= to && e.posting_date > to
        } else {
            from <= e.error_date && e.error_date <= to
        }
    })
}

pub fn credit_natured(code: &str) -> bool {
    code.starts_with("51") || code.starts_with('7')
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RestatedRow {
    pub code: String,
    pub name: String,
    pub reported: i64,
    pub adjustment: i64,
    pub restated: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RestatedStatement {
    pub code: String,
    pub name: String,
    pub column: String,
    pub rows: Vec<RestatedRow>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RestatedItem {
    pub code: String,
    pub description: String,
    pub error_date: String,
    pub posting_date: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RestatementNote {
    pub from: String,
    pub to: String,
    pub items: Vec<RestatedItem>,
    pub statements: Vec<RestatedStatement>,
}

pub async fn restatement_note<R: LedgerRead>(
    ledger: &R,
    catalog: &Catalog,
    from: Date,
    to: Date,
) -> Result<RestatementNote, AppError> {
    let effects = effects_by(ledger, to).await?;
    let mut statements = Vec::new();
    if !effects.is_empty() {
        for code in ["B01", "B02", "B03G"] {
            if catalog.statement(code).is_none() {
                continue;
            }
            let after = run_statement(ledger, catalog, code, from, to).await?;
            let before = run_statement_as_reported(ledger, catalog, code, from, to).await?;
            let rows = changed(&before, &after);
            if !rows.is_empty() {
                statements.push(RestatedStatement {
                    code: code.to_owned(),
                    name: after.name.clone(),
                    column: before.columns.get(1).cloned().unwrap_or_default(),
                    rows,
                });
            }
        }
    }
    let items = effects
        .iter()
        .filter(|e| e.posting_date >= from)
        .map(|e| RestatedItem {
            code: e.code.clone(),
            description: e.description.clone(),
            error_date: format_date(e.error_date),
            posting_date: format_date(e.posting_date),
        })
        .collect();
    Ok(RestatementNote {
        from: format_date(from),
        to: format_date(to),
        items,
        statements,
    })
}

fn changed(before: &StatementResult, after: &StatementResult) -> Vec<RestatedRow> {
    let old: BTreeMap<&str, i64> = before
        .rows
        .iter()
        .map(|r| (r.code.as_str(), r.values.get(1).copied().unwrap_or(0)))
        .collect();
    after
        .rows
        .iter()
        .filter_map(|r| {
            let restated = r.values.get(1).copied().unwrap_or(0);
            let reported = old.get(r.code.as_str()).copied().unwrap_or(0);
            (restated != reported).then(|| RestatedRow {
                code: r.code.clone(),
                name: r.name.clone(),
                reported,
                adjustment: restated - reported,
                restated,
            })
        })
        .collect()
}
