//! The currencies the ledger knows the minor digits of (ISO 4217), and an amount as written in those minor units: an
//! amount is posted in a currency's smallest unit (`amount_minor`). Used by the guided set-up and by an import of
//! opening balances (milestone M7, task 7b), and by the accountant's file, which writes an amount with its
//! currency's places (task 8a). Another currency joins the table with its digits.

use ledger_expr::Decimal;

/// Each currency known, with its minor digits.
pub const CURRENCIES: &[(&str, u32)] = &[
    ("SGD", 2),
    ("MYR", 2),
    ("IDR", 2),
    ("THB", 2),
    ("PHP", 2),
    ("VND", 0),
    ("USD", 2),
    ("EUR", 2),
    ("GBP", 2),
    ("CNY", 2),
    ("HKD", 2),
    ("JPY", 0),
    ("AUD", 2),
];

/// The minor digits of a currency known.
pub fn digits_of(currency: &str) -> Option<u32> {
    CURRENCIES
        .iter()
        .find(|(code, _)| *code == currency)
        .map(|(_, digits)| *digits)
}

/// An amount as written, in the currency's minor units: refused when it does not read, when it is below zero, when the
/// currency's digits are not known, or when it has more places than the currency has.
pub fn minor_of(written: &str, currency: &str) -> Result<i64, String> {
    let digits = digits_of(currency)
        .ok_or_else(|| format!("the minor digits of {currency} are not known"))?;
    let amount = Decimal::parse(written.trim())
        .map_err(|_| format!("\"{written}\" is not an amount of {currency}"))?;
    if amount.is_negative() {
        return Err(format!("{written} is below zero"));
    }
    let scale = u32::from(amount.scale());
    let units = amount.units();
    let minor = if scale <= digits {
        units.checked_mul(10_i128.pow(digits - scale))
    } else {
        let over = 10_i128.pow(scale - digits);
        (units % over == 0).then(|| units / over)
    };
    minor
        .and_then(|minor| i64::try_from(minor).ok())
        .ok_or_else(|| format!("{written} has more places than {currency}'s {digits}"))
}

/// The ISO 4217 currencies whose minor unit is not two places, besides the set-up's own (`CURRENCIES`, read first, so
/// JPY and VND are not repeated here). An account may be in any currency, not only those the set-up offers: an amount
/// is written with its currency's places (M7, task 8a: the accountant's file).
pub const MINOR_UNIT_NOT_TWO: &[(&str, u32)] = &[
    ("BIF", 0),
    ("CLP", 0),
    ("DJF", 0),
    ("GNF", 0),
    ("ISK", 0),
    ("KMF", 0),
    ("KRW", 0),
    ("PYG", 0),
    ("RWF", 0),
    ("UGX", 0),
    ("UYI", 0),
    ("VUV", 0),
    ("XAF", 0),
    ("XOF", 0),
    ("XPF", 0),
    ("BHD", 3),
    ("IQD", 3),
    ("JOD", 3),
    ("KWD", 3),
    ("LYD", 3),
    ("OMR", 3),
    ("TND", 3),
    ("CLF", 4),
    ("UYW", 4),
];

/// A currency's minor unit, in places: the set-up's own, then ISO 4217's exceptions, then two.
pub fn minor_unit(currency: &str) -> u32 {
    digits_of(currency)
        .or_else(|| {
            MINOR_UNIT_NOT_TWO
                .iter()
                .find(|(code, _)| *code == currency)
                .map(|(_, places)| *places)
        })
        .unwrap_or(2)
}

/// An amount in minor units, written with its currency's places and no sign: `12000` SGD is `120.00`, `1500` JPY is
/// `1500`, `1250` BHD is `1.250`. The sign is the caller's (a debit or a credit column).
pub fn written(minor: i64, currency: &str) -> String {
    let places = minor_unit(currency);
    let units = minor.unsigned_abs();
    if places == 0 {
        return units.to_string();
    }
    let scale = 10_u64.pow(places);
    format!(
        "{}.{:0width$}",
        units / scale,
        units % scale,
        width = places as usize
    )
}

