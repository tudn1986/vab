use serde::{Deserialize, Serialize};
pub use vab_domain::stagecost::ELEMENTS;

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StageStepInput {
    pub name: String,
    pub cost_object: String,
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub material_at: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StageRouteInput {
    #[serde(default)]
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    #[serde(default = "yes")]
    pub active: bool,
    pub steps: Vec<StageStepInput>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct StageStepView {
    pub id: i64,
    pub seq: i64,
    pub name: String,
    pub cost_object: String,
    pub cost_object_name: String,
    pub item: String,
    pub material_at: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StageRouteView {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub note: String,
    pub active: bool,
    pub last_month: String,
    pub steps: Vec<StageStepView>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StageQtyInput {
    pub step_id: i64,
    #[serde(default)]
    pub completed: String,
    #[serde(default)]
    pub wip_qty: String,
    #[serde(default)]
    pub wip_method: String,
    #[serde(default)]
    pub wip_percent: String,
    #[serde(default)]
    pub wip_amount: i64,
    #[serde(default)]
    pub stocked_qty: String,
    #[serde(default)]
    pub warehouse: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StageRunInput {
    pub route_id: i64,
    pub month: String,
    pub steps: Vec<StageQtyInput>,
    #[serde(default)]
    pub acct_wip: String,
    #[serde(default)]
    pub acct_finished: String,
    #[serde(default)]
    pub memo: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StageCostCell {
    pub origin: i64,
    pub element: String,
    pub opening: i64,
    pub added: i64,
    pub wip: i64,
    pub stocked: i64,
    pub moved: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StageRunStep {
    pub step_id: i64,
    pub seq: i64,
    pub name: String,
    pub cost_object: String,
    pub item: String,
    pub wip_open_qty: String,
    pub received_qty: String,
    pub completed: String,
    pub wip_qty: String,
    pub wip_percent: String,
    pub wip_method: String,
    pub stocked_qty: String,
    pub warehouse: String,
    pub receipt_move_id: Option<i64>,
    pub lines: Vec<crate::prodcost::ProdCostLine>,
    pub direct_wip: i64,
    pub cells: Vec<StageCostCell>,
    pub opening: i64,
    pub added: i64,
    pub received: i64,
    pub wip: i64,
    pub finished: i64,
    pub unit_cost: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StageRunView {
    pub id: i64,
    pub route_id: i64,
    pub route_code: String,
    pub route_name: String,
    pub month: String,
    pub acct_wip: String,
    pub acct_finished: String,
    pub memo: String,
    pub steps: Vec<StageRunStep>,
    pub voucher_id: Option<String>,
    pub voucher_no: Option<String>,
    pub status: String,
    pub cancel_reason: String,
    pub warnings: Vec<String>,
}
