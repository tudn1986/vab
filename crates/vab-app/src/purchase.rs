use crate::trade::TradeInvoice;
use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

fn credit() -> String {
    "credit".into()
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct InvoiceReceiptLineInput {
    pub voucher_id: String,
    pub line_no: i64,
    pub vat_code: String,
    #[serde(default)]
    pub vat_amount: Option<i64>,
    #[serde(default)]
    pub non_deductible: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct InvoiceReceiptInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-12")]
    pub date: Date,
    pub partner: String,
    pub invoice: TradeInvoice,
    pub sources: Vec<String>,
    pub lines: Vec<InvoiceReceiptLineInput>,
    #[serde(default)]
    pub vat_reason: Option<String>,
    #[serde(default = "credit")]
    pub settlement: String,
    #[serde(default)]
    pub settlement_account: Option<String>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub exchange_rate: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InvoiceCandidateLine {
    pub line_no: i64,
    pub description: String,
    pub item: String,
    pub unit: String,
    pub qty: String,
    pub account: String,
    pub amount: i64,
    pub original: Option<i64>,
    pub suggested_vat_code: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InvoiceCandidate {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub partner: String,
    pub partner_name: String,
    pub net_amount: i64,
    pub currency: String,
    pub exchange_rate: String,
    pub lines: Vec<InvoiceCandidateLine>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InvoiceReceiptLineView {
    pub source_voucher_id: String,
    pub source_voucher_no: String,
    pub line_no: i64,
    pub description: String,
    pub item: String,
    pub account: String,
    pub amount: i64,
    pub vat_code: String,
    pub vat_amount: i64,
    pub non_deductible: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct InvoiceReceiptView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub partner: String,
    pub partner_name: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub invoice_date: String,
    pub net_amount: i64,
    pub vat_amount: i64,
    pub gross_amount: i64,
    pub settlement: String,
    pub source_nos: Vec<String>,
    pub lines: Vec<InvoiceReceiptLineView>,
    pub active: bool,
    pub currency: String,
    pub exchange_rate: String,
    pub vat_original: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<vab_domain::tax::TaxWarning>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TransitOpenRow {
    pub move_id: i64,
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub partner: String,
    pub partner_name: String,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub warehouse: String,
    pub account: String,
    pub qty: String,
    pub arrived_qty: String,
    pub remaining_qty: String,
    pub value: i64,
    pub arrived_value: i64,
    pub remaining_value: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct TransitArrivalLineInput {
    pub receipt_move_id: i64,
    pub qty: String,
    pub warehouse: String,
    #[serde(default)]
    pub inventory_account: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct TransitArrivalInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-04-03")]
    pub date: Date,
    #[serde(default)]
    pub memo: String,
    pub lines: Vec<TransitArrivalLineInput>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TransitArrivalLineView {
    pub line_no: i64,
    pub transit_move_id: i64,
    pub source_voucher_no: String,
    pub item: String,
    pub qty: String,
    pub amount: i64,
    pub from_account: String,
    pub warehouse: String,
    pub account: String,
    pub issue_move_id: Option<i64>,
    pub receipt_move_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TransitArrivalView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub memo: String,
    pub amount: i64,
    pub lines: Vec<TransitArrivalLineView>,
    pub active: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PurchaseCostTarget {
    pub voucher_id: String,
    #[serde(default)]
    pub amount: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PurchaseCostInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-15")]
    pub date: Date,
    pub partner: String,
    #[serde(default)]
    pub description: String,
    pub amount: i64,
    #[serde(default)]
    pub invoice: Option<TradeInvoice>,
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub vat_amount: Option<i64>,
    #[serde(default)]
    pub non_deductible: Option<bool>,
    #[serde(default)]
    pub vat_reason: Option<String>,
    #[serde(default = "credit")]
    pub settlement: String,
    #[serde(default)]
    pub settlement_account: Option<String>,
    #[serde(default)]
    pub allocate: String,
    pub targets: Vec<PurchaseCostTarget>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub exchange_rate: Option<String>,
    #[serde(default)]
    pub rate_reason: String,
    #[serde(default)]
    pub original: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PurchaseCostAllocRow {
    pub target_voucher_id: String,
    pub target_voucher_no: String,
    pub target_move_id: i64,
    pub item: String,
    pub warehouse: String,
    pub account: String,
    pub qty: String,
    pub value: i64,
    pub amount: i64,
    pub adjust_move_id: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PurchaseCostView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub partner: String,
    pub partner_name: String,
    pub description: String,
    pub amount: i64,
    pub vat_amount: i64,
    pub allocated: i64,
    pub allocate: String,
    pub invoice_no: String,
    pub settlement: String,
    pub allocations: Vec<PurchaseCostAllocRow>,
    pub active: bool,
    pub currency: String,
    pub original: Option<i64>,
    pub origin_no: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<vab_domain::tax::TaxWarning>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AllocatedCost {
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PurchaseDetailRow {
    pub kind: String,
    pub date: String,
    pub voucher_no: String,
    pub invoice_date: String,
    pub invoice_no: String,
    pub partner: String,
    pub partner_name: String,
    pub buyer: String,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub qty: String,
    pub unit_price: String,
    pub amount: i64,
    pub discount: i64,
    pub return_qty: String,
    pub return_amount: i64,
    pub reduction: i64,
    pub vat_amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PurchaseByBuyerRow {
    pub buyer: String,
    pub buyer_name: String,
    pub item: String,
    pub item_name: String,
    pub unit: String,
    pub qty: String,
    pub amount: i64,
    pub discount: i64,
    pub return_amount: i64,
    pub reduction: i64,
    pub net: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PayableInvoiceRow {
    pub partner: String,
    pub partner_name: String,
    pub date: String,
    pub voucher_no: String,
    pub voucher_id: Option<String>,
    pub voucher_type: String,
    pub invoice_no: String,
    pub due_date: String,
    pub amount: i64,
    pub paid: i64,
    pub open: i64,
    pub overdue_days: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct OrderProgressRow {
    pub order_no: String,
    pub date: String,
    pub due_date: String,
    pub partner: String,
    pub partner_name: String,
    pub status: String,
    pub line_no: i64,
    pub item: String,
    pub description: String,
    pub unit: String,
    pub qty: String,
    pub amount: i64,
    pub received_qty: String,
    pub received_amount: i64,
    pub remaining_qty: String,
    pub remaining_amount: i64,
    pub overdue: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct PurchaseCostReconRow {
    pub kind: String,
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub partner: String,
    pub amount: i64,
    pub allocated: i64,
    pub difference: i64,
}
