use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct CashFlowItem {
    pub date: String,
    pub bucket: i32,
    pub source: String,
    pub amount: i64,
    pub code: String,
    pub name: String,
    pub memo: String,
    pub plan_id: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct CashBucket {
    pub from: String,
    pub to: String,
    pub opening: i64,
    pub inflow: i64,
    pub outflow: i64,
    pub closing: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct CashAccountBalance {
    pub account: String,
    pub name: String,
    pub balance: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CashForecast {
    pub as_of: String,
    pub step: String,
    pub with_overdue: bool,
    pub opening: i64,
    pub accounts: Vec<CashAccountBalance>,
    pub buckets: Vec<CashBucket>,
    pub overdue_in: i64,
    pub overdue_out: i64,
    pub items: Vec<CashFlowItem>,
    pub lowest: i64,
    pub lowest_on: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct CashPlanInput {
    pub date: String,
    pub direction: String,
    pub amount: i64,
    pub memo: String,
    #[serde(default)]
    pub repeat: String,
    #[serde(default)]
    pub until: String,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CashPlanView {
    pub id: i64,
    pub date: String,
    pub direction: String,
    pub amount: i64,
    pub memo: String,
    pub repeat: String,
    pub until: String,
}

pub fn build(
    opening: i64,
    ranges: &[(String, String)],
    items: &mut [CashFlowItem],
    with_overdue: bool,
) -> Vec<CashBucket> {
    let mut out: Vec<CashBucket> = ranges
        .iter()
        .map(|(from, to)| CashBucket {
            from: from.clone(),
            to: to.clone(),
            opening: 0,
            inflow: 0,
            outflow: 0,
            closing: 0,
        })
        .collect();
    for it in items.iter_mut() {
        let pos = ranges
            .iter()
            .position(|(from, to)| *from <= it.date && it.date <= *to);
        it.bucket = pos.and_then(|p| i32::try_from(p).ok()).unwrap_or(-1);
        let pos = pos.or((with_overdue && !out.is_empty()).then_some(0));
        if let Some(b) = pos.and_then(|p| out.get_mut(p)) {
            if it.amount > 0 {
                b.inflow += it.amount;
            } else {
                b.outflow -= it.amount;
            }
        }
    }
    let mut balance = opening;
    for b in &mut out {
        b.opening = balance;
        balance += b.inflow - b.outflow;
        b.closing = balance;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(date: &str, amount: i64) -> CashFlowItem {
        CashFlowItem {
            date: date.into(),
            bucket: 0,
            source: "plan".into(),
            amount,
            code: String::new(),
            name: String::new(),
            memo: String::new(),
            plan_id: None,
        }
    }

    #[test]
    fn items_fall_into_their_period_and_overdue_items_are_counted_only_on_request() {
        let ranges = [
            ("2026-03-02".to_owned(), "2026-03-08".to_owned()),
            ("2026-03-09".to_owned(), "2026-03-15".to_owned()),
        ];
        let mut items = vec![
            item("2026-02-20", 50),
            item("2026-03-08", 100),
            item("2026-03-09", -130),
        ];
        let b = build(10, &ranges, &mut items, false);
        assert_eq!((b[0].closing, b[1].closing), (110, -20));
        assert_eq!(
            items.iter().map(|i| i.bucket).collect::<Vec<_>>(),
            [-1, 0, 1]
        );
        let b = build(10, &ranges, &mut items, true);
        assert_eq!((b[0].inflow, b[1].outflow, b[1].closing), (150, 130, 30));
    }
}
