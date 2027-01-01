use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct DeferredRevenueInput {
    #[serde(default)]
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub object_code: String,
    #[serde(default)]
    pub deferred_account: String,
    pub revenue_account: String,
    pub amount: i64,
    pub months: u32,
    pub start_month: String,
    #[serde(default)]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DeferredMonth {
    pub month: String,
    pub amount: i64,
    pub state: String,
    pub voucher_no: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DeferredRevenue {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub object_code: String,
    pub deferred_account: String,
    pub revenue_account: String,
    pub amount: i64,
    pub months: u32,
    pub start_month: String,
    pub status: String,
    pub stopped_month: String,
    pub note: String,
    pub version: i64,
    pub before_books: i64,
    pub posted: i64,
    pub remaining: i64,
    pub schedule: Vec<DeferredMonth>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct DeferredStatusInput {
    pub status: String,
    #[serde(default)]
    pub month: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DeferredRunLine {
    pub code: String,
    pub name: String,
    pub month: String,
    pub deferred_account: String,
    pub revenue_account: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DeferredRunView {
    pub month: String,
    pub lines: Vec<DeferredRunLine>,
    pub total: i64,
    pub vouchers: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DeferredRunRecord {
    pub month: String,
    pub items: u32,
    pub total: i64,
    pub vouchers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DeferredCheck {
    pub account: String,
    pub schedule: i64,
    pub ledger: i64,
    pub difference: i64,
}

pub fn split(amount: i64, months: u32) -> Vec<i64> {
    if months == 0 {
        return vec![];
    }
    let n = i64::from(months);
    let base = amount / n;
    let mut v = vec![base; months as usize];
    if let Some(last) = v.last_mut() {
        *last = amount - base * (n - 1);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn the_last_month_takes_the_rest() {
        assert_eq!(split(1_000, 3), vec![333, 333, 334]);
        assert_eq!(split(1_200, 12).iter().sum::<i64>(), 1_200);
        assert!(split(5, 0).is_empty());
    }
}
