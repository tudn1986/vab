use crate::input::VoucherLineInput;
use serde::{Deserialize, Serialize};
use vab_domain::ObjectId;

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct RecurringInvoiceTemplate {
    #[serde(default)]
    pub direction: String,
    pub vat_code: String,
    #[serde(default)]
    pub vat_account: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub form_no: String,
    #[serde(default)]
    pub series: String,
    pub party_name: String,
    #[serde(default)]
    pub party_tax_code: String,
    #[serde(default)]
    pub party_address: String,
    #[serde(default)]
    pub non_deductible: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RecurringInvoiceData {
    pub number: String,
    pub date: String,
    #[serde(default)]
    pub series: String,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub vat_amount: Option<i64>,
    #[serde(default)]
    pub vat_code: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RecurringRunInvoice {
    pub id: i64,
    pub invoice: RecurringInvoiceData,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RecurringInvoiceInput {
    pub month: String,
    pub invoice: RecurringInvoiceData,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RecurringInput {
    pub code: String,
    pub name: String,
    pub voucher_type: String,
    pub day_of_month: u32,
    pub start_month: String,
    #[serde(default)]
    pub end_month: Option<String>,
    #[serde(default = "yes")]
    pub active: bool,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub object_id: Option<ObjectId>,
    #[serde(default)]
    pub currency: Option<String>,
    pub lines: Vec<VoucherLineInput>,
    #[serde(default)]
    pub invoice: Option<RecurringInvoiceTemplate>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RecurringFromVoucher {
    #[schema(value_type = String, format = Uuid)]
    pub voucher_id: vab_domain::VoucherId,
    pub code: String,
    pub name: String,
    pub day_of_month: u32,
    pub start_month: String,
    #[serde(default)]
    pub end_month: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RecurringLineView {
    pub debit_account: String,
    pub credit_account: String,
    pub amount: i64,
    pub original: Option<i64>,
    pub debit_object: Option<String>,
    pub credit_object: Option<String>,
    pub debit_object_label: String,
    pub credit_object_label: String,
    pub memo: String,
    pub dims: vab_domain::Dims,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RecurringView {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub voucher_type: String,
    pub day_of_month: u32,
    pub start_month: String,
    pub end_month: Option<String>,
    pub active: bool,
    pub memo: String,
    pub object_id: Option<String>,
    pub object_label: String,
    pub currency: Option<String>,
    pub lines: Vec<RecurringLineView>,
    pub invoice: Option<RecurringInvoiceTemplate>,
    pub total: i64,
    pub runs: u32,
    pub last_month: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RecurringDueView {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub voucher_type: String,
    pub date: String,
    pub state: String,
    pub voucher_no: Option<String>,
    pub voucher_id: Option<String>,
    pub total: i64,
    pub vat: i64,
    pub currency: Option<String>,
    pub invoice_state: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RecurringRunInput {
    pub month: String,
    #[serde(default)]
    pub ids: Vec<i64>,
    #[serde(default = "yes")]
    pub post: bool,
    #[serde(default)]
    pub invoices: Vec<RecurringRunInvoice>,
    #[serde(default)]
    pub without_invoice: bool,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RecurringRunItem {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub status: String,
    pub voucher_no: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RecurringRunView {
    pub month: String,
    pub created: u32,
    pub skipped: u32,
    pub failed: u32,
    pub items: Vec<RecurringRunItem>,
}
