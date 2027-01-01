use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::dates::serde_date;
use vab_domain::tax::LineTax;
use vab_domain::{AccountId, ObjectId};

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateDataInput {
    pub code: String,
    pub company_name: String,
    #[serde(default)]
    pub tax_code: String,
    #[serde(default)]
    pub address: String,
    #[serde(default = "default_package")]
    pub rule_package: String,
    #[serde(default = "one")]
    pub fy_start_month: u8,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-01-01")]
    pub books_start_date: Date,
    #[serde(default = "vnd")]
    pub functional_currency: String,
    #[serde(default)]
    pub foreign_enabled: bool,
    #[serde(default = "deduction")]
    pub vat_method: String,
    #[serde(default = "month")]
    pub vat_period: String,
    pub admin_username: String,
    pub admin_password: String,
    #[serde(default)]
    pub admin_display_name: String,
}
fn default_package() -> String {
    "VN-TT99-2026".into()
}
fn one() -> u8 {
    1
}
fn vnd() -> String {
    "VND".into()
}
fn deduction() -> String {
    "deduction".into()
}
fn month() -> String {
    "month".into()
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct VoucherLineInput {
    #[schema(value_type = Option<String>, format = Uuid)]
    pub debit_account: Option<AccountId>,
    #[schema(value_type = Option<String>, format = Uuid)]
    pub credit_account: Option<AccountId>,
    #[serde(default)]
    pub debit_code: Option<String>,
    #[serde(default)]
    pub credit_code: Option<String>,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub original: Option<i64>,
    #[serde(default)]
    pub rate: Option<String>,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub debit_object: Option<ObjectId>,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub credit_object: Option<ObjectId>,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub tax: Option<LineTax>,
    #[serde(default)]
    pub dims: vab_domain::Dims,
    #[serde(skip)]
    #[schema(ignore)]
    pub dong_only: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct RenumberInput {
    pub voucher_no: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub version: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct VoucherInput {
    pub voucher_type: String,
    #[serde(default)]
    pub voucher_no: Option<String>,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-05")]
    pub voucher_date: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-05")]
    pub posting_date: Date,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub object_id: Option<ObjectId>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub exchange_rate: Option<String>,
    #[serde(default)]
    pub rate_reason: String,
    #[serde(default)]
    pub cash_functional: bool,
    pub lines: Vec<VoucherLineInput>,
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub cash_item: Option<String>,
}

impl VoucherInput {
    pub fn new(
        voucher_type: String,
        voucher_date: Date,
        posting_date: Date,
        lines: Vec<VoucherLineInput>,
    ) -> Self {
        Self {
            voucher_type,
            voucher_no: None,
            voucher_date,
            posting_date,
            memo: String::new(),
            object_id: None,
            currency: None,
            exchange_rate: None,
            rate_reason: String::new(),
            cash_functional: false,
            lines,
            cash_item: None,
            version: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OpeningLineInput {
    #[schema(value_type = String, format = Uuid)]
    pub account: AccountId,
    pub side: String,
    pub amount: i64,
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub object_id: Option<ObjectId>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub original: Option<i64>,
    #[serde(default)]
    pub rate: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OpeningSaveInput {
    #[serde(default)]
    pub replace: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub preview: bool,
}

impl OpeningSaveInput {
    pub fn new() -> Self {
        Self::default()
    }
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct NewUserInput {
    pub username: String,
    #[serde(default)]
    pub display_name: String,
    pub password: String,
    #[serde(default)]
    pub self_posting: bool,
    #[serde(default)]
    pub role_codes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateAccountInput {
    pub name: String,
    pub nature: String,
    pub is_contra: bool,
    #[serde(default)]
    pub object_kind: Option<String>,
    pub track_fx: bool,
    #[serde(default)]
    pub dim_required: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub struct ObjectSplitView {
    pub account: String,
    pub balance: i64,
    pub lines: i64,
    pub last_date: Option<String>,
    pub blocked: String,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ObjectSplitPart {
    #[schema(value_type = String, format = Uuid)]
    pub object: ObjectId,
    pub amount: i64,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ObjectSplitInput {
    pub object_kind: String,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-31")]
    pub date: Date,
    pub parts: Vec<ObjectSplitPart>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct NewAccountInput {
    pub code: String,
    pub name: String,
    #[schema(value_type = String, format = Uuid)]
    pub parent: AccountId,
    #[serde(default)]
    pub policy_note: String,
    #[serde(default, with = "crate::stock::serde_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub move_balance: Option<time::Date>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct NewObjectInput {
    pub code: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub tax_code: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub roles: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateObjectInput {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub tax_code: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub roles: Option<Vec<String>>,
    #[serde(default)]
    pub expected: Option<ObjectExpected>,
}

#[derive(Clone, Debug, Default, Deserialize, utoipa::ToSchema)]
pub struct ObjectExpected {
    pub name: String,
    #[serde(default)]
    pub tax_code: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub roles: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ObjectRolesInput {
    pub roles: Vec<String>,
}
