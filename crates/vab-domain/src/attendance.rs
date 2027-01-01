use crate::DomainError;
use rust_decimal::{Decimal, RoundingStrategy};

const HOURS_PER_DAY: i64 = 8;
const OT_MONTH_LIMIT: i64 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OtRates {
    pub weekday: i64,
    pub rest_day: i64,
    pub holiday: i64,
    pub night_extra: i64,
}

impl Default for OtRates {
    fn default() -> Self {
        OtRates {
            weekday: 150,
            rest_day: 200,
            holiday: 300,
            night_extra: 30,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attendance {
    pub std_days: Decimal,
    pub worked_days: Decimal,
    pub paid_leave_days: Decimal,
    pub ot_weekday_hours: Decimal,
    pub ot_rest_hours: Decimal,
    pub ot_holiday_hours: Decimal,
    pub night_hours: Decimal,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttendancePay {
    pub salary: i64,
    pub ot_taxable: i64,
    pub ot_exempt: i64,
    pub hourly: i64,
    pub warnings: Vec<String>,
}

fn dong(d: Decimal) -> Result<i64, DomainError> {
    i64::try_from(d.round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero))
        .map_err(|_| DomainError::InvalidInput("Số tiền quá lớn.".into()))
}

fn check(name: &str, v: Decimal, max: i64) -> Result<(), DomainError> {
    if v.is_sign_negative() {
        return Err(DomainError::InvalidInput(format!("{name} không được âm.")));
    }
    if v > Decimal::from(max) {
        return Err(DomainError::InvalidInput(format!(
            "{name} quá lớn (tối đa {max})."
        )));
    }
    Ok(())
}

pub fn attendance_pay(
    base_salary: i64,
    a: &Attendance,
    rates: &OtRates,
) -> Result<AttendancePay, DomainError> {
    if base_salary < 0 {
        return Err(DomainError::InvalidInput(
            "Lương hợp đồng không được âm.".into(),
        ));
    }
    if a.std_days <= Decimal::ZERO {
        return Err(DomainError::InvalidInput(
            "Ngày công chuẩn phải lớn hơn 0.".into(),
        ));
    }
    check("Ngày công chuẩn", a.std_days, 31)?;
    check("Ngày đi làm", a.worked_days, 31)?;
    check("Ngày nghỉ hưởng lương", a.paid_leave_days, 31)?;
    for (name, v) in [
        ("Giờ làm thêm ngày thường", a.ot_weekday_hours),
        ("Giờ làm thêm ngày nghỉ", a.ot_rest_hours),
        ("Giờ làm thêm ngày lễ", a.ot_holiday_hours),
        ("Giờ làm đêm", a.night_hours),
    ] {
        check(name, v, 744)?;
    }
    let mut warnings = Vec::new();
    let mut paid_days = a.worked_days + a.paid_leave_days;
    if paid_days > a.std_days {
        warnings.push("days_over_standard".to_owned());
        paid_days = a.std_days;
    }
    let base = Decimal::from(base_salary);
    let salary = dong(base * paid_days / a.std_days)?;
    let hourly = base / a.std_days / Decimal::from(HOURS_PER_DAY);
    let hundred = Decimal::from(100);

    let mut taxable = 0;
    let mut exempt = 0;
    for (hours, pct) in [
        (a.ot_weekday_hours, rates.weekday),
        (a.ot_rest_hours, rates.rest_day),
        (a.ot_holiday_hours, rates.holiday),
    ] {
        let at_100 = dong(hourly * hours)?;
        let total = dong(hourly * hours * Decimal::from(pct) / hundred)?;
        taxable += at_100;
        exempt += total - at_100;
    }
    exempt += dong(hourly * a.night_hours * Decimal::from(rates.night_extra) / hundred)?;
    let ot_hours = a.ot_weekday_hours + a.ot_rest_hours + a.ot_holiday_hours;
    if ot_hours > Decimal::from(OT_MONTH_LIMIT) {
        warnings.push("overtime_over_40h".to_owned());
    }
    Ok(AttendancePay {
        salary,
        ot_taxable: taxable,
        ot_exempt: exempt,
        hourly: dong(hourly)?,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().unwrap()
    }

    fn full() -> Attendance {
        Attendance {
            std_days: d("26"),
            worked_days: d("26"),
            ..Attendance::default()
        }
    }

    #[test]
    fn a_full_month_pays_the_contract_salary() {
        let p = attendance_pay(10_400_000, &full(), &OtRates::default()).unwrap();
        assert_eq!(p.salary, 10_400_000);
        assert_eq!(p.hourly, 50_000);
        assert_eq!((p.ot_taxable, p.ot_exempt), (0, 0));
        assert!(p.warnings.is_empty());
    }

    #[test]
    fn salary_follows_days_and_paid_leave_counts() {
        let a = Attendance {
            worked_days: d("11.5"),
            paid_leave_days: d("1.5"),
            ..full()
        };
        let p = attendance_pay(10_400_000, &a, &OtRates::default()).unwrap();
        assert_eq!(p.salary, 5_200_000);
    }

    #[test]
    fn overtime_splits_into_taxable_and_exempt_parts() {
        let a = Attendance {
            ot_weekday_hours: d("10"),
            ot_rest_hours: d("4"),
            ot_holiday_hours: d("8"),
            night_hours: d("10"),
            ..full()
        };
        let p = attendance_pay(10_400_000, &a, &OtRates::default()).unwrap();
        assert_eq!(p.ot_taxable, 1_100_000);
        assert_eq!(p.ot_exempt, 1_400_000);
        assert!(p.warnings.is_empty());
    }

    #[test]
    fn warns_on_too_many_days_or_overtime_and_rejects_bad_input() {
        let a = Attendance {
            worked_days: d("28"),
            ot_weekday_hours: d("41"),
            ..full()
        };
        let p = attendance_pay(10_400_000, &a, &OtRates::default()).unwrap();
        assert_eq!(p.salary, 10_400_000);
        assert_eq!(
            p.warnings,
            vec![
                "days_over_standard".to_owned(),
                "overtime_over_40h".to_owned()
            ]
        );
        let zero = Attendance {
            std_days: Decimal::ZERO,
            ..full()
        };
        assert!(attendance_pay(1, &zero, &OtRates::default()).is_err());
        let neg = Attendance {
            night_hours: d("-1"),
            ..full()
        };
        assert!(attendance_pay(1, &neg, &OtRates::default()).is_err());
    }
}
