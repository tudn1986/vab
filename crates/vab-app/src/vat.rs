use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct VatOffsetInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-01")]
    pub from: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-31")]
    pub to: Date,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct VatOffsetView {
    pub id: i64,
    pub from: String,
    pub to: String,
    pub amount: i64,
    pub voucher_no: Option<String>,
    pub active: bool,
    pub payable_after: i64,
    pub carry_forward_after: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
