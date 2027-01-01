use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssemblyLineInput {
    pub item: String,
    pub warehouse: String,
    pub qty: String,
    #[serde(default)]
    pub weight: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssemblyInput {
    pub kind: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-11-27")]
    pub date: Date,
    pub inputs: Vec<AssemblyLineInput>,
    pub outputs: Vec<AssemblyLineInput>,
    #[serde(default)]
    pub transit_account: Option<String>,
    #[serde(default)]
    pub extra_cost: i64,
    #[serde(default)]
    pub extra_account: Option<String>,
    #[serde(default)]
    pub extra_object: Option<String>,
    #[serde(default)]
    pub memo: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssemblyCompleteInput {
    #[serde(default, with = "crate::stock::serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date, example = "2026-11-30")]
    pub date: Option<Date>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssemblyLineView {
    pub line_no: i64,
    pub role: String,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse: String,
    pub qty: String,
    pub weight: String,
    pub amount: Option<i64>,
    pub move_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssemblyView {
    pub id: i64,
    pub kind: String,
    pub doc_no: String,
    pub date: String,
    pub status: String,
    pub transit_account: String,
    pub extra_cost: i64,
    pub extra_account: String,
    pub extra_object: String,
    pub memo: String,
    pub total_cost: Option<i64>,
    pub costed: bool,
    pub input_cost: Option<i64>,
    pub completed_date: Option<String>,
    pub voucher_no: Option<String>,
    pub cancel_reason: String,
    pub inputs: Vec<AssemblyLineView>,
    pub outputs: Vec<AssemblyLineView>,
}
