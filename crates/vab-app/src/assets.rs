use crate::stock::serde_date_opt;
use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct NewAssetInput {
    pub code: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub cost_account: String,
    #[serde(default)]
    pub credit_account: String,
    pub expense_account: String,
    pub cost: i64,
    #[serde(default)]
    pub salvage: i64,
    pub life_months: u32,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-15")]
    pub in_service: Date,
    #[serde(default)]
    pub start_rule: String,
    #[serde(default)]
    pub depreciated_before: Option<i64>,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub total_units: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetView {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub cost_account: String,
    pub credit_account: String,
    pub expense_account: String,
    pub cost: i64,
    pub salvage: i64,
    pub life_months: u32,
    pub in_service: String,
    pub start_rule: String,
    pub depreciated_before: i64,
    pub first_month: String,
    pub months: u32,
    pub monthly: i64,
    pub method: String,
    pub total_units: i64,
    pub accumulated: i64,
    pub remaining: i64,
    pub runs: u32,
    pub upgrades: u32,
    pub active: bool,
    pub disposed_on: Option<String>,
    pub note: String,
    pub version: i64,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct ScheduleLine {
    pub month: String,
    pub amount: i64,
    pub accumulated: i64,
    pub remaining: i64,
    pub posted: bool,
    pub voucher_no: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetDetail {
    pub asset: AssetView,
    pub schedule: Vec<ScheduleLine>,
    pub disposal: Option<AssetDisposal>,
    pub transfers: Vec<AssetTransfer>,
    pub upgrades: Vec<AssetUpgrade>,
    pub revalues: Vec<AssetRevalue>,
    pub increase: Option<AssetIncrease>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetUpgrade {
    pub id: i64,
    pub effective_month: String,
    pub date: String,
    pub added_cost: i64,
    pub months: u32,
    pub base: i64,
    pub monthly: i64,
    pub source_account: String,
    pub voucher_no: Option<String>,
    pub note: String,
    pub by: String,
    pub at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetUpgradeInput {
    pub added_cost: i64,
    pub months: u32,
    #[serde(default)]
    pub source_account: String,
    #[serde(default)]
    pub object_code: String,
    #[serde(default, with = "serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date, example = "2026-10-31")]
    pub date: Option<Date>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetTransfer {
    pub effective_month: String,
    pub from_account: String,
    pub to_account: String,
    pub by: String,
    pub at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetRunInput {
    pub month: String,
    #[serde(default)]
    pub catch_up: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetUpdateInput {
    #[serde(flatten)]
    pub card: NewAssetInput,
    #[serde(default)]
    pub expected_version: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetRunLine {
    pub code: String,
    pub name: String,
    pub kind: String,
    pub expense_account: String,
    pub credit_account: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetRunView {
    pub month: String,
    pub date: String,
    pub total: i64,
    pub lines: Vec<AssetRunLine>,
    pub vouchers: Vec<String>,
    pub warnings: Vec<String>,
    pub catch_up: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetRunRecord {
    pub month: String,
    pub assets: u32,
    pub total: i64,
    pub vouchers: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetDisposeInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-06-30")]
    pub date: Date,
    pub reason: String,
    #[serde(default)]
    pub loss_account: String,
    #[serde(default)]
    pub sale: Option<AssetDisposeDeal>,
    #[serde(default)]
    pub expense: Option<AssetDisposeDeal>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetDisposeDeal {
    pub partner: String,
    #[serde(default)]
    pub invoice: Option<crate::trade::TradeInvoice>,
    pub amount: i64,
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub settlement: String,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetDisposalDoc {
    pub voucher_id: String,
    pub voucher_no: String,
    pub partner: String,
    pub invoice_no: String,
    pub net_amount: i64,
    pub vat_amount: i64,
    pub settlement: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetDisposal {
    pub date: String,
    pub write_off_voucher_no: Option<String>,
    pub remaining_value: i64,
    pub sale: Option<AssetDisposalDoc>,
    pub expense: Option<AssetDisposalDoc>,
    pub result: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetReconciliationRow {
    pub account: String,
    pub role: String,
    pub ledger: i64,
    pub cards: i64,
    pub difference: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetOutput {
    pub month: String,
    pub units: i64,
    pub amount: i64,
    pub posted: bool,
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetOutputInput {
    pub month: String,
    pub units: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetRevalueInput {
    pub new_cost: i64,
    #[serde(default)]
    pub new_accumulated: Option<i64>,
    pub months: u32,
    #[serde(default)]
    pub reserve_account: String,
    #[serde(default, with = "serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date, example = "2026-10-31")]
    pub date: Option<Date>,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetRevalue {
    pub id: i64,
    pub effective_month: String,
    pub date: String,
    pub old_cost: i64,
    pub new_cost: i64,
    pub old_accumulated: i64,
    pub new_accumulated: i64,
    pub months: u32,
    pub base: i64,
    pub reserve_account: String,
    pub voucher_no: Option<String>,
    pub note: String,
    pub by: String,
    pub at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetCountInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-12-31")]
    pub date: Date,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetCountSummary {
    pub id: i64,
    pub count_no: String,
    pub date: String,
    pub scope: String,
    pub status: String,
    pub lines: u32,
    pub pending: u32,
    pub found: u32,
    pub missing: u32,
    pub damaged: u32,
    pub extras: u32,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetCountLine {
    pub asset_id: i64,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub cost: i64,
    pub remaining: i64,
    pub result: String,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetCountExtra {
    pub id: i64,
    pub name: String,
    pub location: String,
    pub note: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetCountView {
    pub summary: AssetCountSummary,
    pub lines: Vec<AssetCountLine>,
    pub extras: Vec<AssetCountExtra>,
    pub missing_value: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetCountLineInput {
    pub asset_id: i64,
    pub result: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetCountExtraInput {
    pub name: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AssetIncreaseInput {
    #[serde(default, with = "serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date, example = "2026-03-15")]
    pub date: Option<Date>,
    pub source_account: String,
    #[serde(default)]
    pub object_code: String,
    #[serde(default)]
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AssetIncrease {
    pub date: String,
    pub source_account: String,
    pub object_code: String,
    pub amount: i64,
    pub voucher_id: String,
    pub voucher_no: Option<String>,
    pub created_by: String,
}
