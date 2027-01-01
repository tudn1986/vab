use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Debug, Default, Serialize, Deserialize, ToSchema)]
pub struct FxRateRow {
    pub currency: String,
    #[serde(default)]
    pub account_code: Option<String>,
    #[serde(default)]
    pub bank_name: Option<String>,
    #[serde(default = "yes")]
    pub picked: bool,
    #[serde(default = "yes")]
    pub manual: bool,
    #[serde(default = "avg")]
    pub kind: String,
    #[serde(default)]
    pub buy: Option<String>,
    #[serde(default)]
    pub sell: Option<String>,
    #[serde(default)]
    pub rate: Option<String>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub carried_from: Option<String>,
    #[serde(default)]
    pub nearest_date: Option<String>,
    #[serde(default)]
    pub nearest_rate: Option<String>,
}

fn yes() -> bool {
    true
}

fn avg() -> String {
    "avg".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
pub struct FxItemKey {
    pub account_code: String,
    #[serde(default)]
    pub object_code: Option<String>,
    pub currency: String,
}

#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
pub struct FxDocInput {
    pub reval_date: String,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub rates: Vec<FxRateRow>,
    #[serde(default)]
    pub skips: Vec<FxItemKey>,
    #[serde(default)]
    pub skip_reason: String,
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub doc_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct FxLine {
    pub account_code: String,
    pub account_name: String,
    pub object_code: Option<String>,
    pub object_name: Option<String>,
    pub bank_name: Option<String>,
    pub currency: String,
    pub minor_units: u8,
    pub item_class: String,
    pub handling: String,
    pub fc_net: i64,
    pub fc_excluded: i64,
    pub conv_before: i64,
    pub book_rate: Option<String>,
    pub rate: Option<String>,
    pub rate_source: String,
    pub rate_date: Option<String>,
    pub conv_after: i64,
    pub diff: i64,
    pub skipped_diff: i64,
    pub selected: bool,
    pub selectable: bool,
    pub exclusion_invalid: bool,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct FxTotals {
    pub gain: i64,
    pub loss: i64,
    pub net: i64,
    pub selected: i64,
    pub selectable: i64,
    pub skipped: i64,
    pub skipped_diff: i64,
    pub need_rate: Vec<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxDocRef {
    pub id: String,
    pub doc_no: String,
    pub reval_date: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxRateConflict {
    pub currency: String,
    pub account_code: Option<String>,
    pub rate: String,
    pub doc_no: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxPlanView {
    pub date: String,
    pub mode: String,
    pub rates: Vec<FxRateRow>,
    pub lines: Vec<FxLine>,
    pub totals: FxTotals,
    pub plan_hash: String,
    pub can_post: bool,
    pub block_reason: Option<String>,
    pub block_message: Option<String>,
    pub blocking_doc: Option<FxDocRef>,
    pub same_day: Vec<FxDocRef>,
    pub rate_conflicts: Vec<FxRateConflict>,
    pub mid_period: bool,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxEntryLine {
    pub account_code: String,
    pub object_code: Option<String>,
    pub debit: bool,
    pub amount: i64,
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxHistory {
    pub at: String,
    pub user: String,
    pub action: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxDocView {
    pub id: String,
    pub doc_no: String,
    pub reval_date: String,
    pub memo: String,
    pub status: String,
    pub version: i64,
    pub skip_reason: String,
    pub legacy: bool,
    pub plan: FxPlanView,
    pub entry_no: Option<i64>,
    pub entry_lines: Vec<FxEntryLine>,
    pub history: Vec<FxHistory>,
    pub changed_after: bool,
    pub can_unpost: bool,
    pub unpost_block: Option<String>,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxDocRow {
    pub id: String,
    pub doc_no: String,
    pub reval_date: String,
    pub memo: String,
    pub status: String,
    pub currencies: Vec<String>,
    pub selected: i64,
    pub selectable: i64,
    pub gain: i64,
    pub loss: i64,
    pub net: i64,
    pub entry_no: Option<i64>,
    pub version: i64,
    pub legacy: bool,
    pub missing_rate: bool,
}

#[derive(Clone, Debug, Default, Serialize, ToSchema)]
pub struct FxDocList {
    pub rows: Vec<FxDocRow>,
    pub all: i64,
    pub draft: i64,
    pub unposted: i64,
    pub posted: i64,
    pub posted_gain: i64,
    pub posted_loss: i64,
    pub mode: String,
    pub foreign_enabled: bool,
}

#[derive(Clone, Debug, Default, Deserialize, ToSchema)]
pub struct FxDocFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub status: Option<String>,
    pub q: Option<String>,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct FxPostInput {
    pub version: i64,
    pub plan_hash: String,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct FxUnpostInput {
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxStateView {
    pub date: String,
    pub state: String,
    pub message: String,
    pub missing_rates: Vec<String>,
    pub pending: i64,
    pub gain: i64,
    pub loss: i64,
    pub can_post: bool,
    pub block_reason: Option<String>,
    pub doc: Option<FxDocRef>,
}

#[derive(Clone, Debug, Deserialize, ToSchema)]
pub struct FxExclusionInput {
    pub account_code: String,
    #[serde(default)]
    pub object_code: Option<String>,
    pub currency: String,
    pub fc_excluded: i64,
    #[serde(default)]
    pub conv_kept: Option<i64>,
    pub from_date: String,
    #[serde(default)]
    pub to_date: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct FxExclusionView {
    pub id: i64,
    pub account_code: String,
    pub object_code: Option<String>,
    pub currency: String,
    pub fc_excluded: i64,
    pub conv_kept: i64,
    pub from_date: String,
    pub to_date: Option<String>,
    pub reason: String,
    pub created_by: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct FxRevalSettings {
    pub mode: String,
}
