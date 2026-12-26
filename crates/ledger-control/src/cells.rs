//! What a platform writes in the cells of its files, read (milestone M8, tasks 9a and 9b; design `m8-shop-track.md`, sections 27
//! and 29): amounts, quantities, times and days. Nothing is guessed: what is not one of them is none.

/// An amount in whole cents. The platform writes two decimals, or more of zeros.
pub fn cents(text: &str) -> Option<i64> {
    // cut by bytes below: a sign of three, such as the euro's, is no part of an amount
    if !text.is_ascii() {
        return None;
    }
    let (sign, digits) = match text.trim().strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.trim()),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let (part, rest) = part.split_at(part.len().min(2));
    let digits_only = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty()
        || !digits_only(whole)
        || !digits_only(part)
        || !rest.chars().all(|c| c == '0')
    {
        return None;
    }
    let cents: i64 = format!("{part:0<2}").parse().ok()?;
    whole
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(cents)
        .map(|n| sign * n)
}

pub fn money(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", cents.abs() / 100, cents.abs() % 100)
}

/// A quantity in ten-thousandths: it may have four decimals.
pub fn units_of(quantity: &str) -> Option<i128> {
    let quantity = quantity.trim();
    let (whole, part) = quantity.split_once('.').unwrap_or((quantity, ""));
    let digits_only = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    if part.len() > 4
        || !digits_only(whole)
        || !digits_only(part)
        || (whole.is_empty() && part.is_empty())
    {
        return None;
    }
    format!("{whole}{part:0<4}").parse().ok()
}

pub fn units_said(units: i128) -> String {
    let text = format!("{}.{:04}", units / 10_000, units % 10_000);
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// What a line comes to before its discount, half a cent up.
pub fn value_of_line(quantity: &str, price: i64) -> Option<i64> {
    i64::try_from((units_of(quantity)? * i128::from(price) + 5_000).div_euclid(10_000)).ok()
}

/// A time as the platform writes it, `2026-12-22 14:03:11 +0800`, as a command takes it. Without an offset it is no time: which
/// day it was would be a guess.
pub fn time(text: &str) -> Option<String> {
    let mut parts = text.split_whitespace();
    let (day, clock, offset) = (parts.next()?, parts.next()?, parts.next()?);
    let shaped = |text: &str, shape: &str| {
        text.len() == shape.len()
            && text
                .chars()
                .zip(shape.chars())
                .all(|(c, s)| if s == '0' { c.is_ascii_digit() } else { c == s })
    };
    let (sign, zone) = offset.split_at_checked(1)?;
    let zone = zone.replace(':', "");
    if parts.next().is_some()
        || !shaped(day, "0000-00-00")
        || !shaped(clock, "00:00:00")
        || !matches!(sign, "+" | "-")
        || !shaped(&zone, "0000")
    {
        return None;
    }
    Some(format!("{day}T{clock}{sign}{}:{}", &zone[..2], &zone[2..]))
}

/// The day of a cell: `2026-12-22`, alone or before a time. No other order of day, month and year is read.
pub fn day(text: &str) -> Option<String> {
    let day = text.split_whitespace().next()?;
    let digits = |from: usize, to: usize| {
        day.get(from..to)
            .is_some_and(|part| part.chars().all(|c| c.is_ascii_digit()))
    };
    (day.len() == 10
        && digits(0, 4)
        && day.get(4..5) == Some("-")
        && digits(5, 7)
        && day.get(7..8) == Some("-")
        && digits(8, 10))
    .then(|| day.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_is_whole_cents() {
        assert_eq!(cents("109.00"), Some(10_900));
        assert_eq!(cents("109"), Some(10_900));
        assert_eq!(cents("9.5"), Some(950));
        assert_eq!(cents("9.5000"), Some(950));
        assert_eq!(cents("-0.05"), Some(-5));
        for not in [
            "", "9.555", "1,000.00", "S$9", ".", "9.x", "26.5€", "€9", "٩",
        ] {
            assert_eq!(cents(not), None, "{not}");
        }
        assert_eq!(money(-5), "-0.05");
        for (text, units) in [
            ("7", Some(70_000)),
            (" 7 ", Some(70_000)),
            ("0.5", Some(5_000)),
            ("+5", None),
            ("-5", None),
            ("", None),
            (".", None),
            ("7.12345", None),
            ("7€", None),
        ] {
            assert_eq!(units_of(text), units, "{text}");
        }
        assert_eq!(value_of_line("0.5", 101), Some(51));
        assert_eq!(value_of_line("3", 1_250), Some(3_750));
        assert_eq!(
            (units_said(10_000), units_said(5_000)),
            ("1".to_string(), "0.5".to_string())
        );
    }

    #[test]
    fn a_time_needs_its_offset() {
        assert_eq!(
            time("2026-12-22 14:03:11 +0800").as_deref(),
            Some("2026-12-22T14:03:11+08:00")
        );
        assert_eq!(
            time("2026-12-22 14:03:11 -03:30").as_deref(),
            Some("2026-12-22T14:03:11-03:30")
        );
        for not in [
            "2026-12-22 14:03:11",
            "2026-12-22",
            "22/12/2026 14:03:11 +0800",
            "2026-12-22 14:03:11 SGT",
            "",
        ] {
            assert_eq!(time(not), None, "{not}");
        }
    }

    #[test]
    fn a_day_is_written_one_way() {
        assert_eq!(day("2026-12-22").as_deref(), Some("2026-12-22"));
        assert_eq!(
            day("2026-12-22 14:03:11 +0800").as_deref(),
            Some("2026-12-22")
        );
        for not in [
            "22/12/2026",
            "2026/12/22",
            "20261222",
            "",
            "2026-1-2",
            "\u{ff12}026-12-22",
        ] {
            assert_eq!(day(not), None, "{not}");
        }
    }
}
