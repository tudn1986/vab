use super::*;
use std::collections::BTreeMap;

pub fn cost_history_booked(
    method: CostMethod,
    moves: &[DatedMovement],
    booked: &BTreeMap<u64, i64>,
) -> Result<CostResult, DomainError> {
    if method != CostMethod::PeriodAverage || booked.is_empty() {
        return cost_history(method, moves);
    }
    let mut months: BTreeMap<(i32, u8), Vec<Movement>> = BTreeMap::new();
    let mut sorted: Vec<&DatedMovement> = moves.iter().collect();
    sorted.sort_by_key(|m| m.date);
    for m in sorted {
        let key = (m.date.year(), u8::from(m.date.month()));
        months.entry(key).or_default().push(m.movement.clone());
    }
    let mut out = CostResult {
        issues: Vec::new(),
        closing_qty: Decimal::ZERO,
        closing_amount: 0,
    };
    for month in months.values() {
        let (q, v) = (out.closing_qty, out.closing_amount);
        let fresh = cost_issues(method, q, v, month)?;
        let same = |i: &IssueCost| booked.get(&i.seq).is_none_or(|b| *b == i.amount);
        let r = if fresh.issues.iter().all(same) {
            fresh
        } else {
            keep_booked(q, v, month, booked).unwrap_or(fresh)
        };
        out.issues.extend(r.issues);
        out.closing_qty = r.closing_qty;
        out.closing_amount = r.closing_amount;
    }
    Ok(out)
}

fn keep_booked(
    oq: Decimal,
    oa: i64,
    moves: &[Movement],
    booked: &BTreeMap<u64, i64>,
) -> Option<CostResult> {
    let fixed: Vec<Movement> = moves
        .iter()
        .map(|m| match (&m.flow, booked.get(&m.seq)) {
            (Flow::Issue { qty }, Some(amount)) => Movement {
                seq: m.seq,
                flow: Flow::FixedIssue {
                    qty: *qty,
                    amount: *amount,
                    lot: None,
                },
            },
            _ => m.clone(),
        })
        .collect();
    let inflow: Vec<Movement> = moves
        .iter()
        .filter(|m| !matches!(m.flow, Flow::Issue { .. }))
        .cloned()
        .collect();
    let all = period_average(oq, oa, &inflow).ok()?;
    if all.closing_qty <= Decimal::ZERO || all.closing_amount < 0 {
        return None;
    }
    let old = old_rounding(all.closing_amount, all.closing_qty, moves);
    for m in moves {
        if let (Flow::Issue { qty }, Some(done)) = (&m.flow, booked.get(&m.seq)) {
            let exact = Decimal::from(all.closing_amount) * *qty / all.closing_qty;
            let near = (Decimal::from(*done) - exact).abs() <= Decimal::ONE;
            if !near && old.get(&m.seq) != Some(done) {
                return None;
            }
        }
    }
    let rest = period_average(oq, oa, &fixed).ok()?;
    if rest.closing_amount < 0 || (rest.closing_qty.is_zero() && rest.closing_amount != 0) {
        return None;
    }
    let new: BTreeMap<u64, i64> = rest.issues.iter().map(|i| (i.seq, i.amount)).collect();
    let issues = moves
        .iter()
        .filter(|m| matches!(m.flow, Flow::Issue { .. }))
        .map(|m| IssueCost {
            seq: m.seq,
            amount: booked
                .get(&m.seq)
                .or_else(|| new.get(&m.seq))
                .copied()
                .unwrap_or(0),
        })
        .collect();
    Some(CostResult { issues, ..rest })
}

fn old_rounding(value: i64, qty: Decimal, moves: &[Movement]) -> BTreeMap<u64, i64> {
    let mut out = BTreeMap::new();
    let (mut taken, mut left, mut last) = (0i64, qty, None);
    for m in moves {
        if let Flow::Issue { qty: q } = &m.flow {
            let Ok(v) = share(value, *q, qty) else {
                return BTreeMap::new();
            };
            out.insert(m.seq, v);
            taken += v;
            left -= *q;
            last = Some((m.seq, v));
        }
    }
    if let (true, Some((seq, v))) = (left.is_zero(), last) {
        out.insert(seq, value - (taken - v));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(m: u8, seq: u64, flow: Flow) -> DatedMovement {
        let month = time::Month::try_from(m).unwrap();
        DatedMovement {
            date: Date::from_calendar_date(2026, month, 10).unwrap(),
            movement: Movement { seq, flow },
        }
    }
    fn rec(m: u8, seq: u64, qty: i64, amount: i64) -> DatedMovement {
        let qty = Decimal::from(qty);
        at(m, seq, Flow::Receipt { qty, amount })
    }
    fn iss(m: u8, seq: u64, qty: i64) -> DatedMovement {
        let qty = Decimal::from(qty);
        at(m, seq, Flow::Issue { qty })
    }
    fn run(moves: &[DatedMovement], booked: &[(u64, i64)]) -> CostResult {
        let booked = booked.iter().copied().collect();
        cost_history_booked(CostMethod::PeriodAverage, moves, &booked).unwrap()
    }

    #[test]
    fn a_real_change_shows_the_new_cost() {
        let m = [rec(1, 1, 10, 1_000), rec(1, 3, 10, 2_000), iss(1, 2, 5)];
        assert_eq!(run(&m, &[(2, 500)]).issues[0].amount, 750);
        assert_eq!(
            run(&[m[0].clone(), m[2].clone()], &[(2, 500)]).issues[0].amount,
            500
        );
    }

    #[test]
    fn the_next_month_opens_with_the_booked_value() {
        let m = [
            rec(1, 1, 1000, 100_500),
            iss(1, 2, 1),
            iss(1, 3, 1),
            iss(1, 4, 1),
            iss(2, 5, 997),
        ];
        let r = run(&m, &[(2, 101), (3, 101), (4, 101)]);
        assert_eq!(r.issues.last().unwrap().amount, 100_197);
        assert_eq!((r.closing_qty, r.closing_amount), (Decimal::ZERO, 0));
    }

    #[test]
    fn an_old_month_that_took_more_than_it_had_is_a_change() {
        let mut m = vec![rec(1, 1, 6, 3)];
        m.extend((2..=6).map(|s| iss(1, s, 1)));
        let booked: Vec<(u64, i64)> = (2..=6).map(|s| (s, 1)).collect();
        let r = run(&m, &booked);
        assert_eq!(r.closing_amount, 0);
        assert!(r.issues.iter().any(|i| i.amount == 0));
    }
}
