use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CustodyLine {
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub lot_no: String,
    #[serde(default)]
    pub expiry: Option<String>,
    pub qty: String,
    #[serde(default)]
    pub value: i64,
    #[serde(default)]
    pub disposal: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CustodyInput {
    pub kind: String,
    pub purpose: String,
    #[serde(default)]
    pub doc_no: Option<String>,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-10")]
    pub date: Date,
    pub partner: String,
    #[serde(default)]
    pub person: String,
    #[serde(default)]
    pub contract: String,
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub memo: String,
    pub lines: Vec<CustodyLine>,
    #[serde(default)]
    pub version: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CustodyDoc {
    pub id: i64,
    pub kind: String,
    pub purpose: String,
    pub doc_no: String,
    pub date: String,
    pub partner: String,
    pub partner_name: String,
    pub person: String,
    pub contract: String,
    pub place: String,
    pub memo: String,
    pub status: String,
    pub cancel_reason: String,
    pub version: i64,
    pub created_by: String,
    pub lines: Vec<CustodyLine>,
    pub value: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CustodyBalance {
    pub purpose: String,
    pub partner: String,
    pub partner_name: String,
    pub item: String,
    pub name: String,
    pub unit: String,
    pub lot_no: String,
    pub expiry: Option<String>,
    pub opening_qty: String,
    pub opening_value: i64,
    pub in_qty: String,
    pub in_value: i64,
    pub out_qty: String,
    pub out_value: i64,
    pub closing_qty: String,
    pub closing_value: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CustodyEntry {
    pub doc_id: i64,
    pub doc_no: String,
    pub date: String,
    pub kind: String,
    pub purpose: String,
    pub partner: String,
    pub partner_name: String,
    pub item: String,
    pub name: String,
    pub unit: String,
    pub lot_no: String,
    pub qty: String,
    pub value: i64,
    pub disposal: String,
    pub left_qty: String,
    pub left_value: i64,
    pub memo: String,
}
