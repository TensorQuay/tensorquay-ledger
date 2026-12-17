//! Tests of values (milestone M5, task 3): the reference set (EXP-001), exact decimals (EXP-003, 015, 016),
//! membership (EXP-009), functions over lines (EXP-010), dates (EXP-011), lookups (EXP-012) and division by zero
//! (EXP-013). Written before the code.

mod support;

use ledger_expr::{Date, Decimal, EvalErrorKind, Limits, NumberError, Value};
use support::{checked, facts, failed, number, printed, row, rows, text, value};

// ---------------------------------------------------------------- EXP-001: the reference set

#[test]
fn exp_001_the_reference_set_evaluates_as_stated() {
    let set = include_str!("reference-set.txt");
    let mut count = 0;
    let mut wrong = Vec::new();
    for (number, line) in set.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (expression, expected) = line
            .split_once("=>")
            .unwrap_or_else(|| panic!("line {}: no `=>`", number + 1));
        let (expression, expected) = (expression.trim(), expected.trim());
        let got = printed(expression);
        if got != expected {
            wrong.push(format!(
                "line {}: {expression} gave {got}, not {expected}",
                number + 1
            ));
        }
        count += 1;
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(count >= 60, "the set holds {count} expressions");
}

// ---------------------------------------------------------------- EXP-003: decimals are exact

#[test]
fn exp_003_a_tenth_and_two_tenths_are_exactly_three_tenths() {
    assert_eq!(value("0.1 + 0.2 == 0.3"), Value::Bool(true));
    assert_eq!(printed("0.1 + 0.2"), "0.3");
    let sum = Decimal::parse("0.1")
        .unwrap()
        .plus(Decimal::parse("0.2").unwrap())
        .unwrap();
    assert_eq!(sum, Decimal::parse("0.3").unwrap());
    assert_eq!(sum.to_string(), "0.3");
}

#[test]
fn exp_003_numbers_are_read_from_text_exactly() {
    for (written, units, scale) in [
        ("1234.50", 123_450, 2),
        ("-0.075", -75, 3),
        ("0", 0, 0),
        ("+7", 7, 0),
        ("0.000000000000000001", 1, 18),
    ] {
        let decimal = Decimal::parse(written).unwrap();
        assert_eq!(
            (decimal.units(), decimal.scale()),
            (units, scale),
            "{written}"
        );
    }
    for bad in [
        "",
        "1.",
        ".5",
        "1e3",
        "1,000",
        "--1",
        "0.0000000000000000001",
        "NaN",
    ] {
        assert!(Decimal::parse(bad).is_err(), "{bad:?} was read");
    }
    assert_eq!(
        Decimal::parse("170141183460469231731687303715884105728"),
        Err(NumberError::OutOfRange),
        "one past the largest"
    );
}

#[test]
fn exp_003_equal_values_are_equal_whatever_their_scale() {
    let one = Decimal::parse("1.0").unwrap();
    let also_one = Decimal::parse("1.00").unwrap();
    assert_eq!(one, also_one);
    assert_eq!(one.to_string(), "1.0", "each keeps its scale when printed");
    assert!(Decimal::parse("2.99").unwrap() < Decimal::parse("3").unwrap());
    assert!(Decimal::parse("-3").unwrap() < Decimal::parse("-2.99").unwrap());
}

// ---------------------------------------------------------------- EXP-015: never a wrapped value

#[test]
fn exp_015_a_result_beyond_the_range_is_an_error() {
    for expression in [
        "170141183460469231731687303715884105727 + 1",
        "170141183460469231731687303715884105727 + 2",
        "100000000000000000000000000000000000000 + 100000000000000000000000000000000000000",
        "-170141183460469231731687303715884105727 - 1",
        "10000000000000000000 * 20000000000000000000",
        "1000 / 0.000000000000000001",
        "round(170141183460469231731687303715884105727, 1)",
        "lines.sum(l, l.quantity * 100000000000000000000000000000000000000)",
    ] {
        let error = failed(expression);
        assert_eq!(
            error.kind,
            EvalErrorKind::OutOfRange,
            "{expression}: {error}"
        );
        assert!(error.to_string().contains("out of range"), "{error}");
    }
}

