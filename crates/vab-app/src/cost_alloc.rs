use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;
use vab_domain::{DimId, DimKind};

pub const COST_PREFIXES: [&str; 5] = ["632", "635", "641", "642", "811"];
pub const FULL: i64 = 10_000;

pub fn split_by_weight(total: i64, weights: &[i64]) -> Vec<i64> {
    let sum: i128 = weights.iter().map(|w| i128::from((*w).max(0))).sum();
    if sum == 0 || total <= 0 {
        return vec![0; weights.len()];
    }
    let mut out = Vec::with_capacity(weights.len());
    let mut rest: Vec<(i128, usize)> = Vec::with_capacity(weights.len());
    let mut given = 0i64;
    for (i, w) in weights.iter().enumerate() {
        let x = i128::from(total) * i128::from((*w).max(0));
        let part = i64::try_from(x / sum).unwrap_or(0);
        given += part;
        out.push(part);
        rest.push((x % sum, i));
    }
    rest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let left = usize::try_from(total - given).unwrap_or(0);
    for (_, i) in rest.into_iter().take(left) {
        out[i] += 1;
    }
    out
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct AllocRatio {
    #[schema(value_type = String, format = Uuid)]
    pub dim: DimId,
    pub ratio: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AllocCostInput {
    pub account: String,
    #[serde(default)]
    pub percent: Option<i64>,
    #[serde(default)]
    pub ratios: Vec<AllocRatio>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CostAllocInput {
    pub code: String,
    pub name: String,
    pub kind: DimKind,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-01")]
    pub from: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-31")]
    pub to: Date,
    pub basis: String,
    #[serde(default)]
    pub note: String,
    pub ratios: Vec<AllocRatio>,
    pub costs: Vec<AllocCostInput>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct AllocSource {
    pub account: String,
    pub name: String,
    pub amount: i64,
    pub used_in: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct AllocBasisRow {
    pub dim: String,
    pub code: String,
    pub name: String,
    pub value: i64,
    pub ratio: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AllocLineView {
    pub dim: String,
    pub code: String,
    pub name: String,
    pub ratio: i64,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AllocCostView {
    pub account: String,
    pub account_name: String,
    pub source: i64,
    pub source_now: i64,
    pub percent: i64,
    pub amount: i64,
    pub lines: Vec<AllocLineView>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CostAllocView {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub kind: DimKind,
    pub kind_label: String,
    pub from: String,
    pub to: String,
    pub basis: String,
    pub note: String,
    pub total: i64,
    pub stale: bool,
    pub costs: Vec<AllocCostView>,
    pub version: i64,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct AllocReportRow {
    pub dim: String,
    pub code: String,
    pub name: String,
    pub revenue: i64,
    pub direct_cost: i64,
    pub allocated: i64,
    pub result: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AllocReport {
    pub kind: DimKind,
    pub kind_label: String,
    pub from: String,
    pub to: String,
    pub rows: Vec<AllocReportRow>,
    pub total: AllocReportRow,
    pub sheets: Vec<String>,
    pub warnings: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_always_add_up() {
        assert_eq!(split_by_weight(100, &[1, 1, 1]), [34, 33, 33]);
        assert_eq!(split_by_weight(10, &[2_550, 7_450]), [3, 7]);
        assert_eq!(split_by_weight(1, &[5_000, 5_000]), [1, 0]);
        assert_eq!(split_by_weight(0, &[1, 2]), [0, 0]);
        assert_eq!(split_by_weight(10, &[0, 0]), [0, 0]);
        assert_eq!(split_by_weight(FULL, &[1, 2, 4]).iter().sum::<i64>(), FULL);
        let big = split_by_weight(9_000_000_000_000_001, &[3_333, 3_333, 3_334]);
        assert_eq!(big.iter().sum::<i64>(), 9_000_000_000_000_001);
    }
}
