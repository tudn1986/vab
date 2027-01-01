use serde::Serialize;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::{LedgerRead, TaxRead};
use vab_domain::dates::{first_of_next_month, format_date, month_end, month_start, report_date};

pub const MAX_MONTHS: u32 = 24;
pub const TOP: usize = 5;

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CashAccount {
    pub code: String,
    pub balance: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct CashPosition {
    pub total: i64,
    pub accounts: Vec<CashAccount>,
    pub negative: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct PartnerAmount {
    pub code: String,
    pub name: String,
    pub amount: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct DebtPosition {
    pub total: i64,
    pub partners: usize,
    pub top: Vec<PartnerAmount>,
    pub opposite: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct MonthPoint {
    pub month: String,
    pub revenue: i64,
    pub expense: i64,
    pub profit: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct PendingCounts {
    pub draft: usize,
    pub submitted: usize,
    pub approved: usize,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct Dashboard {
    pub as_of: String,
    pub cash: CashPosition,
    pub receivable: DebtPosition,
    pub payable: DebtPosition,
    pub months: Vec<MonthPoint>,
    pub pending: PendingCounts,
}

fn months_back(d: Date, n: u32) -> Date {
    let mut cur = month_start(d);
    for _ in 0..n {
        cur = cur.previous_day().map_or(cur, month_start);
    }
    cur
}

fn starts(code: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| code.starts_with(p))
}

fn debts(rows: &[(String, String, i64)]) -> DebtPosition {
    let mut owed: Vec<PartnerAmount> = rows
        .iter()
        .filter(|r| r.2 > 0)
        .map(|r| PartnerAmount {
            code: r.0.clone(),
            name: r.1.clone(),
            amount: r.2,
        })
        .collect();
    let opposite: i64 = rows.iter().filter(|r| r.2 < 0).map(|r| -r.2).sum();
    owed.sort_by(|a, b| b.amount.cmp(&a.amount).then_with(|| a.code.cmp(&b.code)));
    let total = owed.iter().map(|p| p.amount).sum();
    let partners = owed.len();
    owed.truncate(TOP);
    DebtPosition {
        total,
        partners,
        top: owed,
        opposite,
    }
}

pub async fn dashboard<R: LedgerRead + TaxRead>(
    r: &R,
    as_of: Date,
    months: u32,
) -> Result<Dashboard, AppError> {
    if months == 0 || months > MAX_MONTHS {
        return Err(AppError::bad_request(
            "invalid_input",
            format!("Số tháng phải từ 1 đến {MAX_MONTHS}."),
        ));
    }
    let as_of = report_date(as_of)?;
    let mut by_code: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    for b in r.code_balances(as_of).await? {
        if starts(&b.code, &["111", "112"]) {
            *by_code.entry(b.code).or_default() += b.net;
        }
    }
    let accounts: Vec<CashAccount> = by_code
        .into_iter()
        .filter(|(_, v)| *v != 0)
        .map(|(code, balance)| CashAccount { code, balance })
        .collect();
    let cash = CashPosition {
        total: accounts.iter().map(|a| a.balance).sum(),
        negative: accounts.iter().any(|a| a.balance < 0),
        accounts,
    };

    let pb = r.partner_balances(as_of, as_of).await?;
    let recv: Vec<(String, String, i64)> = pb
        .iter()
        .filter(|b| b.account == "131")
        .map(|b| (b.object_code.clone(), b.object_name.clone(), b.close))
        .collect();
    let pay: Vec<(String, String, i64)> = pb
        .iter()
        .filter(|b| b.account == "331")
        .map(|b| (b.object_code.clone(), b.object_name.clone(), -b.close))
        .collect();

    let first = months_back(as_of, months - 1);
    let mut points = Vec::with_capacity(months as usize);
    let mut cur = first;
    for _ in 0..months {
        let (from, to) = (cur, month_end(cur));
        let (mut revenue, mut expense) = (0i64, 0i64);
        for t in r.code_turnover(from, to).await? {
            if starts(&t.code, &["511", "515", "711"]) {
                revenue += t.credit - t.debit;
            } else if starts(&t.code, &["521"]) {
                revenue -= t.debit - t.credit;
            } else if starts(&t.code, &["632", "635", "641", "642", "811"]) {
                expense += t.debit - t.credit;
            }
        }
        points.push(MonthPoint {
            month: format!("{:04}-{:02}", from.year(), u8::from(from.month())),
            revenue,
            expense,
            profit: revenue - expense,
        });
        cur = first_of_next_month(cur);
    }

    let mut pending = PendingCounts {
        draft: 0,
        submitted: 0,
        approved: 0,
    };
    for p in r
        .pending_vouchers(month_start(as_of), month_end(as_of))
        .await?
    {
        match p.status.as_str() {
            "draft" => pending.draft += 1,
            "submitted" => pending.submitted += 1,
            "approved" => pending.approved += 1,
            _ => {}
        }
    }
    Ok(Dashboard {
        as_of: format_date(as_of),
        cash,
        receivable: debts(&recv),
        payable: debts(&pay),
        months: points,
        pending,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn month_arithmetic_crosses_year_ends_and_leap_days() {
        assert_eq!(month_end(date!(2026 - 02 - 10)), date!(2026 - 02 - 28));
        assert_eq!(month_end(date!(2028 - 02 - 10)), date!(2028 - 02 - 29));
        assert_eq!(month_end(date!(2026 - 12 - 31)), date!(2026 - 12 - 31));
        assert_eq!(months_back(date!(2026 - 02 - 15), 0), date!(2026 - 02 - 01));
        assert_eq!(months_back(date!(2026 - 02 - 15), 3), date!(2025 - 11 - 01));
    }

    #[test]
    fn debts_keep_the_right_side_sort_by_amount_and_report_the_rest_apart() {
        let rows = vec![
            ("A".to_owned(), "Khách A".to_owned(), 100),
            ("B".to_owned(), "Khách B".to_owned(), 300),
            ("C".to_owned(), "Khách C".to_owned(), -40),
            ("D".to_owned(), "Khách D".to_owned(), 300),
            ("E".to_owned(), "Khách E".to_owned(), 0),
            ("F".to_owned(), "Khách F".to_owned(), 1),
            ("G".to_owned(), "Khách G".to_owned(), 2),
        ];
        let d = debts(&rows);
        assert_eq!(d.total, 703);
        assert_eq!(d.partners, 5);
        assert_eq!(d.opposite, 40);
        assert_eq!(d.top.len(), TOP);
        assert_eq!(d.top[0].code, "B");
        assert_eq!(d.top[1].code, "D");
        assert_eq!(d.top[2].code, "A");
    }
}
