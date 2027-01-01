use std::collections::VecDeque;
use time::Date;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub date: Date,
    pub amount: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aging {
    pub buckets: Vec<i64>,
    pub open: i64,
    pub unapplied: i64,
}

pub const DEFAULT_BOUNDS: [i64; 5] = [30, 60, 90, 180, 365];

pub fn age(items: &[Item], as_of: Date, bounds: &[i64]) -> Aging {
    let mut open: VecDeque<(Date, i64)> = VecDeque::new();
    let mut pool: i64 = 0;
    for it in items {
        if it.amount > 0 {
            let used = pool.min(it.amount);
            pool -= used;
            if it.amount > used {
                open.push_back((it.date, it.amount - used));
            }
        } else if it.amount < 0 {
            let mut need = -it.amount;
            while need > 0 {
                let Some(front) = open.front_mut() else { break };
                let take = front.1.min(need);
                front.1 -= take;
                need -= take;
                if front.1 == 0 {
                    open.pop_front();
                }
            }
            pool += need;
        }
    }
    let mut buckets = vec![0i64; bounds.len() + 1];
    for (d, rest) in &open {
        let days = (as_of - *d).whole_days().max(0);
        let i = bounds
            .iter()
            .position(|b| days <= *b)
            .unwrap_or(bounds.len());
        buckets[i] += rest;
    }
    Aging {
        open: buckets.iter().sum(),
        buckets,
        unapplied: pool,
    }
}

pub fn labels(bounds: &[i64]) -> Vec<String> {
    let mut out = Vec::new();
    let mut from = 0;
    for b in bounds {
        out.push(format!("{from}-{b}"));
        from = b + 1;
    }
    out.push(format!(">{}", bounds.last().copied().unwrap_or(0)));
    out
}