/// An amount as a person reads it: `S$1,234.00`, `-USD 5.00`, `JPY 1,500`. Nothing for a currency whose minor digits are not
/// known here: a person decides by this figure, so it is never a guess.
pub fn read_aloud(minor: i64, currency: &str) -> Option<String> {
    let currency = currency.to_uppercase();
    let known = digits_of(&currency).is_some()
        || MINOR_UNIT_NOT_TWO.iter().any(|(code, _)| *code == currency);
    if !known {
        return None;
    }
    let text = written(minor, &currency);
    let (whole, places) = text.split_once('.').unwrap_or((text.as_str(), ""));
    let mut grouped = String::new();
    for (n, digit) in whole.chars().enumerate() {
        if n > 0 && (whole.len() - n) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let sign = if minor < 0 { "-" } else { "" };
    let unit = if currency == "SGD" {
        "S$".to_string()
    } else {
        format!("{currency} ")
    };
    let point = if places.is_empty() { "" } else { "." };
    Some(format!("{sign}{unit}{grouped}{point}{places}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_read_aloud() {
        let said = |minor, currency| read_aloud(minor, currency);
        assert_eq!(said(123400, "SGD").as_deref(), Some("S$1,234.00"));
        assert_eq!(said(-5, "sgd").as_deref(), Some("-S$0.05"));
        assert_eq!(
            said(123_456_789, "USD").as_deref(),
            Some("USD 1,234,567.89")
        );
        assert_eq!(said(1500, "JPY").as_deref(), Some("JPY 1,500"));
        assert_eq!(said(1250, "BHD").as_deref(), Some("BHD 1.250"));
        assert_eq!(said(0, "SGD").as_deref(), Some("S$0.00"));
        assert_eq!(said(100, "XYZ"), None, "never a guess");
    }

    #[test]
    fn an_amount_in_minor_units() {
        assert_eq!(minor_of("200.00", "SGD"), Ok(20000));
        assert_eq!(minor_of("200.5", "SGD"), Ok(20050));
        assert_eq!(minor_of("7", "SGD"), Ok(700));
        assert_eq!(minor_of("12.340", "SGD"), Ok(1234));
        assert_eq!(minor_of("5000000", "VND"), Ok(5_000_000));
        assert!(minor_of("12.345", "SGD").unwrap_err().contains("SGD's 2"));
        assert!(minor_of("1.5", "JPY").unwrap_err().contains("JPY's 0"));
        assert!(minor_of("-1.00", "SGD").unwrap_err().contains("below zero"));
        assert!(
            minor_of("ten", "SGD")
                .unwrap_err()
                .contains("not an amount")
        );
        assert!(minor_of("1.00", "XYZ").unwrap_err().contains("XYZ"));
    }

    #[test]
    fn exd_003_an_amount_is_written_with_its_currencys_places() {
        assert_eq!(written(12000, "SGD"), "120.00");
        assert_eq!(written(-12000, "SGD"), "120.00");
        assert_eq!(written(5, "SGD"), "0.05");
        assert_eq!(written(1500, "JPY"), "1500");
        assert_eq!(written(1250, "BHD"), "1.250");
        assert_eq!(written(7, "KWD"), "0.007");
        assert_eq!(written(10000, "CLF"), "1.0000");
        // a code the tables do not name has two places, as most of ISO 4217
        assert_eq!(written(199, "ZZZ"), "1.99");
        assert_eq!(written(i64::MIN, "SGD"), "92233720368547758.08");
    }

    #[test]
    fn exd_003_the_set_ups_currencies_keep_their_places() {
        for (code, places) in CURRENCIES {
            assert_eq!(minor_unit(code), *places, "{code}");
        }
    }
}
