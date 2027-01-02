use crate::DomainError;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use std::collections::BTreeMap;

pub const ELEMENTS: [&str; 4] = ["material", "labor", "machine", "overhead"];

pub type CellKey = (usize, usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageCell {
    pub origin: usize,
    pub element: usize,
    pub opening: i64,
    pub added: i64,
    pub wip: i64,
    pub stocked: i64,
    pub moved: i64,
}

#[derive(Clone, Debug, Default)]
pub struct StageCalc {
    pub opening: BTreeMap<CellKey, i64>,
    pub own: [i64; 4],
    pub completed: Decimal,
    pub wip_qty: Decimal,
    pub percent: Decimal,
    pub method: String,
    pub manual: i64,
    pub stocked: Decimal,
    pub material_along: bool,
}

fn bad(msg: String) -> DomainError {
    DomainError::InvalidInput(msg)
}

fn part(total: i64, num: Decimal, den: Decimal) -> Result<i64, DomainError> {
    if num.is_zero() || den.is_zero() {
        return Ok(0);
    }
    Decimal::from(total)
        .checked_mul(num)
        .and_then(|x| x.checked_div(den))
        .map(|x| x.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero))
        .and_then(|x| x.to_i64())
        .ok_or(DomainError::Overflow)
}

fn split(value: i64, sums: &[i64], total: i64) -> Result<Vec<i64>, DomainError> {
    let mut out = Vec::with_capacity(sums.len());
    for s in sums {
        out.push(part(value, Decimal::from(*s), Decimal::from(total))?);
    }
    let rest = value - out.iter().sum::<i64>();
    if let Some((i, _)) = sums.iter().enumerate().max_by_key(|(_, s)| **s) {
        out[i] += rest;
    }
    Ok(out)
}

pub fn compute(stages: &[StageCalc]) -> Result<Vec<Vec<StageCell>>, DomainError> {
    let mut out: Vec<Vec<StageCell>> = Vec::with_capacity(stages.len());
    let mut incoming: BTreeMap<CellKey, i64> = BTreeMap::new();
    for (i, s) in stages.iter().enumerate() {
        let n = i + 1;
        let mut cells: BTreeMap<CellKey, (i64, i64)> = BTreeMap::new();
        for (k, v) in &s.opening {
            cells.entry(*k).or_default().0 += v;
        }
        for (k, v) in &incoming {
            cells.entry(*k).or_default().1 += v;
        }
        for (e, v) in s.own.iter().enumerate() {
            if *v != 0 {
                cells.entry((i, e)).or_default().1 += v;
            }
        }
        cells.retain(|_, (o, a)| *o != 0 || *a != 0);
        let total: i64 = cells.values().map(|(o, a)| o + a).sum();
        if total < 0 {
            return Err(bad(format!(
                "Công đoạn {n}: tổng chi phí âm, hãy kiểm tra chi phí đã ghi sổ."
            )));
        }
        let wips = closing_wip(n, i, s, &cells, total)?;
        incoming.clear();
        let mut rows = Vec::with_capacity(cells.len());
        for ((key, (opening, added)), wip) in cells.into_iter().zip(wips) {
            let done = opening + added - wip;
            let stocked = if s.stocked == s.completed {
                if s.completed.is_zero() { 0 } else { done }
            } else {
                part(done, s.stocked, s.completed)?
            };
            let moved = done - stocked;
            if moved != 0 {
                incoming.insert(key, moved);
            }
            rows.push(StageCell {
                origin: key.0,
                element: key.1,
                opening,
                added,
                wip,
                stocked,
                moved,
            });
        }
        out.push(rows);
    }
    Ok(out)
}

