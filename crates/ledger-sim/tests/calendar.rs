//! Tests of the simulator's calendar (work package P0-03, second task): case SIM-008 and the date arithmetic
//! under it. Written before the code they test.
//!
//! The expected day counts, weekdays and moments were worked out with a separate calendar implementation, not
//! with the code under test.

use ledger_sim::calendar::{Date, Instant, Zone, full_years};

fn date(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).unwrap()
}

#[test]
fn days_are_counted_from_the_first_of_january_1970() {
    // year, month, day, days since 1 January 1970, weekday (1 is Monday)
    for (year, month, day, days, weekday) in [
        (1970, 1, 1, 0, 4),
        (2026, 12, 1, 20_788, 2),
        (2027, 1, 4, 20_822, 1),
        (2028, 2, 29, 21_243, 2),
        (2000, 2, 29, 11_016, 2),
        (1969, 12, 31, -1, 3),
        (2100, 3, 1, 47_541, 1),
    ] {
        let d = date(year, month, day);
        assert_eq!(d.days(), days, "{d}");
        assert_eq!(Date::from_days(days), d, "{days}");
        assert_eq!(d.weekday(), weekday, "{d}");
    }
}

#[test]
fn every_day_of_four_centuries_comes_back_as_itself() {
    // 1 January 1900 to 31 December 2299: each day number gives a date that gives the same number, one day
    // after the one before
    let first = date(1900, 1, 1).days();
    let last = date(2299, 12, 31).days();
    let mut previous = Date::from_days(first - 1);
    for days in first..=last {
        let d = Date::from_days(days);
        assert_eq!(d.days(), days);
        assert!(d > previous);
        assert_eq!(Date::new(d.year(), d.month(), d.day()).unwrap(), d);
        previous = d;
    }
    assert_eq!(
        last - first + 1,
        146_097,
        "four centuries hold 146,097 days"
    );
}

#[test]
fn a_date_that_does_not_exist_is_refused() {
    for (year, month, day) in [
        (2027, 2, 29),
        (2100, 2, 29),
        (2026, 13, 1),
        (2026, 0, 10),
        (2026, 4, 31),
        (2026, 6, 0),
    ] {
        assert!(Date::new(year, month, day).is_err(), "{year}-{month}-{day}");
    }
    assert!(Date::new(2028, 2, 29).is_ok());
    assert!(Date::new(2000, 2, 29).is_ok());
}

#[test]
fn adding_days_crosses_months_years_and_leap_days() {
    assert_eq!(date(2026, 12, 31).plus(1), date(2027, 1, 1));
    assert_eq!(date(2028, 2, 28).plus(1), date(2028, 2, 29));
    assert_eq!(date(2027, 2, 28).plus(1), date(2027, 3, 1));
    assert_eq!(date(2027, 1, 1).plus(-1), date(2026, 12, 31));
    assert_eq!(date(2026, 12, 1).plus(27), date(2026, 12, 28));
}

#[test]
fn a_date_reads_and_is_read_as_year_month_day() {
    assert_eq!(date(2026, 12, 1).to_string(), "2026-12-01");
    assert_eq!(Date::parse("2025-03-15").unwrap(), date(2025, 3, 15));
    for text in [
        "2025-3-15",
        "15-03-2025",
        "2025-02-30",
        "2025-03-15T00:00:00",
        "",
        "2025/03/15",
    ] {
        assert!(Date::parse(text).is_err(), "{text:?}");
    }
}

#[test]
fn sim_008_the_day_ends_at_midnight_business_time() {
    let singapore = Zone::fixed(8, 0).unwrap();
    let last_second = singapore.at(date(2026, 12, 1), 23, 59, 59).unwrap();
    let midnight = singapore.at(date(2026, 12, 2), 0, 0, 0).unwrap();
    assert_eq!(last_second, Instant(1_796_140_799));
    assert_eq!(midnight, Instant(1_796_140_800));
    assert_eq!(singapore.date_of(last_second), date(2026, 12, 1));
    assert_eq!(singapore.date_of(midnight), date(2026, 12, 2));
    // the day is the business's, not the machine's: by the clock of Greenwich both moments are on 1 December
    let greenwich = Zone::fixed(0, 0).unwrap();
    assert_eq!(greenwich.date_of(last_second), date(2026, 12, 1));
    assert_eq!(greenwich.date_of(midnight), date(2026, 12, 1));
}

#[test]
fn a_moment_reads_with_its_offset() {
    let singapore = Zone::fixed(8, 0).unwrap();
    assert_eq!(
        singapore.text(Instant(1_796_140_799)),
        "2026-12-01T23:59:59+08:00"
    );
    let west = Zone::fixed(-5, 0).unwrap();
    assert_eq!(
        west.at(date(2026, 12, 1), 0, 0, 0).unwrap(),
        Instant(1_796_101_200)
    );
    assert_eq!(
        west.text(Instant(1_796_101_200)),
        "2026-12-01T00:00:00-05:00"
    );
    // west of Greenwich, the first second of 1970 is still in 1969
    assert_eq!(west.date_of(Instant(0)), date(1969, 12, 31));
    assert_eq!(west.text(Instant(0)), "1969-12-31T19:00:00-05:00");
    assert_eq!(
        Zone::fixed(0, 0).unwrap().text(Instant(0)),
        "1970-01-01T00:00:00+00:00"
    );
    // an offset with a half hour
    assert_eq!(
        Zone::fixed(5, 30).unwrap().text(Instant(0)),
        "1970-01-01T05:30:00+05:30"
    );
    assert_eq!(
        Zone::fixed(-3, 30).unwrap().text(Instant(0)),
        "1969-12-31T20:30:00-03:30"
    );
}

#[test]
fn a_time_or_an_offset_that_does_not_exist_is_refused() {
    let zone = Zone::fixed(8, 0).unwrap();
    let day = date(2026, 12, 1);
    assert!(zone.at(day, 24, 0, 0).is_err());
    assert!(zone.at(day, 0, 60, 0).is_err());
    assert!(zone.at(day, 0, 0, 60).is_err());
    assert!(zone.at(day, 23, 59, 59).is_ok());
    assert!(Zone::fixed(15, 0).is_err());
    assert!(Zone::fixed(-13, 0).is_err());
    assert!(Zone::fixed(8, 60).is_err());
    assert!(Zone::fixed(14, 0).is_ok());
    assert!(Zone::fixed(-12, 0).is_ok());
}

#[test]
fn full_years_count_anniversaries() {
    // joined 15 March 2025: no full year the day before the first anniversary, one on it
    assert_eq!(full_years(date(2025, 3, 15), date(2026, 3, 14)), 0);
    assert_eq!(full_years(date(2025, 3, 15), date(2026, 3, 15)), 1);
    assert_eq!(full_years(date(2025, 3, 15), date(2027, 1, 1)), 1);
    assert_eq!(full_years(date(2020, 6, 1), date(2027, 1, 1)), 6);
    // joined on a leap day: the anniversary in a common year is 1 March
    assert_eq!(full_years(date(2024, 2, 29), date(2025, 2, 28)), 0);
    assert_eq!(full_years(date(2024, 2, 29), date(2025, 3, 1)), 1);
    assert_eq!(full_years(date(2024, 2, 29), date(2028, 2, 29)), 4);
    // before the start there are none, never a negative count
    assert_eq!(full_years(date(2027, 1, 1), date(2026, 1, 1)), 0);
    assert_eq!(full_years(date(2027, 1, 1), date(2027, 1, 1)), 0);
}