#[test]
fn exp_015_a_result_that_fits_is_never_lost_to_the_work_in_between() {
    // Each of these passes through a product wider than 128 bits on the way.
    assert_eq!(
        printed("10000000000000000000 * 10000000000000000000"),
        "100000000000000000000000000000000000000"
    );
    assert_eq!(
        printed("100.000000000000000000 * 100.000000000000000000"),
        "10000.000000000000000000"
    );
    assert_eq!(
        printed("1 / 0.000000000000000001"),
        "1000000000000000000.000000000000000000"
    );
    assert_eq!(
        printed("170141183460469231731 / 1"),
        "170141183460469231731.000000000000000000"
    );
}

/// The value, or the kind of its error, as text.
fn failed_or(expression: &str) -> String {
    match checked(expression).evaluate(&facts(), &rows(), &Limits::default()) {
        Ok(value) => value.to_string(),
        Err(error) => format!("{:?}", error.kind),
    }
}

#[test]
fn exp_015_the_largest_number_divided_by_one_is_out_of_range_at_scale_18() {
    // Division gives scale 18, so the largest whole number has no room for its eighteen places.
    assert_eq!(
        failed_or("170141183460469231731687303715884105727 / 1"),
        "OutOfRange"
    );
}

#[test]
fn exp_015_a_written_number_beyond_the_range_is_refused_when_saved() {
    let message = support::refused("quantity > 170141183460469231731687303715884105728");
    assert!(message.contains("out of range"), "{message}");
    assert!(message.contains("column 12"), "{message}");
}

// ---------------------------------------------------------------- EXP-016: division, the same every time

#[test]
fn exp_016_a_third_is_eighteen_places_on_every_run() {
    let first = printed("1 / 3");
    assert_eq!(first, "0.333333333333333333");
    for _ in 0..1_000 {
        assert_eq!(printed("1 / 3"), first);
    }
}

#[test]
fn exp_016_division_rounds_half_to_even_at_the_eighteenth_place() {
    assert_eq!(printed("1 / 2000000000000000000"), "0.000000000000000000");
    assert_eq!(printed("3 / 2000000000000000000"), "0.000000000000000002");
    assert_eq!(printed("5 / 2000000000000000000"), "0.000000000000000002");
    assert_eq!(printed("-3 / 2000000000000000000"), "-0.000000000000000002");
    assert_eq!(printed("2 / 3"), "0.666666666666666667");
    assert_eq!(printed("-2 / 3"), "-0.666666666666666667");
}

#[test]
fn exp_016_a_product_beyond_eighteen_places_rounds_half_to_even() {
    assert_eq!(
        printed("1.5 * 0.000000000000000001"),
        "0.000000000000000002"
    );
    assert_eq!(
        printed("2.5 * 0.000000000000000001"),
        "0.000000000000000002"
    );
    assert_eq!(printed("0.000000001 * 0.000000001"), "0.000000000000000001");
    assert_eq!(
        printed("0.000000001 * 0.0000000001"),
        "0.000000000000000000"
    );
}

#[test]
fn round_is_half_to_even_and_keeps_money_money() {
    assert_eq!(printed("round(0.125, 2)"), "0.12");
    assert_eq!(printed("round(0.135, 2)"), "0.14");
    assert_eq!(printed("round(-0.125, 2)"), "-0.12");
    assert_eq!(printed("round(amount, 0)"), "SGD 1234");
    assert_eq!(printed("round(amount * 3, 1)"), "SGD 3703.5");
}

// ---------------------------------------------------------------- EXP-009: membership