fn closing_wip(
    n: usize,
    stage: usize,
    s: &StageCalc,
    cells: &BTreeMap<CellKey, (i64, i64)>,
    total: i64,
) -> Result<Vec<i64>, DomainError> {
    let sums: Vec<i64> = cells.values().map(|(o, a)| o + a).collect();
    if s.method == "manual" {
        if s.manual < 0 || s.manual > total {
            return Err(bad(format!(
                "Công đoạn {n}: dở dang cuối kỳ phải từ 0 đến tổng chi phí của công đoạn."
            )));
        }
        if s.completed.is_zero() && s.manual != total {
            return Err(bad(format!(
                "Công đoạn {n}: chưa có sản phẩm hoàn thành thì toàn bộ chi phí là dở dang cuối kỳ."
            )));
        }
        if s.manual == total {
            return Ok(sums);
        }
        return split(s.manual, &sums, total);
    }
    if s.completed.is_zero() {
        if s.wip_qty.is_zero() && total != 0 {
            return Err(bad(format!(
                "Công đoạn {n}: có chi phí nhưng chưa nhập số lượng hoàn thành hoặc dở dang."
            )));
        }
        return Ok(sums);
    }
    if s.method == "none" || s.wip_qty.is_zero() {
        return Ok(vec![0; sums.len()]);
    }
    let full = s.completed + s.wip_qty;
    let eq = s.wip_qty * s.percent / Decimal::ONE_HUNDRED;
    cells
        .iter()
        .map(|((origin, element), (o, a))| {
            let whole = *origin < stage || (*element == 0 && !s.material_along);
            if whole {
                part(o + a, s.wip_qty, full)
            } else if s.method == "material" && *element != 0 {
                Ok(0)
            } else {
                part(o + a, eq, s.completed + eq)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: i64) -> Decimal {
        Decimal::from(n)
    }

    #[test]
    fn two_stages_keep_the_original_cost_elements() {
        let one = StageCalc {
            own: [1_200, 330, 0, 110],
            completed: d(100),
            wip_qty: d(20),
            percent: d(50),
            method: "equivalent".into(),
            stocked: d(25),
            ..StageCalc::default()
        };
        let two = StageCalc {
            own: [0, 280, 0, 0],
            completed: d(60),
            wip_qty: d(15),
            percent: d(40),
            method: "equivalent".into(),
            ..StageCalc::default()
        };
        let r = compute(&[one, two]).unwrap();
        let sum = |c: &[StageCell], f: fn(&StageCell) -> i64| c.iter().map(f).sum::<i64>();
        assert_eq!(sum(&r[0], |c| c.wip), 240);
        assert_eq!(
            (sum(&r[0], |c| c.stocked), sum(&r[0], |c| c.moved)),
            (350, 1_050)
        );
        assert_eq!(sum(&r[1], |c| c.wip), 210 + 25);
        assert_eq!(sum(&r[1], |c| c.moved), 1_050 + 280 - 235);
        let material = r[1].iter().find(|c| c.element == 0).unwrap();
        assert_eq!((material.origin, material.moved), (0, 600));
        for c in r.iter().flatten() {
            assert_eq!(c.opening + c.added, c.wip + c.stocked + c.moved);
        }
    }

    #[test]
    fn other_ways_to_value_work_in_progress() {
        let base = StageCalc {
            opening: BTreeMap::from([((0, 0), 100)]),
            own: [500, 90, 0, 0],
            completed: d(50),
            wip_qty: d(10),
            percent: d(50),
            ..StageCalc::default()
        };
        let wip = |m: &str, manual: i64| {
            compute(&[StageCalc {
                method: m.into(),
                manual,
                ..base.clone()
            }])
            .map(|r| r[0].iter().map(|c| c.wip).collect::<Vec<_>>())
        };
        assert_eq!(wip("material", 0).unwrap(), vec![100, 0]);
        assert_eq!(wip("none", 0).unwrap(), vec![0, 0]);
        assert_eq!(wip("manual", 69).unwrap(), vec![60, 9]);
        assert!(wip("manual", 700).is_err());
        let none = StageCalc {
            completed: d(0),
            method: "equivalent".into(),
            ..base.clone()
        };
        assert_eq!(compute(std::slice::from_ref(&none)).unwrap()[0][0].wip, 600);
        assert!(
            compute(&[StageCalc {
                wip_qty: d(0),
                ..none
            }])
            .is_err()
        );
        let along = StageCalc {
            method: "equivalent".into(),
            material_along: true,
            ..base
        };
        assert_eq!(compute(&[along]).unwrap()[0][0].wip, 55);
    }
}
