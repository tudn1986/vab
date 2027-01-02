use crate::account::{AccountKind, BalanceNature};
use crate::closing::{FxBalance, is_monetary};
use crate::error::DomainError;
use crate::ids::{AccountId, ObjectId};
use crate::money::{Currency, CurrencyCode, ExchangeRate, Money, convert};
use crate::posting::BookBalance;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemClass {
    Cash,
    Receivable,
    Payable,
}

impl ItemClass {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::Receivable => "receivable",
            Self::Payable => "payable",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handling {
    Adjust,
    Match,
    Residue,
    Advance,
    Excluded,
    Skipped,
    NeedRate,
}

impl Handling {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adjust => "adjust",
            Self::Match => "match",
            Self::Residue => "residue",
            Self::Advance => "advance",
            Self::Excluded => "excluded",
            Self::Skipped => "skipped",
            Self::NeedRate => "need_rate",
        }
    }

    pub fn selectable(self) -> bool {
        self != Self::Advance
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemKey {
    pub account_id: AccountId,
    pub currency: CurrencyCode,
    pub object_id: Option<ObjectId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RevalItem {
    pub key: ItemKey,
    pub class: ItemClass,
    pub fc_net: i64,
    pub conv_net: i64,
    pub advance: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exclusion {
    pub fc: i64,
    pub conv: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RateUse {
    pub rate: ExchangeRate,
    pub source: &'static str,
    pub date: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanLine {
    pub key: ItemKey,
    pub class: ItemClass,
    pub handling: Handling,
    pub fc_net: i64,
    pub fc_excluded: i64,
    pub conv_before: i64,
    pub rate: Option<RateUse>,
    pub conv_after: i64,
    pub diff: i64,
    pub skipped_diff: i64,
    pub exclusion_invalid: bool,
}

pub fn items_of(
    key: ItemKey,
    b: &BookBalance,
    kind: AccountKind,
    nature: BalanceNature,
    cash: bool,
) -> Vec<RevalItem> {
    let class = if cash {
        ItemClass::Cash
    } else if kind == AccountKind::Asset {
        ItemClass::Receivable
    } else {
        ItemClass::Payable
    };
    let mut out = Vec::new();
    if b.conv_net != 0 || b.fc_net != 0 {
        let monetary = is_monetary(&FxBalance {
            account_id: key.account_id,
            currency: key.currency,
            object_id: key.object_id,
            conv_net: b.conv_net,
            fc_net: b.fc_net,
            kind,
            nature,
        });
        out.push(RevalItem {
            key,
            class,
            fc_net: b.fc_net,
            conv_net: b.conv_net,
            advance: !monetary,
        });
    }
    if b.adv_fc != 0 {
        out.push(RevalItem {
            key,
            class,
            fc_net: b.adv_fc,
            conv_net: b.adv_conv,
            advance: true,
        });
    }
    out
}

fn target(
    fc_net: i64,
    excluded: Exclusion,
    cur: &Currency,
    functional_minor: u8,
    rate: ExchangeRate,
) -> Result<i64, DomainError> {
    if fc_net == 0 {
        return Ok(0);
    }
    let abs = fc_net.checked_abs().ok_or(DomainError::Overflow)?;
    let rest = abs
        .checked_sub(excluded.fc)
        .ok_or(DomainError::Overflow)?
        .max(0);
    let mut v = if rest == 0 {
        0
    } else {
        convert(
            Money::line_amount(rest)?,
            cur.minor_units,
            functional_minor,
            rate,
            cur.conversion,
        )?
        .get()
    };
    v = v.checked_add(excluded.conv).ok_or(DomainError::Overflow)?;
    Ok(if fc_net < 0 { -v } else { v })
}

pub fn plan(
    items: &[RevalItem],
    mut rate_of: impl FnMut(&ItemKey) -> Option<RateUse>,
    currencies: &HashMap<CurrencyCode, Currency>,
    functional_minor: u8,
    skips: &HashSet<ItemKey>,
    exclusions: &HashMap<ItemKey, Exclusion>,
) -> Result<Vec<PlanLine>, DomainError> {
    let mut out = Vec::with_capacity(items.len());
    for it in items {
        let mut line = PlanLine {
            key: it.key,
            class: it.class,
            handling: Handling::Advance,
            fc_net: it.fc_net,
            fc_excluded: 0,
            conv_before: it.conv_net,
            rate: None,
            conv_after: it.conv_net,
            diff: 0,
            skipped_diff: 0,
            exclusion_invalid: false,
        };
        if it.advance {
            out.push(line);
            continue;
        }
        let cur = currencies.get(&it.key.currency).ok_or_else(|| {
            DomainError::FxInvalid(format!("không có loại tiền {}", it.key.currency))
        })?;
        let excluded = exclusions.get(&it.key).copied();
        line.fc_excluded = excluded.map_or(0, |x| x.fc);
        line.exclusion_invalid =
            excluded.is_some_and(|x| x.fc.unsigned_abs() > it.fc_net.unsigned_abs());
        line.rate = rate_of(&it.key);
        let want = match (&line.rate, it.fc_net) {
            (_, 0) => Some(0),
            (Some(r), _) if !line.exclusion_invalid => Some(target(
                it.fc_net,
                excluded.unwrap_or(Exclusion { fc: 0, conv: 0 }),
                cur,
                functional_minor,
                r.rate,
            )?),
            _ => None,
        };
        let diff = match want {
            Some(t) => Some(t.checked_sub(it.conv_net).ok_or(DomainError::Overflow)?),
            None => None,
        };
        if skips.contains(&it.key) {
            line.handling = Handling::Skipped;
            line.skipped_diff = diff.unwrap_or(0);
        } else if let (Some(t), Some(d)) = (want, diff) {
            line.conv_after = t;
            line.diff = d;
            line.handling = if line.fc_excluded != 0 {
                Handling::Excluded
            } else if it.fc_net == 0 {
                Handling::Residue
            } else if d == 0 {
                Handling::Match
            } else {
                Handling::Adjust
            };
        } else {
            line.handling = Handling::NeedRate;
        }
        out.push(line);
    }
    Ok(out)
}

pub fn totals(lines: &[PlanLine]) -> Result<(i64, i64), DomainError> {
    let mut gain = 0i64;
    let mut loss = 0i64;
    for l in lines {
        if l.diff > 0 {
            gain = gain.checked_add(l.diff).ok_or(DomainError::Overflow)?;
        } else {
            loss = loss.checked_sub(l.diff).ok_or(DomainError::Overflow)?;
        }
    }
    Ok((gain, loss))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Conversion;

    fn cur(code: &str, minor: u8, conversion: Conversion) -> (CurrencyCode, Currency) {
        let c = CurrencyCode::new(code).unwrap();
        (
            c,
            Currency {
                code: c,
                name: code.into(),
                minor_units: minor,
                conversion,
                active: true,
            },
        )
    }

    fn item(a: AccountId, c: CurrencyCode, fc: i64, conv: i64) -> RevalItem {
        RevalItem {
            key: ItemKey {
                account_id: a,
                currency: c,
                object_id: None,
            },
            class: ItemClass::Cash,
            fc_net: fc,
            conv_net: conv,
            advance: false,
        }
    }

    fn rate(s: &str) -> Option<RateUse> {
        Some(RateUse {
            rate: ExchangeRate::parse(s).unwrap(),
            source: "common",
            date: "2026-06-30".into(),
        })
    }

    #[test]
    fn spec_example_numbers() {
        let (usd, u) = cur("USD", 2, Conversion::Multiply);
        let (jpy, j) = cur("JPY", 0, Conversion::Multiply);
        let currencies = HashMap::from([(usd, u), (jpy, j)]);
        let acc: Vec<AccountId> = (0..7).map(|_| AccountId::new()).collect();
        let mut items = vec![
            item(acc[0], usd, 5_000_000, 1_262_500_000),
            item(acc[1], usd, 1_000_000, 252_000_000),
            item(acc[2], usd, 2_000_000, 506_000_000),
            item(acc[3], jpy, -3_000_000, -501_000_000),
            item(acc[4], usd, -3_000_000, -757_500_000),
            item(acc[5], usd, 0, 1_250),
            item(acc[6], usd, 500_000, 126_000_000),
        ];
        items[6].advance = true;
        let rates = |k: &ItemKey| {
            if k.account_id == acc[0] {
                rate("25480")
            } else if k.account_id == acc[1] {
                rate("25470")
            } else if k.currency == jpy {
                rate("170.25")
            } else {
                rate("25500")
            }
        };
        let lines = plan(
            &items,
            rates,
            &currencies,
            0,
            &HashSet::new(),
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|l| l.diff).collect::<Vec<_>>(),
            vec![
                11_500_000, 2_700_000, 4_000_000, -9_750_000, -7_500_000, -1_250, 0
            ]
        );
        assert_eq!(totals(&lines).unwrap(), (18_200_000, 17_251_250));
        assert_eq!(lines[5].handling, Handling::Residue);
        assert_eq!(lines[6].handling, Handling::Advance);
    }

    #[test]
    fn provisioned_part_keeps_its_book_value() {
        let (usd, u) = cur("USD", 2, Conversion::Multiply);
        let currencies = HashMap::from([(usd, u)]);
        let a = AccountId::new();
        let items = [item(a, usd, 1_000_000, 253_000_000)];
        let ex = HashMap::from([(
            items[0].key,
            Exclusion {
                fc: 400_000,
                conv: 101_200_000,
            },
        )]);
        let lines = plan(
            &items,
            |_| rate("25500"),
            &currencies,
            0,
            &HashSet::new(),
            &ex,
        )
        .unwrap();
        assert_eq!(
            (lines[0].conv_after, lines[0].diff, lines[0].handling),
            (254_200_000, 1_200_000, Handling::Excluded)
        );
        let ex = HashMap::from([(
            items[0].key,
            Exclusion {
                fc: 1_000_001,
                conv: 1,
            },
        )]);
        let lines = plan(
            &items,
            |_| rate("25500"),
            &currencies,
            0,
            &HashSet::new(),
            &ex,
        )
        .unwrap();
        assert!(lines[0].exclusion_invalid && lines[0].diff == 0);
    }

    #[test]
    fn missing_rate_and_skipped_lines_post_nothing() {
        let (usd, u) = cur("USD", 2, Conversion::Multiply);
        let currencies = HashMap::from([(usd, u)]);
        let (a, b) = (AccountId::new(), AccountId::new());
        let items = [item(a, usd, 100, 25_000), item(b, usd, 100, 25_000)];
        let skips = HashSet::from([items[1].key]);
        let lines = plan(
            &items,
            |k| {
                if k.account_id == a {
                    None
                } else {
                    rate("26000")
                }
            },
            &currencies,
            0,
            &skips,
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!((lines[0].handling, lines[0].diff), (Handling::NeedRate, 0));
        assert_eq!(
            (lines[1].handling, lines[1].diff, lines[1].skipped_diff),
            (Handling::Skipped, 0, 1_000)
        );
        assert_eq!(totals(&lines).unwrap(), (0, 0));
    }

    #[test]
    fn rounds_each_item_to_the_functional_unit() {
        let (usd, u) = cur("USD", 2, Conversion::Multiply);
        let (jpy, j) = cur("JPY", 0, Conversion::Multiply);
        let currencies = HashMap::from([(usd, u), (jpy, j)]);
        let items = vec![
            item(AccountId::new(), usd, 12_347, 0),
            item(AccountId::new(), jpy, 3_000_001, 0),
        ];
        let rates = |k: &ItemKey| rate(if k.currency == jpy { "170.25" } else { "25470" });
        let lines = plan(
            &items,
            rates,
            &currencies,
            0,
            &HashSet::new(),
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(
            lines.iter().map(|l| l.diff).collect::<Vec<_>>(),
            vec![3_144_781, 510_750_170]
        );
        let (vnd, v) = cur("VND", 0, Conversion::Divide);
        let items = vec![item(AccountId::new(), vnd, 1_000_000, 0)];
        let lines = plan(
            &items,
            |_| rate("25470"),
            &HashMap::from([(vnd, v)]),
            2,
            &HashSet::new(),
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(lines[0].diff, 3_926);
    }
}
