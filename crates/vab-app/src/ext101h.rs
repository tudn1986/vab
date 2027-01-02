use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct MergeInput {
    pub into: String,
    #[serde(with = "vab_domain::dates::serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-12-31")]
    pub date: time::Date,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub transit: Option<String>,
    #[serde(default)]
    pub preview: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MergeBalance {
    pub account: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MergeRef {
    pub label: String,
    pub count: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MergeView {
    pub kind: String,
    pub from_code: String,
    pub into_code: String,
    pub date: String,
    pub reason: String,
    pub vouchers: Vec<String>,
    pub moved: usize,
    pub merged_by: String,
    pub merged_at: String,
    #[serde(default)]
    pub balances: Vec<MergeBalance>,
    #[serde(default)]
    pub refs: Vec<MergeRef>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CurrencyInput {
    pub code: String,
    pub name: String,
    #[serde(default = "two")]
    pub minor_units: u8,
    #[serde(default)]
    pub conversion: Option<String>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn two() -> u8 {
    2
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct ClosingPair {
    pub from: Vec<String>,
    pub to: String,
    pub memo: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ClosingRulesInput {
    #[serde(default)]
    pub pairs: Vec<ClosingPair>,
    #[serde(default)]
    pub reset: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OrderProfitRow {
    pub returns: i64,
    pub order_id: i64,
    pub order_no: String,
    pub date: String,
    pub status: String,
    pub partner: String,
    pub partner_name: String,
    pub order_net: i64,
    pub revenue: i64,
    pub cogs: i64,
    pub profit: i64,
    pub uncosted: i64,
    pub documents: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct VoucherDueInput {
    #[serde(default)]
    pub due_date: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct VoucherDueView {
    pub voucher_id: String,
    pub doc_date: String,
    pub due_date: String,
    pub term_days: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ClosingRulesView {
    pub pairs: Vec<ClosingPair>,
    pub defaults: Vec<ClosingPair>,
    pub result: String,
    pub retained: String,
    pub custom: bool,
    pub updated_by: Option<String>,
    pub updated_at: Option<String>,
}
