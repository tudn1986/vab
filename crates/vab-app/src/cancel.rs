use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct VoucherOwner {
    pub module: String,
    pub label: String,
    pub screen: String,
    pub run: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CancelInfo {
    pub cancelled_no: String,
    pub cancelled_at: String,
    pub cancelled_by: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CancelEffect {
    pub kind: String,
    pub count: i64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CancelCheck {
    pub voucher_id: String,
    pub voucher_type: String,
    pub voucher_no: String,
    pub posting_date: String,
    pub status: String,
    pub total: i64,
    pub posted: bool,
    pub blocked: Option<CancelBlock>,
    pub owner: Option<VoucherOwner>,
    pub effects: Vec<CancelEffect>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CancelBlock {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CancelledRow {
    pub id: String,
    pub voucher_type: String,
    pub voucher_no: String,
    pub voucher_date: String,
    pub posting_date: String,
    pub memo: String,
    pub object_code: String,
    pub object_name: String,
    pub total: i64,
    pub cancelled_at: String,
    pub cancelled_by: String,
    pub reason: String,
    pub created_by: String,
    pub converted: bool,
}

#[derive(Clone, Debug, Default, Deserialize, utoipa::IntoParams)]
pub struct CancelledFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub q: Option<String>,
    pub voucher_type: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ConvertItem {
    pub voucher_id: String,
    pub voucher_type: String,
    pub voucher_no: String,
    pub posting_date: String,
    pub reversal_date: String,
    pub plan: String,
    pub total: i64,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ConvertDelta {
    pub month: String,
    pub account: String,
    pub debit: i64,
    pub credit: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ConvertReport {
    pub items: Vec<ConvertItem>,
    pub deltas: Vec<ConvertDelta>,
    pub new_entries: i64,
    pub applied: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct VoucherCopy {
    pub input: crate::input::VoucherInput,
    pub copied_from: String,
    pub copied_from_no: String,
    pub cash_item: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TradeCopy {
    pub kind: String,
    pub input: crate::trade::TradeInput,
    pub copied_from: String,
    pub copied_from_no: String,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct HistoryRow {
    pub seq: i64,
    pub at: String,
    pub actor: String,
    pub kind: String,
    pub subject: String,
    pub detail: String,
    pub snapshot: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ReversalInput {
    #[serde(with = "vab_domain::dates::serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-12-23")]
    pub date: time::Date,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct VoucherLink {
    pub id: String,
    pub voucher_no: String,
    pub voucher_type: String,
    pub posting_date: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct BulkCopyInput {
    pub ids: Vec<String>,
    #[serde(with = "vab_domain::dates::serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-12-23")]
    pub date: time::Date,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BulkCopied {
    pub from_no: String,
    pub id: String,
    pub voucher_no: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BulkSkipped {
    pub voucher_no: String,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct BulkCopyOut {
    pub created: Vec<BulkCopied>,
    pub skipped: Vec<BulkSkipped>,
}
