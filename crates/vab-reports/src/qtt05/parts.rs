use super::*;

pub(super) struct Builder<'a> {
    pub(super) given: &'a Manual,
    pub(super) all_editable: bool,
    pub(super) rows: Vec<Row>,
    pub(super) off_formula: Vec<(String, i64, i64)>,
}

impl Builder<'_> {
    pub(super) fn push(&mut self, stt: &str, label: &str, formula: &str, cell: Cell) {
        self.rows.push(Row {
            stt: stt.to_owned(),
            label: label.to_owned(),
            kind: "line",
            formula: formula.to_owned(),
            cell: Some(cell),
        });
    }

    fn cell(&self, code: &str, amount: i64, unit: &'static str, source: &'static str) -> Cell {
        let given = self.given.get(code).copied();
        let mut cell = cell_of(
            code,
            given.unwrap_or(amount),
            unit,
            if given.is_some() {
                "nhập tay"
            } else {
                source
            },
        );
        cell.editable = self.all_editable;
        cell.overridden = given.is_some();
        cell
    }

    pub(super) fn calc(
        &mut self,
        stt: &str,
        label: &str,
        formula: &str,
        code: &str,
        amount: i64,
        unit: &'static str,
    ) {
        let source = if formula.is_empty() {
            "bảng lương"
        } else {
            "công thức"
        };
        let cell = self.cell(code, amount, unit, source);
        if !formula.is_empty() && cell.amount != amount {
            self.off_formula
                .push((code.to_owned(), cell.amount, amount));
        }
        self.push(stt, label, formula, cell);
    }

    pub(super) fn manual(&mut self, stt: &str, label: &str, code: &str, unit: &'static str) -> i64 {
        let mut cell = self.cell(code, 0, unit, "chưa có");
        cell.editable = true;
        let amount = cell.amount;
        self.push(stt, label, "", cell);
        amount
    }

    pub(super) fn unsupported(&mut self, stt: &str, label: &str, code: &str, unit: &'static str) {
        let cell = self.cell(code, 0, unit, "chưa hỗ trợ");
        self.push(stt, label, "", cell);
    }
}

#[derive(Default)]
pub(super) struct Facts {
    pub(super) staff: i64,
    pub(super) contract: i64,
    pub(super) wh_res: i64,
    pub(super) wh_non: i64,
    pub(super) dependents: i64,
    pub(super) income_res: i64,
    pub(super) income_non: i64,
    pub(super) subj_res: i64,
    pub(super) subj_non: i64,
    pub(super) tax_res: i64,
    pub(super) tax_non: i64,
    pub(super) auth_people: i64,
    pub(super) auth_withheld: i64,
    pub(super) auth_due: i64,
    pub(super) auth_small: i64,
}

impl Facts {
    pub(super) fn of(rows1: &[Row1], rows2: &[Row2]) -> Facts {
        let mut f = Facts::default();
        let mut staff: BTreeSet<String> = BTreeSet::new();
        let who = |id: i64, key: &str| {
            if id > 0 {
                id.to_string()
            } else {
                key.to_owned()
            }
        };
        for r in rows1 {
            staff.insert(who(r.employee_id, &r.key));
            f.contract += 1;
            f.dependents += i64::from(r.dependents);
            f.income_res += r.income;
            f.tax_res += r.withheld;
            if r.withheld > 0 {
                f.wh_res += 1;
                f.subj_res += r.income;
            }
            if r.settles() {
                f.auth_people += 1;
                f.auth_withheld += r.withheld;
                f.auth_due += r.tax_due;
                if r.small_exempt {
                    f.auth_small += r.payable;
                }
            }
        }
        for r in rows2 {
            staff.insert(who(r.employee_id, &r.key));
            let (income, tax, people, subject) = if r.nonresident {
                (
                    &mut f.income_non,
                    &mut f.tax_non,
                    &mut f.wh_non,
                    &mut f.subj_non,
                )
            } else {
                (
                    &mut f.income_res,
                    &mut f.tax_res,
                    &mut f.wh_res,
                    &mut f.subj_res,
                )
            };
            *income += r.income;
            *tax += r.withheld;
            if r.withheld > 0 {
                *people += 1;
                *subject += r.income;
            }
        }
        f.staff = i64::try_from(staff.len()).unwrap_or(0);
        f
    }

