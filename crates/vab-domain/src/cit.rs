pub const LOSS_YEARS: i32 = 5;

pub const ADD_CATEGORIES: [&str; 6] = ["B2", "B3", "B4", "B5", "B6", "B7"];

pub const SUB_CATEGORIES: [&str; 6] = ["B9", "B10", "B11", "B12", "B12a", "C2"];

pub fn default_category(direction: &str) -> &'static str {
    if direction == "add" { "B4" } else { "C2" }
}

pub fn category_ok(direction: &str, category: &str) -> bool {
    match direction {
        "add" => ADD_CATEGORIES.contains(&category),
        "sub" => SUB_CATEGORIES.contains(&category),
        _ => false,
    }
}

pub fn tax(taxable: i64, rate_bp: i64) -> i64 {
    if taxable <= 0 {
        return 0;
    }
    (taxable * rate_bp + 5_000).div_euclid(10_000)
}

pub fn use_losses(income: i64, year: i32, losses: &[(i32, i64)]) -> (i64, Vec<(i32, i64)>) {
    if income <= 0 {
        return (0, Vec::new());
    }
    let mut usable: Vec<(i32, i64)> = losses
        .iter()
        .copied()
        .filter(|(y, left)| *y < year && year - *y <= LOSS_YEARS && *left > 0)
        .collect();
    usable.sort_by_key(|(y, _)| *y);
    let mut rest = income;
    let mut used = Vec::new();
    for (y, left) in usable {
        if rest == 0 {
            break;
        }
        let take = left.min(rest);
        used.push((y, take));
        rest -= take;
    }
    (income - rest, used)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjustment_categories_follow_the_direction() {
        assert!(category_ok("add", "B4") && category_ok("add", "B7"));
        assert!(category_ok("sub", "C2") && category_ok("sub", "B12a"));
        assert!(!category_ok("add", "C2") && !category_ok("sub", "B4"));
        assert!(!category_ok("add", "") && !category_ok("x", "B4"));
        assert_eq!(default_category("add"), "B4");
        assert_eq!(default_category("sub"), "C2");
    }

    #[test]
    fn tax_rounds_half_up_and_is_zero_for_a_loss() {
        assert_eq!(tax(620_000_000, 2000), 124_000_000);
        assert_eq!(tax(1_003, 2000), 201);
        assert_eq!(tax(1_002, 2000), 200);
        assert_eq!(tax(0, 2000), 0);
        assert_eq!(tax(-5, 2000), 0);
    }

    #[test]
    fn losses_are_used_oldest_first_within_five_years() {
        let l = [(2024, 100), (2020, 50), (2021, 30)];
        assert_eq!(use_losses(60, 2026, &l), (60, vec![(2021, 30), (2024, 30)]));
        assert_eq!(
            use_losses(500, 2026, &l),
            (130, vec![(2021, 30), (2024, 100)])
        );
        assert_eq!(use_losses(0, 2026, &l), (0, vec![]));
        assert_eq!(use_losses(10, 2024, &[(2024, 5), (2025, 5)]), (0, vec![]));
    }
}
