use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use vab_domain::period::Period;

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct LockResult {
    pub period: Period,
    pub pending_vouchers: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct LockDateView {
    pub date: Option<String>,
    pub open_before: i64,
    pub books_start: String,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct LockDateInput {
    pub date: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub acknowledged: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct LockDateResult {
    pub from: Option<String>,
    pub date: Option<String>,
    pub pending_vouchers: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxPreviewLine {
    pub account_code: String,
    pub currency: String,
    pub object: Option<String>,
    pub rate: String,
    pub rate_date: String,
    pub diff: i64,
    pub object_name: Option<String>,
    pub fc_net: i64,
    pub conv_before: i64,
    pub conv_after: i64,
    pub minor_units: u8,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxPreview {
    pub date: String,
    pub lines: Vec<FxPreviewLine>,
    pub gain: i64,
    pub loss: i64,
    pub entry_no: Option<i64>,
    pub last_run: Option<FxRun>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct FxRun {
    pub date: String,
    pub entry_no: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxCancelOut {
    pub date: String,
    pub entry_no: i64,
    pub reversal_no: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct ClosingPreviewLine {
    pub debit_code: String,
    pub credit_code: String,
    pub amount: i64,
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct ClosingPreview {
    pub from: String,
    pub to: String,
    pub lines: Vec<ClosingPreviewLine>,
    pub profit: i64,
    pub entry_no: Option<i64>,
    pub last_run: Option<ClosingRun>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct ClosingRun {
    pub from: String,
    pub to: String,
    pub entry_no: i64,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct ClosingCancelInput {
    pub entry_no: i64,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct ClosingCancelOut {
    pub from: String,
    pub to: String,
    pub entry_no: i64,
    pub reversal_no: i64,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct YearCloseResult {
    pub closed_year: String,
    pub next_year: String,
    pub carried: i64,
    pub entry_no: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct OpeningRemoved {
    pub account_code: String,
    pub object_code: String,
    pub object_name: String,
    pub side: String,
    pub amount: i64,
    pub currency: Option<String>,
    pub original: Option<i64>,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct OpeningAffected {
    pub voucher_no: String,
    pub date: String,
    pub currency: String,
    pub fx_difference: i64,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct OpeningResult {
    pub entry_no: i64,
    pub difference: i64,
    pub difference_account: Option<String>,
    pub warnings: Vec<String>,
    pub preview: bool,
    pub replace: String,
    pub replaced_lines: usize,
    pub kept_lines: usize,
    pub new_lines: usize,
    pub old_debit: i64,
    pub old_credit: i64,
    pub new_debit: i64,
    pub new_credit: i64,
    pub removed: Vec<OpeningRemoved>,
    pub affected: Vec<OpeningAffected>,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct OpeningView {
    pub date: String,
    pub entry_no: Option<i64>,
    pub lines: Vec<OpeningViewLine>,
    pub debit_total: i64,
    pub credit_total: i64,
    pub unbalanced: i64,
    pub version: i64,
    pub has_postings: bool,
    pub stock: Vec<OpeningStockLine>,
    pub checks: Vec<OpeningCheck>,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct OpeningViewLine {
    pub account_id: String,
    pub account_code: String,
    pub account_name: String,
    pub side: String,
    pub amount: i64,
    pub object_id: Option<String>,
    pub object_code: Option<String>,
    pub object_name: Option<String>,
    pub currency: Option<String>,
    pub original: Option<i64>,
    pub rate: Option<String>,
    pub balancing: bool,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct OpeningStockLine {
    pub move_id: String,
    pub item_code: String,
    pub item_name: String,
    pub warehouse_code: String,
    pub lot: Option<String>,
    pub qty: String,
    pub amount: i64,
    pub account_code: String,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct OpeningCheck {
    pub key: String,
    pub label: String,
    pub left: i64,
    pub right: i64,
    pub difference: i64,
}
