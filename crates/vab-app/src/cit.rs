use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CitSetting {
    pub rate_bp: i64,
    pub acct_expense: String,
    pub acct_payable: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CitAdjustmentInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-31")]
    pub date: Date,
    pub direction: String,
    pub amount: i64,
    pub reason: String,
    #[serde(default)]
    pub category: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CitAdjustmentView {
    pub id: i64,
    pub date: String,
    pub direction: String,
    pub amount: i64,
    pub reason: String,
    pub category: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CitRunInput {
    pub year: i32,
    pub period: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CitLossUse {
    pub year: i32,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CitRunView {
    pub id: i64,
    pub year: i32,
    pub period: String,
    pub from: String,
    pub to: String,
    pub accounting_profit: i64,
    pub add_total: i64,
    pub sub_total: i64,
    pub loss_used: i64,
    pub taxable_income: i64,
    pub rate_bp: i64,
    pub tax_ytd: i64,
    pub paid_before: i64,
    pub due: i64,
    pub voucher_no: Option<String>,
    pub status: String,
    pub losses: Vec<CitLossUse>,
    pub loss_carried: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CitLossYear {
    pub year: i32,
    pub amount: i64,
    pub used_before: i64,
    pub used_now: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CitReturnInputs {
    pub year: i32,
    pub profit: i64,
    pub rate_bp: i64,
    pub adjustments: Vec<CitAdjustmentView>,
    pub losses: Vec<CitLossYear>,
    pub year_run: Option<CitRunView>,
    pub provisional_recorded: i64,
}
