use crate::error::DomainError;
use crate::ids::NumberRuleId;
use serde::{Deserialize, Serialize};
use std::fmt;
use time::Date;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String))]
#[serde(try_from = "String", into = "String")]
pub struct VoucherNo(String);

impl VoucherNo {
    pub fn new(s: &str) -> Result<Self, DomainError> {
        let t = s.trim();
        let n = t.chars().count();
        if n == 0 || n > 20 || t.chars().any(|c| c.is_control()) {
            return Err(DomainError::InvalidVoucherNo(format!(
                "{s:?} (cần 1–20 ký tự in được)"
            )));
        }
        Ok(VoucherNo(t.to_owned()))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl fmt::Display for VoucherNo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl TryFrom<String> for VoucherNo {
    type Error = DomainError;
    fn try_from(s: String) -> Result<Self, DomainError> {
        VoucherNo::new(&s)
    }
}
impl From<VoucherNo> for String {
    fn from(v: VoucherNo) -> String {
        v.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetCycle {
    Never,
    Year,
    Month,
}
impl ResetCycle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Year => "year",
            Self::Month => "month",
        }
    }
    pub fn parse(s: &str) -> Result<Self, DomainError> {
        match s {
            "never" => Ok(Self::Never),
            "year" => Ok(Self::Year),
            "month" => Ok(Self::Month),
            _ => Err(DomainError::InvalidNumberRule(format!(
                "chu kỳ đặt lại không hợp lệ: {s}"
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Lit(String),
    Yyyy,
    Yy,
    Mm,
    Seq(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberPattern {
    source: String,
    tokens: Vec<Token>,
}

impl NumberPattern {
    pub fn parse(src: &str) -> Result<Self, DomainError> {
        let bad = |m: &str| DomainError::InvalidNumberRule(format!("{m} trong mẫu {src:?}"));
        let mut tokens = Vec::new();
        let mut lit = String::new();
        let mut chars = src.chars();
        while let Some(c) = chars.next() {
            match c {
                '{' => {
                    let mut name = String::new();
                    loop {
                        match chars.next() {
                            Some('}') => break,
                            Some(ch) => name.push(ch),
                            None => return Err(bad("thiếu dấu }")),
                        }
                    }
                    if !lit.is_empty() {
                        tokens.push(Token::Lit(std::mem::take(&mut lit)));
                    }
                    tokens.push(match name.as_str() {
                        "yyyy" => Token::Yyyy,
                        "yy" => Token::Yy,
                        "mm" => Token::Mm,
                        s if s.starts_with("seq:") => {
                            let n: u8 = s[4..]
                                .parse()
                                .map_err(|_| bad("độ rộng {seq:n} không hợp lệ"))?;
                            if !(1..=10).contains(&n) {
                                return Err(bad("độ rộng {seq:n} phải từ 1 đến 10"));
                            }
                            Token::Seq(n)
                        }
                        _ => return Err(bad(&format!("trường không hỗ trợ {{{name}}}"))),
                    });
                }
                '}' => return Err(bad("thừa dấu }")),
                c if c.is_control() => return Err(bad("ký tự điều khiển")),
                c => lit.push(c),
            }
        }
        if !lit.is_empty() {
            tokens.push(Token::Lit(lit));
        }
        if tokens.iter().filter(|t| matches!(t, Token::Seq(_))).count() != 1 {
            return Err(bad("phải có đúng một trường {seq:n}"));
        }
        let p = NumberPattern {
            source: src.to_owned(),
            tokens,
        };
        if p.max_len() > 20 {
            return Err(bad("số chứng từ dài quá 20 ký tự"));
        }
        Ok(p)
    }
    pub fn as_str(&self) -> &str {
        &self.source
    }
    fn has(&self, f: impl Fn(&Token) -> bool) -> bool {
        self.tokens.iter().any(f)
    }
    fn max_len(&self) -> usize {
        self.tokens
            .iter()
            .map(|t| match t {
                Token::Lit(s) => s.chars().count(),
                Token::Yyyy => 4,
                Token::Yy | Token::Mm => 2,
                Token::Seq(n) => usize::from(*n),
            })
            .sum()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NumberRule {
    pub id: NumberRuleId,
    pub code: String,
    pub name: String,
    pub pattern: NumberPattern,
    pub reset: ResetCycle,
    pub start_value: u64,
    pub active: bool,
}

impl NumberRule {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.code.trim().is_empty() || self.name.trim().is_empty() {
            return Err(DomainError::InvalidNumberRule(
                "mã và tên quy tắc là bắt buộc".into(),
            ));
        }
        if self.start_value == 0 {
            return Err(DomainError::InvalidNumberRule(
                "giá trị bắt đầu phải > 0".into(),
            ));
        }
        let year = self.pattern.has(|t| matches!(t, Token::Yyyy | Token::Yy));
        let month = self.pattern.has(|t| matches!(t, Token::Mm));
        match self.reset {
            ResetCycle::Never => {}
            ResetCycle::Year if !year => {
                return Err(DomainError::InvalidNumberRule(
                    "đặt lại theo năm thì mẫu phải có {yyyy} hoặc {yy}".into(),
                ));
            }
            ResetCycle::Month if !(year && month) => {
                return Err(DomainError::InvalidNumberRule(
                    "đặt lại theo tháng thì mẫu phải có {yyyy} hoặc {yy} và {mm}".into(),
                ));
            }
            _ => {}
        }
        Ok(())
    }

    pub fn period_key(&self, date: Date) -> String {
        match self.reset {
            ResetCycle::Never => String::new(),
            ResetCycle::Year => format!("{:04}", date.year()),
            ResetCycle::Month => format!("{:04}-{:02}", date.year(), date.month() as u8),
        }
    }

    pub fn format(&self, date: Date, seq: u64) -> Result<VoucherNo, DomainError> {
        let mut s = String::new();
        for t in &self.pattern.tokens {
            match t {
                Token::Lit(l) => s.push_str(l),
                Token::Yyyy => s.push_str(&format!("{:04}", date.year())),
                Token::Yy => s.push_str(&format!("{:02}", date.year().rem_euclid(100))),
                Token::Mm => s.push_str(&format!("{:02}", date.month() as u8)),
                Token::Seq(n) => s.push_str(&format!("{:0width$}", seq, width = usize::from(*n))),
            }
        }
        VoucherNo::new(&s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn rule(p: &str, r: ResetCycle) -> NumberRule {
        NumberRule {
            id: NumberRuleId::new(),
            code: "PT".into(),
            name: "Phiếu thu".into(),
            pattern: NumberPattern::parse(p).unwrap(),
            reset: r,
            start_value: 1,
            active: true,
        }
    }

    #[test]
    fn formats_like_the_design_example() {
        let r = rule("PT{yyyy}-{seq:5}", ResetCycle::Year);
        r.validate().unwrap();
        assert_eq!(
            r.format(date!(2026 - 03 - 05), 12).unwrap().as_str(),
            "PT2026-00012"
        );
        assert_eq!(r.period_key(date!(2026 - 03 - 05)), "2026");
    }

    #[test]
    fn reset_requires_date_fields() {
        assert!(rule("PT{seq:5}", ResetCycle::Year).validate().is_err());
        assert!(
            rule("PT{yyyy}-{seq:5}", ResetCycle::Month)
                .validate()
                .is_err()
        );
        assert!(
            rule("PT{yy}{mm}-{seq:4}", ResetCycle::Month)
                .validate()
                .is_ok()
        );
        assert!(rule("PT{seq:5}", ResetCycle::Never).validate().is_ok());
    }

    #[test]
    fn month_key_and_short_year() {
        let r = rule("PC{yy}{mm}-{seq:3}", ResetCycle::Month);
        assert_eq!(r.period_key(date!(2026 - 03 - 05)), "2026-03");
        assert_eq!(
            r.format(date!(2026 - 03 - 05), 7).unwrap().as_str(),
            "PC2603-007"
        );
    }

    #[test]
    fn bad_patterns() {
        assert!(NumberPattern::parse("PT{seq:0}").is_err());
        assert!(NumberPattern::parse("PT{foo}").is_err());
        assert!(NumberPattern::parse("PT{yyyy}").is_err());
        assert!(NumberPattern::parse("PT{seq:3}{seq:3}").is_err());
        assert!(NumberPattern::parse("PT{seq:3").is_err());
        assert!(NumberPattern::parse("ABCDEFGHIJKLMNOPQ{seq:5}").is_err());
    }

    #[test]
    fn voucher_no_limits() {
        assert!(VoucherNo::new("").is_err());
        assert!(VoucherNo::new("   ").is_err());
        assert!(VoucherNo::new(&"x".repeat(21)).is_err());
        assert_eq!(VoucherNo::new("  PT1 ").unwrap().as_str(), "PT1");
    }
}
