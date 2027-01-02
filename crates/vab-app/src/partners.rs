use crate::input::VoucherInput;
use crate::ports::VoucherView;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct PartnerFc {
    pub opening: i64,
    pub debit: i64,
    pub credit: i64,
    pub closing: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PartnerBalanceRow {
    pub object_code: String,
    pub object_name: String,
    pub object_kind: String,
    pub opening_debit: i64,
    pub opening_credit: i64,
    pub debit: i64,
    pub credit: i64,
    pub closing_debit: i64,
    pub closing_credit: i64,
    pub group_code: String,
    pub group_name: String,
    pub fc: Option<PartnerFc>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PartnerBalances {
    pub account: String,
    pub from: String,
    pub to: String,
    pub rows: Vec<PartnerBalanceRow>,
    pub total: PartnerBalanceRow,
    pub group_by: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AgingRow {
    pub object_code: String,
    pub object_name: String,
    pub buckets: Vec<i64>,
    pub open: i64,
    pub unapplied: i64,
    pub original: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PartnerAging {
    pub account: String,
    pub as_of: String,
    pub owed_side: String,
    pub basis: String,
    pub labels: Vec<String>,
    pub rows: Vec<AgingRow>,
    pub total: AgingRow,
    pub unassigned: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DebtDoc {
    pub doc_ref: String,
    pub account: String,
    pub object_code: String,
    pub date: String,
    pub due_date: String,
    pub voucher_no: String,
    pub voucher_id: Option<String>,
    pub voucher_type: String,
    pub invoice_no: String,
    pub memo: String,
    pub amount: i64,
    pub offset: i64,
    pub open: i64,
    pub currency: Option<String>,
    pub original: Option<i64>,
    pub open_original: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DebtDocs {
    pub account: String,
    pub object_code: String,
    pub object_name: String,
    pub as_of: String,
    pub owed_side: String,
    pub raises: Vec<DebtDoc>,
    pub settles: Vec<DebtDoc>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct DebtOffsetPair {
    pub raise_ref: String,
    pub settle_ref: String,
    pub amount: i64,
    #[serde(default)]
    pub original: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct DebtOffsetInput {
    pub account: String,
    pub object_code: String,
    pub date: String,
    #[serde(default)]
    pub pairs: Vec<DebtOffsetPair>,
    #[serde(default)]
    pub auto: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct DebtOffsetRow {
    pub id: i64,
    pub account: String,
    pub object_code: String,
    pub date: String,
    pub raise_ref: String,
    pub raise_no: String,
    pub raise_date: String,
    pub settle_ref: String,
    pub settle_no: String,
    pub settle_date: String,
    pub amount: i64,
    pub original: Option<i64>,
    pub valid: bool,
    pub created_by: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SettlementPair {
    pub raise_ref: String,
    pub amount: i64,
    #[serde(default)]
    pub original: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct SettlementInput {
    pub account: String,
    pub object_code: String,
    pub voucher: VoucherInput,
    pub pairs: Vec<SettlementPair>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct SettlementView {
    #[serde(flatten)]
    pub saved: VoucherView,
    pub offsets: Vec<DebtOffsetRow>,
}
