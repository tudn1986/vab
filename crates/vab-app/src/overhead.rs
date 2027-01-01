use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OverheadWeight {
    pub code: String,
    #[serde(default)]
    pub weight: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OverheadInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-11-01")]
    pub from: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-11-30")]
    pub to: Date,
    pub kind: String,
    pub basis: String,
    #[serde(default)]
    pub accounts: Vec<String>,
    #[serde(default)]
    pub targets: Vec<OverheadWeight>,
    #[serde(default)]
    pub fixed_accounts: Vec<String>,
    #[serde(default)]
    pub capacity: String,
    #[serde(default)]
    pub acct_wip: String,
    #[serde(default)]
    pub acct_idle: String,
    #[serde(default)]
    pub memo: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct OverheadSource {
    pub account: String,
    pub name: String,
    pub amount: i64,
    pub fixed: bool,
    pub idle: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct OverheadTarget {
    pub code: String,
    pub name: String,
    pub weight: i64,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct OverheadView {
    pub id: i64,
    pub kind: String,
    pub from: String,
    pub to: String,
    pub basis: String,
    pub capacity: String,
    pub acct_wip: String,
    pub acct_idle: String,
    pub memo: String,
    pub sources: Vec<OverheadSource>,
    pub targets: Vec<OverheadTarget>,
    pub total: i64,
    pub idle: i64,
    pub allocated: i64,
    pub voucher_id: Option<String>,
    pub voucher_no: Option<String>,
    pub status: String,
    pub cancel_reason: String,
}

pub fn units4(s: &str) -> Option<i64> {
    let s = s.trim();
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    if int.is_empty()
        || frac.len() > 4
        || !int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let int: i64 = int.parse().ok()?;
    let frac: i64 = format!("{frac:0<4}").parse().ok()?;
    int.checked_mul(10_000)?.checked_add(frac)
}

pub fn idle_part(amount: i64, capacity: Option<i64>) -> i64 {
    const FULL: i128 = 1_000_000;
    let Some(cap) = capacity.map(i128::from).filter(|c| *c < FULL) else {
        return 0;
    };
    if amount <= 0 {
        return 0;
    }
    let num = i128::from(amount) * (FULL - cap);
    i64::try_from((num + FULL / 2) / FULL).unwrap_or(0)
}

pub fn spread(sources: &[i64], weights: &[i64]) -> Vec<Vec<i64>> {
    sources
        .iter()
        .map(|s| {
            let part = crate::cost_alloc::split_by_weight(s.abs(), weights);
            part.into_iter()
                .map(|p| if *s < 0 { -p } else { p })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_overhead_below_normal_capacity_stays_out_of_the_cost() {
        assert_eq!(units4("80"), Some(800_000));
        assert_eq!(units4("72.5"), Some(725_000));
        assert_eq!(units4("-1"), None);
        assert_eq!(units4("1.23456"), None);
        assert_eq!(idle_part(100_000_000, units4("80")), 20_000_000);
        assert_eq!(idle_part(100_000_000, units4("120")), 0);
        assert_eq!(idle_part(100_000_000, None), 0);
    }

    #[test]
    fn every_account_is_spread_in_full() {
        let m = spread(&[100, -10], &[1, 1, 1]);
        assert_eq!(m[0].iter().sum::<i64>(), 100);
        assert_eq!(m[1].iter().sum::<i64>(), -10);
        assert_eq!(m[0], vec![34, 33, 33]);
    }
}
