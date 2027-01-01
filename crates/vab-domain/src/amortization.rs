use time::Date;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    year: i32,
    month: u8,
}

impl Month {
    pub fn new(year: i32, month: u8) -> Option<Month> {
        ((1..=12).contains(&month) && (1900..=9999).contains(&year))
            .then_some(Month { year, month })
    }

    pub fn of(d: Date) -> Month {
        Month {
            year: d.year(),
            month: d.month() as u8,
        }
    }

    pub fn parse(s: &str) -> Option<Month> {
        let (y, m) = s.trim().split_once('-')?;
        if y.len() != 4 || m.len() != 2 {
            return None;
        }
        Month::new(y.parse().ok()?, m.parse().ok()?)
    }

    pub fn year(self) -> i32 {
        self.year
    }

    pub fn month(self) -> u8 {
        self.month
    }

    fn index(self) -> i64 {
        i64::from(self.year) * 12 + i64::from(self.month) - 1
    }

    fn from_index(i: i64) -> Month {
        Month {
            year: i32::try_from(i.div_euclid(12)).expect("year in range"),
            month: u8::try_from(i.rem_euclid(12)).expect("0..12") + 1,
        }
    }

    pub fn plus(self, n: i64) -> Month {
        Month::from_index(self.index() + n)
    }

    pub fn since(self, earlier: Month) -> i64 {
        self.index() - earlier.index()
    }

    pub fn last_day(self) -> Date {
        let m = time::Month::try_from(self.month).expect("1..=12");
        Date::from_calendar_date(self.year, m, time::util::days_in_month(m, self.year))
            .expect("a valid month has a last day")
    }

    pub fn first_day(self) -> Date {
        let m = time::Month::try_from(self.month).expect("1..=12");
        Date::from_calendar_date(self.year, m, 1).expect("a valid month has a first day")
    }
}

impl std::fmt::Display for Month {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartRule {
    NextMonth,
    SameMonth,
    ByDay,
}

impl StartRule {
    pub fn parse(s: &str) -> Option<StartRule> {
        match s.trim() {
            "" | "next_month" => Some(StartRule::NextMonth),
            "same_month" => Some(StartRule::SameMonth),
            "by_day" => Some(StartRule::ByDay),
            _ => None,
        }
    }
}

pub fn first_month(in_service: Date, rule: StartRule) -> Month {
    match rule {
        StartRule::NextMonth => Month::of(in_service).plus(1),
        StartRule::SameMonth | StartRule::ByDay => Month::of(in_service),
    }
}

impl StartRule {
    pub fn as_str(self) -> &'static str {
        match self {
            StartRule::NextMonth => "next_month",
            StartRule::SameMonth => "same_month",
            StartRule::ByDay => "by_day",
        }
    }
}

pub fn first_month_by_day(base: i64, life_months: u32, in_service: Date) -> i64 {
    if life_months == 0 || in_service.day() == 1 {
        return 0;
    }
    let dim = i64::from(Month::of(in_service).last_day().day());
    let used = dim - i64::from(in_service.day()) + 1;
    let monthly = base / i64::from(life_months);
    i64::try_from(i128::from(monthly) * i128::from(used) / i128::from(dim)).expect("fits")
}

pub fn amount_at(base: i64, months: u32, k: u32) -> i64 {
    if months == 0 || k >= months {
        return 0;
    }
    let each = base / i64::from(months);
    if k + 1 == months {
        base - each * i64::from(months - 1)
    } else {
        each
    }
}

