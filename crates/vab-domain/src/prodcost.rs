use crate::DomainError;
use rust_decimal::{Decimal, RoundingStrategy};

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub code: String,
    pub qty: Decimal,
    pub coef: Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputCost {
    pub code: String,
    pub total: i64,
    pub unit: i64,
}

fn bad(msg: &str) -> DomainError {
    DomainError::InvalidInput(msg.to_owned())
}

fn round(d: Decimal) -> Result<i64, DomainError> {
    i64::try_from(d.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero))
        .map_err(|_| DomainError::Overflow)
}

pub fn allocate(finished: i64, outputs: &[Output]) -> Result<Vec<OutputCost>, DomainError> {
    if finished < 0 {
        return Err(bad("Giá thành sản phẩm hoàn thành không được âm."));
    }
    if outputs.is_empty() {
        return Err(bad("Phải có ít nhất một sản phẩm hoàn thành."));
    }
    let mut seen = std::collections::HashSet::new();
    let mut weights = Vec::with_capacity(outputs.len());
    for o in outputs {
        if o.qty <= Decimal::ZERO {
            return Err(bad("Số lượng sản phẩm phải lớn hơn 0."));
        }
        if o.coef <= Decimal::ZERO {
            return Err(bad("Hệ số quy đổi phải lớn hơn 0."));
        }
        if !seen.insert(o.code.clone()) {
            return Err(bad("Một sản phẩm chỉ được khai báo một lần."));
        }
        weights.push(o.qty * o.coef);
    }
    let sum: Decimal = weights.iter().copied().sum();
    let mut totals = Vec::with_capacity(outputs.len());
    for w in &weights {
        totals.push(round(Decimal::from(finished) * *w / sum)?);
    }
    let rest = finished - totals.iter().sum::<i64>();
    let mut big = 0;
    for (i, w) in weights.iter().enumerate() {
        if *w > weights[big] {
            big = i;
        }
    }
    totals[big] += rest;
    outputs
        .iter()
        .zip(totals)
        .map(|(o, total)| {
            Ok(OutputCost {
                code: o.code.clone(),
                total,
                unit: round(Decimal::from(total) / o.qty)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn dec(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    fn out(code: &str, qty: Decimal, coef: Decimal) -> Output {
        Output {
            code: code.into(),
            qty,
            coef,
        }
    }

    #[test]
    fn simple_method_divides_by_quantity() {
        let r = allocate(1_000_000, &[out("A", dec("250"), dec("1"))]).unwrap();
        assert_eq!(r[0].total, 1_000_000);
        assert_eq!(r[0].unit, 4_000);
    }

    #[test]
    fn coefficient_method_splits_by_weight_and_conserves_total() {
        let r = allocate(
            1_000_001,
            &[
                out("A", dec("100"), dec("1")),
                out("B", dec("50"), dec("2")),
            ],
        )
        .unwrap();
        assert_eq!(r.iter().map(|x| x.total).sum::<i64>(), 1_000_001);
        assert_eq!(r[0].total, 500_000);
        assert_eq!(r[1].total, 500_001);
        assert_eq!(r[1].unit, 10_000);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(allocate(-1, &[out("A", dec("1"), dec("1"))]).is_err());
        assert!(allocate(1, &[]).is_err());
        assert!(allocate(1, &[out("A", dec("0"), dec("1"))]).is_err());
        assert!(allocate(1, &[out("A", dec("1"), dec("0"))]).is_err());
        assert!(
            allocate(
                1,
                &[out("A", dec("1"), dec("1")), out("A", dec("1"), dec("1"))]
            )
            .is_err()
        );
    }
}
