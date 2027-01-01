use super::*;
use crate::qtt05::EditOp;

pub(super) const SHEET_LOSSES: &str = "03-2A";

pub(super) struct Values<'a> {
    manual: &'a Manual,
    all: bool,
    seen: BTreeSet<&'static str>,
    off_formula: Vec<(&'static str, i64, i64)>,
}

impl<'a> Values<'a> {
    pub(super) fn new(manual: &'a Manual, all: bool) -> Self {
        Values {
            manual,
            all,
            seen: BTreeSet::new(),
            off_formula: Vec::new(),
        }
    }

    pub(super) fn source(&mut self, code: &'static str, auto: i64) -> i64 {
        if !self.all {
            return auto;
        }
        self.seen.insert(code);
        self.manual.get(code).copied().unwrap_or(auto)
    }

    pub(super) fn formula(&mut self, code: &'static str, auto: i64) -> i64 {
        let used = self.source(code, auto);
        if used != auto {
            self.off_formula.push((code, used, auto));
        }
        used
    }

    pub(super) fn seen(&self, code: &str) -> bool {
        self.seen.contains(code)
    }

    pub(super) fn off_formula_warning(&self) -> Option<String> {
        let list: Vec<String> = self
            .off_formula
            .iter()
            .map(|(code, given, right)| {
                format!(
                    "[{code}] đang là {}, theo công thức là {}",
                    money(*given),
                    money(*right)
                )
            })
            .collect();
        (!list.is_empty()).then(|| {
            format!(
                "Chỉ tiêu người lập sửa khác kết quả công thức: {}.",
                list.join("; ")
            )
        })
    }
}

pub(super) fn apply_losses(
    base: &[LossRow],
    edits: &[Edit],
) -> Result<(Vec<LossRow>, Vec<LossRow>), AppError> {
    let mine = || edits.iter().filter(|e| e.sheet == SHEET_LOSSES);
    let bad =
        |what: &str| AppError::bad_request("invalid_input", format!("Phụ lục 03-2A: {what}."));
    let mut rows = base.to_vec();
    for e in mine().filter(|e| e.op == EditOp::Add) {
        let year: i32 = e
            .row_key
            .parse()
            .map_err(|_| bad("năm phát sinh lỗ không hợp lệ"))?;
        if !rows.iter().any(|r| r.year == year) {
            rows.push(LossRow {
                year,
                amount: 0,
                used_before: 0,
                used_now: 0,
                remaining: 0,
                last_year: year + rules::LOSS_YEARS,
            });
        }
    }
    let mut kept_remaining: BTreeMap<i32, i64> = BTreeMap::new();
    for e in mine().filter(|e| e.op != EditOp::Remove && !e.code.is_empty()) {
        let v: i64 = e
            .value
            .trim()
            .parse()
            .map_err(|_| bad("số tiền không hợp lệ"))?;
        let Some(r) = rows.iter_mut().find(|r| r.year.to_string() == e.row_key) else {
            continue;
        };
        match e.code.as_str() {
            "amount" => r.amount = v,
            "used_before" => r.used_before = v,
            "used_now" => r.used_now = v,
            "remaining" => {
                kept_remaining.insert(r.year, v);
            }
            "last_year" => r.last_year = i32::try_from(v).map_err(|_| bad("năm không hợp lệ"))?,
            _ => return Err(bad("không có cột này")),
        }
    }
    for r in &mut rows {
        r.remaining = kept_remaining
            .get(&r.year)
            .copied()
            .unwrap_or(r.amount - r.used_before - r.used_now);
    }
    let mut removed = Vec::new();
    for e in mine().filter(|e| e.op == EditOp::Remove) {
        if let Some(i) = rows.iter().position(|r| r.year.to_string() == e.row_key) {
            removed.push(rows.remove(i));
        }
    }
    rows.sort_by_key(|r| r.year);
    Ok((rows, removed))
}
