use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::Dims;
use vab_domain::dates::serde_date;

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LoanInstallment {
    pub due_date: String,
    pub principal: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_fc: Option<i64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LoanInput {
    #[serde(default)]
    pub code: String,
    pub name: String,
    pub lender_code: String,
    #[serde(default)]
    pub account: String,
    pub amount: i64,
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub amount_fc: Option<i64>,
    #[serde(default)]
    pub rate: String,
    pub start_date: String,
    pub maturity_date: String,
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub installments: Vec<LoanInstallment>,
    #[serde(default)]
    pub side: String,
    #[serde(default)]
    pub day_basis: i64,
    #[serde(default)]
    pub day_rule: String,
    #[serde(default)]
    pub interest_account: String,
    #[serde(default)]
    pub accrual_account: String,
    #[serde(default)]
    pub rates: Vec<LoanRate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_version: Option<i64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct LoanRate {
    pub from_date: String,
    pub rate: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LoanStatusInput {
    pub status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LoanContract {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub lender_code: String,
    pub lender_name: String,
    pub account: String,
    pub amount: i64,
    pub rate: String,
    pub start_date: String,
    pub maturity_date: String,
    pub purpose: String,
    pub status: String,
    pub note: String,
    pub installments: Vec<LoanInstallment>,
    pub as_of: String,
    pub balance: i64,
    pub short_term: i64,
    pub long_term: i64,
    pub monthly_interest: i64,
    pub shared_with: u32,
    pub side: String,
    pub day_basis: i64,
    pub day_rule: String,
    pub interest_account: String,
    pub accrual_account: String,
    pub rates: Vec<LoanRate>,
    pub accrued: i64,
    pub interest_to: String,
    pub version: i64,
    pub currency: String,
    pub amount_fc: Option<i64>,
    pub balance_fc: Option<i64>,
    pub accrued_fc: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct LoanPairCheck {
    pub account: String,
    pub lender_code: String,
    pub ledger: i64,
    pub contracts: i64,
    pub uncovered: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LoanTermView {
    pub as_of: String,
    pub contracts: Vec<LoanContract>,
    pub short_total: i64,
    pub long_total: i64,
    pub lend_short_total: i64,
    pub lend_long_total: i64,
    pub pairs: Vec<LoanPairCheck>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct InterestSegment {
    pub from: String,
    pub to: String,
    pub days: i64,
    pub balance: i64,
    pub rate: String,
    pub interest: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LoanInterestLine {
    pub contract_id: i64,
    pub code: String,
    pub name: String,
    pub side: String,
    pub lender_code: String,
    pub lender_name: String,
    pub from: String,
    pub to: String,
    pub segments: Vec<InterestSegment>,
    pub computed: i64,
    pub interest_account: String,
    pub accrual_account: String,
    pub note: String,
    pub currency: String,
    pub computed_fc: Option<i64>,
    pub rate_fx: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LoanInterestPick {
    pub contract_id: i64,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub amount_fc: Option<i64>,
    #[serde(default)]
    pub rate: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub dims: Dims,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LoanInterestInput {
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-01")]
    pub from: Date,
    #[serde(with = "serde_date")]
    #[schema(value_type = String, format = Date, example = "2026-03-31")]
    pub to: Date,
    pub contracts: Vec<LoanInterestPick>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LoanInterestView {
    pub id: i64,
    pub contract_id: i64,
    pub code: String,
    pub from: String,
    pub to: String,
    pub computed: i64,
    pub amount: i64,
    pub note: String,
    pub segments: Vec<InterestSegment>,
    pub voucher_id: String,
    pub voucher_no: String,
    pub amount_fc: Option<i64>,
    pub rate_fx: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LoanVoucherInput {
    pub kind: String,
    pub date: String,
    pub cash_account: String,
    #[serde(default)]
    pub principal: i64,
    #[serde(default)]
    pub accrued: i64,
    #[serde(default)]
    pub interest: i64,
    #[serde(default)]
    pub principal_fc: i64,
    #[serde(default)]
    pub accrued_fc: i64,
    #[serde(default)]
    pub interest_fc: i64,
    #[serde(default)]
    pub rate: String,
    #[serde(default)]
    pub cash_functional: bool,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub voucher_no: Option<String>,
    #[serde(default)]
    pub dims: Dims,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LoanVoucherView {
    pub id: i64,
    pub contract_id: i64,
    pub kind: String,
    pub date: String,
    pub principal: i64,
    pub accrued: i64,
    pub interest: i64,
    pub voucher_id: String,
    pub voucher_no: String,
    pub voucher_type: String,
    pub principal_fc: Option<i64>,
    pub accrued_fc: Option<i64>,
    pub interest_fc: Option<i64>,
    pub rate: Option<String>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct LoanHistory {
    pub interest: Vec<LoanInterestView>,
    pub vouchers: Vec<LoanVoucherView>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct LoanCancelInput {
    pub reason: String,
}

pub fn interest_segments(days: &[(Date, i64, String)], basis: i64) -> Vec<InterestSegment> {
    let mut out: Vec<InterestSegment> = Vec::new();
    let mut last: Option<Date> = None;
    for (d, balance, rate) in days {
        if *balance <= 0 || rate_units(rate).unwrap_or(0) == 0 {
            last = None;
            continue;
        }
        match out.last_mut() {
            Some(s)
                if last.and_then(Date::next_day) == Some(*d)
                    && s.balance == *balance
                    && s.rate == *rate =>
            {
                s.to = vab_domain::dates::format_date(*d);
                s.days += 1;
            }
            _ => out.push(InterestSegment {
                from: vab_domain::dates::format_date(*d),
                to: vab_domain::dates::format_date(*d),
                days: 1,
                balance: *balance,
                rate: rate.clone(),
                interest: 0,
            }),
        }
        last = Some(*d);
    }
    for s in &mut out {
        s.interest = period_interest(s.balance, &s.rate, s.days, basis);
    }
    out
}

pub fn period_interest(balance: i64, rate: &str, days: i64, basis: i64) -> i64 {
    let Some(units) = rate_units(rate).filter(|_| basis > 0) else {
        return 0;
    };
    let num = i128::from(balance) * i128::from(units) * i128::from(days);
    let den: i128 = i128::from(basis) * 100 * 10_000;
    i64::try_from((num + den / 2) / den).unwrap_or(0)
}

pub fn remaining_schedule(outstanding: i64, plan: &LoanPlan) -> Vec<(Date, i64)> {
    let mut left = outstanding.max(0);
    let mut out: Vec<(Date, i64)> = Vec::new();
    for (d, a) in plan.schedule.iter().rev() {
        if left == 0 {
            break;
        }
        let take = left.min(*a);
        out.push((*d, take));
        left -= take;
    }
    if left > 0
        && let Some(first) = out.last_mut()
    {
        first.1 += left;
    }
    out.reverse();
    out
}

pub type LoanPair = (String, vab_domain::ObjectId, i64, Vec<LoanPlan>);

#[derive(Clone, Debug)]
pub struct LoanPlan {
    pub amount: i64,
    pub maturity: time::Date,
    pub schedule: Vec<(time::Date, i64)>,
}

pub fn allocate(balance: i64, plans: &[LoanPlan]) -> Vec<i64> {
    let mut order: Vec<usize> = (0..plans.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(plans[i].maturity));
    let mut out = vec![0; plans.len()];
    let mut left = balance.max(0);
    for &i in &order {
        let take = left.min(plans[i].amount);
        out[i] = take;
        left -= take;
    }
    if let Some(&first) = order.first() {
        out[first] += left;
    }
    out
}

pub fn long_part(outstanding: i64, plan: &LoanPlan, cut: time::Date) -> i64 {
    let after: i64 = plan
        .schedule
        .iter()
        .filter(|(d, _)| *d > cut)
        .map(|(_, a)| *a)
        .sum();
    outstanding.min(after).max(0)
}

pub fn plus_year(d: time::Date) -> time::Date {
    d.replace_year(d.year() + 1)
        .or_else(|_| d.replace_day(28).and_then(|x| x.replace_year(d.year() + 1)))
        .unwrap_or(d)
}

pub fn monthly_interest(balance: i64, rate: &str) -> i64 {
    let Some(bp) = rate_units(rate) else {
        return 0;
    };
    let num = i128::from(balance) * i128::from(bp);
    let den: i128 = 12 * 100 * 10_000;
    i64::try_from((num + den / 2) / den).unwrap_or(0)
}

pub fn rate_units(rate: &str) -> Option<i64> {
    let t = rate.trim();
    if t.is_empty() {
        return None;
    }
    let (i, f) = t.split_once('.').unwrap_or((t, ""));
    if i.is_empty()
        || f.len() > 4
        || !i.bytes().all(|b| b.is_ascii_digit())
        || !f.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let whole: i64 = i.parse().ok()?;
    let frac: i64 = format!("{f:0<4}").parse().ok()?;
    let v = whole.checked_mul(10_000)?.checked_add(frac)?;
    (v <= 1_000_000).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn interest_follows_the_balance_and_the_rate_of_each_day() {
        let days: Vec<(time::Date, i64, String)> = (1..=31u8)
            .map(|d| {
                (
                    time::Date::from_calendar_date(2026, time::Month::March, d).unwrap(),
                    if d <= 10 { 100_000_000 } else { 60_000_000 },
                    if d <= 20 {
                        "9".to_owned()
                    } else {
                        "10".to_owned()
                    },
                )
            })
            .collect();
        let s = interest_segments(&days, 365);
        assert_eq!(
            s.iter().map(|x| (x.days, x.interest)).collect::<Vec<_>>(),
            [(10, 246_575), (10, 147_945), (11, 180_822)]
        );
        assert_eq!(
            (s[1].from.as_str(), s[1].to.as_str()),
            ("2026-03-11", "2026-03-20")
        );
        assert!(interest_segments(&[(date!(2026 - 03 - 01), 0, "9".into())], 365).is_empty());
        assert_eq!(period_interest(100_000_000, "9", 10, 360), 250_000);
    }

    #[test]
    fn the_remaining_schedule_keeps_the_latest_installments() {
        let p = plan(
            300,
            date!(2026 - 12 - 31),
            &[
                (date!(2026 - 03 - 31), 100),
                (date!(2026 - 06 - 30), 100),
                (date!(2026 - 12 - 31), 100),
            ],
        );
        assert_eq!(
            remaining_schedule(150, &p),
            [(date!(2026 - 06 - 30), 50), (date!(2026 - 12 - 31), 100)]
        );
        assert_eq!(remaining_schedule(320, &p)[0], (date!(2026 - 03 - 31), 120));
        assert!(remaining_schedule(0, &p).is_empty());
    }

    fn plan(amount: i64, maturity: time::Date, schedule: &[(time::Date, i64)]) -> LoanPlan {
        LoanPlan {
            amount,
            maturity,
            schedule: schedule.to_vec(),
        }
    }

    #[test]
    fn split_and_allocate() {
        let a = plan(
            1_000,
            date!(2028 - 06 - 30),
            &[(date!(2028 - 06 - 30), 1_000)],
        );
        let b = plan(600, date!(2027 - 03 - 31), &[(date!(2027 - 03 - 31), 600)]);
        assert_eq!(allocate(1_200, &[a, b]), vec![1_000, 200]);
        let a = plan(1_000, date!(2028 - 06 - 30), &[]);
        assert_eq!(allocate(1_500, &[a]), vec![1_500]);
        let c = plan(
            1_200,
            date!(2028 - 12 - 31),
            &[
                (date!(2027 - 06 - 30), 400),
                (date!(2027 - 12 - 31), 400),
                (date!(2028 - 12 - 31), 400),
            ],
        );
        let cut = plus_year(date!(2026 - 12 - 31));
        assert_eq!(cut, date!(2027 - 12 - 31));
        assert_eq!(long_part(1_200, &c, cut), 400);
        assert_eq!(long_part(300, &c, cut), 300);
        assert_eq!(plus_year(date!(2028 - 02 - 29)), date!(2029 - 02 - 28));
        assert_eq!(rate_units("8.5"), Some(85_000));
        assert_eq!(rate_units("8,5"), None);
        assert_eq!(rate_units(""), None);
        assert_eq!(rate_units("101"), None);
        assert_eq!(monthly_interest(1_200_000_000, "8.5"), 8_500_000);
    }
}