    pub(super) fn apply(&mut self, version: Version, given: &Manual) {
        let codes = match version {
            Version::Tt89 => [
                "15", "16", "18", "19", "21", "23", "24", "31", "32", "34", "35", "37", "38", "40",
                "41",
            ],
            Version::Tt80 => [
                "16", "17", "19", "20", "22", "24", "25", "29", "30", "32", "33", "35", "36", "38",
                "39",
            ],
        };
        let slots = [
            &mut self.staff,
            &mut self.contract,
            &mut self.wh_res,
            &mut self.wh_non,
            &mut self.dependents,
            &mut self.income_res,
            &mut self.income_non,
            &mut self.subj_res,
            &mut self.subj_non,
            &mut self.tax_res,
            &mut self.tax_non,
            &mut self.auth_people,
            &mut self.auth_withheld,
            &mut self.auth_due,
            &mut self.auth_small,
        ];
        for (code, slot) in codes.into_iter().zip(slots) {
            if let Some(v) = given.get(code) {
                *slot = *v;
            }
        }
    }
}

pub(super) fn number<'a>(stts: impl Iterator<Item = &'a mut u32>) {
    for (i, stt) in stts.enumerate() {
        *stt = u32::try_from(i + 1).unwrap_or(u32::MAX);
    }
}

pub(super) fn row2_of(s: &QttSum, nonresident: bool) -> Row2 {
    Row2 {
        key: format!("{}:{}", s.employee_id, s.pit_mode),
        employee_id: s.employee_id,
        code: s.code.clone(),
        name: s.name.clone(),
        tax_code: s.tax_code.clone(),
        id_number: s.id_number.clone(),
        nonresident,
        months: s.months,
        income: s.income,
        withheld: s.withheld,
        ..Row2::default()
    }
}

pub(super) fn count_dependents(rows1: &mut [Row1], rows3: &[Row3], keep: impl Fn(&str) -> bool) {
    for r in rows1.iter_mut().filter(|r| !keep(&r.key)) {
        let n = rows3
            .iter()
            .filter(|d| {
                if d.employee_code.is_empty() {
                    !r.tax_code.is_empty() && d.employee_tax_code == r.tax_code
                } else {
                    d.employee_code == r.code
                }
            })
            .count();
        r.dependents = u32::try_from(n).unwrap_or(u32::MAX);
    }
}

pub(super) fn deduction_warnings(inp: &QttInputs) -> Vec<String> {
    let (mut double, mut elsewhere, mut mismatch) = (vec![], vec![], vec![]);
    for p in &inp.people {
        let Some(code) = inp
            .sums
            .iter()
            .find(|s| s.employee_id == p.employee_id)
            .map(|s| s.code.as_str())
        else {
            continue;
        };
        let here = p.confirmed_months.unwrap_or(p.own_months);
        if here + p.months_elsewhere > 12 {
            double.push(format!(
                "{code} ({here} tháng tại đơn vị, {} tháng ở nơi khác)",
                p.months_elsewhere
            ));
        }
        if p.income_elsewhere > 0 || p.tax_elsewhere > 0 {
            elsewhere.push(code.to_owned());
        }
        let listed: usize = inp
            .dependents
            .iter()
            .filter(|d| d.employee_id == p.employee_id)
            .map(|d| {
                p.months
                    .iter()
                    .filter(|m| d.from_month <= **m && d.to_month.as_ref().is_none_or(|t| *m <= t))
                    .count()
            })
            .sum();
        if u32::try_from(listed).ok() != Some(p.dependent_months) {
            mismatch.push(format!(
                "{code} (bảng lương {} tháng, danh sách {listed} tháng)",
                p.dependent_months
            ));
        }
    }
    let mut out = Vec::new();
    for (list, what) in [
        (
            double,
            "Giảm trừ bản thân tại đơn vị cộng ở nơi khác vượt 12 tháng, có thể trừ trùng",
        ),
        (
            elsewhere,
            "Có thu nhập hoặc thuế ở nơi khác, VAB không cộng vào tờ khai",
        ),
        (
            mismatch,
            "Số tháng giảm trừ người phụ thuộc trên bảng lương đã ghi sổ khác danh sách người phụ thuộc (phụ lục 05-3)",
        ),
    ] {
        if !list.is_empty() {
            out.push(format!("{what}: {}.", list.join("; ")));
        }
    }
    out
}
