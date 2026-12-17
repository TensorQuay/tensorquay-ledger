//! Dates (M5 design, "Task 3 in detail"): a day of the proleptic Gregorian calendar from 0001-01-01 to 9999-12-31,
//! read and printed as `YYYY-MM-DD` and nothing else. Days between two dates, and full years by anniversary.

use std::fmt;

/// A day, as days from 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    days: i32,
}

/// Why a text is not a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateError;

impl fmt::Display for DateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a date written as YYYY-MM-DD")
    }
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days from 1970-01-01 to a day of the proleptic Gregorian calendar (Howard Hinnant's method).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_from_march = i64::from((month + 9) % 12);
    let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The year, month and day of a count of days from 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_from_march + 2) / 5 + 1) as u32;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

impl Date {
    /// A date from its year, month and day, if there is such a day from year 1 to 9999.
    pub fn from_ymd(year: i64, month: u32, day: u32) -> Option<Date> {
        let valid = (1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=days_in_month(year, month)).contains(&day);
        valid.then(|| Date {
            days: days_from_civil(year, month, day) as i32,
        })
    }

    /// Read `YYYY-MM-DD`, and nothing else.
    pub fn parse(text: &str) -> Result<Date, DateError> {
        let bytes = text.as_bytes();
        let shape = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(at, b)| at == 4 || at == 7 || b.is_ascii_digit());
        if !shape {
            return Err(DateError);
        }
        let number = |range: std::ops::Range<usize>| -> i64 {
            text[range]
                .bytes()
                .fold(0, |sum, b| sum * 10 + i64::from(b - b'0'))
        };
        let (year, month, day) = (number(0..4), number(5..7), number(8..10));
        Date::from_ymd(year, month as u32, day as u32).ok_or(DateError)
    }

    /// Its year, month and day.
    pub fn ymd(&self) -> (i64, u32, u32) {
        civil_from_days(i64::from(self.days))
    }

    /// The days from this date to another: negative when the other is earlier.
    pub fn days_until(&self, other: &Date) -> i64 {
        i64::from(other.days) - i64::from(self.days)
    }

    /// The full years from this date to another, by anniversary: a date of 29 February reaches its anniversary on
    /// 1 March in a common year. Negative when the other is earlier.
    pub fn full_years_until(&self, other: &Date) -> i64 {
        if other < self {
            return -other.full_years_until(self);
        }
        let (from_year, from_month, from_day) = self.ymd();
        let (to_year, to_month, to_day) = other.ymd();
        let short = (to_month, to_day) < (from_month, from_day);
        to_year - from_year - i64::from(short)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.ymd();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}
