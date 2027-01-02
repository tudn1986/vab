use serde::Serialize;
use std::collections::HashMap;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;
use vab_domain::dates::format_date;
use vab_domain::{DimId, DimKind};

pub const UNASSIGNED: &str = "(Chưa gắn)";

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DimensionAccountRow {
    pub account_code: String,
    pub account_name: String,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DimensionGroup {
    pub dim: Option<DimId>,
    pub code: String,
    pub name: String,
    pub rows: Vec<DimensionAccountRow>,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DimensionReport {
    pub kind: DimKind,
    pub kind_label: String,
    pub from: String,
    pub to: String,
    pub prefix: String,
    pub groups: Vec<DimensionGroup>,
    pub total_debit: i64,
    pub total_credit: i64,
}

pub async fn by_dimension<R: LedgerRead>(
    r: &R,
    kind: DimKind,
    prefix: &str,
    from: Date,
    to: Date,
) -> Result<DimensionReport, AppError> {
    let names: HashMap<String, String> = r.account_names().await?.into_iter().collect();
    let mut groups: Vec<DimensionGroup> = Vec::new();
    for t in r.dimension_turnover(kind, prefix, from, to).await? {
        if t.debit == 0 && t.credit == 0 {
            continue;
        }
        let at = match groups.iter().position(|g| g.dim == t.dim) {
            Some(i) => i,
            None => {
                groups.push(DimensionGroup {
                    dim: t.dim,
                    code: t.dim_code.clone(),
                    name: if t.dim.is_some() {
                        t.dim_name.clone()
                    } else {
                        UNASSIGNED.to_owned()
                    },
                    rows: Vec::new(),
                    debit: 0,
                    credit: 0,
                });
                groups.len() - 1
            }
        };
        let g = &mut groups[at];
        g.debit += t.debit;
        g.credit += t.credit;
        g.rows.push(DimensionAccountRow {
            account_name: names.get(&t.account_code).cloned().unwrap_or_default(),
            account_code: t.account_code,
            debit: t.debit,
            credit: t.credit,
        });
    }
    groups.sort_by(|a, b| {
        (a.dim.is_none(), a.code.to_lowercase()).cmp(&(b.dim.is_none(), b.code.to_lowercase()))
    });
    let total_debit = groups.iter().map(|g| g.debit).sum();
    let total_credit = groups.iter().map(|g| g.credit).sum();
    Ok(DimensionReport {
        kind,
        kind_label: kind.label().to_owned(),
        from: format_date(from),
        to: format_date(to),
        prefix: prefix.to_owned(),
        groups,
        total_debit,
        total_credit,
    })
}
