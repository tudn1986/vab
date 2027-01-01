use crate::error::DomainError;
use rust_decimal::prelude::*;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = i64))]
#[serde(try_from = "i64", into = "i64")]
pub struct Money(i64);

impl Money {
    pub const MAX_LINE: i64 = 999_999_999_999_999;

    pub fn line_amount(v: i64) -> Result<Self, DomainError> {
        if v <= 0 || v > Self::MAX_LINE {
            return Err(DomainError::InvalidAmount(v));
        }
        Ok(Money(v))
    }
    pub fn get(self) -> i64 {
        self.0
    }
    pub fn checked_add(self, o: Money) -> Option<Money> {
        self.0.checked_add(o.0).map(Money)
    }
}

impl TryFrom<i64> for Money {
    type Error = DomainError;
    fn try_from(v: i64) -> Result<Self, DomainError> {
        Money::line_amount(v)
    }
}
impl From<Money> for i64 {
    fn from(m: Money) -> i64 {
        m.0
    }
}
impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String))]
pub struct CurrencyCode([u8; 3]);

impl CurrencyCode {
    pub const VND: CurrencyCode = CurrencyCode(*b"VND");
    pub fn new(s: &str) -> Result<Self, DomainError> {
        let b = s.as_bytes();
        if b.len() != 3 || !b.iter().all(|c| c.is_ascii_uppercase()) {
            return Err(DomainError::FxInvalid(format!(
                "mã tiền tệ không hợp lệ: {s:?}"
            )));
        }
        Ok(CurrencyCode([b[0], b[1], b[2]]))
    }
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("ascii")
    }
}
impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
impl TryFrom<String> for CurrencyCode {
    type Error = DomainError;
    fn try_from(s: String) -> Result<Self, DomainError> {
        CurrencyCode::new(&s)
    }
}
impl From<CurrencyCode> for String {
    fn from(c: CurrencyCode) -> String {
        c.as_str().to_owned()
    }
}
impl Serialize for CurrencyCode {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}
impl<'de> Deserialize<'de> for CurrencyCode {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        CurrencyCode::new(&s).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Conversion {
    Multiply,
    Divide,
}

impl Conversion {
    pub fn as_char(self) -> char {
        match self {
            Conversion::Multiply => 'M',
            Conversion::Divide => 'D',
        }
    }
    pub fn from_char(c: char) -> Result<Self, DomainError> {
        match c {
            'M' => Ok(Conversion::Multiply),
            'D' => Ok(Conversion::Divide),
            _ => Err(DomainError::FxInvalid(format!(
                "phép quy đổi không hợp lệ: {c}"
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Currency {
    pub code: CurrencyCode,
    pub name: String,
    pub minor_units: u8,
    pub conversion: Conversion,
    pub active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String))]
pub struct ExchangeRate(Decimal);

impl ExchangeRate {
    pub fn new(d: Decimal) -> Result<Self, DomainError> {
        if d <= Decimal::ZERO {
            return Err(DomainError::InvalidRate(format!("tỷ giá phải > 0: {d}")));
        }
        if d.normalize().scale() > 6 {
            return Err(DomainError::InvalidRate(format!(
                "tỷ giá tối đa 6 chữ số thập phân: {d}"
            )));
        }
        Ok(ExchangeRate(d.normalize()))
    }
    pub fn parse(s: &str) -> Result<Self, DomainError> {
        let d = Decimal::from_str(s.trim())
            .map_err(|_| DomainError::InvalidRate(format!("không đọc được tỷ giá: {s:?}")))?;
        Self::new(d)
    }
    pub fn get(&self) -> Decimal {
        self.0
    }
}
impl fmt::Display for ExchangeRate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl TryFrom<String> for ExchangeRate {
    type Error = DomainError;
    fn try_from(s: String) -> Result<Self, DomainError> {
        ExchangeRate::parse(&s)
    }
}
impl From<ExchangeRate> for String {
    fn from(r: ExchangeRate) -> String {
        r.0.to_string()
    }
}
impl Serialize for ExchangeRate {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0.to_string())
    }
}
impl<'de> Deserialize<'de> for ExchangeRate {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        ExchangeRate::parse(&s).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ForeignPart {
    pub currency: CurrencyCode,
    pub original: Money,
    pub rate: ExchangeRate,
    pub manual: bool,
    #[serde(default)]
    pub advance: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LineAmount {
    pub amount: Money,
    pub foreign: Option<ForeignPart>,
}

impl LineAmount {
    pub fn functional(amount: Money) -> Self {
        LineAmount {
            amount,
            foreign: None,
        }
    }

    pub fn from_foreign(
        original: Money,
        currency: &Currency,
        functional_minor_units: u8,
        rate: ExchangeRate,
    ) -> Result<Self, DomainError> {
        let amount = convert(
            original,
            currency.minor_units,
            functional_minor_units,
            rate,
            currency.conversion,
        )?;
        Ok(LineAmount {
            amount,
            foreign: Some(ForeignPart {
                currency: currency.code,
                original,
                rate,
                manual: false,
                advance: false,
            }),
        })
    }

    pub fn manual(original: Money, currency: &Currency, rate: ExchangeRate, amount: Money) -> Self {
        LineAmount {
            amount,
            foreign: Some(ForeignPart {
                currency: currency.code,
                original,
                rate,
                manual: true,
                advance: false,
            }),
        }
    }
}

fn pow10(n: u8) -> Decimal {
    Decimal::from(10i64.pow(u32::from(n)))
}

pub fn convert(
    original: Money,
    from_minor: u8,
    to_minor: u8,
    rate: ExchangeRate,
    conv: Conversion,
) -> Result<Money, DomainError> {
    let major = Decimal::from(original.get())
        .checked_div(pow10(from_minor))
        .ok_or(DomainError::Overflow)?;
    let converted = match conv {
        Conversion::Multiply => major.checked_mul(rate.get()),
        Conversion::Divide => major.checked_div(rate.get()),
    }
    .ok_or(DomainError::Overflow)?;
    let minor = converted
        .checked_mul(pow10(to_minor))
        .ok_or(DomainError::Overflow)?;
    let rounded = minor.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    let v = rounded.to_i64().ok_or(DomainError::Overflow)?;
    Money::line_amount(v).map_err(|_| {
        DomainError::FxInvalid(format!(
            "số quy đổi ra {v} không hợp lệ (nguyên tệ {original}, tỷ giá {rate})"
        ))
    })
}

pub fn mul_div_round(value: i64, num: i64, den: i64) -> Result<i64, DomainError> {
    if den == 0 {
        return Err(DomainError::Overflow);
    }
    let n = i128::from(value) * i128::from(num);
    let d = i128::from(den);
    let neg = (n < 0) != (d < 0);
    let (n, d) = (n.abs(), d.abs());
    let q = (2 * n + d) / (2 * d);
    let q = if neg { -q } else { q };
    i64::try_from(q).map_err(|_| DomainError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd() -> Currency {
        Currency {
            code: CurrencyCode::new("USD").unwrap(),
            name: "Đô la Mỹ".into(),
            minor_units: 2,
            conversion: Conversion::Multiply,
            active: true,
        }
    }

    #[test]
    fn money_rejects_zero_negative_and_too_big() {
        assert!(Money::line_amount(0).is_err());
        assert!(Money::line_amount(-5).is_err());
        assert!(Money::line_amount(Money::MAX_LINE + 1).is_err());
        assert_eq!(Money::line_amount(1).unwrap().get(), 1);
        assert!(serde_json::from_str::<Money>("-3").is_err());
    }

    #[test]
    fn rate_validation() {
        assert!(ExchangeRate::parse("25400.5").is_ok());
        assert!(ExchangeRate::parse("0").is_err());
        assert!(ExchangeRate::parse("-1").is_err());
        assert!(ExchangeRate::parse("1.1234567").is_err());
        assert!(ExchangeRate::parse("abc").is_err());
    }

    #[test]
    fn usd_to_vnd_rounds_half_away_from_zero() {
        let a = LineAmount::from_foreign(
            Money::line_amount(10_000).unwrap(),
            &usd(),
            0,
            ExchangeRate::parse("25400.5").unwrap(),
        )
        .unwrap();
        assert_eq!(a.amount.get(), 2_540_050);
        let b = LineAmount::from_foreign(
            Money::line_amount(1).unwrap(),
            &usd(),
            0,
            ExchangeRate::parse("25350").unwrap(),
        )
        .unwrap();
        assert_eq!(b.amount.get(), 254);
    }

    #[test]
    fn divide_conversion() {
        let vnd = Currency {
            code: CurrencyCode::VND,
            name: "VND".into(),
            minor_units: 0,
            conversion: Conversion::Divide,
            active: true,
        };
        let a = LineAmount::from_foreign(
            Money::line_amount(2_540_000).unwrap(),
            &vnd,
            2,
            ExchangeRate::parse("25400").unwrap(),
        )
        .unwrap();
        assert_eq!(a.amount.get(), 10_000);
    }

    #[test]
    fn mul_div_rounding() {
        assert_eq!(mul_div_round(10, 1, 4).unwrap(), 3);
        assert_eq!(mul_div_round(-10, 1, 4).unwrap(), -3);
        assert_eq!(mul_div_round(7, 1, 2).unwrap(), 4);
        assert!(mul_div_round(1, 1, 0).is_err());
    }
}
