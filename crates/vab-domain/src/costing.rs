use crate::DomainError;
use rust_decimal::{Decimal, RoundingStrategy};
use std::collections::VecDeque;
use time::Date;

mod booked;
pub use booked::cost_history_booked;

pub const NEGATIVE_VALUE: &str = "giá trị tồn đang âm";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CostMethod {
    MovingAverage,
    PeriodAverage,
    Fifo,
    Specific,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Flow {
    Receipt {
        qty: Decimal,
        amount: i64,
    },
    Issue {
        qty: Decimal,
    },
    Adjust {
        amount: i64,
        lot: Option<u64>,
    },
    FixedIssue {
        qty: Decimal,
        amount: i64,
        lot: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Movement {
    pub seq: u64,
    pub flow: Flow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueCost {
    pub seq: u64,
    pub amount: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CostResult {
    pub issues: Vec<IssueCost>,
    pub closing_qty: Decimal,
    pub closing_amount: i64,
}

fn bad(msg: impl Into<String>) -> DomainError {
    DomainError::InvalidInput(msg.into())
}

fn to_dong(d: Decimal) -> Result<i64, DomainError> {
    i64::try_from(d.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero))
        .map_err(|_| DomainError::Overflow)
}

fn negative(value: i64) -> DomainError {
    bad(format!("{NEGATIVE_VALUE} ({value} đồng)"))
}

fn share(value: i64, part: Decimal, qty: Decimal) -> Result<i64, DomainError> {
    if value < 0 {
        return Err(negative(value));
    }
    let v = to_dong(Decimal::from(value) * part / qty)?;
    Ok(v.clamp(0, value))
}

fn validate(
    opening_qty: Decimal,
    opening_amount: i64,
    moves: &[Movement],
) -> Result<(), DomainError> {
    if opening_qty < Decimal::ZERO || opening_amount < 0 {
        return Err(bad("tồn đầu kỳ không được âm"));
    }
    if opening_qty.is_zero() && opening_amount != 0 {
        return Err(bad("tồn đầu kỳ có giá trị nhưng số lượng bằng 0"));
    }
    for m in moves {
        match &m.flow {
            Flow::Receipt { qty, amount } => {
                if *qty <= Decimal::ZERO || *amount < 0 {
                    return Err(bad(format!(
                        "phiếu nhập {}: số lượng phải dương, giá trị không âm",
                        m.seq
                    )));
                }
            }
            Flow::Issue { qty } => {
                if *qty <= Decimal::ZERO {
                    return Err(bad(format!("phiếu xuất {}: số lượng phải dương", m.seq)));
                }
            }
            Flow::Adjust { .. } => {}
            Flow::FixedIssue { qty, amount, .. } => {
                if *qty <= Decimal::ZERO || *amount < 0 {
                    return Err(bad(format!(
                        "phiếu xuất {}: số lượng phải dương, giá trị không âm",
                        m.seq
                    )));
                }
            }
        }
    }
    Ok(())
}

fn short(seq: u64) -> DomainError {
    bad(format!("phiếu xuất {seq}: số lượng xuất vượt số lượng tồn"))
}

pub fn cost_issues(
    method: CostMethod,
    opening_qty: Decimal,
    opening_amount: i64,
    moves: &[Movement],
) -> Result<CostResult, DomainError> {
    validate(opening_qty, opening_amount, moves)?;
    match method {
        CostMethod::MovingAverage => moving_average(opening_qty, opening_amount, moves),
        CostMethod::PeriodAverage => period_average(opening_qty, opening_amount, moves),
        CostMethod::Fifo => fifo(opening_qty, opening_amount, moves),
        CostMethod::Specific => Err(bad(
            "phương pháp đích danh cần chỉ rõ lô của từng phiếu xuất: dùng cost_specific",
        )),
    }
}

fn moving_average(oq: Decimal, oa: i64, moves: &[Movement]) -> Result<CostResult, DomainError> {
    let (mut qty, mut value) = (oq, oa);
    let mut issues = Vec::new();
    for m in moves {
        match &m.flow {
            Flow::Receipt { qty: q, amount } => {
                qty += *q;
                value = value.checked_add(*amount).ok_or(DomainError::Overflow)?;
            }
            Flow::Issue { qty: q } => {
                if *q > qty {
                    return Err(short(m.seq));
                }
                let amount = if *q == qty && value >= 0 {
                    value
                } else {
                    share(value, *q, qty)?
                };
                issues.push(IssueCost { seq: m.seq, amount });
                qty -= *q;
                value -= amount;
            }
            Flow::Adjust { amount, .. } => {
                value = value.checked_add(*amount).ok_or(DomainError::Overflow)?;
            }
            Flow::FixedIssue { qty: q, amount, .. } => {
                if *q > qty {
                    return Err(short(m.seq));
                }
                qty -= *q;
                value -= *amount;
            }
        }
    }
    Ok(CostResult {
        issues,
        closing_qty: qty,
        closing_amount: value,
    })
}

fn period_average(oq: Decimal, oa: i64, moves: &[Movement]) -> Result<CostResult, DomainError> {
    let (mut in_qty, mut in_value, mut out_qty) = (oq, oa, Decimal::ZERO);
    for m in moves {
        match &m.flow {
            Flow::Receipt { qty, amount } => {
                in_qty += *qty;
                in_value = in_value.checked_add(*amount).ok_or(DomainError::Overflow)?;
            }
            Flow::Issue { qty } => out_qty += *qty,
            Flow::Adjust { amount, .. } => {
                in_value = in_value.checked_add(*amount).ok_or(DomainError::Overflow)?;
            }
            Flow::FixedIssue { qty, amount, .. } => {
                in_qty -= *qty;
                in_value -= *amount;
            }
        }
    }
    if out_qty > in_qty {
        let seq = moves
            .iter()
            .rev()
            .find(|m| matches!(m.flow, Flow::Issue { .. }))
            .map_or(0, |m| m.seq);
        return Err(short(seq));
    }
    let closing_qty = in_qty - out_qty;
    let mut issues = Vec::new();
    let (mut taken, mut gone) = (0i64, Decimal::ZERO);
    for m in moves {
        if let Flow::Issue { qty } = &m.flow {
            gone += *qty;
            let upto = if gone == in_qty && in_value >= 0 {
                in_value
            } else {
                share(in_value, gone, in_qty)?
            };
            issues.push(IssueCost {
                seq: m.seq,
                amount: upto - taken,
            });
            taken = upto;
        }
    }
    Ok(CostResult {
        issues,
        closing_qty,
        closing_amount: in_value - taken,
    })
}

fn fifo(oq: Decimal, oa: i64, moves: &[Movement]) -> Result<CostResult, DomainError> {
    let mut layers: VecDeque<(Option<u64>, Decimal, i64)> = VecDeque::new();
    if oq > Decimal::ZERO {
        layers.push_back((None, oq, oa));
    }
    let mut issues = Vec::new();
    fn take(
        layers: &mut VecDeque<(Option<u64>, Decimal, i64)>,
        mut need: Decimal,
        seq: u64,
    ) -> Result<i64, DomainError> {
        let mut amount = 0i64;
        while need > Decimal::ZERO {
            let Some((_, lq, lv)) = layers.front_mut() else {
                return Err(short(seq));
            };
            if *lv < 0 {
                return Err(negative(*lv));
            }
            if *lq <= need {
                need -= *lq;
                amount += *lv;
                layers.pop_front();
            } else {
                let part = share(*lv, need, *lq)?;
                *lq -= need;
                *lv -= part;
                amount += part;
                need = Decimal::ZERO;
            }
        }
        Ok(amount)
    }
    for m in moves {
        match &m.flow {
            Flow::Receipt { qty, amount } => layers.push_back((Some(m.seq), *qty, *amount)),
            Flow::Issue { qty } => {
                let amount = take(&mut layers, *qty, m.seq)?;
                issues.push(IssueCost { seq: m.seq, amount });
            }
            Flow::Adjust { amount, lot } => {
                let pos = lot
                    .and_then(|l| layers.iter().position(|x| x.0 == Some(l)))
                    .or(if layers.is_empty() { None } else { Some(0) });
                match pos {
                    Some(i) => {
                        layers[i].2 = layers[i]
                            .2
                            .checked_add(*amount)
                            .ok_or(DomainError::Overflow)?
                    }
                    None => layers.push_back((None, Decimal::ZERO, *amount)),
                }
            }
            Flow::FixedIssue { qty, amount, lot } => {
                let pos =
                    lot.and_then(|l| layers.iter().position(|x| x.0 == Some(l) && x.1 >= *qty));
                if let Some(i) = pos {
                    layers[i].1 -= *qty;
                    layers[i].2 -= *amount;
                    if layers[i].1.is_zero() {
                        let left = layers[i].2;
                        layers.remove(i);
                        if left != 0 {
                            match layers.front_mut() {
                                Some(f) => f.2 += left,
                                None => layers.push_back((None, Decimal::ZERO, left)),
                            }
                        }
                    }
                } else {
                    let taken = take(&mut layers, *qty, m.seq)?;
                    let left = taken - *amount;
                    if left != 0 {
                        match layers.front_mut() {
                            Some(f) => f.2 += left,
                            None => layers.push_back((None, Decimal::ZERO, left)),
                        }
                    }
                }
            }
        }
    }
    let closing_qty = layers.iter().map(|l| l.1).sum();
    let closing_amount = layers.iter().map(|l| l.2).sum();
    Ok(CostResult {
        issues,
        closing_qty,
        closing_amount,
    })
}

impl CostMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MovingAverage => "moving_average",
            Self::PeriodAverage => "period_average",
            Self::Fifo => "fifo",
            Self::Specific => "specific",
        }
    }

    pub fn parse(s: &str) -> Result<Self, DomainError> {
        match s {
            "moving_average" => Ok(Self::MovingAverage),
            "period_average" => Ok(Self::PeriodAverage),
            "fifo" => Ok(Self::Fifo),
            "specific" => Ok(Self::Specific),
            _ => Err(bad(format!("phương pháp tính giá không hợp lệ: {s}"))),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DatedMovement {
    pub date: Date,
    pub movement: Movement,
}

pub fn cost_history(
    method: CostMethod,
    moves: &[DatedMovement],
) -> Result<CostResult, DomainError> {
    let mut sorted: Vec<&DatedMovement> = moves.iter().collect();
    sorted.sort_by_key(|m| m.date);
    if method != CostMethod::PeriodAverage {
        let plain: Vec<Movement> = sorted.iter().map(|m| m.movement.clone()).collect();
        return cost_issues(method, Decimal::ZERO, 0, &plain);
    }
    let mut issues = Vec::new();
    let (mut carry_qty, mut carry_amount) = (Decimal::ZERO, 0i64);
    let mut i = 0;
    while i < sorted.len() {
        let key = (sorted[i].date.year(), u8::from(sorted[i].date.month()));
        let mut j = i;
        let mut month = Vec::new();
        while j < sorted.len() && (sorted[j].date.year(), u8::from(sorted[j].date.month())) == key {
            month.push(sorted[j].movement.clone());
            j += 1;
        }
        let r = cost_issues(CostMethod::PeriodAverage, carry_qty, carry_amount, &month)?;
        issues.extend(r.issues);
        carry_qty = r.closing_qty;
        carry_amount = r.closing_amount;
        i = j;
    }
    Ok(CostResult {
        issues,
        closing_qty: carry_qty,
        closing_amount: carry_amount,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum SpecificMove {
    Lot {
        seq: u64,
        qty: Decimal,
        amount: i64,
    },
    Issue {
        seq: u64,
        takes: Vec<(u64, Decimal)>,
    },
    Adjust {
        lot: u64,
        amount: i64,
    },
}

pub fn cost_specific(moves: &[SpecificMove]) -> Result<Vec<IssueCost>, DomainError> {
    let mut lots: std::collections::BTreeMap<u64, (Decimal, i64)> =
        std::collections::BTreeMap::new();
    let mut out = Vec::new();
    for m in moves {
        match m {
            SpecificMove::Lot { seq, qty, amount } => {
                if *qty <= Decimal::ZERO || *amount < 0 {
                    return Err(bad(format!(
                        "lô {seq}: số lượng phải dương, giá trị không âm"
                    )));
                }
                lots.insert(*seq, (*qty, *amount));
            }
            SpecificMove::Adjust { lot, amount } => {
                let (rem_qty, rem_value) = lots.get_mut(lot).ok_or_else(|| {
                    bad(format!(
                        "điều chỉnh giá trị: lô {lot} không có hoặc chưa nhập"
                    ))
                })?;
                if *rem_qty <= Decimal::ZERO {
                    return Err(bad(format!(
                        "điều chỉnh giá trị: lô {lot} đã xuất hết, không nhận thêm giá trị"
                    )));
                }
                *rem_value = rem_value
                    .checked_add(*amount)
                    .ok_or(DomainError::Overflow)?;
                if *rem_value < 0 {
                    return Err(bad(format!(
                        "điều chỉnh giá trị: lô {lot} có giá trị âm sau điều chỉnh"
                    )));
                }
            }
            SpecificMove::Issue { seq, takes } => {
                if takes.is_empty() {
                    return Err(bad(format!(
                        "phiếu xuất {seq}: chưa chỉ rõ xuất từ lô nào (giá đích danh)"
                    )));
                }
                let mut total = 0i64;
                for (lot, q) in takes {
                    if *q <= Decimal::ZERO {
                        return Err(bad(format!(
                            "phiếu xuất {seq}: số lượng lấy từ lô phải dương"
                        )));
                    }
                    let (rem_qty, rem_value) = lots.get_mut(lot).ok_or_else(|| {
                        bad(format!(
                            "phiếu xuất {seq}: lô {lot} không có hoặc chưa nhập"
                        ))
                    })?;
                    if *q > *rem_qty {
                        return Err(short(*seq));
                    }
                    let part = if *q == *rem_qty {
                        *rem_value
                    } else {
                        share(*rem_value, *q, *rem_qty)?
                    };
                    *rem_qty -= *q;
                    *rem_value -= part;
                    total = total.checked_add(part).ok_or(DomainError::Overflow)?;
                }
                out.push(IssueCost {
                    seq: *seq,
                    amount: total,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: i64) -> Decimal {
        Decimal::from(n)
    }
    fn rec(seq: u64, q: i64, a: i64) -> Movement {
        Movement {
            seq,
            flow: Flow::Receipt {
                qty: d(q),
                amount: a,
            },
        }
    }
    fn iss(seq: u64, q: i64) -> Movement {
        Movement {
            seq,
            flow: Flow::Issue { qty: d(q) },
        }
    }
    fn amounts(r: &CostResult) -> Vec<i64> {
        r.issues.iter().map(|i| i.amount).collect()
    }

    fn sample() -> Vec<Movement> {
        vec![rec(1, 10, 1_200), iss(2, 15)]
    }

    #[test]
    fn moving_average_hand_figures() {
        let r = cost_issues(CostMethod::MovingAverage, d(10), 1_000, &sample()).unwrap();
        assert_eq!(amounts(&r), vec![1_650]);
        assert_eq!((r.closing_qty, r.closing_amount), (d(5), 550));
    }

    #[test]
    fn period_average_hand_figures() {
        let r = cost_issues(CostMethod::PeriodAverage, d(10), 1_000, &sample()).unwrap();
        assert_eq!(amounts(&r), vec![1_650]);
        assert_eq!((r.closing_qty, r.closing_amount), (d(5), 550));
    }

    #[test]
    fn fifo_hand_figures() {
        let r = cost_issues(CostMethod::Fifo, d(10), 1_000, &sample()).unwrap();
        assert_eq!(amounts(&r), vec![1_600]);
        assert_eq!((r.closing_qty, r.closing_amount), (d(5), 600));
    }

    #[test]
    fn moving_average_follows_the_order_of_movements() {
        let m = vec![iss(1, 5), rec(2, 10, 2_000), iss(3, 10)];
        let r = cost_issues(CostMethod::MovingAverage, d(10), 1_000, &m).unwrap();
        assert_eq!(amounts(&r), vec![500, 1_667]);
        assert_eq!((r.closing_qty, r.closing_amount), (d(5), 833));
    }

    #[test]
    fn the_issue_that_empties_the_stock_takes_the_rounding_remainder() {
        for method in [
            CostMethod::MovingAverage,
            CostMethod::PeriodAverage,
            CostMethod::Fifo,
        ] {
            let r = cost_issues(method, d(3), 100, &[iss(1, 1), iss(2, 1), iss(3, 1)]).unwrap();
            assert_eq!(r.closing_amount, 0, "{method:?}");
            assert_eq!(
                r.issues.iter().map(|i| i.amount).sum::<i64>(),
                100,
                "{method:?}"
            );
        }
    }

    #[test]
    fn issuing_more_than_is_on_hand_is_refused() {
        for method in [
            CostMethod::MovingAverage,
            CostMethod::PeriodAverage,
            CostMethod::Fifo,
        ] {
            let e = cost_issues(method, d(2), 100, &[iss(7, 3)]).unwrap_err();
            assert_eq!(e.code(), "invalid_input", "{method:?}");
        }
    }

    #[test]
    fn bad_input_is_refused() {
        assert!(cost_issues(CostMethod::Fifo, d(0), 10, &[]).is_err());
        assert!(cost_issues(CostMethod::Fifo, d(1), -1, &[]).is_err());
        assert!(cost_issues(CostMethod::Fifo, d(1), 1, &[iss(1, 0)]).is_err());
        assert!(cost_issues(CostMethod::Fifo, d(1), 1, &[rec(1, 1, -5)]).is_err());
    }

    #[test]
    fn value_is_conserved_for_every_method() {
        let mut seed = 12345u64;
        let mut next = |m: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % m
        };
        for _ in 0..300 {
            let oq = next(20) as i64;
            let oa = if oq == 0 { 0 } else { next(50_000) as i64 };
            let mut moves = Vec::new();
            let mut on_hand = oq;
            let mut total_in = oa;
            for seq in 1..=12u64 {
                if next(3) == 0 && on_hand > 0 {
                    let q = 1 + next(on_hand as u64) as i64;
                    moves.push(iss(seq, q));
                    on_hand -= q;
                } else {
                    let q = 1 + next(15) as i64;
                    let a = next(40_000) as i64;
                    moves.push(rec(seq, q, a));
                    on_hand += q;
                    total_in += a;
                }
            }
            for method in [
                CostMethod::MovingAverage,
                CostMethod::PeriodAverage,
                CostMethod::Fifo,
            ] {
                let r = cost_issues(method, d(oq), oa, &moves).unwrap();
                let out: i64 = r.issues.iter().map(|i| i.amount).sum();
                assert_eq!(out + r.closing_amount, total_in, "{method:?}");
                assert_eq!(r.closing_qty, d(on_hand), "{method:?}");
                assert!(
                    r.closing_qty > Decimal::ZERO || r.closing_amount == 0,
                    "{method:?}"
                );
                assert!(r.issues.iter().all(|i| i.amount >= 0));
            }
        }
    }
    fn on(m: u8, day: u8, mv: Movement) -> DatedMovement {
        DatedMovement {
            date: Date::from_calendar_date(2026, time::Month::try_from(m).unwrap(), day).unwrap(),
            movement: mv,
        }
    }

    #[test]
    fn period_average_is_per_month_and_carries_the_closing_stock() {
        let m = vec![
            on(1, 2, rec(1, 10, 1_000)),
            on(1, 20, iss(2, 5)),
            on(2, 3, rec(3, 10, 2_000)),
            on(2, 25, iss(4, 5)),
        ];
        let r = cost_history(CostMethod::PeriodAverage, &m).unwrap();
        assert_eq!(amounts(&r), vec![500, 833]);
        assert_eq!((r.closing_qty, r.closing_amount), (d(10), 1_667));
    }

    #[test]
    fn cost_history_sorts_by_date_and_matches_cost_issues_for_sequential_methods() {
        let m = vec![on(1, 9, iss(2, 4)), on(1, 1, rec(1, 10, 1_000))];
        let a = cost_history(CostMethod::Fifo, &m).unwrap();
        assert_eq!(amounts(&a), vec![400]);
        let b = cost_history(CostMethod::MovingAverage, &m).unwrap();
        assert_eq!(amounts(&b), vec![400]);
    }

    #[test]
    fn method_codes_round_trip() {
        for m in [
            CostMethod::MovingAverage,
            CostMethod::PeriodAverage,
            CostMethod::Fifo,
        ] {
            assert_eq!(CostMethod::parse(m.as_str()).unwrap(), m);
        }
        assert!(CostMethod::parse("lifo").is_err());
    }

    #[test]
    fn specific_takes_the_value_of_the_named_lot_and_clears_the_remainder() {
        let moves = vec![
            SpecificMove::Lot {
                seq: 1,
                qty: d(3),
                amount: 100,
            },
            SpecificMove::Lot {
                seq: 2,
                qty: d(2),
                amount: 1_000,
            },
            SpecificMove::Issue {
                seq: 3,
                takes: vec![(2, d(1))],
            },
            SpecificMove::Issue {
                seq: 4,
                takes: vec![(1, d(1)), (2, d(1))],
            },
            SpecificMove::Issue {
                seq: 5,
                takes: vec![(1, d(2))],
            },
        ];
        let r = cost_specific(&moves).unwrap();
        let a: Vec<i64> = r.iter().map(|i| i.amount).collect();
        assert_eq!(a, vec![500, 33 + 500, 67]);
    }

    #[test]
    fn specific_refuses_an_issue_without_lots_or_beyond_the_lot() {
        let lot = SpecificMove::Lot {
            seq: 1,
            qty: d(2),
            amount: 10,
        };
        assert!(
            cost_specific(&[
                lot.clone(),
                SpecificMove::Issue {
                    seq: 2,
                    takes: vec![]
                }
            ])
            .is_err()
        );
        assert!(
            cost_specific(&[
                lot,
                SpecificMove::Issue {
                    seq: 2,
                    takes: vec![(1, d(3))]
                }
            ])
            .is_err()
        );
    }
}

#[cfg(test)]
mod lo102_tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }
    fn mv(seq: u64, flow: Flow) -> Movement {
        Movement { seq, flow }
    }

    #[test]
    fn an_adjustment_raises_the_moving_average_of_later_issues() {
        let moves = [
            mv(
                1,
                Flow::Receipt {
                    qty: d("10"),
                    amount: 1_000_000,
                },
            ),
            mv(
                2,
                Flow::Adjust {
                    amount: 200_000,
                    lot: Some(1),
                },
            ),
            mv(3, Flow::Issue { qty: d("5") }),
        ];
        for m in [
            CostMethod::MovingAverage,
            CostMethod::PeriodAverage,
            CostMethod::Fifo,
        ] {
            let r = cost_issues(m, Decimal::ZERO, 0, &moves).unwrap();
            assert_eq!(
                r.issues,
                vec![IssueCost {
                    seq: 3,
                    amount: 600_000
                }],
                "{m:?}"
            );
            assert_eq!(
                (r.closing_qty, r.closing_amount),
                (d("5"), 600_000),
                "{m:?}"
            );
        }
    }

    #[test]
    fn a_fixed_issue_leaves_with_its_own_value() {
        let moves = [
            mv(
                1,
                Flow::Receipt {
                    qty: d("100"),
                    amount: 1_000_000,
                },
            ),
            mv(
                2,
                Flow::Receipt {
                    qty: d("100"),
                    amount: 3_000_000,
                },
            ),
            mv(
                3,
                Flow::FixedIssue {
                    qty: d("50"),
                    amount: 500_000,
                    lot: Some(1),
                },
            ),
            mv(4, Flow::Issue { qty: d("150") }),
        ];
        for m in [
            CostMethod::MovingAverage,
            CostMethod::PeriodAverage,
            CostMethod::Fifo,
        ] {
            let r = cost_issues(m, Decimal::ZERO, 0, &moves).unwrap();
            assert_eq!(
                r.issues,
                vec![IssueCost {
                    seq: 4,
                    amount: 3_500_000
                }],
                "{m:?}"
            );
            assert_eq!(
                (r.closing_qty, r.closing_amount),
                (Decimal::ZERO, 0),
                "{m:?}"
            );
        }
    }

    #[test]
    fn a_specific_lot_takes_an_adjustment_only_while_it_has_stock() {
        let ok = cost_specific(&[
            SpecificMove::Lot {
                seq: 1,
                qty: d("2"),
                amount: 1_000,
            },
            SpecificMove::Issue {
                seq: 2,
                takes: vec![(1, d("1"))],
            },
            SpecificMove::Adjust {
                lot: 1,
                amount: 100,
            },
            SpecificMove::Issue {
                seq: 3,
                takes: vec![(1, d("1"))],
            },
        ])
        .unwrap();
        assert_eq!(
            ok,
            vec![
                IssueCost {
                    seq: 2,
                    amount: 500
                },
                IssueCost {
                    seq: 3,
                    amount: 600
                }
            ]
        );
        assert!(
            cost_specific(&[
                SpecificMove::Lot {
                    seq: 1,
                    qty: d("1"),
                    amount: 1_000
                },
                SpecificMove::Issue {
                    seq: 2,
                    takes: vec![(1, d("1"))]
                },
                SpecificMove::Adjust {
                    lot: 1,
                    amount: 100
                },
            ])
            .is_err()
        );
    }
}
