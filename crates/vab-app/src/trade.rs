use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;

fn credit() -> String {
    "credit".into()
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct TradeInvoice {
    pub form_no: String,
    pub series: String,
    pub number: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-05")]
    pub date: Date,
    #[serde(default)]
    pub kind: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct TradeDims {
    #[serde(default)]
    pub department: Option<String>,
    #[serde(default)]
    pub expense_item: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub contract: Option<String>,
    #[serde(default)]
    pub cost_object: Option<String>,
    #[serde(default)]
    pub statistic: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct TradeLine {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub warehouse: Option<String>,
    #[serde(default)]
    pub qty: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub unit_price: Option<String>,
    pub amount: i64,
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub vat_amount: Option<i64>,
    #[serde(default)]
    pub non_deductible: Option<bool>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub dims: TradeDims,
    #[serde(default)]
    pub stock_account: Option<String>,
    #[serde(default)]
    pub discount: Option<i64>,
    #[serde(default)]
    pub original: Option<i64>,
    #[serde(default)]
    pub import_duty: Option<i64>,
    #[serde(default)]
    pub excise_duty: Option<i64>,
    #[serde(default)]
    pub env_duty: Option<i64>,
    #[serde(default)]
    pub import_vat_code: Option<String>,
    #[serde(default)]
    pub import_vat_amount: Option<i64>,
    #[serde(default)]
    pub antidumping_duty: Option<i64>,
    #[serde(default)]
    pub antidumping_account: Option<String>,
    #[serde(default)]
    pub unreasonable: Option<bool>,
    #[serde(default)]
    pub lot_no: String,
    #[serde(default)]
    pub expiry: Option<String>,
    #[serde(default)]
    pub cogs_account: Option<String>,
    #[serde(default)]
    pub vat_account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seller: Option<crate::suggest::SellerLine>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filled: Vec<crate::suggest::FilledCell>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct TradeCost {
    #[serde(default)]
    pub description: String,
    pub amount: i64,
    #[serde(default)]
    pub partner: Option<String>,
    #[serde(default)]
    pub counter_account: Option<String>,
    #[serde(default)]
    pub allocate: Option<String>,
    #[serde(default)]
    pub invoice: Option<TradeInvoice>,
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub vat_amount: Option<i64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct PreCustomsCost {
    #[serde(default)]
    pub description: String,
    pub partner: String,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub exchange_rate: Option<String>,
    #[serde(default)]
    pub rate_reason: String,
    #[serde(default)]
    pub original: Option<i64>,
    #[serde(default)]
    pub amount: i64,
    #[serde(default)]
    pub allocate: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct TradeInput {
    #[serde(default)]
    pub voucher_no: Option<String>,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-05")]
    pub date: Date,
    pub partner: String,
    #[serde(default)]
    pub invoice: Option<TradeInvoice>,
    pub lines: Vec<TradeLine>,
    #[serde(default = "credit")]
    pub settlement: String,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub vat_reason: Option<String>,
    #[serde(default)]
    pub settlement_account: Option<String>,
    #[serde(default)]
    pub settlement_object: Option<String>,
    #[serde(default)]
    pub cash_functional: bool,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub exchange_rate: Option<String>,
    #[serde(default)]
    pub rate_reason: String,
    #[serde(default)]
    pub customs: Option<TradeInvoice>,
    #[serde(default)]
    pub costs: Vec<TradeCost>,
    #[serde(default)]
    pub pre_costs: Vec<PreCustomsCost>,
    #[serde(default)]
    pub deliverer: String,
    #[serde(default)]
    pub buyer: Option<String>,
    #[serde(default)]
    pub attachments: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub doc_type: Option<String>,
    #[serde(default)]
    pub invoice_mode: Option<String>,
    #[serde(default)]
    pub payment_method: Option<String>,
    #[serde(default)]
    pub customs_rate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept_duplicate: Option<String>,
}

impl TradeInput {
    pub fn new(date: Date, partner: String, lines: Vec<TradeLine>) -> Self {
        Self {
            voucher_no: None,
            date,
            partner,
            invoice: None,
            lines,
            settlement: credit(),
            memo: String::new(),
            vat_reason: None,
            settlement_account: None,
            settlement_object: None,
            cash_functional: false,
            currency: None,
            exchange_rate: None,
            rate_reason: String::new(),
            customs: None,
            costs: Vec::new(),
            pre_costs: Vec::new(),
            deliverer: String::new(),
            buyer: None,
            attachments: String::new(),
            reference: String::new(),
            doc_type: None,
            invoice_mode: None,
            payment_method: None,
            customs_rate: None,
            accept_duplicate: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TradeView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub kind: String,
    pub date: String,
    pub partner: String,
    pub invoice_no: String,
    pub net_amount: i64,
    pub vat_amount: i64,
    pub gross_amount: i64,
    pub settlement: String,
    pub settlement_account: String,
    pub stock_moves: Vec<i64>,
    pub active: bool,
    pub status: String,
    pub currency: String,
    pub deliverer: String,
    pub buyer: String,
    pub buyer_name: String,
    pub attachments: String,
    pub reference: String,
    pub invoice_late: bool,
    pub invoice_receipt_no: String,
    pub allocated_costs: Vec<crate::purchase::AllocatedCost>,
    pub doc_type: String,
    pub invoice_mode: String,
    pub payment_method: String,
    pub issued: Vec<crate::stock_doc::StockLinkView>,
    pub link_notes: Vec<String>,
    pub unseen_cells: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<vab_domain::tax::TaxWarning>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OffsetInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-31")]
    pub date: Date,
    pub customer: String,
    pub supplier: String,
    pub amount: i64,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub payable_account: Option<String>,
    #[serde(default)]
    pub receivable_account: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub exchange_rate: Option<String>,
    #[serde(default)]
    pub original: Option<i64>,
    #[serde(default)]
    pub three_party_reason: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AdjustLine {
    #[serde(default)]
    pub description: String,
    pub amount: i64,
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub account: Option<String>,
    #[serde(default)]
    pub item: Option<String>,
    #[serde(default)]
    pub warehouse: Option<String>,
    #[serde(default)]
    pub qty: Option<String>,
    #[serde(default)]
    pub cost: Option<i64>,
    #[serde(default)]
    pub lot_no: String,
    #[serde(default)]
    pub expiry: Option<String>,
    #[serde(default)]
    pub stock_account: Option<String>,
    #[serde(default)]
    pub cogs_account: Option<String>,
    #[serde(default)]
    pub vat_account: Option<String>,
    #[serde(default)]
    pub vat_amount: Option<i64>,
    #[serde(default)]
    pub original: Option<i64>,
    #[serde(default)]
    pub lots: Vec<crate::stock::IssueLotInput>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AdjustInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-05")]
    pub date: Date,
    pub kind: String,
    pub partner: String,
    #[serde(default)]
    pub original_invoice: Option<TradeInvoice>,
    #[serde(default)]
    pub invoice: Option<TradeInvoice>,
    pub lines: Vec<AdjustLine>,
    #[serde(default = "credit")]
    pub settlement: String,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub settlement_account: Option<String>,
    #[serde(default)]
    pub vat_reason: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub exchange_rate: Option<String>,
    #[serde(default)]
    pub rate_reason: String,
    #[serde(default)]
    pub cash_functional: bool,
    #[serde(default)]
    pub source_voucher_id: Option<String>,
}

impl AdjustInput {
    pub fn new(date: Date, kind: String, partner: String, lines: Vec<AdjustLine>) -> Self {
        Self {
            date,
            kind,
            partner,
            original_invoice: None,
            invoice: None,
            lines,
            settlement: credit(),
            memo: String::new(),
            settlement_account: None,
            vat_reason: None,
            currency: None,
            exchange_rate: None,
            rate_reason: String::new(),
            cash_functional: false,
            source_voucher_id: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdjustView {
    pub voucher_id: String,
    pub voucher_no: String,
    pub kind: String,
    pub date: String,
    pub partner: String,
    pub original_invoice_no: String,
    pub invoice_no: String,
    pub net_amount: i64,
    pub vat_amount: i64,
    pub gross_amount: i64,
    pub settlement: String,
    pub settlement_account: String,
    pub active: bool,
    pub currency: String,
    pub original_amount: Option<i64>,
    pub source_voucher_id: String,
    pub created_by: String,
    pub warnings: Vec<vab_domain::tax::TaxWarning>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct TradeLineRow {
    pub voucher_id: String,
    pub voucher_no: String,
    pub kind: String,
    pub date: String,
    pub partner: String,
    pub partner_name: String,
    pub invoice_no: String,
    pub line_no: i64,
    pub item: String,
    pub description: String,
    pub unit: String,
    pub qty: String,
    pub unit_price: String,
    pub price_derived: bool,
    pub cost_price: String,
    pub amount: i64,
    pub vat_code: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct EinvUpsert {
    pub direction: String,
    pub source: String,
    pub portal: String,
    pub seller_tax_code: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub issue_date: String,
    pub party_name: String,
    pub party_tax_code: String,
    pub net: Option<i64>,
    pub vat: Option<i64>,
    pub gross: Option<i64>,
    pub gdt_status: String,
    pub xml: Option<Vec<u8>>,
    pub detail_json: Option<String>,
    pub invoice_status: String,
    pub doc_kind: String,
    pub currency: String,
    pub fx_rate: String,
    pub buyer_tax_code: String,
    pub rel_nature: String,
    pub rel_form_no: String,
    pub rel_series: String,
    pub rel_number: String,
    pub rel_date: String,
}

#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct EinvInboxRow {
    pub id: i64,
    pub direction: String,
    pub source: String,
    pub portal: String,
    pub seller_tax_code: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub issue_date: String,
    pub party_name: String,
    pub party_tax_code: String,
    pub net_amount: Option<i64>,
    pub vat_amount: Option<i64>,
    pub gross_amount: Option<i64>,
    pub gdt_status: String,
    pub has_xml: bool,
    pub has_detail: bool,
    pub voucher_no: String,
    pub invoice_status: String,
    pub doc_kind: String,
    pub currency: String,
    pub fx_rate: String,
    pub buyer_tax_code: String,
    pub rel_nature: String,
    pub rel_form_no: String,
    pub rel_series: String,
    pub rel_number: String,
    pub rel_date: String,
    pub buyer_mismatch: bool,
}

#[derive(Clone, Debug)]
pub struct EinvRecord {
    pub row: EinvInboxRow,
    pub xml: Option<Vec<u8>>,
    pub detail_json: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub struct EinvSkip {
    pub reason: String,
    pub by: String,
    pub at: String,
}

#[derive(Clone, Debug, Default, Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct EinvItemMap {
    pub seller_tax_code: String,
    #[serde(default)]
    pub seller_item_code: String,
    #[serde(default)]
    pub seller_item_name: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub item_code: String,
    #[serde(default)]
    pub account: String,
}

pub fn einv_doc_kind(form_no: &str) -> &'static str {
    match form_no.trim() {
        "1" => "vat",
        "2" => "sales",
        "6" => "delivery",
        _ => "other",
    }
}
