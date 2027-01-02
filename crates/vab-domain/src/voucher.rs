use crate::dates::serde_date;
use crate::error::DomainError;
use crate::ids::{AccountId, LedgerEntryId, NumberRuleId, ObjectId, UserId, VoucherId};
use crate::money::{CurrencyCode, ExchangeRate, LineAmount};
use crate::numbering::VoucherNo;
use serde::{Deserialize, Serialize};
use std::fmt;
use time::{Date, OffsetDateTime};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String))]
#[serde(try_from = "String", into = "String")]
pub struct VoucherType(String);

impl VoucherType {
    pub const PT: &'static str = "PT";
    pub const PC: &'static str = "PC";
    pub const BN: &'static str = "BN";
    pub const BC: &'static str = "BC";
    pub const PKT: &'static str = "PKT";
    pub const KC: &'static str = "KC";
    pub fn new(s: &str) -> Result<Self, DomainError> {
        let ok = (1..=6).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        if !ok {
            return Err(DomainError::InvalidInput(format!(
                "loại chứng từ không hợp lệ: {s:?}"
            )));
        }
        Ok(VoucherType(s.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Display for VoucherType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl TryFrom<String> for VoucherType {
    type Error = DomainError;
    fn try_from(s: String) -> Result<Self, DomainError> {
        VoucherType::new(&s)
    }
}
impl From<VoucherType> for String {
    fn from(v: VoucherType) -> String {
        v.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum VoucherStatus {
    Draft,
    Submitted,
    Approved,
    Posted,
    Cancelled,
}
impl VoucherStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Submitted => "submitted",
            Self::Approved => "approved",
            Self::Posted => "posted",
            Self::Cancelled => "cancelled",
        }
    }
    pub fn parse(s: &str) -> Result<Self, DomainError> {
        Ok(match s {
            "draft" => Self::Draft,
            "submitted" => Self::Submitted,
            "approved" => Self::Approved,
            "posted" => Self::Posted,
            "cancelled" => Self::Cancelled,
            _ => {
                return Err(DomainError::InvalidInput(format!(
                    "trạng thái chứng từ không hợp lệ: {s}"
                )));
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct VoucherLine {
    pub debit_account: AccountId,
    pub credit_account: AccountId,
    pub amount: LineAmount,
    pub debit_object: Option<ObjectId>,
    pub credit_object: Option<ObjectId>,
    pub memo: String,
    #[serde(default)]
    pub tax: Option<crate::tax::LineTax>,
    #[serde(default)]
    pub dims: crate::dims::Dims,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Voucher {
    pub id: VoucherId,
    pub voucher_type: VoucherType,
    pub voucher_no: VoucherNo,
    pub number_rule_id: Option<NumberRuleId>,
    pub currency: Option<CurrencyCode>,
    pub exchange_rate: Option<ExchangeRate>,
    #[serde(default)]
    pub cash_functional: bool,
    #[serde(with = "serde_date")]
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date))]
    pub voucher_date: Date,
    #[serde(with = "serde_date")]
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date))]
    pub posting_date: Date,
    pub memo: String,
    pub object_id: Option<ObjectId>,
    pub status: VoucherStatus,
    pub created_by: UserId,
    #[serde(with = "time::serde::rfc3339")]
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = DateTime))]
    pub created_at: OffsetDateTime,
    pub approved_by: Option<UserId>,
    pub posted_by: Option<UserId>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[cfg_attr(feature = "openapi", schema(value_type = Option<String>, format = DateTime))]
    pub posted_at: Option<OffsetDateTime>,
    pub version: i64,
    pub request_id: Option<String>,
    pub posting_revision: i32,
    pub source: String,
    pub entry_id: Option<LedgerEntryId>,
    pub lines: Vec<VoucherLine>,
}

impl Voucher {
    pub fn source_key(&self) -> String {
        format!("{}:{}", self.id, self.posting_revision)
    }
}
