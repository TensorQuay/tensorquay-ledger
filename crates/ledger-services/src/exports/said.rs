//! What a report says, in a person's words (M8): days as they are spoken, a quantity without its empty decimals, a share as
//! percent, the name of a place. Nothing is worked out here that the answer doesn't hold; a file rounds nothing.

use super::layout::text;
use serde_json::Value;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

type Day = (i64, u32, u32);

fn day_of(text: &str) -> Option<Day> {
    let mut parts = text.splitn(3, '-').map(str::parse::<u32>);
    let (year, month, day) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((i64::from(year), month, day))
}

fn month_name(month: u32) -> &'static str {
    MONTHS[(month as usize - 1) % 12]
}

/// `2026-12-25` as "25 December 2026"; what is no day stays as it is.
pub fn day(text: &str) -> String {
    day_of(text).map_or_else(
        || text.to_string(),
        |(year, month, day)| format!("{day} {} {year}", month_name(month)),
    )
}

/// Two days as one: "1 to 31 December 2026", "27 September to 25 December 2026", "20 December 2026 to 4 January 2027".
fn between(from: Day, to: Day) -> String {
    let long = |(year, month, day): Day| format!("{day} {} {year}", month_name(month));
    if from == to {
        long(to)
    } else if (from.0, from.1) == (to.0, to.1) {
        format!("{} to {}", from.2, long(to))
    } else if from.0 == to.0 {
        format!("{} {} to {}", from.2, month_name(from.1), long(to))
    } else {
        format!("{} to {}", long(from), long(to))
    }
}

fn last_day((year, month, _): Day) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

/// The days a report counts, `today` being the business's own day. It counts to the last day that was asked, what is booked for a day
/// to come too: so a period that isn't over says that, and never that it goes to today.
pub fn period(asked: &Value, today: &str) -> String {
    let (from, to) = (
        asked["from"].as_str().and_then(day_of),
        asked["to"].as_str().and_then(day_of),
    );
    let Some(now) = day_of(today) else {
        return format!("{} to {}", text(&asked["from"]), text(&asked["to"]));
    };
    // where the books begin with the period or after it, its first day says nothing; one still to come does
    let from = from.filter(|from| asked["all_days"] != true || *from > now);
    let (from, to) = match (from, to) {
        (None, None) => return "All days".to_string(),
        (None, Some(to)) => return format!("All days up to {}", between(to, to)),
        (Some(from), None) if from > now => return format!("From {}", between(from, from)),
        (Some(from), None) => return format!("From {} on", between(from, from)),
        (Some(from), Some(to)) => (from, to),
    };
    if let Some(days) = asked["asked"].as_str().and_then(|a| {
        a.strip_prefix("last:")?
            .strip_suffix('d')?
            .parse::<u32>()
            .ok()
    }) {
        return match days {
            1 => format!("Today, {}", between(to, to)),
            days => format!("The last {days} days, {}", between(from, to)),
        };
    }
    let said = if from.2 == 1 && (from.0, from.1) == (to.0, to.1) && to.2 == last_day(to) {
        format!("{} {}", month_name(from.1), from.0)
    } else if from == (from.0, 1, 1) && to == (from.0, 12, 31) {
        from.0.to_string()
    } else {
        between(from, to)
    };
    if from <= now && now < to {
        format!("{said}, not over yet")
    } else {
        said
    }
}

