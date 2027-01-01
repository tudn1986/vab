use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ProdOutputInput {
    pub code: String,
    pub qty: String,
    #[serde(default)]
    pub coef: Option<String>,
    #[serde(default)]
    pub warehouse: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ProdCostInput {
    pub month: String,
    pub wip_close: i64,
    #[serde(default)]
    pub acct_wip: Option<String>,
    #[serde(default)]
    pub acct_finished: Option<String>,
    pub outputs: Vec<ProdOutputInput>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ProdCostLine {
    pub account: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ProdOutputView {
    pub code: String,
    pub qty: String,
    pub coef: String,
    pub total: i64,
    pub unit: i64,
    pub warehouse: Option<String>,
    pub receipt_move_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ProdCostView {
    pub id: i64,
    pub month: String,
    pub acct_wip: String,
    pub acct_finished: String,
    pub wip_balance: i64,
    pub lines: Vec<ProdCostLine>,
    pub pool: i64,
    pub total_cost: i64,
    pub wip_close: i64,
    pub finished: i64,
    pub outputs: Vec<ProdOutputView>,
    pub voucher_no: Option<String>,
    pub status: String,
    #[serde(default)]
    pub warnings: Vec<String>,
}
