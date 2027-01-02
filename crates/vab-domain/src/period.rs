use crate::dates::{first_of_next_month, last_of_month, serde_date, serde_date_option};
use crate::error::DomainError;
use crate::ids::{FiscalYearId, LedgerEntryId, PeriodId, UserId};
use serde::{Deserialize, Serialize};
use time::{Date, Month, OffsetDateTime};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct FiscalYear {
    pub id: FiscalYearId,
    pub code: String,
    #[serde(with = "serde_date")]
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date))]
    pub start: Date,
    #[serde(with = "serde_date")]
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date))]
    pub end: Date,
    pub closed: bool,
    pub closing_entry: Option<LedgerEntryId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Period {
    pub id: PeriodId,
    pub fiscal_year_id: FiscalYearId,
    pub number: u8,
    #[serde(with = "serde_date")]
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date))]
    pub start: Date,
    #[serde(with = "serde_date")]
    #[cfg_attr(feature = "openapi", schema(value_type = String, format = Date))]
    pub end: Date,
    pub locked: bool,
    pub locked_by: Option<UserId>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[cfg_attr(feature = "openapi", schema(value_type = Option<String>, format = DateTime))]
    pub locked_at: Option<OffsetDateTime>,
    pub lock_reason: Option<String>,
    #[serde(default, with = "serde_date_option")]
    #[cfg_attr(feature = "openapi", schema(value_type = Option<String>, format = Date))]
    pub locked_to: Option<Date>,
}

impl Period {
    pub fn contains(&self, d: Date) -> bool {
        d >= self.start && d <= self.end
    }

    pub fn is_locked_on(&self, d: Date) -> bool {
        self.locked || self.locked_to.is_some_and(|to| d <= to)
    }

    pub fn locked_message(&self) -> String {
        match self.locked_to {
            Some(to) if !self.locked => format!(
                "Sổ đã khóa đến ngày {:02}/{:02}/{}.",
                to.day(),
                to.month() as u8,
                to.year()
            ),
            _ => format!(
                "Kỳ {:02}/{} đã khóa sổ.",
                self.start.month() as u8,
                self.start.year()
            ),
        }
    }
}

pub fn fiscal_year_ranges(year: i32, start_month: u8) -> Result<Vec<(Date, Date)>, DomainError> {
    let m = Month::try_from(start_month).map_err(|_| {
        DomainError::InvalidInput(format!(
            "tháng bắt đầu năm tài chính không hợp lệ: {start_month}"
        ))
    })?;
    let mut out = Vec::with_capacity(12);
    let mut cur = Date::from_calendar_date(year, m, 1)
        .map_err(|_| DomainError::InvalidInput("năm không hợp lệ".into()))?;
    for _ in 0..12 {
        let end = last_of_month(cur.year(), cur.month());
        out.push((cur, end));
        cur = first_of_next_month(cur);
    }
    Ok(out)
}

pub fn fiscal_year_code_for(d: Date, start_month: u8) -> i32 {
    if (d.month() as u8) >= start_month {
        d.year()
    } else {
        d.year() - 1
    }
}

pub fn ranges_compatible(old: (Date, Date), new: (Date, Date)) -> bool {
    let apart = old.1 < new.0 || new.1 < old.0;
    let inside = new.0 <= old.0 && old.1 <= new.1;
    apart || inside
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn a_closed_range_only_admits_wider_or_separate_ones() {
        let (jan, feb, mar) = (
            (date!(2026 - 01 - 01), date!(2026 - 01 - 31)),
            (date!(2026 - 02 - 01), date!(2026 - 02 - 28)),
            (date!(2026 - 03 - 01), date!(2026 - 03 - 31)),
        );
        let quarter = (jan.0, mar.1);
        assert!(ranges_compatible(jan, feb) && ranges_compatible(feb, jan));
        assert!(ranges_compatible(jan, jan) && ranges_compatible(jan, quarter));
        for month in [jan, feb, mar] {
            assert!(!ranges_compatible(quarter, month));
        }
        assert!(!ranges_compatible((jan.0, feb.1), (feb.0, mar.1)));
        assert!(!ranges_compatible((feb.0, mar.1), (jan.0, feb.1)));
    }

    #[test]
    fn twelve_periods_calendar_year() {
        let r = fiscal_year_ranges(2026, 1).unwrap();
        assert_eq!(r.len(), 12);
        assert_eq!(r[0], (date!(2026 - 01 - 01), date!(2026 - 01 - 31)));
        assert_eq!(r[1].1, date!(2026 - 02 - 28));
        assert_eq!(r[11].1, date!(2026 - 12 - 31));
    }
    #[test]
    fn leap_year_and_shifted_year() {
        assert_eq!(
            fiscal_year_ranges(2028, 1).unwrap()[1].1,
            date!(2028 - 02 - 29)
        );
        let r = fiscal_year_ranges(2026, 4).unwrap();
        assert_eq!(r[0].0, date!(2026 - 04 - 01));
        assert_eq!(r[11].1, date!(2027 - 03 - 31));
        assert_eq!(fiscal_year_code_for(date!(2027 - 02 - 10), 4), 2026);
        assert_eq!(fiscal_year_code_for(date!(2026 - 04 - 10), 4), 2026);
    }
    #[test]
    fn bad_month() {
        assert!(fiscal_year_ranges(2026, 13).is_err());
    }
}
