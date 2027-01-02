use crate::amortization::Month;
use time::{Date, Weekday};

pub const SUSPEND_DAYS: u32 = 14;

pub const KINDS: [&str; 3] = ["maternity", "sick", "unpaid"];

pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "maternity" => "Nghỉ thai sản",
        "sick" => "Nghỉ ốm đau",
        "unpaid" => "Nghỉ không lương",
        _ => "Nghỉ dài ngày",
    }
}

pub fn working_days_in(from: Date, to: Date, month: Month) -> u32 {
    let start = from.max(month.first_day());
    let end = to.min(month.last_day());
    if start > end {
        return 0;
    }
    let mut n = 0;
    let mut d = start;
    loop {
        if d.weekday() != Weekday::Sunday {
            n += 1;
        }
        if d == end {
            return n;
        }
        d = d.next_day().expect("a date before the end has a next day");
    }
}

pub fn suspends(days: u32) -> bool {
    days >= SUSPEND_DAYS
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn m(y: i32, mo: u8) -> Month {
        Month::new(y, mo).unwrap()
    }

    #[test]
    fn sundays_are_not_working_days() {
        assert_eq!(
            working_days_in(date!(2026 - 09 - 01), date!(2026 - 09 - 30), m(2026, 9)),
            26
        );
        assert_eq!(
            working_days_in(date!(2026 - 09 - 07), date!(2026 - 09 - 13), m(2026, 9)),
            6
        );
    }

    #[test]
    fn only_the_part_inside_the_month_counts() {
        assert_eq!(
            working_days_in(date!(2026 - 08 - 20), date!(2026 - 09 - 10), m(2026, 9)),
            9
        );
        assert_eq!(
            working_days_in(date!(2026 - 08 - 20), date!(2026 - 09 - 10), m(2026, 10)),
            0
        );
        assert_eq!(
            working_days_in(date!(2026 - 10 - 01), date!(2026 - 10 - 01), m(2026, 9)),
            0
        );
    }

    #[test]
    fn fourteen_working_days_suspend_insurance() {
        assert!(!suspends(13));
        assert!(suspends(14));
        assert_eq!(kind_label("maternity"), "Nghỉ thai sản");
    }
}
