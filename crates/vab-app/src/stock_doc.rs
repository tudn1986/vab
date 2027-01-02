use crate::stock::{CostingRun, IssueLotInput};
use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockReasonView {
    pub code: String,
    pub kind: String,
    pub name: String,
    pub account: String,
    pub default_account: String,
    pub hint: String,
    pub active: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockReasonInput {
    pub name: String,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub hint: String,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockLineSource {
    pub key: String,
    pub line: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockDocLineInput {
    pub item: String,
    pub qty: String,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub inventory_account: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub lots: Vec<IssueLotInput>,
    #[serde(default)]
    pub lot_no: String,
    #[serde(default)]
    pub expiry: Option<String>,
    #[serde(default)]
    pub alt_unit: String,
    #[serde(default)]
    pub alt_qty: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<StockLineSource>,
    #[serde(default, skip_serializing_if = "dims_empty")]
    #[schema(value_type = Object)]
    pub dims: vab_domain::Dims,
}

fn dims_empty(d: &vab_domain::Dims) -> bool {
    d.is_empty()
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockDocInput {
    pub kind: String,
    pub reason: String,
    #[serde(default)]
    pub doc_no: Option<String>,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-10")]
    pub date: Date,
    pub warehouse: String,
    #[serde(default)]
    pub to_warehouse: Option<String>,
    #[serde(default)]
    pub final_warehouse: Option<String>,
    #[serde(default)]
    pub object_code: Option<String>,
    #[serde(default)]
    pub person: String,
    #[serde(default)]
    pub department: String,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub ref_no: String,
    #[serde(default)]
    pub ref_date: Option<String>,
    #[serde(default)]
    pub attachments: String,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub dims: vab_domain::Dims,
    pub lines: Vec<StockDocLineInput>,
    pub post: bool,
    #[serde(default)]
    pub version: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockDocAction {
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockDocRow {
    pub key: String,
    pub id: Option<i64>,
    pub kind: String,
    pub doc_no: String,
    pub date: String,
    pub status: String,
    pub source: String,
    pub reason: String,
    pub reason_name: String,
    pub warehouse: String,
    pub to_warehouse: String,
    pub final_warehouse: String,
    pub source_doc: Option<i64>,
    pub person: String,
    pub object_code: String,
    pub object_name: String,
    pub memo: String,
    pub lines: usize,
    pub qty: String,
    pub amount: Option<i64>,
    pub uncosted: usize,
    pub inventory_accounts: String,
    pub contra_accounts: String,
    pub voucher_id: Option<String>,
    pub voucher_no: String,
    pub created_by: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockDocLineView {
    pub key: String,
    pub doc_no: String,
    pub date: String,
    pub kind: String,
    pub source: String,
    pub reason_name: String,
    pub move_id: i64,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse: String,
    pub to_warehouse: String,
    pub qty: String,
    pub amount: Option<i64>,
    pub debit_account: String,
    pub credit_account: String,
    pub object_code: String,
    pub object_name: String,
    pub memo: String,
    pub lot_no: String,
    pub expiry: Option<String>,
    pub voucher_id: Option<String>,
    pub voucher_no: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockLinkLine {
    pub line: i64,
    pub source_line: i64,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub qty: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockLinkView {
    pub key: String,
    pub doc_no: String,
    pub date: String,
    pub status: String,
    pub source: String,
    pub lines: Vec<StockLinkLine>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockDocView {
    #[serde(flatten)]
    pub head: StockDocRow,
    pub input: Option<StockDocInput>,
    pub detail: Vec<StockDocLineView>,
    pub version: i64,
    pub cancel_reason: String,
    pub sources: Vec<StockLinkView>,
    pub issued: Vec<StockLinkView>,
    pub link_notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct IssueSourceQuery {
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub warehouse: Option<String>,
    pub partner: Option<String>,
    pub item: Option<String>,
    pub keys: Vec<String>,
    pub only_open: bool,
    pub as_of: Option<Date>,
    pub except_doc: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct IssueSourceRow {
    pub key: String,
    pub source: String,
    pub doc_no: String,
    pub date: String,
    pub line: i64,
    pub partner: String,
    pub partner_name: String,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub method: String,
    pub warehouse: String,
    pub warehouse_name: String,
    pub account: String,
    pub lot_no: String,
    pub expiry: Option<String>,
    pub received: String,
    pub issued: String,
    pub drafted: String,
    pub remaining: String,
    pub over: String,
    pub available: String,
    pub suggest: String,
    pub unit_price: Option<i64>,
    pub amount: Option<i64>,
    pub receipt_move_id: i64,
    #[schema(value_type = Object)]
    pub dims: vab_domain::Dims,
    pub blocked: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockTransitLine {
    pub line: i64,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub lot_no: String,
    pub expiry: Option<String>,
    pub qty: String,
    pub received: String,
    pub returned: String,
    pub lost: String,
    pub remaining: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockTransitReceipt {
    pub id: i64,
    pub doc_no: String,
    pub date: String,
    pub what: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockTransitView {
    pub id: i64,
    pub doc_no: String,
    pub date: String,
    pub warehouse: String,
    pub transit_warehouse: String,
    pub final_warehouse: String,
    pub person: String,
    pub memo: String,
    pub days: i64,
    pub done: bool,
    pub lines: Vec<StockTransitLine>,
    pub receipts: Vec<StockTransitReceipt>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockTransitReceiveLine {
    pub line: i64,
    #[serde(default)]
    pub qty: String,
    #[serde(default)]
    pub lost: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockTransitReceiveInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-10")]
    pub date: Date,
    pub lines: Vec<StockTransitReceiveLine>,
    #[serde(default)]
    pub back: bool,
    #[serde(default)]
    pub person: String,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub lost_account: Option<String>,
    #[serde(default)]
    pub object_code: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockOrderInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-10")]
    pub date: Date,
    pub keys: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockOnHandRow {
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse: String,
    pub account: String,
    pub qty: String,
    pub available: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CostingLine {
    pub move_id: i64,
    pub doc_no: String,
    pub date: String,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse: String,
    pub qty: String,
    pub cost: i64,
    pub debit_account: String,
    pub credit_account: String,
    pub transfer: bool,
    #[serde(default)]
    pub error: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CostingRedoInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-01")]
    pub from: Date,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub preview: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CostingChange {
    pub doc_no: String,
    pub date: String,
    pub item: String,
    pub warehouse: String,
    pub qty: String,
    pub old_cost: i64,
    pub new_cost: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CostingRedoView {
    pub vouchers_cancelled: usize,
    pub moves_reset: usize,
    pub run: Option<CostingRun>,
    pub changes: Vec<CostingChange>,
    pub old_total: i64,
    pub new_total: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockAgingRow {
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse: String,
    pub qty: String,
    pub amount: i64,
    pub last_in: String,
    pub last_out: String,
    pub idle_days: i64,
    pub buckets: Vec<String>,
    #[serde(default)]
    pub error: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockLotBalance {
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse: String,
    pub lot_no: String,
    pub expiry: Option<String>,
    pub qty: String,
    pub days_left: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CountMember {
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub role: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockCountLineInput {
    pub item: String,
    #[serde(default)]
    pub inventory_account: Option<String>,
    pub counted_qty: String,
    #[serde(default)]
    pub poor_qty: String,
    #[serde(default)]
    pub lost_qty: String,
    #[serde(default)]
    pub gain_amount: Option<i64>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StockCountInput {
    #[serde(default)]
    pub doc_no: Option<String>,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-31")]
    pub date: Date,
    pub warehouse: String,
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub conclusion: String,
    #[serde(default)]
    pub members: Vec<CountMember>,
    pub lines: Vec<StockCountLineInput>,
    #[serde(default)]
    pub version: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockCountLineView {
    pub line_no: i64,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub inventory_account: String,
    pub book_qty: String,
    pub book_amount: i64,
    pub counted_qty: String,
    pub poor_qty: String,
    pub lost_qty: String,
    pub diff_qty: String,
    pub diff_amount: i64,
    pub gain_amount: Option<i64>,
    pub note: String,
    pub move_id: Option<i64>,
    #[serde(default)]
    pub error: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct StockCountView {
    pub id: i64,
    pub doc_no: String,
    pub date: String,
    pub warehouse: String,
    pub warehouse_name: String,
    pub status: String,
    pub purpose: String,
    pub conclusion: String,
    pub members: Vec<CountMember>,
    pub lines: Vec<StockCountLineView>,
    pub version: i64,
    pub surplus_lines: usize,
    pub shortage_lines: usize,
    pub loss_value: i64,
    pub loss_uncosted: usize,
    pub loss_resolved: i64,
    pub gain_value: i64,
    pub gain_resolved: i64,
    pub resolutions: Vec<CountResolutionView>,
    pub cancel_reason: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CountResolutionView {
    pub id: i64,
    pub date: String,
    pub decision: String,
    pub loss_amount: i64,
    pub gain_amount: i64,
    pub voucher_id: String,
    pub voucher_no: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CountResolutionLine {
    pub side: String,
    pub account: String,
    pub amount: i64,
    #[serde(default)]
    pub object_code: Option<String>,
    #[serde(default)]
    pub memo: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CountResolutionInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-02-05")]
    pub date: Date,
    #[serde(default)]
    pub decision: String,
    pub lines: Vec<CountResolutionLine>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ProvisionLineView {
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub qty: String,
    pub cost: i64,
    pub nrv_unit: Option<i64>,
    pub required: i64,
    pub note: String,
    #[serde(default)]
    pub error: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ProvisionView {
    pub id: Option<i64>,
    pub as_of: String,
    pub account: String,
    pub expense: String,
    pub lines: Vec<ProvisionLineView>,
    pub required: i64,
    pub previous: i64,
    pub difference: i64,
    pub voucher_id: Option<String>,
    pub voucher_no: String,
    pub memo: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ProvisionLineInput {
    pub item: String,
    pub nrv_unit: Option<i64>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ProvisionInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-12-31")]
    pub as_of: Date,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub expense: Option<String>,
    #[serde(default)]
    pub memo: String,
    pub lines: Vec<ProvisionLineInput>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct NormLine {
    pub component: String,
    pub qty: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct NormInput {
    pub lines: Vec<NormLine>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct NormView {
    pub product: String,
    pub product_name: String,
    pub unit: String,
    pub lines: Vec<NormLine>,
}
