use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DimCategory {
    pub kind: String,
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub used: i64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct DimDetailInput {
    #[serde(default)]
    pub parent: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub start_date: String,
    #[serde(default)]
    pub end_date: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DimDetail {
    pub id: String,
    pub kind: String,
    pub code: String,
    pub name: String,
    pub parent: String,
    pub parent_name: String,
    pub category: String,
    pub category_name: String,
    pub start_date: String,
    pub end_date: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BudgetLine {
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub item_name: String,
    pub amount: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct DimBudget {
    pub kind: String,
    pub code: String,
    pub name: String,
    pub lines: Vec<BudgetLine>,
    pub total: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct DimBudgetInput {
    pub lines: Vec<BudgetLine>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BudgetReportRow {
    pub item: String,
    pub item_name: String,
    pub budget: i64,
    pub actual: i64,
    pub remaining: i64,
    pub permille: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BudgetReport {
    pub kind: String,
    pub code: String,
    pub name: String,
    pub from: String,
    pub to: String,
    pub rows: Vec<BudgetReportRow>,
    pub budget: i64,
    pub actual: i64,
}

pub const COST_PREFIXES: [&str; 4] = ["154", "241", "6", "811"];
pub const OUTPUT_PREFIXES: [&str; 4] = ["632", "155", "157", "911"];

pub fn is_cost_account(code: &str) -> bool {
    COST_PREFIXES.iter().any(|p| code.starts_with(p)) && !code.starts_with("632")
}

pub fn is_skipped_contra(contra: &str) -> bool {
    COST_PREFIXES.iter().any(|p| contra.starts_with(p))
        || OUTPUT_PREFIXES.iter().any(|p| contra.starts_with(p))
}

pub fn merge_budget(
    budget: &[BudgetLine],
    actual: &[(String, String, i64)],
) -> Vec<BudgetReportRow> {
    let mut rows: Vec<BudgetReportRow> = Vec::new();
    for b in budget {
        rows.push(BudgetReportRow {
            item: b.item.clone(),
            item_name: b.item_name.clone(),
            budget: b.amount,
            actual: 0,
            remaining: 0,
            permille: None,
        });
    }
    for (code, name, amt) in actual {
        match rows.iter_mut().find(|r| r.item == *code) {
            Some(r) => r.actual += amt,
            None => rows.push(BudgetReportRow {
                item: code.clone(),
                item_name: name.clone(),
                budget: 0,
                actual: *amt,
                remaining: 0,
                permille: None,
            }),
        }
    }
    for r in &mut rows {
        r.remaining = r.budget - r.actual;
        r.permille = (r.budget > 0).then(|| r.actual * 1000 / r.budget);
    }
    rows.sort_by(|a, b| (a.item.is_empty(), &a.item).cmp(&(b.item.is_empty(), &b.item)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_accounts_and_skipped_contras() {
        assert!(is_cost_account("621") && is_cost_account("1541") && is_cost_account("2412"));
        assert!(is_cost_account("6422") && is_cost_account("811"));
        assert!(!is_cost_account("632") && !is_cost_account("152") && !is_cost_account("331"));
        assert!(is_skipped_contra("154") && is_skipped_contra("632") && is_skipped_contra("155"));
        assert!(
            !is_skipped_contra("331") && !is_skipped_contra("152") && !is_skipped_contra("111")
        );
    }

    #[test]
    fn budget_and_actual_merge_by_item_with_the_blank_item_last() {
        let b = vec![
            BudgetLine {
                item: "VL".into(),
                item_name: "Vật liệu".into(),
                amount: 1_000,
                note: String::new(),
            },
            BudgetLine {
                item: String::new(),
                item_name: String::new(),
                amount: 500,
                note: String::new(),
            },
        ];
        let a = vec![
            ("VL".to_owned(), "Vật liệu".to_owned(), 1_200),
            ("NC".to_owned(), "Nhân công".to_owned(), 300),
        ];
        let r = merge_budget(&b, &a);
        assert_eq!(
            r.iter().map(|x| x.item.as_str()).collect::<Vec<_>>(),
            ["NC", "VL", ""]
        );
        assert_eq!((r[1].remaining, r[1].permille), (-200, Some(1_200)));
        assert_eq!((r[0].budget, r[0].permille), (0, None));
        assert_eq!(r[2].remaining, 500);
    }
}
