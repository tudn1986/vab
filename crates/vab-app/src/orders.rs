use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

fn one() -> String {
    "1".into()
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OrderLineInput {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default = "one")]
    pub qty: String,
    pub unit_price: i64,
    #[serde(default)]
    pub vat_code: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OrderInput {
    #[serde(default)]
    pub kind: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-11-27")]
    pub date: Date,
    #[serde(default, with = "crate::stock::serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date, example = "2026-12-15")]
    pub due_date: Option<Date>,
    pub partner: String,
    pub lines: Vec<OrderLineInput>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub terms: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OrderUpdateInput {
    #[serde(flatten)]
    pub order: OrderInput,
    #[serde(default)]
    pub expected_version: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OrderCancelInput {
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OrderLinkInput {
    pub voucher_id: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct OrderLineView {
    pub line_no: i64,
    pub description: String,
    pub item: Option<String>,
    pub unit: String,
    pub qty: String,
    pub unit_price: i64,
    pub amount: i64,
    pub vat_code: String,
    pub vat_amount: i64,
    pub fulfilled_qty: Option<String>,
    pub remaining_qty: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct OrderDocView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub invoice_no: String,
    pub net_amount: i64,
    pub vat_amount: i64,
    pub active: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct OrderView {
    pub id: i64,
    pub kind: String,
    pub order_no: String,
    pub date: String,
    pub due_date: Option<String>,
    pub partner: String,
    pub partner_name: String,
    pub status: String,
    pub memo: String,
    pub terms: String,
    pub net_amount: i64,
    pub vat_amount: i64,
    pub gross_amount: i64,
    pub source_no: Option<String>,
    pub converted_to: Option<String>,
    pub cancel_reason: String,
    pub created_by: String,
    pub lines: Vec<OrderLineView>,
    pub documents: Vec<OrderDocView>,
    pub fulfilled_net: i64,
    pub returned_net: i64,
    pub version: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<vab_domain::tax::TaxWarning>,
    pub fulfilment: String,
    pub overdue: bool,
}
