//! The simulator's calendar: dates, moments, and the business's own time.
//!
//! A business day ends at midnight where the business is, not where the machine is. This module is written in
//! full here, with no library, so that the simulator's idea of a day cannot change under it and shares nothing
//! with the service.
//!
//! Limits: the offset of a zone is fixed. A place that changes its clocks in summer is not modelled yet.

use std::fmt;

/// A day of the calendar in use today (the Gregorian calendar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u32,
    day: u32,
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

impl Date {
    /// The date, or an error if there is no such day.
    pub fn new(year: i32, month: u32, day: u32) -> Result<Self, String> {
        if day == 0 || day > days_in_month(year, month) {
            return Err(format!("{year:04}-{month:02}-{day:02} is not a date"));
        }
        Ok(Self { year, month, day })
    }

    /// Read a date written as year, month and day: `2026-12-01`. Nothing else is accepted.
    pub fn parse(text: &str) -> Result<Self, String> {
        let wrong = || format!("{text:?} is not a date written as YYYY-MM-DD");
        let bytes = text.as_bytes();
        let shaped = bytes.len() == 10
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
        if !shaped {
            return Err(wrong());
        }
        let year = text[0..4].parse().map_err(|_| wrong())?;
        let month = text[5..7].parse().map_err(|_| wrong())?;
        let day = text[8..10].parse().map_err(|_| wrong())?;
        Self::new(year, month, day).map_err(|_| wrong())
    }

    /// The day that is this many days after 1 January 1970 (or before it, if negative).
    pub fn from_days(days: i64) -> Self {
        // Days are counted in eras of 400 years, each of 146,097 days, with the year starting in March so that
        // the leap day comes last.
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_from_march = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
        let month = if month_from_march < 10 {
            month_from_march + 3
        } else {
            month_from_march - 9
        };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Self {
            year: i32::try_from(year).unwrap_or(i32::MAX),
            month: u32::try_from(month).unwrap_or(1),
            day: u32::try_from(day).unwrap_or(1),
        }
    }

    /// The number of days from 1 January 1970 to this day.
    pub fn days(&self) -> i64 {
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let month = i64::from(self.month);
        let month_from_march = if month > 2 { month - 3 } else { month + 9 };
        let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// The day this many days later (or earlier, if negative).
    pub fn plus(&self, days: i64) -> Self {
        Self::from_days(self.days() + days)
    }

    /// The day of the week: 1 is Monday, 7 is Sunday.
    pub fn weekday(&self) -> u32 {
        // 1 January 1970 was a Thursday
        u32::try_from((self.days() + 3).rem_euclid(7) + 1).unwrap_or(1)
    }

    /// The year.
    pub fn year(&self) -> i32 {
        self.year
    }

    /// The month, from 1.
    pub fn month(&self) -> u32 {
        self.month
    }

    /// The day of the month, from 1.
    pub fn day(&self) -> u32 {
        self.day
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// The number of whole years from one day to another: anniversaries reached. Never negative.
///
/// Someone who started on 29 February reaches the anniversary on 1 March in a year without that day.
pub fn full_years(from: Date, to: Date) -> i64 {
    let mut years = i64::from(to.year) - i64::from(from.year);
    if (to.month, to.day) < (from.month, from.day) {
        years -= 1;
    }
    years.max(0)
}

/// A moment: seconds since the start of 1 January 1970 at Greenwich.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant(pub i64);

/// The time of a business: a fixed number of hours and minutes ahead of Greenwich, or behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone {
    offset_seconds: i64,
}

const DAY: i64 = 86_400;

impl Zone {
    /// A zone this far from Greenwich. `fixed(8, 0)` is Singapore; `fixed(-3, 30)` is three and a half hours
    /// behind. Offsets in use run from 12 hours behind to 14 hours ahead.
    pub fn fixed(hours: i32, minutes: u32) -> Result<Self, String> {
        if !(-12..=14).contains(&hours) || minutes >= 60 {
            return Err(format!(
                "{hours} hours and {minutes} minutes is not an offset from Greenwich"
            ));
        }
        let size = i64::from(hours.unsigned_abs()) * 3_600 + i64::from(minutes) * 60;
        Ok(Self {
            offset_seconds: if hours < 0 { -size } else { size },
        })
    }

    /// The moment at which the business's clock shows this date and time.
    pub fn at(&self, date: Date, hour: u32, minute: u32, second: u32) -> Result<Instant, String> {
        if hour >= 24 || minute >= 60 || second >= 60 {
            return Err(format!(
                "{hour:02}:{minute:02}:{second:02} is not a time of day"
            ));
        }
        let of_day = i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second);
        Ok(Instant(date.days() * DAY + of_day - self.offset_seconds))
    }

    /// The business day a moment falls on.
    pub fn date_of(&self, instant: Instant) -> Date {
        Date::from_days((instant.0 + self.offset_seconds).div_euclid(DAY))
    }

    /// The moment as the business's clock shows it, with the offset: `2026-12-01T23:59:59+08:00`.
    pub fn text(&self, instant: Instant) -> String {
        let local = instant.0 + self.offset_seconds;
        let date = Date::from_days(local.div_euclid(DAY));
        let of_day = local.rem_euclid(DAY);
        let sign = if self.offset_seconds < 0 { '-' } else { '+' };
        let offset = self.offset_seconds.abs();
        format!(
            "{date}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
            of_day / 3_600,
            of_day % 3_600 / 60,
            of_day % 60,
            offset / 3_600,
            offset % 3_600 / 60
        )
    }
}
