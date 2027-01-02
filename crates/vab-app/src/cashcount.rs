use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::VoucherId;
use vab_domain::dates::serde_date;

pub const DENOMINATIONS: [i64; 12] = [
    500_000, 200_000, 100_000, 50_000, 20_000, 10_000, 5_000, 2_000, 1_000, 500, 200, 100,
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct DenomLine {
    pub denom: i64,
    pub qty: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CashCountInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-11-30")]
    pub date: Date,
    pub gl_account: String,
    #[serde(default)]
    pub denominations: Vec<DenomLine>,
    #[serde(default)]
    pub other_amount: i64,
    #[serde(default)]
    pub surplus_account: Option<String>,
    #[serde(default)]
    pub shortage_account: Option<String>,
    #[serde(default)]
    pub counter: String,
    #[serde(default)]
    pub treasurer: String,
    #[serde(default)]
    pub accountant: String,
    #[serde(default)]
    pub explanation: String,
    #[serde(default)]
    pub resolution: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CashCancelInput {
    pub reason: String,
    #[serde(default, with = "crate::stock::serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date, example = "2026-12-01")]
    pub date: Option<Date>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CashCountView {
    pub id: i64,
    pub count_no: String,
    pub date: String,
    pub gl_account: String,
    pub status: String,
    pub denominations: Vec<DenomLine>,
    pub other_amount: i64,
    pub counted: i64,
    pub book_balance: i64,
    pub difference: i64,
    pub book_now: i64,
    pub stale: bool,
    pub surplus_account: String,
    pub shortage_account: String,
    pub counter: String,
    pub treasurer: String,
    pub accountant: String,
    pub explanation: String,
    pub resolution: String,
    pub voucher_id: Option<VoucherId>,
    pub voucher_no: Option<String>,
    pub cancel_reason: String,
    pub created_by: String,
    pub created_at: String,
    pub confirmed_by: Option<String>,
    pub confirmed_at: Option<String>,
    pub cancelled_by: Option<String>,
    pub cancelled_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CashBookBalance {
    pub gl_account: String,
    pub date: String,
    pub balance: i64,
}