pub fn valid_bounds(bounds: &[i64]) -> bool {
    !bounds.is_empty() && bounds[0] > 0 && bounds.windows(2).all(|w| w[0] < w[1])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DueItem {
    pub date: Date,
    pub due: Date,
    pub amount: i64,
}

pub fn open_by_due(items: &[DueItem]) -> (Vec<(Date, i64)>, i64) {
    let mut open: VecDeque<(Date, i64)> = VecDeque::new();
    let mut pool: i64 = 0;
    for it in items {
        if it.amount > 0 {
            let used = pool.min(it.amount);
            pool -= used;
            if it.amount > used {
                open.push_back((it.due, it.amount - used));
            }
        } else if it.amount < 0 {
            let mut need = -it.amount;
            while need > 0 {
                let Some(front) = open.front_mut() else { break };
                let take = front.1.min(need);
                front.1 -= take;
                need -= take;
                if front.1 == 0 {
                    open.pop_front();
                }
            }
            pool += need;
        }
    }
    (open.into(), pool)
}

pub fn age_by_due(items: &[DueItem], as_of: Date, bounds: &[i64]) -> Aging {
    let (open, pool) = open_by_due(items);
    let mut buckets = vec![0i64; bounds.len() + 2];
    for (due, rest) in &open {
        let late = (as_of - *due).whole_days();
        let i = if late <= 0 {
            0
        } else {
            1 + bounds
                .iter()
                .position(|b| late <= *b)
                .unwrap_or(bounds.len())
        };
        buckets[i] += rest;
    }
    Aging {
        open: buckets.iter().sum(),
        buckets,
        unapplied: pool,
    }
}

pub fn due_labels(bounds: &[i64]) -> Vec<String> {
    let mut out = vec!["Chưa đến hạn".to_owned()];
    out.extend(labels(bounds).into_iter().map(|l| {
        let l = match l.strip_prefix("0-") {
            Some(rest) => format!("1-{rest}"),
            None => l,
        };
        format!("Quá hạn {l}")
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn it(d: Date, a: i64) -> Item {
        Item { date: d, amount: a }
    }

    #[test]
    fn payments_settle_the_oldest_invoice_first() {
        let items = [
            it(date!(2026 - 01 - 01), 100),
            it(date!(2026 - 02 - 01), 50),
            it(date!(2026 - 02 - 15), -120),
        ];
        let a = age(&items, date!(2026 - 03 - 01), &DEFAULT_BOUNDS);
        assert_eq!(a.buckets, [30, 0, 0, 0, 0, 0]);
        assert_eq!((a.open, a.unapplied), (30, 0));
    }

    #[test]
    fn an_advance_settles_the_next_invoice() {
        let items = [
            it(date!(2026 - 01 - 01), -40),
            it(date!(2026 - 01 - 10), 100),
        ];
        let a = age(&items, date!(2026 - 04 - 20), &DEFAULT_BOUNDS);
        assert_eq!(a.buckets, [0, 0, 0, 60, 0, 0]);
        assert_eq!(a.unapplied, 0);
    }

    #[test]
    fn an_overpayment_is_kept_apart() {
        let items = [
            it(date!(2026 - 01 - 01), 100),
            it(date!(2026 - 01 - 20), -130),
        ];
        let a = age(&items, date!(2026 - 02 - 01), &DEFAULT_BOUNDS);
        assert_eq!((a.open, a.unapplied), (0, 30));
    }

    #[test]
    fn bucket_edges_and_old_debt() {
        let d = date!(2026 - 12 - 31);
        let items = [
            it(date!(2026 - 12 - 01), 1),
            it(date!(2026 - 11 - 30), 2),
            it(date!(2025 - 12 - 31), 4),
            it(date!(2025 - 12 - 30), 8),
        ];
        let mut sorted = items;
        sorted.sort_by_key(|x| x.date);
        let a = age(&sorted, d, &DEFAULT_BOUNDS);
        assert_eq!(a.buckets, [1, 2, 0, 0, 4, 8]);
    }

    #[test]
    fn labels_and_bounds() {
        assert_eq!(labels(&[30, 60]), ["0-30", "31-60", ">60"]);
        assert!(valid_bounds(&[30, 60, 90]));
        assert!(!valid_bounds(&[]));
        assert!(!valid_bounds(&[60, 30]));
        assert!(!valid_bounds(&[0, 30]));
    }

    #[test]
    fn by_due_date_what_is_not_due_yet_is_kept_apart() {
        let d = |y, m, dd| {
            time::Date::from_calendar_date(y, time::Month::try_from(m).unwrap(), dd).unwrap()
        };
        let items = [
            DueItem {
                date: d(2026, 1, 1),
                due: d(2026, 1, 31),
                amount: 100,
            },
            DueItem {
                date: d(2026, 2, 10),
                due: d(2026, 2, 10),
                amount: -30,
            },
            DueItem {
                date: d(2026, 3, 1),
                due: d(2026, 3, 31),
                amount: 50,
            },
        ];
        let a = age_by_due(&items, d(2026, 3, 15), &DEFAULT_BOUNDS);
        assert_eq!(a.buckets, [50, 0, 70, 0, 0, 0, 0]);
        assert_eq!((a.open, a.unapplied), (120, 0));
        let one = [DueItem {
            date: d(2026, 1, 1),
            due: d(2026, 1, 31),
            amount: 5,
        }];
        assert_eq!(age_by_due(&one, d(2026, 1, 31), &[30]).buckets, [5, 0, 0]);
        assert_eq!(age_by_due(&one, d(2026, 2, 1), &[30]).buckets, [0, 5, 0]);
        assert_eq!(
            due_labels(&[30, 60]),
            [
                "Chưa đến hạn",
                "Quá hạn 1-30",
                "Quá hạn 31-60",
                "Quá hạn >60"
            ]
        );
    }

    #[test]
    fn the_total_is_conserved() {
        let items = [
            it(date!(2026 - 01 - 01), 70),
            it(date!(2026 - 01 - 02), -20),
            it(date!(2026 - 01 - 03), 35),
            it(date!(2026 - 01 - 04), -100),
        ];
        let a = age(&items, date!(2026 - 02 - 01), &DEFAULT_BOUNDS);
        let net: i64 = items.iter().map(|i| i.amount).sum();
        assert_eq!(a.open - a.unapplied, net);
    }
}
