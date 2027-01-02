mod cells;
mod engine;
mod link;
mod name;
mod pair;
mod tally;

pub use cells::{
    FilledCell, SeenCell, SeenInput, SellerLine, fill_summary, mark_seen, strip_marks, tidy,
};
pub use engine::suggest;
pub use link::{
    ConfirmedLink, Linked, MAX_OLD, MaybeLink, OldInvoice, PastVoucher, PortalStats,
    RelatedVoucher, inv_key, link, related,
};
pub use name::{NameKey, name_key, unit_key};
pub use pair::{OldLine, Paired, pair_lines};

use crate::AppError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const SUGGEST_SETTING: &str = "purchase_suggest";
pub const MIN_VOUCHERS: usize = 3;

pub const FILL_FIELDS: &[&str] = &[
    "item",
    "mode",
    "factor",
    "warehouse",
    "account",
    "department",
    "expense_item",
    "doc_type",
];

fn d_mode() -> String {
    "fill".into()
}
fn d_months() -> u32 {
    24
}
fn d_true() -> bool {
    true
}
fn d_pct() -> u32 {
    30
}
fn d_floor() -> i64 {
    30_000_000
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SuggestConfig {
    #[serde(default = "d_mode")]
    pub mode: String,
    #[serde(default = "d_months")]
    pub months: u32,
    #[serde(default = "d_true")]
    pub others: bool,
    #[serde(default = "d_pct")]
    pub price_pct: u32,
    #[serde(default = "d_floor")]
    pub asset_floor: i64,
}

impl Default for SuggestConfig {
    fn default() -> Self {
        SuggestConfig {
            mode: d_mode(),
            months: d_months(),
            others: true,
            price_pct: d_pct(),
            asset_floor: d_floor(),
        }
    }
}

impl SuggestConfig {
    pub fn read(json: &str) -> SuggestConfig {
        serde_json::from_str::<SuggestConfig>(json)
            .ok()
            .filter(|c| c.check().is_none())
            .unwrap_or_default()
    }
    pub fn check(&self) -> Option<&'static str> {
        if !matches!(self.mode.as_str(), "fill" | "show" | "off") {
            return Some("Mức gợi ý là Điền sẵn, Chỉ hiện hoặc Tắt.");
        }
        if !(1..=60).contains(&self.months) {
            return Some("Số tháng xem lại từ 1 đến 60.");
        }
        if !(1..=1000).contains(&self.price_pct) {
            return Some("Mức lệch đơn giá từ 1 đến 1.000 phần trăm.");
        }
        if self.asset_floor < 0 {
            return Some("Ngưỡng tài sản là số không âm.");
        }
        None
    }
    pub fn check_json(json: &str) -> Result<(), AppError> {
        let c: SuggestConfig = Some(json)
            .filter(|j| j.trim_start().starts_with('{'))
            .and_then(|j| serde_json::from_str(j).ok())
            .ok_or_else(|| {
                AppError::bad_request(
                    "invalid_input",
                    "Cấu hình gợi ý lập phiếu mua không đọc được.",
                )
            })?;
        c.check()
            .map_or(Ok(()), |m| Err(AppError::bad_request("invalid_input", m)))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Seller {
    #[default]
    Same,
    Branch,
    Other,
}

#[derive(Clone, Debug, Default)]
pub struct NewLine {
    pub code: String,
    pub name: String,
    pub unit: String,
    pub qty: f64,
    pub unit_price: f64,
    pub amount: i64,
    pub discount: i64,
    pub vat_code: String,
    pub given_item: Option<String>,
    pub given_mode: Option<String>,
    pub given_account: Option<String>,
    pub map_item: String,
    pub map_account: String,
}

#[derive(Clone, Debug, Default)]
pub struct PastLine {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub line_no: i64,
    pub visible: bool,
    pub trade: bool,
    pub seller: Seller,
    pub seller_label: String,
    pub invoice_no: String,
    pub desc: String,
    pub seller_code: String,
    pub seller_name: String,
    pub seller_unit: String,
    pub seller_qty: f64,
    pub seller_price: f64,
    pub portal: bool,
    pub merged: bool,
    pub split: bool,
    pub item: Option<String>,
    pub mode: Option<String>,
    pub warehouse: Option<String>,
    pub account: Option<String>,
    pub department: Option<String>,
    pub expense_item: Option<String>,
    pub project: Option<String>,
    pub contract: Option<String>,
    pub cost_object: Option<String>,
    pub statistic: Option<String>,
    pub unit: String,
    pub qty: f64,
    pub unit_price: f64,
    pub net: i64,
    pub vat_code: String,
    pub non_deductible: bool,
    pub foreign: bool,
    pub unseen: BTreeSet<String>,
    pub edited: BTreeSet<String>,
    pub moved: Option<Moved>,
}

impl PastLine {
    pub fn shown_name(&self) -> &str {
        if self.seller_name.is_empty() {
            &self.desc
        } else {
            &self.seller_name
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub account: String,
    pub voucher_no: String,
}

#[derive(Clone, Debug, Default)]
pub struct PastHead {
    pub voucher_id: String,
    pub date: String,
    pub doc_type: String,
    pub settlement: String,
    pub settlement_account: String,
    pub vat_account: String,
    pub non_deductible: bool,
    pub buyer: String,
}

#[derive(Clone, Debug, Default)]
pub struct CatItem {
    pub name: String,
    pub unit: String,
    pub active: bool,
    pub inventory_account: String,
    pub warehouse: String,
    pub conversions: Vec<(String, f64)>,
}

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub items: BTreeMap<String, CatItem>,
    pub warehouses: BTreeMap<String, (String, bool)>,
    pub accounts: BTreeMap<String, (String, bool)>,
    pub dims: BTreeMap<(String, String), (String, bool)>,
    pub default_direct: String,
    pub default_service: String,
}

pub struct Input<'a> {
    pub cfg: &'a SuggestConfig,
    pub seller_name: &'a str,
    pub lines: &'a [NewLine],
    pub past: &'a [PastLine],
    pub heads: &'a [PastHead],
    pub catalog: &'a Catalog,
    pub foreign: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SuggestEvidence {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub line_no: i64,
    pub description: String,
    pub trade: bool,
    pub invoice_no: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SuggestOption {
    pub value: String,
    pub name: String,
    pub basis: String,
    pub count: usize,
    pub total: usize,
    pub last_date: String,
    pub why: String,
    pub evidence: Vec<SuggestEvidence>,
    pub hidden: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SuggestField {
    pub field: String,
    pub label: String,
    pub prefill: bool,
    pub options: Vec<SuggestOption>,
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SuggestLine {
    pub line_no: usize,
    pub group: usize,
    pub fields: Vec<SuggestField>,
    pub holds: Vec<String>,
    pub notes: Vec<String>,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SuggestHabit {
    pub field: String,
    pub value: String,
    pub name: String,
    pub count: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct SuggestResult {
    pub lines: Vec<SuggestLine>,
    pub doc_type: Option<SuggestField>,
    pub habits: Vec<SuggestHabit>,
    pub vouchers: usize,
}

#[derive(Clone, Debug, Default)]
pub struct SuggestQuery {
    pub seller_tax_code: String,
    pub seller_name: String,
    pub series: String,
    pub number: String,
    pub date: String,
    pub net: i64,
    pub gross: i64,
    pub foreign: bool,
    pub lines: Vec<NewLine>,
    pub old: Vec<OldInvoice>,
    pub confirmed: Vec<ConfirmedLink>,
    pub show_only: bool,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct SuggestAnswer {
    pub mode: String,
    pub months: u32,
    pub lines: Vec<SuggestLine>,
    pub doc_type: Option<SuggestField>,
    pub habits: Vec<SuggestHabit>,
    pub vouchers: usize,
    pub related: Vec<RelatedVoucher>,
    pub maybe: Vec<MaybeLink>,
    pub portal: PortalStats,
}
