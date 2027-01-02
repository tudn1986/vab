use crate::prodcost::ProdCostLine;
use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct JobCostInput {
    pub kind: String,
    pub code: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-11-30")]
    pub date: Date,
    pub wip_close: i64,
    #[serde(default)]
    pub acct_wip: Option<String>,
    #[serde(default)]
    pub acct_finished: Option<String>,
    #[serde(default)]
    pub qty: Option<String>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub outputs: Vec<crate::prodcost::ProdOutputInput>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct JobCostView {
    pub id: i64,
    pub kind: String,
    pub code: String,
    pub name: String,
    pub date: String,
    pub acct_wip: String,
    pub acct_finished: String,
    pub wip_balance: i64,
    pub lines: Vec<ProdCostLine>,
    pub pool: i64,
    pub total_cost: i64,
    pub wip_close: i64,
    pub finished: i64,
    pub qty: String,
    pub unit_cost: Option<i64>,
    pub memo: String,
    pub voucher_no: Option<String>,
    pub status: String,
    pub cancel_reason: String,
    pub outputs: Vec<crate::prodcost::ProdOutputView>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct JobCostRow {
    pub code: String,
    pub name: String,
    pub active: bool,
    pub order_no: Option<String>,
    pub order_amount: Option<i64>,
    pub material: i64,
    pub labor: i64,
    pub machine: i64,
    pub overhead: i64,
    pub direct_wip: i64,
    pub total_cost: i64,
    pub wip_balance: i64,
    pub finished: i64,
    pub revenue: i64,
    pub margin: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct JobCostSummary {
    pub kind: String,
    pub to_date: String,
    pub rows: Vec<JobCostRow>,
}
