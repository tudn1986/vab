use serde::{Deserialize, Serialize};
use time::Date;
use vab_domain::DimId;

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ContractStage {
    pub due_date: String,
    pub amount: i64,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ContractInput {
    pub side: String,
    pub code: String,
    pub name: String,
    pub partner_code: String,
    pub signed_date: String,
    #[serde(default)]
    pub end_date: String,
    pub value: i64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub stages: Vec<ContractStage>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ContractStatusInput {
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, utoipa::ToSchema)]
pub struct StageProgress {
    pub due_date: String,
    pub amount: i64,
    pub note: String,
    pub paid: i64,
    pub remaining: i64,
    pub overdue: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct Contract {
    pub id: DimId,
    pub side: String,
    pub code: String,
    pub name: String,
    pub partner_code: String,
    pub partner_name: String,
    pub signed_date: String,
    pub end_date: String,
    pub value: i64,
    pub status: String,
    pub note: String,
    pub as_of: String,
    pub invoiced: i64,
    pub settled: i64,
    pub revenue: i64,
    pub cost: i64,
    pub to_invoice: i64,
    pub outstanding: i64,
    pub overdue_amount: i64,
    pub progress_permille: i64,
    pub stages: Vec<StageProgress>,
}

#[derive(Clone, Debug, Deserialize, Serialize, utoipa::ToSchema)]
pub struct ContractListView {
    pub side: String,
    pub as_of: String,
    pub contracts: Vec<Contract>,
    pub total_value: i64,
    pub total_invoiced: i64,
    pub total_settled: i64,
    pub total_overdue: i64,
}

pub fn stage_progress(
    stages: &[(Date, i64, String)],
    settled: i64,
    as_of: Date,
) -> Vec<StageProgress> {
    let mut sorted: Vec<&(Date, i64, String)> = stages.iter().collect();
    sorted.sort_by_key(|s| s.0);
    let mut rest = settled.max(0);
    sorted
        .into_iter()
        .map(|(d, amount, note)| {
            let paid = rest.min(*amount);
            rest -= paid;
            let remaining = amount - paid;
            StageProgress {
                due_date: vab_domain::dates::format_date(*d),
                amount: *amount,
                note: note.clone(),
                paid,
                remaining,
                overdue: remaining > 0 && *d < as_of,
            }
        })
        .collect()
}

pub fn permille(part: i64, whole: i64) -> i64 {
    if whole <= 0 {
        0
    } else {
        i64::try_from(i128::from(part.max(0)) * 1000 / i128::from(whole)).unwrap_or(i64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn stages_take_payments_in_due_order() {
        let st = vec![
            (date!(2026 - 09 - 30), 300, "Đợt 2".to_owned()),
            (date!(2026 - 06 - 30), 500, "Đợt 1".to_owned()),
            (date!(2026 - 12 - 31), 200, String::new()),
        ];
        let p = stage_progress(&st, 600, date!(2026 - 10 - 15));
        assert_eq!(
            p.iter()
                .map(|s| (s.paid, s.remaining, s.overdue))
                .collect::<Vec<_>>(),
            vec![(500, 0, false), (100, 200, true), (0, 200, false)]
        );
        assert_eq!(p[0].due_date, "2026-06-30");
        assert_eq!(permille(250, 1000), 250);
        assert_eq!(permille(5, 0), 0);
        assert_eq!(permille(1200, 1000), 1200);
    }
}
