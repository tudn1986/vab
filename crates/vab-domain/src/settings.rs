use crate::dates::serde_date;
use crate::error::DomainError;
use crate::money::CurrencyCode;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::Date;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CompanyProfile {
    pub name: String,
    pub tax_code: String,
    pub address: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookRateMethod {
    WeightedAverage,
    SpecificIdentification,
}
impl BookRateMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WeightedAverage => "weighted_average",
            Self::SpecificIdentification => "specific_identification",
        }
    }
    pub fn parse(s: &str) -> Result<Self, DomainError> {
        match s {
            "weighted_average" => Ok(Self::WeightedAverage),
            "specific_identification" => Ok(Self::SpecificIdentification),
            _ => Err(DomainError::InvalidInput(format!(
                "phương pháp tỷ giá ghi sổ không hợp lệ: {s}"
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountingSettings {
    pub regime: String,
    pub rule_package: String,
    pub rule_package_version: String,
    pub fy_start_month: u8,
    #[serde(with = "serde_date")]
    pub books_start_date: Date,
    pub functional_currency: CurrencyCode,
    pub foreign_enabled: bool,
    pub book_rate: BookRateMethod,
    pub rate_tolerance: Decimal,
}
