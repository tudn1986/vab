use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const LIST_KINDS: &[(&str, &str)] = &[
    ("unit", "Đơn vị tính"),
    ("item_group", "Nhóm vật tư, hàng hóa, dịch vụ"),
    ("object_group", "Nhóm khách hàng, nhà cung cấp"),
    ("payment_term", "Điều khoản thanh toán"),
    ("bank", "Ngân hàng"),
    ("asset_category", "Loại tài sản cố định"),
    ("tool_category", "Loại công cụ dụng cụ"),
    ("shipping_method", "Phương thức vận chuyển"),
    ("employee_group", "Tổ, nhóm nhân viên"),
];

pub const EXT_KINDS: &[&str] = &["object", "item", "warehouse", "account", "asset"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogKind {
    pub code: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CatalogListRow {
    pub list: String,
    pub code: String,
    pub name: String,
    pub data: BTreeMap<String, String>,
    pub active: bool,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CatalogListInput {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub data: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CatalogListUpdate {
    pub name: String,
    #[serde(default)]
    pub data: BTreeMap<String, String>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ExtRow {
    pub kind: String,
    pub key: String,
    pub data: BTreeMap<String, String>,
    pub updated_at: String,
    pub updated_by: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ExtInput {
    pub data: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DataRev {
    pub rev: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct CompanyView {
    pub name: String,
    pub tax_code: String,
    pub address: String,
    pub regime: String,
    pub rule_package: String,
    pub fy_start_month: i64,
    pub books_start_date: String,
    pub functional_currency: String,
    pub foreign_enabled: bool,
    pub vat_method: String,
    pub vat_period: String,
    pub extra: BTreeMap<String, String>,
    pub version: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CompanyInput {
    pub name: String,
    pub tax_code: String,
    pub address: String,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
    #[serde(default)]
    pub foreign_enabled: Option<bool>,
    #[serde(default)]
    pub expected_version: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NumberRuleView {
    pub code: String,
    pub name: String,
    pub pattern: String,
    pub reset: String,
    pub start_value: i64,
    pub active: bool,
    pub voucher_types: Vec<NumberRuleUse>,
    pub counters: Vec<NumberRuleCounter>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NumberRuleUse {
    pub voucher_type: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct NumberRuleCounter {
    pub bucket: String,
    pub next_value: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UpdateStockItemInput {
    pub name: String,
    pub unit: String,
    pub inventory_account: String,
    pub cogs_account: String,
    pub method: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct UpdateWarehouseInput {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct OpeningInvoiceRow {
    pub id: i64,
    pub account: String,
    pub object_code: String,
    pub object_name: String,
    pub invoice_no: String,
    pub invoice_date: String,
    pub due_date: String,
    pub amount: i64,
    pub note: String,
    pub currency: Option<String>,
    pub original: Option<i64>,
    pub rate: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OpeningInvoiceLine {
    pub object_code: String,
    pub invoice_no: String,
    pub invoice_date: String,
    #[serde(default)]
    pub due_date: String,
    pub amount: i64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub original: Option<i64>,
    #[serde(default)]
    pub rate: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OpeningInvoicesInput {
    pub account: String,
    pub lines: Vec<OpeningInvoiceLine>,
}
