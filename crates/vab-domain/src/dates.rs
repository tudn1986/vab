use crate::error::DomainError;
use time::{Date, Month, format_description::BorrowedFormatItem, macros::format_description};

pub mod serde_date {
    use super::{format_date, parse_date};
    use serde::{Deserialize, Deserializer, Serializer};
    use time::Date;
    pub fn serialize<S: Serializer>(d: &Date, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format_date(*d))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Date, D::Error> {
        let s = String::deserialize(de)?;
        parse_date(&s).map_err(serde::de::Error::custom)
    }
}

pub mod serde_date_option {
    use super::{format_date, parse_date};
    use serde::{Deserialize, Deserializer, Serializer};
    use time::Date;
    pub fn serialize<S: Serializer>(d: &Option<Date>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.serialize_str(&format_date(*d)),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Date>, D::Error> {
        Option::<String>::deserialize(de)?
            .map(|s| parse_date(&s).map_err(serde::de::Error::custom))
            .transpose()
    }
}

const FMT: &[BorrowedFormatItem<'static>] = format_description!("[year]-[month]-[day]");

pub fn parse_date(s: &str) -> Result<Date, DomainError> {
    Date::parse(s, FMT)
        .map_err(|_| DomainError::InvalidInput(format!("ngày không hợp lệ (cần YYYY-MM-DD): {s}")))
}

pub fn format_date(d: Date) -> String {
    d.format(FMT).expect("date format is infallible")
}

pub const REPORT_YEARS: std::ops::RangeInclusive<i32> = 1900..=2100;

pub fn report_date(d: Date) -> Result<Date, DomainError> {
    if REPORT_YEARS.contains(&d.year()) {
        Ok(d)
    } else {
        Err(DomainError::InvalidInput(format!(
            "ngày {} nằm ngoài khoảng báo cáo tính được (01/01/{} đến 31/12/{}). Hãy chọn lại ngày trong khoảng này.",
            format_date(d),
            REPORT_YEARS.start(),
            REPORT_YEARS.end()
        )))
    }
}

pub fn month_start(d: Date) -> Date {
    d.replace_day(1).unwrap_or(d)
}

pub fn month_end(d: Date) -> Date {
    last_of_month(d.year(), d.month())
}

pub fn year_before(d: Date) -> Date {
    let y = d.year() - 1;
    d.replace_year(y)
        .or_else(|_| Date::from_calendar_date(y, d.month(), 28))
        .unwrap_or(d)
}

pub fn year_before_end(d: Date) -> Date {
    if d == month_end(d) {
        last_of_month(d.year() - 1, d.month())
    } else {
        year_before(d)
    }
}

pub fn first_of_next_month(d: Date) -> Date {
    let (y, m) = (d.year(), d.month());
    let (ny, nm) = if m == Month::December {
        (y + 1, Month::January)
    } else {
        (y, m.next())
    };
    Date::from_calendar_date(ny, nm, 1).unwrap_or(Date::MAX)
}

pub fn last_of_month(y: i32, m: Month) -> Date {
    (28..=31)
        .rev()
        .find_map(|day| Date::from_calendar_date(y, m, day).ok())
        .unwrap_or(Date::MAX)
}

pub fn business_today() -> Date {
    time::OffsetDateTime::now_utc()
        .to_offset(time::macros::offset!(+7))
        .date()
}

#[cfg(test)]
mod business_today_tests {
    #[test]
    fn business_today_is_the_utc_date_or_the_next_day() {
        let utc = time::OffsetDateTime::now_utc().date();
        let d = super::business_today();
        assert!(d == utc || Some(d) == utc.next_day(), "{d} vs {utc}");
    }
}

#[cfg(test)]
mod month_tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn api_001_month_arithmetic_stops_at_the_last_date_without_a_panic() {
        assert_eq!(last_of_month(9999, Month::December), Date::MAX);
        assert_eq!(last_of_month(9999, Month::February), date!(9999 - 02 - 28));
        assert_eq!(first_of_next_month(Date::MAX), Date::MAX);
        assert_eq!(
            first_of_next_month(date!(2026 - 12 - 31)),
            date!(2027 - 01 - 01)
        );
        assert_eq!(last_of_month(2028, Month::February), date!(2028 - 02 - 29));
    }

    #[test]
    fn api_001_report_dates_stay_between_1900_and_2100() {
        for d in [date!(1900 - 01 - 01), date!(2100 - 12 - 31)] {
            assert_eq!(report_date(d), Ok(d));
        }
        for d in [date!(1899 - 12 - 31), date!(2101 - 01 - 01), Date::MAX] {
            let e = report_date(d).unwrap_err();
            assert_eq!(e.code(), "invalid_input");
            assert!(e.to_string().contains("01/01/1900 đến 31/12/2100"), "{e}");
        }
        assert_eq!(month_start(date!(2028 - 02 - 29)), date!(2028 - 02 - 01));
        assert_eq!(month_end(date!(2028 - 02 - 01)), date!(2028 - 02 - 29));
    }

    #[test]
    fn rep_019_the_period_a_year_before_keeps_every_day() {
        for (d, start, end) in [
            (
                date!(2029 - 02 - 28),
                date!(2028 - 02 - 28),
                date!(2028 - 02 - 29),
            ),
            (
                date!(2029 - 02 - 27),
                date!(2028 - 02 - 27),
                date!(2028 - 02 - 27),
            ),
            (
                date!(2028 - 02 - 29),
                date!(2027 - 02 - 28),
                date!(2027 - 02 - 28),
            ),
            (
                date!(2028 - 02 - 28),
                date!(2027 - 02 - 28),
                date!(2027 - 02 - 28),
            ),
            (
                date!(2026 - 12 - 31),
                date!(2025 - 12 - 31),
                date!(2025 - 12 - 31),
            ),
            (
                date!(2026 - 01 - 01),
                date!(2025 - 01 - 01),
                date!(2025 - 01 - 01),
            ),
        ] {
            assert_eq!((year_before(d), year_before_end(d)), (start, end), "{d}");
        }
    }

    #[test]
    fn api_001_stored_dates_outside_the_report_years_are_still_read() {
        for s in ["9999-12-31", "0001-01-01", "1899-12-31", "2199-06-30"] {
            assert_eq!(format_date(parse_date(s).unwrap()), s);
        }
    }
}