pub fn schedule(base: i64, months: u32) -> Vec<i64> {
    (0..months).map(|k| amount_at(base, months, k)).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seg {
    pub start: Month,
    pub months: u32,
    pub base: i64,
    pub coef10: u8,
    pub life: u32,
    pub lead: i64,
}

impl Seg {
    pub fn straight(start: Month, months: u32, base: i64) -> Seg {
        Seg {
            start,
            months,
            base,
            coef10: 0,
            life: months,
            lead: 0,
        }
    }
}

pub fn declining_coefficient10(life_months: u32) -> u8 {
    match life_months {
        0..=48 => 15,
        49..=72 => 20,
        _ => 25,
    }
}

pub fn declining_amount_at(base: i64, months: u32, life: u32, coef10: u8, k: u32) -> i64 {
    if months == 0 || k >= months || base <= 0 {
        return 0;
    }
    let life = i128::from(life.max(1));
    let mut remaining = base;
    let mut done = 0u32;
    loop {
        let left = months - done;
        let (monthly, n) = if left <= 12 {
            (remaining / i64::from(left), left)
        } else {
            let decl = i128::from(remaining) * i128::from(coef10) * 12 / (10 * life);
            let line = i128::from(remaining) * 12 / i128::from(left);
            let annual = decl.max(line).min(i128::from(remaining));
            (i64::try_from(annual / 12).expect("fits in i64"), 12)
        };
        if k < done + n {
            return if k + 1 == months {
                remaining - monthly * i64::from(left - 1)
            } else {
                monthly
            };
        }
        remaining -= monthly * i64::from(n);
        done += n;
    }
}

impl Seg {
    pub fn amount(&self, k: u32) -> i64 {
        if self.lead < 0 && self.coef10 == 0 {
            let monthly = -self.lead;
            return match (k + 1).cmp(&self.months) {
                std::cmp::Ordering::Less => monthly,
                std::cmp::Ordering::Equal => self.base - monthly * i64::from(self.months - 1),
                std::cmp::Ordering::Greater => 0,
            };
        }
        if self.lead > 0 && self.coef10 == 0 && self.months >= 2 {
            if k >= self.months {
                return 0;
            }
            let monthly = self.base / i64::from(self.months - 1);
            return if k == 0 {
                self.lead
            } else if k + 1 == self.months {
                self.base - self.lead - monthly * i64::from(self.months - 2)
            } else {
                monthly
            };
        }
        if self.coef10 == 0 {
            amount_at(self.base, self.months, k)
        } else {
            declining_amount_at(self.base, self.months, self.life, self.coef10, k)
        }
    }
}

pub fn seg_amount(segs: &[Seg], month: Month) -> Option<i64> {
    let s = segs.iter().rev().find(|s| s.start <= month)?;
    let idx = u32::try_from(month.since(s.start)).ok()?;
    (idx < s.months).then(|| s.amount(idx))
}

pub fn seg_horizon(segs: &[Seg]) -> Option<Month> {
    segs.iter().map(|s| s.start.plus(i64::from(s.months))).max()
}

pub fn seg_due_before(segs: &[Seg], month: Month) -> i64 {
    let (Some(first), Some(end)) = (segs.first(), seg_horizon(segs)) else {
        return 0;
    };
    let end = end.min(month);
    let mut n = 0;
    let mut m = first.start;
    while m < end {
        if seg_amount(segs, m).is_some_and(|a| a != 0) {
            n += 1;
        }
        m = m.plus(1);
    }
    n
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub first_month: Month,
    pub months: u32,
    pub base: i64,
    pub before: i64,
    pub lead: i64,
}

pub fn plan(
    cost: i64,
    salvage: i64,
    life_months: u32,
    in_service: Date,
    rule: StartRule,
    books_start: Month,
    depreciated_before: Option<i64>,
) -> Result<Plan, String> {
    if cost <= 0 {
        return Err("Nguyên giá phải lớn hơn 0.".into());
    }
    if salvage < 0 || salvage >= cost {
        return Err("Giá trị thanh lý ước tính phải từ 0 đến dưới nguyên giá.".into());
    }
    if life_months == 0 || life_months > 1200 {
        return Err("Số tháng sử dụng hoặc phân bổ phải từ 1 đến 1200.".into());
    }
    let depreciable = cost - salvage;
    let fm = first_month(in_service, rule);
    if fm >= books_start {
        if depreciated_before.is_some_and(|b| b != 0) {
            return Err("Tài sản chưa đến kỳ khấu hao thì không có hao mòn lũy kế đầu kỳ.".into());
        }
        let lead = if rule == StartRule::ByDay {
            first_month_by_day(depreciable, life_months, in_service)
        } else {
            0
        };
        return Ok(Plan {
            first_month: fm,
            months: if lead > 0 {
                life_months + 1
            } else {
                life_months
            },
            base: depreciable,
            before: 0,
            lead,
        });
    }
    let elapsed = u32::try_from(books_start.since(fm)).unwrap_or(u32::MAX);
    let part_month = rule == StartRule::ByDay && in_service.day() != 1;
    let span = life_months + u32::from(part_month);
    let default_before = if elapsed >= span {
        depreciable
    } else if part_month {
        first_month_by_day(depreciable, life_months, in_service)
            + depreciable / i64::from(life_months) * i64::from(elapsed - 1)
    } else {
        i64::try_from(i128::from(depreciable) * i128::from(elapsed) / i128::from(life_months))
            .expect("fits: not more than the base")
    };
    let before = depreciated_before.unwrap_or(default_before);
    if before < 0 || before > depreciable {
        return Err("Hao mòn lũy kế đầu kỳ phải từ 0 đến giá trị phải khấu hao.".into());
    }
    let months = span.saturating_sub(elapsed);
    if months == 0 && before < depreciable {
        return Err(format!(
            "Thẻ còn {} chưa khấu hao, phân bổ nhưng đã hết thời gian sử dụng. Hãy nhập lại số tháng sử dụng để có số tháng còn lại, hoặc nhập lại hao mòn lũy kế đầu kỳ.",
            dots(depreciable - before)
        ));
    }
    if before == depreciable {
        return Ok(Plan {
            first_month: books_start,
            months: 0,
            base: 0,
            before,
            lead: 0,
        });
    }
    let base = depreciable - before;
    let monthly = depreciable / i64::from(life_months);
    let tail = base - monthly * i64::from(months - 1);
    let lead = if part_month && tail > 0 && tail <= monthly {
        -monthly
    } else {
        0
    };
    Ok(Plan {
        first_month: books_start,
        months,
        base,
        before,
        lead,
    })
}

fn dots(n: i64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn months_add_and_compare() {
        let m = Month::new(2026, 11).unwrap();
        assert_eq!(m.plus(1), Month::new(2026, 12).unwrap());
        assert_eq!(m.plus(2), Month::new(2027, 1).unwrap());
        assert_eq!(m.plus(-11), Month::new(2025, 12).unwrap());
        assert_eq!(Month::new(2027, 3).unwrap().since(m), 4);
        assert_eq!(m.last_day(), date!(2026 - 11 - 30));
        assert_eq!(
            Month::new(2028, 2).unwrap().last_day(),
            date!(2028 - 02 - 29)
        );
        assert_eq!(Month::parse("2026-07").unwrap().to_string(), "2026-07");
        assert!(Month::parse("2026-13").is_none() && Month::parse("26-1").is_none());
    }

    #[test]
    fn a_schedule_adds_up_exactly_and_the_last_month_takes_the_remainder() {
        let s = schedule(100_000_001, 60);
        assert_eq!(s.iter().sum::<i64>(), 100_000_001);
        assert_eq!(s[0], 1_666_666);
        assert_eq!(s[58], 1_666_666);
        assert_eq!(s[59], 1_666_707);
        assert_eq!(schedule(10, 3), vec![3, 3, 4]);
        assert_eq!(schedule(2, 5), vec![0, 0, 0, 0, 2]);
        assert!(schedule(0, 0).is_empty());
        assert_eq!(amount_at(10, 3, 3), 0);
    }

    #[test]
    fn a_new_asset_starts_the_month_after_it_is_put_into_use() {
        let p = plan(
            120_000_000,
            0,
            120,
            date!(2026 - 03 - 15),
            StartRule::NextMonth,
            Month::new(2026, 1).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(p.first_month, Month::new(2026, 4).unwrap());
        assert_eq!((p.months, p.base, p.before), (120, 120_000_000, 0));
        let same = plan(
            120_000_000,
            0,
            120,
            date!(2026 - 03 - 15),
            StartRule::SameMonth,
            Month::new(2026, 1).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(same.first_month, Month::new(2026, 3).unwrap());
    }

    #[test]
    fn an_asset_older_than_the_books_carries_its_accumulated_depreciation() {
        let p = plan(
            120_000_000,
            0,
            120,
            date!(2024 - 06 - 10),
            StartRule::NextMonth,
            Month::new(2026, 1).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(p.before, 18_000_000);
        assert_eq!(
            (p.first_month, p.months, p.base),
            (Month::new(2026, 1).unwrap(), 102, 102_000_000)
        );
        let q = plan(
            120_000_000,
            0,
            120,
            date!(2024 - 06 - 10),
            StartRule::NextMonth,
            Month::new(2026, 1).unwrap(),
            Some(20_000_000),
        )
        .unwrap();
        assert_eq!((q.before, q.months, q.base), (20_000_000, 102, 100_000_000));
    }

    #[test]
    fn a_fully_depreciated_asset_has_nothing_left_to_run() {
        let p = plan(
            10_000_000,
            1_000_000,
            12,
            date!(2020 - 01 - 01),
            StartRule::NextMonth,
            Month::new(2026, 1).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!((p.months, p.base, p.before), (0, 0, 9_000_000));
    }

    #[test]
    fn bad_cards_are_refused() {
        let b = Month::new(2026, 1).unwrap();
        let d = date!(2026 - 02 - 01);
        assert!(plan(0, 0, 12, d, StartRule::NextMonth, b, None).is_err());
        assert!(plan(100, 100, 12, d, StartRule::NextMonth, b, None).is_err());
        assert!(plan(100, 0, 0, d, StartRule::NextMonth, b, None).is_err());
        assert!(plan(100, 0, 12, d, StartRule::NextMonth, b, Some(5)).is_err());
        assert!(
            plan(
                100,
                0,
                12,
                date!(2020 - 01 - 01),
                StartRule::NextMonth,
                b,
                Some(101)
            )
            .is_err()
        );
    }

    #[test]
    fn a_later_segment_replaces_the_months_from_its_start() {
        let m = |y, mo| Month::new(y, mo).unwrap();
        let segs = [
            Seg {
                coef10: 0,
                life: 0,
                lead: 0,
                start: m(2026, 1),
                months: 12,
                base: 1_200_000,
            },
            Seg {
                coef10: 0,
                life: 0,
                lead: 0,
                start: m(2026, 4),
                months: 9,
                base: 1_800_000,
            },
        ];
        assert_eq!(seg_amount(&segs, m(2025, 12)), None);
        assert_eq!(seg_amount(&segs, m(2026, 1)), Some(100_000));
        assert_eq!(seg_amount(&segs, m(2026, 3)), Some(100_000));
        assert_eq!(seg_amount(&segs, m(2026, 4)), Some(200_000));
        assert_eq!(seg_amount(&segs, m(2026, 12)), Some(200_000));
        assert_eq!(seg_amount(&segs, m(2027, 1)), None);
        assert_eq!(seg_horizon(&segs), Some(m(2027, 1)));
        assert_eq!(seg_due_before(&segs, m(2026, 1)), 0);
        assert_eq!(seg_due_before(&segs, m(2026, 5)), 4);
        assert_eq!(seg_due_before(&segs, m(2030, 1)), 12);
        let total: i64 = (0..12)
            .filter_map(|k| seg_amount(&segs, m(2026, 1).plus(k)))
            .sum();
        assert_eq!(total, 300_000 + 1_800_000);
        assert_eq!(seg_horizon(&[]), None);
        assert_eq!(seg_due_before(&[], m(2026, 5)), 0);
    }

    #[test]
    fn declining_balance_takes_the_larger_of_the_rate_and_the_straight_line_and_adds_up() {
        assert_eq!(declining_coefficient10(36), 15);
        assert_eq!(declining_coefficient10(60), 20);
        assert_eq!(declining_coefficient10(84), 25);
        let seg = Seg {
            start: Month::new(2026, 1).unwrap(),
            months: 60,
            base: 120_000_000,
            coef10: 20,
            life: 60,
            lead: 0,
        };
        let all: Vec<i64> = (0..60).map(|k| seg.amount(k)).collect();
        assert_eq!(all.iter().sum::<i64>(), 120_000_000);
        assert_eq!(all[0], 4_000_000);
        assert_eq!(all[11], 4_000_000);
        assert_eq!(all[12], 2_400_000);
        assert_eq!(all[24], 1_440_000);
        assert_eq!(all[36], 1_080_000);
        assert_eq!(all[48], 1_080_000);
        assert_eq!(all[59], 1_080_000);
        assert!(all.windows(2).all(|w| w[0] >= w[1]));
        assert_eq!(seg.amount(60), 0);
    }

    #[test]
    fn declining_balance_of_a_short_remainder_is_the_straight_line() {
        let seg = Seg {
            start: Month::new(2026, 1).unwrap(),
            months: 10,
            base: 1_000_005,
            coef10: 25,
            life: 84,
            lead: 0,
        };
        let all: Vec<i64> = (0..10).map(|k| seg.amount(k)).collect();
        assert_eq!(all.iter().sum::<i64>(), 1_000_005);
        assert_eq!(all[0], 100_000);
        assert_eq!(all[9], 100_005);
    }

    #[test]
    fn by_day_the_first_month_takes_the_days_in_use_and_one_month_more_takes_the_rest() {
        let p = plan(
            120_000_000,
            0,
            60,
            date!(2026 - 03 - 15),
            StartRule::ByDay,
            Month::new(2026, 1).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(
            (p.first_month, p.months, p.lead),
            (Month::new(2026, 3).unwrap(), 61, 1_096_774)
        );
        let seg = Seg {
            lead: p.lead,
            ..Seg::straight(p.first_month, p.months, p.base)
        };
        let all: Vec<i64> = (0..61).map(|k| seg.amount(k)).collect();
        assert_eq!(all[0], 1_096_774);
        assert_eq!(all[1], 2_000_000);
        assert_eq!(all[59], 2_000_000);
        assert_eq!(all[60], 903_226);
        assert_eq!(all.iter().sum::<i64>(), 120_000_000);
        let q = plan(
            120_000_000,
            0,
            60,
            date!(2026 - 03 - 01),
            StartRule::ByDay,
            Month::new(2026, 1).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!((q.months, q.lead), (60, 0));
        assert_eq!(StartRule::parse("by_day"), Some(StartRule::ByDay));
    }

    #[test]
    fn by_day_an_asset_older_than_the_books_carries_in_the_part_month_and_the_whole_months() {
        let p = plan(
            120_000_000,
            0,
            60,
            date!(2026 - 03 - 15),
            StartRule::ByDay,
            Month::new(2026, 7).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(p.before, 7_096_774);
        assert_eq!((p.base, p.months), (112_903_226, 57));
        let seg = Seg {
            lead: p.lead,
            ..Seg::straight(p.first_month, p.months, p.base)
        };
        let all: Vec<i64> = (0..57).map(|k| seg.amount(k)).collect();
        assert!(all[..56].iter().all(|a| *a == 2_000_000), "{all:?}");
        assert_eq!(all[56], 903_226);
        assert_eq!((all.iter().sum::<i64>(), seg.amount(57)), (p.base, 0));
        let q = plan(
            120_000_000,
            0,
            60,
            date!(2026 - 03 - 01),
            StartRule::ByDay,
            Month::new(2026, 7).unwrap(),
            None,
        )
        .unwrap();
        assert_eq!(q.before, 8_000_000);
        let own = by_day_from_july(Some(20_000_000)).unwrap();
        assert_eq!((own.base, own.months, own.lead), (100_000_000, 57, 0));
    }

    fn by_day_from_july(before: Option<i64>) -> Result<Plan, String> {
        plan(
            120_000_000,
            0,
            60,
            date!(2026 - 03 - 15),
            StartRule::ByDay,
            Month::new(2026, 7).unwrap(),
            before,
        )
    }

    #[test]
    fn by_day_the_part_month_at_the_end_is_still_due_when_the_books_start_there() {
        let at = |m: u8| {
            plan(
                120_000_000,
                0,
                60,
                date!(2021 - 03 - 15),
                StartRule::ByDay,
                Month::new(2026, m).unwrap(),
                None,
            )
            .unwrap()
        };
        let p = at(3);
        assert_eq!((p.before, p.months, p.base), (119_096_774, 1, 903_226));
        let q = at(4);
        assert_eq!((q.before, q.months, q.base), (120_000_000, 0, 0));
    }

    #[test]
    fn a_card_out_of_time_with_value_left_is_refused() {
        let old = |before| {
            plan(
                60_000_000,
                0,
                60,
                date!(2020 - 01 - 10),
                StartRule::NextMonth,
                Month::new(2026, 1).unwrap(),
                before,
            )
        };
        assert!(old(Some(50_000_000)).unwrap_err().contains("10.000.000"));
        assert_eq!(old(Some(60_000_000)).unwrap().months, 0);
        assert_eq!(old(None).unwrap().before, 60_000_000);
    }
}