#[test]
fn exp_009_text_is_in_a_list_only_exactly() {
    assert_eq!(
        value(r#"unit_name in ["Bugis", "Tampines"]"#),
        Value::Bool(true)
    );
    assert_eq!(
        value(r#""bugis" in ["Bugis", "Tampines"]"#),
        Value::Bool(false)
    );
    assert_eq!(value(r#""Bugis " in ["Bugis"]"#), Value::Bool(false));
    assert_eq!(value(r#""approver" in actor.roles"#), Value::Bool(true));
    assert_eq!(value(r#""Approver" in actor.roles"#), Value::Bool(false));
    assert_eq!(
        value("12.0 in [1, 12, 30]"),
        Value::Bool(true),
        "numbers by value"
    );
}

// ---------------------------------------------------------------- EXP-010: over lines

#[test]
fn exp_010_over_three_lines_and_over_none() {
    assert_eq!(printed("lines.sum(l, l.amount)"), "SGD 29.50");
    assert_eq!(printed("lines.count()"), "3");
    assert_eq!(printed("lines.min(l, l.amount)"), "SGD 4.50");
    assert_eq!(printed("lines.max(l, l.quantity)"), "3");
    assert_eq!(printed("no_lines.sum(l, l.amount)"), "SGD 0.00");
    assert_eq!(printed("no_lines.count()"), "0");
    for expression in ["no_lines.min(l, l.amount)", "no_lines.max(l, l.quantity)"] {
        let error = failed(expression);
        assert_eq!(error.kind, EvalErrorKind::NoRecords, "{expression}");
        assert!(error.to_string().contains("no_lines"), "{error}");
    }
}

#[test]
fn exp_010_a_function_inside_another_sees_both_variables() {
    assert_eq!(
        printed("lines.count(l, lines.any(m, m.amount > l.amount))"),
        "2",
        "two lines have a larger one"
    );
}

// ---------------------------------------------------------------- EXP-011: between dates

#[test]
fn exp_011_full_years_and_days_across_a_leap_day() {
    assert_eq!(
        printed(r#"years_between(date("2025-03-15"), date("2027-01-01"))"#),
        "1"
    );
    assert_eq!(
        printed(r#"years_between(date("2025-03-15"), date("2027-03-14"))"#),
        "1"
    );
    assert_eq!(
        printed(r#"years_between(date("2025-03-15"), date("2027-03-15"))"#),
        "2"
    );
    assert_eq!(
        printed(r#"days_between(date("2028-02-28"), date("2028-03-01"))"#),
        "2"
    );
    assert_eq!(
        printed(r#"days_between(date("2027-02-28"), date("2027-03-01"))"#),
        "1"
    );
    assert_eq!(
        printed(r#"days_between(date("2024-01-01"), date("2025-01-01"))"#),
        "366"
    );
    assert_eq!(
        printed(r#"days_between(date("2100-02-28"), date("2100-03-01"))"#),
        "1"
    );
    assert_eq!(
        printed(r#"days_between(date("2000-02-28"), date("2000-03-01"))"#),
        "2"
    );
    assert_eq!(
        printed(r#"years_between(date("2024-02-29"), date("2025-02-28"))"#),
        "0"
    );
    assert_eq!(
        printed(r#"years_between(date("2024-02-29"), date("2025-03-01"))"#),
        "1"
    );
    assert_eq!(
        printed(r#"years_between(date("2024-02-29"), date("2028-02-29"))"#),
        "4"
    );
}

#[test]
fn exp_011_years_are_counted_by_anniversary_not_by_365_days() {
    // 1 January 2024 to 31 December 2024 is 365 days, inside a leap year: not yet a full year.
    assert_eq!(
        printed(r#"years_between(date("2024-01-01"), date("2024-12-31"))"#),
        "0"
    );
    // 1 March 2023 to 29 February 2024 is 365 days: not yet a full year either.
    assert_eq!(
        printed(r#"years_between(date("2023-03-01"), date("2024-02-29"))"#),
        "0"
    );
    // Ten years with three leap days: full on the tenth anniversary, not three days before.
    assert_eq!(
        printed(r#"years_between(date("2017-06-10"), date("2027-06-09"))"#),
        "9"
    );
    assert_eq!(
        printed(r#"years_between(date("2017-06-10"), date("2027-06-10"))"#),
        "10"
    );
}

#[test]
fn dates_are_read_and_printed_exactly() {
    for good in ["0001-01-01", "2024-02-29", "9999-12-31", "2027-01-01"] {
        assert_eq!(Date::parse(good).unwrap().to_string(), good);
    }
    for bad in [
        "2027-02-29",
        "2027-13-01",
        "2027-00-10",
        "2027-1-1",
        "27-01-01",
        "2027/01/01",
        "0000-01-01",
        "",
    ] {
        assert!(Date::parse(bad).is_err(), "{bad:?} was read");
    }
}

#[test]
fn a_date_of_text_that_is_not_a_date_is_refused_when_saved_or_when_run() {
    let message = support::refused(r#"date < date("2027-02-30")"#);
    assert!(message.contains("2027-02-30"), "{message}");
    assert!(message.contains("column 8"), "{message}");
    let mut given = facts();
    given.insert("unit_name".to_string(), text("not a date"));
    let error = checked("date(unit_name) > date")
        .evaluate(&given, &rows(), &Limits::default())
        .unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::NotADate, "{error}");
}

// ---------------------------------------------------------------- EXP-012: a lookup with no row

#[test]
fn exp_012_a_lookup_with_no_row_is_an_error_never_a_value() {
    let error = failed(r#"lookup(leave_days, "Z").days"#);
    assert_eq!(error.kind, EvalErrorKind::NoRow);
    assert!(error.to_string().contains("leave_days"), "{error}");
    assert!(error.to_string().contains(r#""Z""#), "{error}");
    let error = failed("lookup(gst, 2026).rate > 0");
    assert_eq!(error.kind, EvalErrorKind::NoRow, "{error}");
}

#[test]
fn two_rows_for_one_key_are_an_error_never_a_choice() {
    let mut given = rows();
    given
        .get_mut("leave_days")
        .unwrap()
        .push(row(vec![text("B")], "days", number("99")));
    let error = checked("lookup(leave_days, grade).days")
        .evaluate(&facts(), &given, &Limits::default())
        .unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::TwoRows, "{error}");
}

#[test]
fn a_table_the_caller_did_not_give_has_no_row() {
    let mut given = rows();
    given.remove("gst");
    let error = checked("lookup(gst, 2027).rate")
        .evaluate(&facts(), &given, &Limits::default())
        .unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::NoRow, "{error}");
}

// ---------------------------------------------------------------- EXP-013: division by zero

#[test]
fn exp_013_division_by_zero_is_an_error_with_its_place() {
    for (expression, column) in [
        ("quantity / 0", 1),
        ("amount / 0.00", 1),
        ("1 + quantity / (quantity - 12)", 5),
        ("lines.sum(l, l.amount / (l.quantity - 1))", 14),
    ] {
        let error = failed(expression);
        assert_eq!(error.kind, EvalErrorKind::DivisionByZero, "{expression}");
        assert_eq!(error.at.column, column, "{expression}: {error}");
        assert!(error.to_string().contains("division by zero"), "{error}");
    }
}

// ---------------------------------------------------------------- the caller's facts

#[test]
fn a_fact_not_given_or_of_the_wrong_type_is_an_error_never_a_value() {
    let mut given = facts();
    given.remove("quantity");
    let error = checked("quantity > 1")
        .evaluate(&given, &rows(), &Limits::default())
        .unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::MissingFact, "{error}");

    let mut given = facts();
    given.insert("amount".to_string(), support::money("USD", "5.00"));
    let error = checked("amount > 1")
        .evaluate(&given, &rows(), &Limits::default())
        .unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::WrongFact, "{error}");

    let mut given = facts();
    given.insert("quantity".to_string(), text("12"));
    let error = checked("quantity > 1")
        .evaluate(&given, &rows(), &Limits::default())
        .unwrap_err();
    assert_eq!(error.kind, EvalErrorKind::WrongFact, "{error}");
}

#[test]
fn and_and_or_stop_at_the_side_that_decides() {
    assert_eq!(
        value("quantity > 100 && quantity / 0 > 1"),
        Value::Bool(false)
    );
    assert_eq!(value("quantity > 1 || quantity / 0 > 1"), Value::Bool(true));
    assert_eq!(printed("quantity > 1 ? 1 : quantity / 0"), "1");
}
