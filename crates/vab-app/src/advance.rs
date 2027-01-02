use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;
use vab_domain::{Dims, ObjectId};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct LineInvoice {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub form_no: String,
    pub series: String,
    pub number: String,
    pub date: String,
    #[serde(default)]
    pub party_tax_code: String,
    pub party_name: String,
    #[serde(default)]
    pub party_address: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ExpenseLine {
    pub debit_account: String,
    pub amount: i64,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub debit_object: Option<ObjectId>,
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub vat_amount: Option<i64>,
    #[serde(default)]
    pub non_deductible: bool,
    #[serde(default)]
    pub invoice: Option<LineInvoice>,
    #[serde(default)]
    pub dims: Dims,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AdvanceItemInput {
    pub source_ref: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AdvanceDifferenceInput {
    pub method: String,
    pub account: String,
    #[serde(default)]
    pub date: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct AdvanceSettlementInput {
    #[serde(default)]
    pub voucher_no: Option<String>,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-05")]
    pub date: Date,
    #[serde(default)]
    pub memo: String,
    #[schema(value_type = String, format = Uuid)]
    pub employee: ObjectId,
    #[serde(default)]
    pub advance_account: String,
    #[serde(default)]
    pub items: Vec<AdvanceItemInput>,
    #[serde(default)]
    pub applied: Option<i64>,
    pub lines: Vec<ExpenseLine>,
    #[serde(default)]
    pub difference: Option<AdvanceDifferenceInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<i64>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdvanceOpenItem {
    pub source_ref: String,
    pub voucher_no: String,
    pub voucher_type: String,
    pub date: String,
    pub memo: String,
    pub employee: String,
    pub employee_code: String,
    pub employee_name: String,
    pub account: String,
    pub amount: i64,
    pub settled: i64,
    pub returned: i64,
    pub remaining: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdvanceEmployee {
    pub employee: String,
    pub code: String,
    pub name: String,
    pub account: String,
    pub balance: i64,
    pub oldest: Option<String>,
    pub pending_differences: u32,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdvanceOpenView {
    pub as_of: String,
    pub employees: Vec<AdvanceEmployee>,
    pub items: Vec<AdvanceOpenItem>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdvanceSettlementItem {
    pub source_ref: String,
    pub voucher_no: String,
    pub date: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct AdvanceSettlementView {
    pub id: i64,
    pub voucher_id: String,
    pub voucher_no: String,
    pub date: String,
    pub memo: String,
    pub employee: String,
    pub employee_code: String,
    pub employee_name: String,
    pub advance_account: String,
    pub applied: i64,
    pub spent: i64,
    pub difference: i64,
    pub difference_state: String,
    pub difference_method: Option<String>,
    pub difference_voucher_id: Option<String>,
    pub difference_voucher_no: Option<String>,
    pub difference_voucher_type: Option<String>,
    pub items: Vec<AdvanceSettlementItem>,
    pub lines: Vec<ExpenseLine>,
    pub warnings: Vec<String>,
    pub version: i64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ReasonInput {
    #[serde(default)]
    pub reason: String,
}
