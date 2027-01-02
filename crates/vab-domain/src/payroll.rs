use crate::amortization::Month;
use serde::{Deserialize, Serialize};
use time::Date;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Bracket {
    pub up_to: Option<i64>,
    pub rate_bp: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EmployeeRates {
    pub bhxh_bp: i64,
    pub bhyt_bp: i64,
    pub bhtn_bp: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EmployerRates {
    pub bhxh_bp: i64,
    pub tnld_bp: i64,
    pub bhyt_bp: i64,
    pub bhtn_bp: i64,
    pub kpcd_bp: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Params {
    pub source: String,
    pub personal_deduction: i64,
    pub dependent_deduction: i64,
    pub brackets: Vec<Bracket>,
    pub flat_rate_bp: i64,
    pub flat_threshold: i64,
    pub nonresident_rate_bp: i64,
    pub base_salary: i64,
    pub cap_multiple: i64,
    pub min_wage: [i64; 4],
    pub employee: EmployeeRates,
    pub employer: EmployerRates,
    pub union_due_bp: i64,
    pub union_due_cap_bp: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParamSet {
    pub effective_from: Date,
    pub params: Params,
}

impl Params {
    pub fn validate(&self) -> Result<(), String> {
        if self.brackets.is_empty() {
            return Err("Biểu thuế phải có ít nhất một bậc.".into());
        }
        let mut prev = 0_i64;
        for (i, b) in self.brackets.iter().enumerate() {
            if !(0..=10_000).contains(&b.rate_bp) {
                return Err("Thuế suất phải từ 0% đến 100%.".into());
            }
            match (b.up_to, i + 1 == self.brackets.len()) {
                (None, true) => {}
                (Some(u), false) if u > prev => prev = u,
                (None, false) => return Err("Chỉ bậc cuối cùng được để trống giới hạn.".into()),
                (Some(_), true) => return Err("Bậc cuối cùng phải không có giới hạn trên.".into()),
                (Some(_), false) => return Err("Giới hạn các bậc phải tăng dần.".into()),
            }
        }
        let rates = [
            self.flat_rate_bp,
            self.nonresident_rate_bp,
            self.employee.bhxh_bp,
            self.employee.bhyt_bp,
            self.employee.bhtn_bp,
            self.employer.bhxh_bp,
            self.employer.tnld_bp,
            self.employer.bhyt_bp,
            self.employer.bhtn_bp,
            self.employer.kpcd_bp,
            self.union_due_bp,
            self.union_due_cap_bp,
        ];
        if rates.iter().any(|r| !(0..=10_000).contains(r)) {
            return Err("Mọi tỷ lệ phải nằm trong khoảng từ 0% đến 100%.".into());
        }
        let amounts = [
            self.personal_deduction,
            self.dependent_deduction,
            self.flat_threshold,
            self.base_salary,
            self.cap_multiple,
        ];
        if amounts.iter().any(|a| *a < 0) || self.base_salary == 0 || self.cap_multiple == 0 {
            return Err(
                "Lương cơ sở, hệ số trần phải lớn hơn 0 và các mức giảm trừ không âm.".into(),
            );
        }
        if self.min_wage.iter().any(|w| *w <= 0) {
            return Err("Lương tối thiểu vùng phải lớn hơn 0.".into());
        }
        Ok(())
    }

    pub fn cap_social(&self) -> i64 {
        self.base_salary * self.cap_multiple
    }

    pub fn cap_unemployment(&self, region: u8) -> i64 {
        self.min_wage_of(region) * self.cap_multiple
    }

    pub fn min_wage_of(&self, region: u8) -> i64 {
        self.min_wage[usize::from(region.clamp(1, 4)) - 1]
    }
}

fn set(
    y: i32,
    m: time::Month,
    d: u8,
    seven: bool,
    base_salary: i64,
    min_wage: [i64; 4],
    source: &str,
) -> ParamSet {
    let b = |up_to: Option<i64>, rate_bp: i64| Bracket { up_to, rate_bp };
    let brackets = if seven {
        vec![
            b(Some(5_000_000), 500),
            b(Some(10_000_000), 1000),
            b(Some(18_000_000), 1500),
            b(Some(32_000_000), 2000),
            b(Some(52_000_000), 2500),
            b(Some(80_000_000), 3000),
            b(None, 3500),
        ]
    } else {
        vec![
            b(Some(10_000_000), 500),
            b(Some(30_000_000), 1000),
            b(Some(60_000_000), 2000),
            b(Some(100_000_000), 3000),
            b(None, 3500),
        ]
    };
    ParamSet {
        effective_from: Date::from_calendar_date(y, m, d).expect("a valid date"),
        params: Params {
            source: source.to_owned(),
            personal_deduction: if seven { 11_000_000 } else { 15_500_000 },
            dependent_deduction: if seven { 4_400_000 } else { 6_200_000 },
            brackets,
            flat_rate_bp: 1000,
            flat_threshold: 2_000_000,
            nonresident_rate_bp: 2000,
            base_salary,
            cap_multiple: 20,
            min_wage,
            employee: EmployeeRates {
                bhxh_bp: 800,
                bhyt_bp: 150,
                bhtn_bp: 100,
            },
            employer: EmployerRates {
                bhxh_bp: 1700,
                tnld_bp: 50,
                bhyt_bp: 300,
                bhtn_bp: 100,
                kpcd_bp: 200,
            },
            union_due_bp: 100,
            union_due_cap_bp: 1000,
        },
    }
}

pub fn built_in() -> Vec<ParamSet> {
    use time::Month::{January, July};
    vec![
        set(
            2024,
            July,
            1,
            true,
            2_340_000,
            [4_960_000, 4_410_000, 3_860_000, 3_450_000],
            "Luật BHXH 2024, Luật BHYT, Luật Việc làm; NĐ 73/2024 (lương cơ sở 2.340.000); NĐ 74/2024 (lương tối thiểu vùng); Luật TNCN 2007 (7 bậc), NQ 954/2020 (giảm trừ 11 và 4,4 triệu).",
        ),
        set(
            2026,
            January,
            1,
            false,
            2_340_000,
            [5_310_000, 4_730_000, 4_140_000, 3_700_000],
            "Luật TNCN 109/2025/QH15 (biểu 5 bậc, giảm trừ 15,5 và 6,2 triệu từ kỳ tính thuế 2026); NĐ 293/2025 (lương tối thiểu vùng).",
        ),
        set(
            2026,
            July,
            1,
            false,
            2_530_000,
            [5_310_000, 4_730_000, 4_140_000, 3_700_000],
            "Như từ 1/1/2026; lương cơ sở 2.530.000 từ 1/7/2026 (trần đóng BHXH, BHYT 50.600.000).",
        ),
        set(
            2027,
            January,
            1,
            false,
            2_530_000,
            [5_700_000, 5_080_000, 4_450_000, 4_040_000],
            "Như từ 1/7/2026; lương tối thiểu vùng theo NĐ 399/2026 (từ 1/1/2027). Cần kiểm tra văn bản chính thức.",
        ),
    ]
}

pub fn params_for(sets: &[ParamSet], month: Month) -> Option<&ParamSet> {
    sets.iter()
        .filter(|s| s.effective_from <= month.first_day())
        .max_by_key(|s| s.effective_from)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PitMode {
    Progressive,
    Flat,
    NonResident,
}

impl PitMode {
    pub fn parse(s: &str) -> Option<PitMode> {
        match s {
            "progressive" => Some(PitMode::Progressive),
            "flat" => Some(PitMode::Flat),
            "nonresident" => Some(PitMode::NonResident),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PitMode::Progressive => "progressive",
            PitMode::Flat => "flat",
            PitMode::NonResident => "nonresident",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Person {
    pub insured: bool,
    pub unemployment: bool,
    pub union_member: bool,
    pub pit_mode: PitMode,
    pub insurance_salary: i64,
    pub dependents: u32,
    pub deducted_elsewhere: bool,
    pub fixed_insurance: Option<Insurance>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pay {
    pub salary: i64,
    pub taxable_other: i64,
    pub exempt_other: i64,
    pub advance: i64,
    pub other_deduction: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Calc {
    pub gross: i64,
    pub base_social: i64,
    pub base_unemployment: i64,
    pub emp_bhxh: i64,
    pub emp_bhyt: i64,
    pub emp_bhtn: i64,
    pub union_due: i64,
    pub pit_income: i64,
    pub deduction: i64,
    pub taxable: i64,
    pub pit: i64,
    pub advance: i64,
    pub other_deduction: i64,
    pub net: i64,
    pub er_bhxh: i64,
    pub er_tnld: i64,
    pub er_bhyt: i64,
    pub er_bhtn: i64,
    pub er_kpcd: i64,
    pub warnings: Vec<String>,
}

pub fn share(base: i64, rate_bp: i64) -> i64 {
    (base * rate_bp + 5_000).div_euclid(10_000)
}

pub fn progressive(taxable: i64, brackets: &[Bracket]) -> i64 {
    let mut acc = 0_i64;
    let mut prev = 0_i64;
    for b in brackets {
        let upper = b.up_to.unwrap_or(i64::MAX);
        let part = taxable.min(upper) - prev;
        if part <= 0 {
            break;
        }
        acc += part * b.rate_bp;
        prev = upper;
    }
    share(acc, 1)
}

pub fn progressive_year(taxable: i64, brackets: &[Bracket]) -> i64 {
    let scaled: Vec<Bracket> = brackets
        .iter()
        .map(|b| Bracket {
            up_to: b.up_to.map(|u| u * 12),
            rate_bp: b.rate_bp,
        })
        .collect();
    progressive(taxable, &scaled)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct YearDeduction {
    pub months: u32,
    pub amount: i64,
    pub confirmed: bool,
}

pub fn year_deduction(
    taken: i64,
    own_taken: i64,
    own_months: u32,
    monthly: i64,
    confirmed: Option<u32>,
) -> YearDeduction {
    match confirmed {
        Some(months) => YearDeduction {
            months,
            amount: taken - own_taken + i64::from(months) * monthly,
            confirmed: true,
        },
        None => YearDeduction {
            months: own_months,
            amount: taken,
            confirmed: false,
        },
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Insurance {
    pub base_social: i64,
    pub base_unemployment: i64,
    pub emp_bhxh: i64,
    pub emp_bhyt: i64,
    pub emp_bhtn: i64,
    pub er_bhxh: i64,
    pub er_tnld: i64,
    pub er_bhyt: i64,
    pub er_bhtn: i64,
    pub er_kpcd: i64,
    pub union_due: i64,
}

pub fn insurance(
    p: &Params,
    region: u8,
    salary: i64,
    unemployment: bool,
    union_member: bool,
) -> Insurance {
    let base = salary.min(p.cap_social());
    let mut i = Insurance {
        base_social: base,
        emp_bhxh: share(base, p.employee.bhxh_bp),
        emp_bhyt: share(base, p.employee.bhyt_bp),
        er_bhxh: share(base, p.employer.bhxh_bp),
        er_tnld: share(base, p.employer.tnld_bp),
        er_bhyt: share(base, p.employer.bhyt_bp),
        er_kpcd: share(base, p.employer.kpcd_bp),
        ..Insurance::default()
    };
    if unemployment {
        i.base_unemployment = salary.min(p.cap_unemployment(region));
        i.emp_bhtn = share(i.base_unemployment, p.employee.bhtn_bp);
        i.er_bhtn = share(i.base_unemployment, p.employer.bhtn_bp);
    }
    if union_member {
        let cap = share(p.base_salary, p.union_due_cap_bp);
        i.union_due = share(salary, p.union_due_bp).min(cap);
    }
    i
}

pub fn personal_tax_code<'a>(tax_code: &'a str, id_number: &'a str) -> &'a str {
    let (tax, id) = (tax_code.trim(), id_number.trim());
    if tax.is_empty() && id.len() == 12 && id.bytes().all(|b| b.is_ascii_digit()) {
        id
    } else {
        tax
    }
}

pub fn calc(p: &Params, region: u8, who: &Person, pay: &Pay) -> Result<Calc, String> {
    if pay.salary < 0 || pay.taxable_other < 0 || pay.exempt_other < 0 {
        return Err("Các khoản thu nhập không được âm.".into());
    }
    if pay.advance < 0 {
        return Err("Số tạm ứng trừ vào lương không được âm.".into());
    }
    if pay.other_deduction < 0 {
        return Err("Số khấu trừ khác không được âm.".into());
    }
    if who.fixed_insurance.is_none() && who.insured && who.insurance_salary <= 0 {
        return Err("Người lao động đóng bảo hiểm phải có mức lương đóng bảo hiểm.".into());
    }
    let mut c = Calc {
        gross: pay.salary + pay.taxable_other + pay.exempt_other,
        ..Calc::default()
    };
    let ins = match who.fixed_insurance {
        Some(entered) => entered,
        None if who.insured => {
            if who.insurance_salary < p.min_wage_of(region) {
                c.warnings.push("below_min_wage".into());
            }
            insurance(
                p,
                region,
                who.insurance_salary,
                who.unemployment,
                who.union_member,
            )
        }
        None => Insurance::default(),
    };
    c.base_social = ins.base_social;
    c.base_unemployment = ins.base_unemployment;
    c.emp_bhxh = ins.emp_bhxh;
    c.emp_bhyt = ins.emp_bhyt;
    c.emp_bhtn = ins.emp_bhtn;
    c.er_bhxh = ins.er_bhxh;
    c.er_tnld = ins.er_tnld;
    c.er_bhyt = ins.er_bhyt;
    c.er_bhtn = ins.er_bhtn;
    c.er_kpcd = ins.er_kpcd;
    c.union_due = ins.union_due;
    let taxable_income = pay.salary + pay.taxable_other;
    match who.pit_mode {
        PitMode::Progressive => {
            c.pit_income = taxable_income - c.emp_bhxh - c.emp_bhyt - c.emp_bhtn;
            let own = if who.deducted_elsewhere {
                0
            } else {
                p.personal_deduction
            };
            c.deduction = own + i64::from(who.dependents) * p.dependent_deduction;
            c.taxable = (c.pit_income - c.deduction).max(0);
            c.pit = progressive(c.taxable, &p.brackets);
        }
        PitMode::Flat => {
            c.pit_income = taxable_income;
            c.taxable = taxable_income;
            c.pit = if taxable_income >= p.flat_threshold {
                share(taxable_income, p.flat_rate_bp)
            } else {
                0
            };
        }
        PitMode::NonResident => {
            c.pit_income = taxable_income;
            c.taxable = taxable_income;
            c.pit = share(taxable_income, p.nonresident_rate_bp);
        }
    }
    c.advance = pay.advance;
    c.other_deduction = pay.other_deduction;
    c.net = c.gross
        - c.emp_bhxh
        - c.emp_bhyt
        - c.emp_bhtn
        - c.union_due
        - c.pit
        - c.advance
        - c.other_deduction;
    if c.net < 0 {
        c.warnings.push("net_negative".into());
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current() -> Params {
        let sets = built_in();
        params_for(&sets, Month::new(2026, 11).unwrap())
            .unwrap()
            .params
            .clone()
    }

    #[test]
    fn the_year_takes_the_confirmed_months_and_never_assumes_twelve() {
        let own = 7 * 15_500_000;
        let taken = own + 7 * 6_200_000;
        let open = year_deduction(taken, own, 7, 15_500_000, None);
        assert_eq!(
            (open.months, open.amount, open.confirmed),
            (7, taken, false)
        );
        let twelve = year_deduction(taken, own, 7, 15_500_000, Some(12));
        assert_eq!(
            (twelve.months, twelve.amount, twelve.confirmed),
            (12, 12 * 15_500_000 + 7 * 6_200_000, true)
        );
        assert_eq!(
            year_deduction(taken, own, 7, 15_500_000, Some(0)).amount,
            7 * 6_200_000
        );
    }

    #[test]
    fn a_deduction_registered_elsewhere_is_not_taken_here() {
        let p = &built_in()[1].params;
        let mut who = person(30_000_000);
        who.dependents = 1;
        let pay = Pay {
            salary: 30_000_000,
            ..Pay::default()
        };
        let here = calc(p, 1, &who, &pay).unwrap();
        who.deducted_elsewhere = true;
        let there = calc(p, 1, &who, &pay).unwrap();
        assert_eq!(here.deduction - there.deduction, p.personal_deduction);
        assert_eq!(there.deduction, p.dependent_deduction);
        assert!(there.pit > here.pit);
    }

    fn person(salary: i64) -> Person {
        Person {
            insured: true,
            unemployment: true,
            union_member: false,
            pit_mode: PitMode::Progressive,
            insurance_salary: salary,
            dependents: 0,
            deducted_elsewhere: false,
            fixed_insurance: None,
        }
    }

    fn pay(salary: i64) -> Pay {
        Pay {
            salary,
            ..Pay::default()
        }
    }

    #[test]
    fn built_in_sets_are_valid_and_dated() {
        let sets = built_in();
        assert!(sets.iter().all(|s| s.params.validate().is_ok()));
        assert!(
            sets.windows(2)
                .all(|w| w[0].effective_from < w[1].effective_from)
        );
        let m = |y, mo| Month::new(y, mo).unwrap();
        assert!(params_for(&sets, m(2024, 6)).is_none());
        assert_eq!(
            params_for(&sets, m(2025, 12))
                .unwrap()
                .params
                .brackets
                .len(),
            7
        );
        assert_eq!(
            params_for(&sets, m(2026, 1)).unwrap().params.brackets.len(),
            5
        );
        assert_eq!(
            params_for(&sets, m(2026, 6)).unwrap().params.base_salary,
            2_340_000
        );
        assert_eq!(
            params_for(&sets, m(2026, 7)).unwrap().params.base_salary,
            2_530_000
        );
        assert_eq!(
            params_for(&sets, m(2027, 1)).unwrap().params.min_wage_of(2),
            5_080_000
        );
    }

    #[test]
    fn salary_of_30_million_without_dependents() {
        let c = calc(&current(), 2, &person(30_000_000), &pay(30_000_000)).unwrap();
        assert_eq!(
            (c.emp_bhxh, c.emp_bhyt, c.emp_bhtn),
            (2_400_000, 450_000, 300_000)
        );
        assert_eq!(c.pit_income, 26_850_000);
        assert_eq!(c.deduction, 15_500_000);
        assert_eq!(c.taxable, 11_350_000);
        assert_eq!(c.pit, 635_000);
        assert_eq!(c.net, 26_215_000);
        assert_eq!(
            (c.er_bhxh, c.er_tnld, c.er_bhyt, c.er_bhtn, c.er_kpcd),
            (5_100_000, 150_000, 900_000, 300_000, 600_000)
        );
        assert!(c.warnings.is_empty());
    }

    #[test]
    fn caps_apply_to_the_insurance_bases_separately() {
        let c = calc(&current(), 2, &person(60_000_000), &pay(60_000_000)).unwrap();
        assert_eq!(c.base_social, 50_600_000);
        assert_eq!(c.base_unemployment, 60_000_000);
        assert_eq!(c.emp_bhxh, 4_048_000);
        assert_eq!(c.emp_bhyt, 759_000);
        assert_eq!(c.emp_bhtn, 600_000);
        let c = calc(&current(), 2, &person(120_000_000), &pay(120_000_000)).unwrap();
        assert_eq!(c.base_unemployment, 94_600_000);
    }

    #[test]
    fn dependents_reduce_the_taxable_income_and_never_below_zero() {
        let mut who = person(30_000_000);
        who.dependents = 1;
        let c = calc(&current(), 2, &who, &pay(30_000_000)).unwrap();
        assert_eq!(c.deduction, 21_700_000);
        assert_eq!(c.taxable, 5_150_000);
        assert_eq!(c.pit, 257_500);
        who.dependents = 2;
        let c = calc(&current(), 2, &who, &pay(30_000_000)).unwrap();
        assert_eq!((c.taxable, c.pit), (0, 0));
    }

    #[test]
    fn progressive_scales_match_the_quick_formulas() {
        let p5 = current();
        assert_eq!(progressive(120_000_000, &p5.brackets), 27_500_000);
        assert_eq!(progressive(10_000_000, &p5.brackets), 500_000);
        assert_eq!(progressive(0, &p5.brackets), 0);
        let sets = built_in();
        let old = &sets[0].params;
        assert_eq!(progressive(35_000_000, &old.brackets), 5_500_000);
    }

    #[test]
    fn an_advance_lowers_the_net_pay_but_not_the_tax() {
        let who = person(30_000_000);
        let base = calc(&current(), 2, &who, &pay(30_000_000)).unwrap();
        let mut taken = pay(30_000_000);
        taken.advance = 5_000_000;
        let c = calc(&current(), 2, &who, &taken).unwrap();
        assert_eq!(c.advance, 5_000_000);
        assert_eq!(c.net, base.net - 5_000_000);
        assert_eq!(
            (c.pit, c.emp_bhxh, c.gross),
            (base.pit, base.emp_bhxh, base.gross)
        );
        assert!(c.warnings.iter().all(|w| w != "net_negative"));
        taken.advance = base.net + 1;
        assert!(
            calc(&current(), 2, &who, &taken)
                .unwrap()
                .warnings
                .contains(&"net_negative".to_owned())
        );
        taken.advance = -1;
        assert!(calc(&current(), 2, &who, &taken).is_err());
    }

    #[test]
    fn other_deductions_lower_the_net_pay_but_not_the_tax() {
        let who = person(30_000_000);
        let base = calc(&current(), 2, &who, &pay(30_000_000)).unwrap();
        let mut taken = pay(30_000_000);
        taken.advance = 1_000_000;
        taken.other_deduction = 2_500_000;
        let c = calc(&current(), 2, &who, &taken).unwrap();
        assert_eq!(c.net, 22_715_000);
        assert_eq!(c.other_deduction, 2_500_000);
        assert_eq!(
            (c.pit, c.emp_bhxh, c.gross),
            (base.pit, base.emp_bhxh, base.gross)
        );
        assert_eq!(base.net, 26_215_000);
        taken.other_deduction = base.net - taken.advance + 1;
        assert!(
            calc(&current(), 2, &who, &taken)
                .unwrap()
                .warnings
                .contains(&"net_negative".to_owned())
        );
        taken.other_deduction = -1;
        assert!(calc(&current(), 2, &who, &taken).is_err());
    }

    #[test]
    fn exempt_income_is_paid_but_not_taxed() {
        let p = Pay {
            salary: 20_000_000,
            taxable_other: 2_000_000,
            exempt_other: 730_000,
            advance: 0,
            other_deduction: 0,
        };
        let mut who = person(20_000_000);
        who.unemployment = false;
        let c = calc(&current(), 2, &who, &p).unwrap();
        assert_eq!(c.gross, 22_730_000);
        assert_eq!(c.emp_bhtn, 0);
        assert_eq!(c.pit_income, 20_100_000);
        assert_eq!(c.pit, 230_000);
        assert_eq!(c.net, 20_600_000);
    }

    #[test]
    fn union_dues_are_one_percent_up_to_a_tenth_of_the_base_salary() {
        let mut who = person(10_000_000);
        who.union_member = true;
        assert_eq!(
            calc(&current(), 2, &who, &pay(10_000_000))
                .unwrap()
                .union_due,
            100_000
        );
        let mut who = person(30_000_000);
        who.union_member = true;
        let c = calc(&current(), 2, &who, &pay(30_000_000)).unwrap();
        assert_eq!(c.union_due, 253_000);
        assert_eq!(c.net, 26_215_000 - 253_000);
    }

    #[test]
    fn uninsured_employee_pays_no_insurance_and_no_union_fee() {
        let mut who = person(0);
        who.insured = false;
        who.unemployment = false;
        who.union_member = true;
        let c = calc(&current(), 2, &who, &pay(8_000_000)).unwrap();
        assert_eq!(
            c.emp_bhxh + c.emp_bhyt + c.union_due + c.er_bhxh + c.er_kpcd,
            0
        );
        assert_eq!((c.pit, c.net), (0, 8_000_000));
    }

    #[test]
    fn flat_and_non_resident_modes() {
        let mut who = person(0);
        who.insured = false;
        who.unemployment = false;
        who.pit_mode = PitMode::Flat;
        let c = calc(&current(), 2, &who, &pay(5_000_000)).unwrap();
        assert_eq!((c.pit, c.net), (500_000, 4_500_000));
        let c = calc(&current(), 2, &who, &pay(1_999_999)).unwrap();
        assert_eq!(c.pit, 0);
        who.pit_mode = PitMode::NonResident;
        let c = calc(&current(), 2, &who, &pay(50_000_000)).unwrap();
        assert_eq!((c.pit, c.net), (10_000_000, 40_000_000));
    }

    #[test]
    fn rounding_is_half_up_per_item() {
        assert_eq!(share(1_234_567, 150), 18_519);
        assert_eq!(share(1_000, 150), 15);
        assert_eq!(share(0, 150), 0);
    }

    #[test]
    fn low_insured_salary_and_negative_net_are_flagged() {
        let c = calc(&current(), 2, &person(4_000_000), &pay(4_000_000)).unwrap();
        assert!(c.warnings.contains(&"below_min_wage".to_owned()));
        let mut who = person(4_730_000);
        who.union_member = true;
        let c = calc(&current(), 2, &who, &pay(100_000)).unwrap();
        assert!(c.net < 0);
        assert!(c.warnings.contains(&"net_negative".to_owned()));
    }

    #[test]
    fn invalid_inputs_are_refused() {
        let p = current();
        assert!(calc(&p, 2, &person(0), &pay(1_000_000)).is_err());
        assert!(calc(&p, 2, &person(1_000_000), &pay(-1)).is_err());
        let mut bad = p.clone();
        bad.brackets[1].up_to = Some(5_000_000);
        assert!(bad.validate().is_err());
        let mut bad = p.clone();
        bad.brackets.last_mut().unwrap().up_to = Some(1);
        assert!(bad.validate().is_err());
        let mut bad = p;
        bad.employee.bhxh_bp = 10_001;
        assert!(bad.validate().is_err());
    }

    #[test]
    fn the_annual_scale_is_the_monthly_scale_times_twelve() {
        let b = [
            Bracket {
                up_to: Some(5_000_000),
                rate_bp: 500,
            },
            Bracket {
                up_to: Some(10_000_000),
                rate_bp: 1000,
            },
            Bracket {
                up_to: None,
                rate_bp: 2000,
            },
        ];
        assert_eq!(progressive_year(100_000_000, &b), 7_000_000);
        assert_eq!(progressive_year(150_000_000, &b), 15_000_000);
        assert_eq!(progressive_year(0, &b), 0);
    }

    #[test]
    fn entered_insurance_is_used_as_is() {
        let p = &current();
        let mut who = person(30_000_000);
        who.insured = false;
        who.insurance_salary = 0;
        who.fixed_insurance = Some(Insurance {
            emp_bhxh: 500_001,
            er_bhxh: 7,
            ..Insurance::default()
        });
        let c = calc(p, 1, &who, &pay(30_000_000)).unwrap();
        assert_eq!((c.emp_bhxh, c.er_bhxh, c.emp_bhyt), (500_001, 7, 0));
        assert_eq!(c.pit_income, 30_000_000 - 500_001);
        assert!(c.warnings.is_empty());
    }

    #[test]
    fn a_twelve_digit_personal_id_stands_for_the_tax_code() {
        assert_eq!(personal_tax_code("", " 001099012345 "), "001099012345");
        assert_eq!(
            personal_tax_code("8000000001", "001099012345"),
            "8000000001"
        );
        for id in ["", "B1234567", "012345678", "00109901234X"] {
            assert_eq!(personal_tax_code(" ", id), "", "{id}");
        }
    }
}
