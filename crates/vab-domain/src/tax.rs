use crate::dates::serde_date;
use crate::error::DomainError;
use crate::ids::AccountId;
use crate::voucher::Voucher;
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use time::Date;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TaxRole {
    Goods,
    Vat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TaxDirection {
    Input,
    Output,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct InvoiceInfo {
    pub direction: TaxDirection,
    pub kind: String,
    pub form_no: String,
    pub series: String,
    pub number: String,
    #[serde(with = "serde_date")]
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date, example = "2026-03-05"))]
    pub date: Date,
    #[serde(default)]
    pub authority_code: Option<String>,
    #[serde(default)]
    pub party_tax_code: String,
    pub party_name: String,
    #[serde(default)]
    pub party_address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LineTax {
    pub role: TaxRole,
    pub group: String,
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub invoice: Option<InvoiceInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatRate {
    pub code: String,
    pub name: String,
    pub percent: Decimal,
    #[serde(with = "serde_date")]
    pub valid_from: Date,
    #[serde(default, with = "opt_date")]
    pub valid_to: Option<Date>,
}

mod opt_date {
    use crate::dates::{format_date, parse_date};
    use serde::{Deserialize, Deserializer, Serializer};
    use time::Date;
    pub fn serialize<S: Serializer>(d: &Option<Date>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.serialize_str(&format_date(*d)),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Date>, D::Error> {
        let o = Option::<String>::deserialize(de)?;
        o.map(|s| parse_date(&s).map_err(serde::de::Error::custom))
            .transpose()
    }
}

#[derive(Clone, Debug, Default)]
pub struct TaxRules {
    pub rates: Vec<VatRate>,
    pub non_cash_threshold: i64,
    pub input_vat_prefixes: Vec<String>,
    pub output_vat_prefixes: Vec<String>,
}

impl TaxRules {
    pub fn rate_on(&self, code: &str, date: Date) -> Option<&VatRate> {
        self.rates.iter().find(|r| {
            r.code == code && r.valid_from <= date && r.valid_to.is_none_or(|t| date <= t)
        })
    }

    pub fn rate_or_expired(&self, code: &str, date: Date) -> Option<DatedRate<'_>> {
        if let Some(rate) = self.rate_on(code, date) {
            return Some(DatedRate {
                rate,
                expired: false,
            });
        }
        let of_code = || self.rates.iter().filter(|r| r.code == code);
        let rate = of_code()
            .filter(|r| r.valid_from <= date)
            .max_by_key(|r| r.valid_from)
            .or_else(|| of_code().min_by_key(|r| r.valid_from))?;
        Some(DatedRate {
            rate,
            expired: true,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DatedRate<'a> {
    pub rate: &'a VatRate,
    pub expired: bool,
}

impl DatedRate<'_> {
    pub fn validity(&self) -> String {
        if !self.expired {
            return String::new();
        }
        match self.rate.valid_to {
            Some(to) => format!(
                "Mức thuế {}% chỉ có hiệu lực từ ngày {} đến hết ngày {}.",
                self.rate.percent.normalize(),
                vn_date(self.rate.valid_from),
                vn_date(to)
            ),
            None => format!(
                "Mức thuế {}% chỉ có hiệu lực từ ngày {}.",
                self.rate.percent.normalize(),
                vn_date(self.rate.valid_from)
            ),
        }
    }
}

pub const VAT_RATE_EXPIRED: &str = "vat_rate_expired";

fn vn_date(d: Date) -> String {
    format!("{:02}/{:02}/{:04}", d.day(), u8::from(d.month()), d.year())
}

pub fn compute_vat(base: i64, percent: Decimal) -> Result<i64, DomainError> {
    let v = (Decimal::from(base) * percent / Decimal::from(100))
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    i64::try_from(v).map_err(|_| DomainError::Overflow)
}

pub fn valid_tax_code(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |x: &[u8]| x.iter().all(u8::is_ascii_digit);
    match b.len() {
        10 | 12 => digits(b),
        14 => digits(&b[..10]) && b[10] == b'-' && digits(&b[11..]),
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TaxWarning {
    pub code: &'static str,
    pub message: String,
}

fn bad(msg: String) -> DomainError {
    DomainError::TaxInvalid(msg)
}

fn code_starts(code: &str, prefixes: &[String]) -> bool {
    prefixes.iter().any(|p| code.starts_with(p.as_str()))
}

fn other_invoice(a: (&InvoiceInfo, &str), b: (&InvoiceInfo, &str)) -> Option<String> {
    let ((x, code), (y, other)) = (a, b);
    [
        ("ký hiệu mẫu số", &x.form_no, &y.form_no),
        ("ký hiệu hóa đơn", &x.series, &y.series),
        ("số hóa đơn", &x.number, &y.number),
        ("mã số thuế", &x.party_tax_code, &y.party_tax_code),
    ]
    .into_iter()
    .map(|(what, p, q)| (what, p.as_str(), q.as_str()))
    .chain([("thuế suất", code, other)])
    .find(|(_, p, q)| p != q)
    .map(|(what, p, q)| format!("hai {what} khác nhau ({p} và {q})"))
}

pub fn validate_voucher_tax(
    v: &Voucher,
    code_of: &dyn Fn(AccountId) -> Option<String>,
    rules: &TaxRules,
) -> Result<Vec<TaxWarning>, DomainError> {
    let mut warnings = Vec::new();
    struct G<'a> {
        dir: Option<TaxDirection>,
        first: Option<(&'a InvoiceInfo, &'a str)>,
        expected: i64,
        actual: i64,
        manual: bool,
        base: i64,
        has_vat_line: bool,
    }
    let mut groups: BTreeMap<&str, G> = BTreeMap::new();
    for (i, line) in v.lines.iter().enumerate() {
        let n = i + 1;
        let Some(t) = &line.tax else { continue };
        if t.group.trim().is_empty() {
            return Err(bad(format!("dòng {n}: thiếu nhóm thuế (tax_group)")));
        }
        let g = groups.entry(t.group.as_str()).or_insert(G {
            dir: None,
            first: None,
            expected: 0,
            actual: 0,
            manual: false,
            base: 0,
            has_vat_line: false,
        });
        match t.role {
            TaxRole::Goods => {
                let inv = t
                    .invoice
                    .as_ref()
                    .ok_or_else(|| bad(format!("dòng {n}: thiếu thông tin hóa đơn")))?;
                for (val, what) in [
                    (&inv.form_no, "ký hiệu mẫu số"),
                    (&inv.series, "ký hiệu hóa đơn"),
                    (&inv.number, "số hóa đơn"),
                    (&inv.party_name, "tên bên kia"),
                ] {
                    if val.trim().is_empty() {
                        return Err(bad(format!("dòng {n}: thiếu {what}")));
                    }
                }
                if !inv.party_tax_code.is_empty() && !valid_tax_code(&inv.party_tax_code) {
                    warnings.push(TaxWarning {
                        code: "tax_code_format",
                        message: format!(
                            "dòng {n}: mã số thuế {} không đúng định dạng, cần kiểm tra lại",
                            inv.party_tax_code
                        ),
                    });
                }
                if inv.direction == TaxDirection::Input
                    && inv.party_tax_code.is_empty()
                    && inv.kind != "nhap_khau"
                {
                    return Err(bad(format!(
                        "dòng {n}: hóa đơn đầu vào phải có mã số thuế người bán"
                    )));
                }
                if g.dir.is_some_and(|d| d != inv.direction) {
                    return Err(bad(format!(
                        "dòng {n}: nhóm thuế lẫn hóa đơn đầu vào và đầu ra"
                    )));
                }
                g.dir = Some(inv.direction);
                let code = t
                    .vat_code
                    .as_deref()
                    .ok_or_else(|| bad(format!("dòng {n}: thiếu mã thuế suất GTGT")))?;
                match g.first {
                    None => g.first = Some((inv, code)),
                    Some(first) => {
                        if let Some(what) = other_invoice(first, (inv, code)) {
                            return Err(bad(format!(
                                "dòng {n}: nhóm thuế {} có {what}. Mỗi nhóm thuế chỉ gồm một hóa đơn và một thuế suất; tách dòng này sang nhóm khác, có dòng thuế riêng",
                                t.group
                            )));
                        }
                    }
                }
                let dated = rules.rate_or_expired(code, inv.date).ok_or_else(|| {
                    bad(format!(
                        "dòng {n}: mã thuế suất {code} không có trong danh mục thuế suất GTGT"
                    ))
                })?;
                if dated.expired {
                    warnings.push(TaxWarning {
                        code: VAT_RATE_EXPIRED,
                        message: format!(
                            "Dòng {n}: {} Hóa đơn {} ghi ngày {}. Người lập kiểm tra căn cứ pháp lý trước khi áp dụng.",
                            dated.validity(),
                            inv.number,
                            vn_date(inv.date)
                        ),
                    });
                }
                let rate = dated.rate;
                let base = line.amount.amount.get();
                g.base += base;
                g.expected += compute_vat(base, rate.percent)?;
            }
            TaxRole::Vat => {
                g.has_vat_line = true;
                g.actual += line.amount.amount.get();
                g.manual |= t.manual;
            }
        }
    }
    for (name, g) in &groups {
        let Some(dir) = g.dir else {
            return Err(bad(format!(
                "nhóm thuế {name}: có dòng thuế nhưng không có dòng hàng"
            )));
        };
        for (i, line) in v.lines.iter().enumerate() {
            let Some(t) = &line.tax else { continue };
            if t.group != *name || t.role != TaxRole::Vat {
                continue;
            }
            let (acct, prefixes) = match dir {
                TaxDirection::Input => (line.debit_account, &rules.input_vat_prefixes),
                TaxDirection::Output => (line.credit_account, &rules.output_vat_prefixes),
            };
            let ok = code_of(acct).is_some_and(|c| code_starts(&c, prefixes));
            if !ok {
                return Err(bad(format!(
                    "dòng {}: dòng thuế phải hạch toán vào tài khoản thuế GTGT {}",
                    i + 1,
                    if dir == TaxDirection::Input {
                        "đầu vào (133)"
                    } else {
                        "đầu ra (3331)"
                    }
                )));
            }
        }
        if g.expected != 0 && !g.has_vat_line {
            return Err(bad(format!(
                "nhóm thuế {name}: thiếu dòng thuế GTGT (cần {})",
                g.expected
            )));
        }
        if g.actual != g.expected {
            if g.manual {
                warnings.push(TaxWarning {
                    code: "vat_manual_adjusted",
                    message: format!(
                        "nhóm thuế {name}: thuế GTGT sửa tay {} khác tính toán {}",
                        g.actual, g.expected
                    ),
                });
            } else {
                return Err(bad(format!(
                    "nhóm thuế {name}: thuế GTGT {} khác số tính được {} (đánh dấu sửa tay nếu khớp hóa đơn)",
                    g.actual, g.expected
                )));
            }
        }
        if dir == TaxDirection::Input
            && rules.non_cash_threshold > 0
            && g.base + g.actual >= rules.non_cash_threshold
            && v.voucher_type.as_str() == "PC"
        {
            warnings.push(TaxWarning {
                code: "vat_cash_over_threshold",
                message: format!(
                    "nhóm thuế {name}: hóa đơn từ {} đồng thanh toán bằng tiền mặt có thể không đủ điều kiện khấu trừ",
                    rules.non_cash_threshold
                ),
            });
        }
    }
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::Account;
    use crate::account::{AccountCode, AccountKind, BalanceNature};
    use crate::ids::{ObjectId, UserId, VoucherId};
    use crate::money::LineAmount;
    use crate::money::Money;
    use crate::numbering::VoucherNo;
    use crate::voucher::{VoucherLine, VoucherStatus, VoucherType};
    use time::OffsetDateTime;
    use time::macros::date;

    fn rules() -> TaxRules {
        let open = |c: &str, p: i64| VatRate {
            code: c.into(),
            name: c.into(),
            percent: Decimal::from(p),
            valid_from: date!(2000 - 01 - 01),
            valid_to: None,
        };
        TaxRules {
            rates: vec![
                open("10", 10),
                open("0", 0),
                VatRate {
                    code: "8".into(),
                    name: "8%".into(),
                    percent: Decimal::from(8),
                    valid_from: date!(2025 - 07 - 01),
                    valid_to: Some(date!(2026 - 12 - 31)),
                },
            ],
            non_cash_threshold: 5_000_000,
            input_vat_prefixes: vec!["133".into()],
            output_vat_prefixes: vec!["3331".into()],
        }
    }

    impl F {
        fn code_of(&self) -> impl Fn(AccountId) -> Option<String> + '_ {
            move |id| self.accts.get(&id).map(|a| a.code.to_string())
        }
    }

    struct F {
        accts: std::collections::HashMap<AccountId, Account>,
        a156: AccountId,
        a1331: AccountId,
        a331: AccountId,
        a3331: AccountId,
        a131: AccountId,
        a511: AccountId,
    }

    fn fixture() -> F {
        let mk = |code: &str| {
            let id = AccountId::new();
            (
                id,
                Account {
                    id,
                    code: AccountCode::new(code).unwrap(),
                    name: code.into(),
                    parent: None,
                    level: 1,
                    kind: AccountKind::Asset,
                    nature: BalanceNature::Debit,
                    is_contra: false,
                    object_kind: None,
                    track_fx: false,
                    is_system: true,
                    active: true,
                    dim_required: Vec::new(),
                },
            )
        };
        let list: Vec<_> = ["156", "1331", "331", "3331", "131", "511"]
            .iter()
            .map(|c| mk(c))
            .collect();
        F {
            a156: list[0].0,
            a1331: list[1].0,
            a331: list[2].0,
            a3331: list[3].0,
            a131: list[4].0,
            a511: list[5].0,
            accts: list.into_iter().collect(),
        }
    }

    fn inv(dir: TaxDirection, d: Date) -> InvoiceInfo {
        InvoiceInfo {
            direction: dir,
            kind: "gtgt".into(),
            form_no: "1".into(),
            series: "C26TAA".into(),
            number: "123".into(),
            date: d,
            authority_code: None,
            party_tax_code: "0101234567".into(),
            party_name: "Cong ty A".into(),
            party_address: String::new(),
        }
    }

    fn line(d: AccountId, c: AccountId, amount: i64, tax: Option<LineTax>) -> VoucherLine {
        VoucherLine {
            debit_account: d,
            credit_account: c,
            amount: LineAmount::functional(Money::line_amount(amount).unwrap()),
            debit_object: None,
            credit_object: None,
            memo: String::new(),
            tax,
            dims: crate::dims::Dims::default(),
        }
    }

    fn voucher(ty: &str, lines: Vec<VoucherLine>) -> Voucher {
        Voucher {
            id: VoucherId::new(),
            voucher_type: VoucherType::new(ty).unwrap(),
            voucher_no: VoucherNo::new("X1").unwrap(),
            number_rule_id: None,
            currency: None,
            exchange_rate: None,
            cash_functional: false,
            voucher_date: date!(2026 - 03 - 01),
            posting_date: date!(2026 - 03 - 01),
            memo: String::new(),
            object_id: None::<ObjectId>,
            status: VoucherStatus::Draft,
            created_by: UserId::new(),
            created_at: OffsetDateTime::UNIX_EPOCH,
            approved_by: None,
            posted_by: None,
            posted_at: None,
            version: 1,
            request_id: None,
            posting_revision: 0,
            source: "manual".into(),
            entry_id: None,
            lines,
        }
    }

    fn goods(dir: TaxDirection, code: &str, d: Date) -> Option<LineTax> {
        Some(LineTax {
            role: TaxRole::Goods,
            group: "g1".into(),
            vat_code: Some(code.into()),
            manual: false,
            invoice: Some(inv(dir, d)),
        })
    }

    fn vat(manual: bool) -> Option<LineTax> {
        Some(LineTax {
            role: TaxRole::Vat,
            group: "g1".into(),
            vat_code: None,
            manual,
            invoice: None,
        })
    }

    #[test]
    fn mst_format() {
        assert!(valid_tax_code("0101234567"));
        assert!(valid_tax_code("0101234567-001"));
        assert!(valid_tax_code("001201012345"));
        assert!(!valid_tax_code("00120101234"), "11 digits");
        assert!(
            !valid_tax_code("0012010123456"),
            "13 digits without the dash"
        );
        assert!(!valid_tax_code("00120101234A"), "a letter in 12 characters");
        assert!(!valid_tax_code("010123456"));
        assert!(!valid_tax_code("0101234567001"));
        assert!(!valid_tax_code("01012345A7"));
        assert!(!valid_tax_code("0101234567_001"));
    }

    #[test]
    fn vat_rounds_to_dong() {
        assert_eq!(compute_vat(1_000_000, Decimal::from(10)).unwrap(), 100_000);
        assert_eq!(compute_vat(1_005, Decimal::from(8)).unwrap(), 80);
        assert_eq!(compute_vat(1_006, Decimal::from(8)).unwrap(), 80);
        assert_eq!(compute_vat(1_007, Decimal::from(8)).unwrap(), 81);
        assert_eq!(compute_vat(50, Decimal::from(10)).unwrap(), 5);
        assert_eq!(compute_vat(5, Decimal::from(10)).unwrap(), 1);
    }

    #[test]
    fn rate_validity_tx1() {
        let r = rules();
        assert!(r.rate_on("8", date!(2026 - 12 - 31)).is_some());
        assert!(r.rate_on("8", date!(2027 - 01 - 05)).is_none());
        assert!(r.rate_on("8", date!(2025 - 06 - 30)).is_none());
        assert!(r.rate_on("10", date!(2027 - 01 - 05)).is_some());
    }

    #[test]
    fn input_invoice_ok_and_wrong_account_and_wrong_amount() {
        let f = fixture();
        let d = date!(2026 - 03 - 01);
        let ok = voucher(
            "PKT",
            vec![
                line(
                    f.a156,
                    f.a331,
                    1_000_000,
                    goods(TaxDirection::Input, "10", d),
                ),
                line(f.a1331, f.a331, 100_000, vat(false)),
            ],
        );
        assert!(
            validate_voucher_tax(&ok, &f.code_of(), &rules())
                .unwrap()
                .is_empty()
        );

        let wrong_acct = voucher(
            "PKT",
            vec![
                line(
                    f.a156,
                    f.a331,
                    1_000_000,
                    goods(TaxDirection::Input, "10", d),
                ),
                line(f.a156, f.a331, 100_000, vat(false)),
            ],
        );
        assert!(validate_voucher_tax(&wrong_acct, &f.code_of(), &rules()).is_err());

        let wrong_amount = voucher(
            "PKT",
            vec![
                line(
                    f.a156,
                    f.a331,
                    1_000_000,
                    goods(TaxDirection::Input, "10", d),
                ),
                line(f.a1331, f.a331, 99_000, vat(false)),
            ],
        );
        assert!(validate_voucher_tax(&wrong_amount, &f.code_of(), &rules()).is_err());

        let manual = voucher(
            "PKT",
            vec![
                line(
                    f.a156,
                    f.a331,
                    1_000_000,
                    goods(TaxDirection::Input, "10", d),
                ),
                line(f.a1331, f.a331, 99_999, vat(true)),
            ],
        );
        let w = validate_voucher_tax(&manual, &f.code_of(), &rules()).unwrap();
        assert_eq!(w[0].code, "vat_manual_adjusted");
    }

    #[test]
    fn output_invoice_uses_3331() {
        let f = fixture();
        let d = date!(2026 - 03 - 01);
        let ok = voucher(
            "PKT",
            vec![
                line(
                    f.a131,
                    f.a511,
                    2_000_000,
                    goods(TaxDirection::Output, "8", d),
                ),
                line(f.a131, f.a3331, 160_000, vat(false)),
            ],
        );
        assert!(
            validate_voucher_tax(&ok, &f.code_of(), &rules())
                .unwrap()
                .is_empty()
        );
        let bad_side = voucher(
            "PKT",
            vec![
                line(
                    f.a131,
                    f.a511,
                    2_000_000,
                    goods(TaxDirection::Output, "8", d),
                ),
                line(f.a131, f.a1331, 160_000, vat(false)),
            ],
        );
        assert!(validate_voucher_tax(&bad_side, &f.code_of(), &rules()).is_err());
    }

    #[test]
    fn trade_026_8_percent_in_2027_is_a_warning() {
        let f = fixture();
        let d = date!(2027 - 01 - 05);
        let sale = |code: &str, vat_amount: i64| {
            voucher(
                "PKT",
                vec![
                    line(
                        f.a131,
                        f.a511,
                        1_000_000,
                        goods(TaxDirection::Output, code, d),
                    ),
                    line(f.a131, f.a3331, vat_amount, vat(false)),
                ],
            )
        };
        let w = validate_voucher_tax(&sale("8", 80_000), &f.code_of(), &rules()).unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].code, VAT_RATE_EXPIRED);
        assert!(w[0].message.contains("đến hết ngày 31/12/2026"), "{w:?}");
        assert!(w[0].message.contains("05/01/2027"), "{w:?}");
        assert!(validate_voucher_tax(&sale("8", 100_000), &f.code_of(), &rules()).is_err());
        let e = validate_voucher_tax(&sale("7", 70_000), &f.code_of(), &rules()).unwrap_err();
        assert!(e.to_string().contains("danh mục"), "{e}");
    }

    #[test]
    fn trade_026_rate_or_expired_marks_the_validity() {
        let mut r = rules();
        let at = |r: &TaxRules, d: Date| {
            r.rate_or_expired("8", d)
                .map(|x| (x.rate.percent, x.expired))
        };
        let p = Decimal::from;
        assert_eq!(at(&r, date!(2026 - 12 - 31)), Some((p(8), false)));
        assert_eq!(at(&r, date!(2027 - 01 - 05)), Some((p(8), true)));
        assert_eq!(at(&r, date!(2025 - 06 - 30)), Some((p(8), true)));
        assert!(r.rate_or_expired("7", date!(2026 - 01 - 01)).is_none());
        let ok = r.rate_or_expired("10", date!(2027 - 01 - 05)).unwrap();
        assert!(!ok.expired && ok.validity().is_empty());
        r.rates.push(VatRate {
            code: "8".into(),
            name: "8% cũ".into(),
            percent: p(9),
            valid_from: date!(2022 - 02 - 01),
            valid_to: Some(date!(2022 - 12 - 31)),
        });
        assert_eq!(at(&r, date!(2023 - 05 - 01)), Some((p(9), true)));
        assert_eq!(at(&r, date!(2027 - 05 - 01)), Some((p(8), true)));
    }

    #[test]
    fn rep_015_one_invoice_and_one_rate_per_group() {
        let f = fixture();
        let d = date!(2026 - 03 - 01);
        let with = |change: &dyn Fn(&mut LineTax), vat_amount: i64| {
            let mut t = goods(TaxDirection::Output, "10", d).unwrap();
            change(&mut t);
            voucher(
                "PKT",
                vec![
                    line(
                        f.a131,
                        f.a511,
                        1_000_000,
                        goods(TaxDirection::Output, "10", d),
                    ),
                    line(f.a131, f.a511, 1_000_000, Some(t)),
                    line(f.a131, f.a3331, vat_amount, vat(true)),
                ],
            )
        };
        let check = |v: &Voucher| validate_voucher_tax(v, &f.code_of(), &rules());
        assert!(check(&with(&|_| (), 200_000)).is_ok());
        let number = |t: &mut LineTax| t.invoice.as_mut().unwrap().number = "124".into();
        let e = check(&with(&number, 200_000)).unwrap_err().to_string();
        assert!(e.contains("dòng 2") && e.contains("số hóa đơn"), "{e}");
        let rate = |t: &mut LineTax| t.vat_code = Some("8".into());
        let e = check(&with(&rate, 180_000)).unwrap_err().to_string();
        assert!(e.contains("thuế suất"), "{e}");
    }

    #[test]
    fn missing_fields_and_missing_vat_line_rejected() {
        let f = fixture();
        let d = date!(2026 - 03 - 01);
        let mut t = goods(TaxDirection::Input, "10", d).unwrap();
        t.invoice.as_mut().unwrap().number.clear();
        let v = voucher("PKT", vec![line(f.a156, f.a331, 1_000_000, Some(t))]);
        assert!(validate_voucher_tax(&v, &f.code_of(), &rules()).is_err());
        let v = voucher(
            "PKT",
            vec![line(
                f.a156,
                f.a331,
                1_000_000,
                goods(TaxDirection::Input, "10", d),
            )],
        );
        assert!(validate_voucher_tax(&v, &f.code_of(), &rules()).is_err());
        let v = voucher(
            "PKT",
            vec![line(
                f.a131,
                f.a511,
                1_000_000,
                goods(TaxDirection::Output, "0", d),
            )],
        );
        assert!(validate_voucher_tax(&v, &f.code_of(), &rules()).is_ok());
    }

    #[test]
    fn import_vat_via_customs_declaration_needs_no_seller_tax_code() {
        let f = fixture();
        let d = date!(2026 - 03 - 01);
        let mut t = goods(TaxDirection::Input, "10", d).unwrap();
        {
            let inv = t.invoice.as_mut().unwrap();
            inv.kind = "nhap_khau".into();
            inv.party_tax_code.clear();
            inv.number = "TKHQ-2026-00123".into();
        }
        let v = voucher(
            "PKT",
            vec![
                line(f.a156, f.a331, 10_000_000, Some(t)),
                line(f.a1331, f.a331, 1_000_000, vat(false)),
            ],
        );
        assert!(validate_voucher_tax(&v, &f.code_of(), &rules()).is_ok());

        let mut t2 = goods(TaxDirection::Input, "10", d).unwrap();
        t2.invoice.as_mut().unwrap().party_tax_code.clear();
        let v2 = voucher(
            "PKT",
            vec![
                line(f.a156, f.a331, 10_000_000, Some(t2)),
                line(f.a1331, f.a331, 1_000_000, vat(false)),
            ],
        );
        assert!(validate_voucher_tax(&v2, &f.code_of(), &rules()).is_err());
    }

    #[test]
    fn cash_threshold_warning_tx5() {
        let f = fixture();
        let d = date!(2026 - 03 - 01);
        let v = voucher(
            "PC",
            vec![
                line(
                    f.a156,
                    f.a331,
                    10_000_000,
                    goods(TaxDirection::Input, "10", d),
                ),
                line(f.a1331, f.a331, 1_000_000, vat(false)),
            ],
        );
        let w = validate_voucher_tax(&v, &f.code_of(), &rules()).unwrap();
        assert!(w.iter().any(|x| x.code == "vat_cash_over_threshold"));
    }
}