/// A number written as text, in its sign, its whole part and its decimals; nothing when it is no plain number.
fn number(text: &str) -> Option<(bool, &str, &str)> {
    let (negative, rest) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let (whole, part) = rest.split_once('.').unwrap_or((rest, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    (!whole.is_empty() && digits(whole) && digits(part)).then_some((negative, whole, part))
}

/// The same number without the zeros after its point that say nothing: `37.0000` is 37, `1.5000` is 1.5.
pub fn plain(text: &str) -> String {
    match number(text) {
        Some((_, _, part)) if !part.is_empty() => {
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        }
        _ => text.to_string(),
    }
}

/// The value times 100, exactly: `0.5278` is 52.78. The point moves; nothing is rounded.
pub fn hundredfold(text: &str) -> String {
    let Some((negative, whole, part)) = number(text) else {
        return text.to_string();
    };
    let padded = format!("{part:0<2}");
    let (moved, rest) = padded.split_at(2);
    let whole = format!("{whole}{moved}");
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let value = plain(&if rest.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{rest}")
    });
    if negative && value != "0" {
        format!("-{value}")
    } else {
        value
    }
}

/// Thousands apart: `1452.56` is 1,452.56.
pub fn apart(text: &str) -> String {
    let Some((negative, whole, part)) = number(text) else {
        return text.to_string();
    };
    let mut out = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    let sign = if negative { "-" } else { "" };
    if part.is_empty() {
        format!("{sign}{out}")
    } else {
        format!("{sign}{out}.{part}")
    }
}

/// A share for a page, in whole percent. "100 %" and "0 %" are said only when they are true; what is close to them says on
/// which side it is.
pub fn percent(text: &str) -> String {
    let exact = hundredfold(text);
    let Some((negative, whole, part)) = number(&exact) else {
        return exact;
    };
    let up = part.bytes().next().is_some_and(|digit| digit >= b'5');
    let Ok(rounded) = whole.parse::<u64>().map(|n| n + u64::from(up)) else {
        return exact;
    };
    match (negative, rounded, part.is_empty()) {
        (false, 0, false) => "under 1 %".to_string(),
        (false, 100, false) if whole == "99" => "over 99 %".to_string(),
        (false, 100, false) => "just over 100 %".to_string(),
        (true, 0, _) => "just under 0 %".to_string(),
        (negative, n, _) => format!(
            "{}{} %",
            if negative { "-" } else { "" },
            apart(&n.to_string())
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn days(from: &str, to: &str, today: &str) -> String {
        let side = |day: &str| {
            if day.is_empty() {
                Value::Null
            } else {
                json!(day)
            }
        };
        period(&json!({"from": side(from), "to": side(to)}), today)
    }

    #[test]
    fn a_period_that_isnt_over_says_so() {
        assert_eq!(
            days("2026-12-01", "2026-12-31", "2026-12-25"),
            "December 2026, not over yet"
        );
        assert_eq!(
            days("2026-12-01", "2026-12-31", "2026-12-01"),
            "December 2026, not over yet"
        );
        assert_eq!(
            days("2026-12-01", "2026-12-31", "2026-12-31"),
            "December 2026"
        );
        assert_eq!(
            days("2026-11-01", "2026-11-30", "2026-12-25"),
            "November 2026"
        );
        assert_eq!(
            days("2028-02-01", "2028-02-29", "2028-02-12"),
            "February 2028, not over yet"
        );
        assert_eq!(
            days("2026-01-01", "2026-12-31", "2026-12-25"),
            "2026, not over yet"
        );
        assert_eq!(
            days("2026-12-10", "2026-12-31", "2026-12-25"),
            "10 to 31 December 2026, not over yet"
        );
        // one that is still to come says no more than it was asked
        assert_eq!(
            days("2027-01-01", "2027-01-31", "2026-12-25"),
            "January 2027"
        );
    }

    #[test]
    fn days_are_said_as_a_person_says_them() {
        assert_eq!(
            days("2026-12-03", "2026-12-03", "2026-12-25"),
            "3 December 2026"
        );
        assert_eq!(
            days("2026-12-01", "2026-12-24", "2026-12-25"),
            "1 to 24 December 2026"
        );
        assert_eq!(
            days("2026-12-20", "2027-01-04", "2027-02-01"),
            "20 December 2026 to 4 January 2027"
        );
        assert_eq!(
            days("2026-12-03", "", "2026-12-25"),
            "From 3 December 2026 on"
        );
        assert_eq!(
            days("", "2026-11-30", "2026-12-25"),
            "All days up to 30 November 2026"
        );
        assert_eq!(days("", "", "2026-12-25"), "All days");
        // the day that was asked, also when it is still to come: what is booked until then counts
        assert_eq!(
            days("", "2026-12-31", "2026-12-25"),
            "All days up to 31 December 2026"
        );
        assert_eq!(
            days("2026-12-20", "2027-01-04", "2026-12-25"),
            "20 December 2026 to 4 January 2027, not over yet"
        );
    }

    #[test]
    fn the_first_day_of_the_books() {
        let asked = |all: bool| json!({"from": "2000-01-01", "to": null, "all_days": all});
        assert_eq!(period(&asked(true), "2026-12-25"), "All days");
        assert_eq!(
            period(&asked(false), "2026-12-25"),
            "From 1 January 2000 on"
        );
    }

    #[test]
    fn the_last_90_days_are_called_so() {
        let asked = json!({"from": "2026-09-27", "to": "2026-12-25", "asked": "last:90d"});
        assert_eq!(
            period(&asked, "2026-12-25"),
            "The last 90 days, 27 September to 25 December 2026"
        );
        let one = json!({"from": "2026-12-25", "to": "2026-12-25", "asked": "last:1d"});
        assert_eq!(period(&one, "2026-12-25"), "Today, 25 December 2026");
    }

    #[test]
    fn a_number_loses_only_what_says_nothing() {
        for (given, said) in [
            ("37.0000", "37"),
            ("1.5000", "1.5"),
            ("0.0000", "0"),
            ("100", "100"),
            ("-2.5000", "-2.5"),
            ("n/a", "n/a"),
        ] {
            assert_eq!(plain(given), said);
        }
        for (given, said) in [
            ("1452.56", "1,452.56"),
            ("999", "999"),
            ("-1234567", "-1,234,567"),
            ("0.5", "0.5"),
        ] {
            assert_eq!(apart(given), said);
        }
    }

    #[test]
    fn a_share_is_exact_in_the_file_and_true_on_the_page() {
        for (given, exact) in [
            ("0.5278", "52.78"),
            ("0.6667", "66.67"),
            ("1", "100"),
            ("0.05", "5"),
            ("0", "0"),
            ("-0.1", "-10"),
            ("0.00005", "0.005"),
        ] {
            assert_eq!(hundredfold(given), exact);
        }
        for (given, said) in [
            ("0.6667", "67 %"),
            ("0.5278", "53 %"),
            ("0.525", "53 %"),
            ("1.0000", "100 %"),
            ("0.0000", "0 %"),
            ("0.9967", "over 99 %"),
            ("0.992", "99 %"),
            ("0.004", "under 1 %"),
            ("0.006", "1 %"),
            ("1.5", "150 %"),
            ("-0.1", "-10 %"),
            ("1.004", "just over 100 %"),
            ("1.006", "101 %"),
            ("-0.003", "just under 0 %"),
            ("-0.0000", "0 %"),
        ] {
            assert_eq!(percent(given), said, "{given}");
        }
    }
}
