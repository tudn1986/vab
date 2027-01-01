use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use time::Date;

pub const SOURCE: &str = "fx_issue";

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct FxIssueLine {
    pub line: String,
    pub posting_date: String,
    pub entry_no: i64,
    pub account_code: String,
    pub object: Option<String>,
    pub currency: String,
    pub original: i64,
    pub booked: i64,
    pub expected: Option<i64>,
    pub diff: i64,
    pub picked: i64,
    pub rate: String,
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct FxIssueAdjust {
    pub account_code: String,
    pub currency: String,
    pub object: Option<String>,
    pub computed: i64,
    pub posted: i64,
    pub diff: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct FxIssueView {
    pub from: String,
    pub to: String,
    pub method: String,
    pub lines: Vec<FxIssueLine>,
    pub adjust: Vec<FxIssueAdjust>,
    pub gain: i64,
    pub loss: i64,
    pub unpicked: usize,
    pub entry_no: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct FxIssueRange {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct FxPick {
    pub source: String,
    pub original: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct FxPickInput {
    pub line: String,
    #[serde(default)]
    pub picks: Vec<FxPick>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct FxIssueSource {
    pub line: String,
    pub posting_date: String,
    pub entry_no: i64,
    pub original: i64,
    pub amount: i64,
    pub rate: String,
    pub remaining: i64,
    pub memo: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct FxIssueSourceView {
    pub line: String,
    pub account_code: String,
    pub currency: String,
    pub object: Option<String>,
    pub original: i64,
    pub picks: Vec<FxPick>,
    pub sources: Vec<FxIssueSource>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct FxMethodInput {
    pub method: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct FxMethodView {
    pub method: String,
}

pub type Key = (String, String, Option<String>);

#[derive(Clone, Debug)]
pub struct Move {
    pub key: Key,
    pub line: String,
    pub date: Date,
    pub entry_no: i64,
    pub debit: bool,
    pub amount: i64,
    pub original: i64,
    pub rate: String,
    pub own: bool,
    pub memo: String,
}

pub struct Calc {
    pub lines: Vec<FxIssueLine>,
    pub adjust: Vec<FxIssueAdjust>,
    pub unpicked: usize,
}

fn signed(debit: bool, v: i64) -> i64 {
    if debit { v } else { -v }
}

pub fn compute(
    moves: &[Move],
    from: Date,
    specific: bool,
    picks: &HashMap<String, Vec<(String, i64)>>,
) -> Result<Calc, crate::AppError> {
    let by_line: HashMap<&str, &Move> = moves.iter().map(|m| (m.line.as_str(), m)).collect();
    let mut bal: HashMap<&Key, (i64, i64)> = HashMap::new();
    let mut posted: BTreeMap<Key, i64> = BTreeMap::new();
    let mut computed: BTreeMap<Key, i64> = BTreeMap::new();
    let mut lines = Vec::new();
    let mut unpicked = 0;
    let ovf = || crate::AppError::internal("tràn số khi tính tỷ giá xuất quỹ");
    for m in moves {
        let s = signed(m.debit, m.amount);
        let so = signed(m.debit, m.original);
        if m.own && m.date >= from {
            *posted.entry(m.key.clone()).or_default() += s;
            continue;
        }
        let b = bal.entry(&m.key).or_default();
        let decreasing = m.date >= from
            && m.original > 0
            && (if m.debit { b.1 < 0 } else { b.1 > 0 })
            && m.original <= b.1.abs();
        if !decreasing {
            b.0 = b.0.checked_add(s).ok_or_else(ovf)?;
            b.1 = b.1.checked_add(so).ok_or_else(ovf)?;
            continue;
        }
        let (expected, picked) = if specific {
            let mut e = 0i64;
            let mut got = 0i64;
            for (src, o) in picks.get(&m.line).map(Vec::as_slice).unwrap_or(&[]) {
                let Some(sm) = by_line.get(src.as_str()) else {
                    continue;
                };
                if sm.original <= 0 {
                    continue;
                }
                let part = vab_domain::money::mul_div_round(sm.amount, *o, sm.original)
                    .map_err(|_| ovf())?;
                e = e.checked_add(part).ok_or_else(ovf)?;
                got += o;
            }
            (if got == m.original { Some(e) } else { None }, got)
        } else {
            let e = vab_domain::money::mul_div_round(b.0.abs(), m.original, b.1.abs())
                .map_err(|_| ovf())?;
            (Some(e), 0)
        };
        let applied = match expected {
            Some(e) => signed(m.debit, e),
            None => {
                unpicked += 1;
                s
            }
        };
        let diff = applied - s;
        *computed.entry(m.key.clone()).or_default() += diff;
        b.0 = b.0.checked_add(applied).ok_or_else(ovf)?;
        b.1 = b.1.checked_add(so).ok_or_else(ovf)?;
        lines.push(FxIssueLine {
            line: m.line.clone(),
            posting_date: vab_domain::dates::format_date(m.date),
            entry_no: m.entry_no,
            account_code: m.key.0.clone(),
            object: m.key.2.clone(),
            currency: m.key.1.clone(),
            original: m.original,
            booked: m.amount,
            expected,
            diff,
            picked,
            rate: m.rate.clone(),
            memo: m.memo.clone(),
        });
    }
    let mut keys: Vec<&Key> = computed.keys().chain(posted.keys()).collect();
    keys.sort();
    keys.dedup();
    let adjust = keys
        .into_iter()
        .map(|k| {
            let c = computed.get(k).copied().unwrap_or(0);
            let p = posted.get(k).copied().unwrap_or(0);
            FxIssueAdjust {
                account_code: k.0.clone(),
                currency: k.1.clone(),
                object: k.2.clone(),
                computed: c,
                posted: p,
                diff: c - p,
            }
        })
        .filter(|a| a.computed != 0 || a.posted != 0)
        .collect();
    Ok(Calc {
        lines,
        adjust,
        unpicked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn mv(line: &str, d: Date, debit: bool, amount: i64, original: i64) -> Move {
        Move {
            key: ("1122".into(), "USD".into(), None),
            line: line.into(),
            date: d,
            entry_no: 0,
            debit,
            amount,
            original,
            rate: String::new(),
            own: false,
            memo: String::new(),
        }
    }

    #[test]
    fn average_follows_the_dates_and_specific_follows_the_picks() {
        let moves = vec![
            mv("a:1", date!(2026 - 01 - 02), true, 2_500_000, 10_000),
            mv("b:1", date!(2026 - 01 - 05), true, 2_600_000, 10_000),
            mv("c:1", date!(2026 - 01 - 10), false, 2_650_000, 10_000),
        ];
        let c = compute(&moves, date!(2026 - 01 - 01), false, &HashMap::new()).unwrap();
        assert_eq!(c.lines.len(), 1);
        assert_eq!(c.lines[0].expected, Some(2_550_000));
        assert_eq!(c.lines[0].diff, 100_000);
        assert_eq!(c.adjust[0].diff, 100_000);
        let c = compute(&moves, date!(2026 - 01 - 01), true, &HashMap::new()).unwrap();
        assert_eq!(
            (c.unpicked, c.lines[0].expected, c.lines[0].diff),
            (1, None, 0)
        );
        let picks = HashMap::from([("c:1".to_owned(), vec![("a:1".to_owned(), 10_000)])]);
        let c = compute(&moves, date!(2026 - 01 - 01), true, &picks).unwrap();
        assert_eq!((c.unpicked, c.lines[0].diff), (0, 150_000));
        let mut m2 = moves.clone();
        m2.push(Move {
            own: true,
            ..mv("d:1", date!(2026 - 01 - 31), true, 100_000, 0)
        });
        let c = compute(&m2, date!(2026 - 01 - 01), false, &HashMap::new()).unwrap();
        assert_eq!((c.adjust[0].posted, c.adjust[0].diff), (100_000, 0));
    }
}
