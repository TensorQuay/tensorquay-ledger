//! Tests of the type check (milestone M5, task 3): a type error (EXP-002), money of two currencies (EXP-008), a fact
//! that does not exist (EXP-014), the fixed set of functions, what a checked tree reads, and its words with types.
//! Written before the code.

mod support;

use std::collections::BTreeSet;

use ledger_expr::{Limits, Schema, Type, check};
use support::{checked, refused, schema};

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| item.to_string()).collect()
}

// ---------------------------------------------------------------- EXP-002: a type error

#[test]
fn exp_002_a_number_compared_with_text_is_refused_with_its_place() {
    let message = refused(r#"quantity > "500""#);
    assert!(message.starts_with("line 1, column 1:"), "{message}");
    assert!(
        message.contains("a number") && message.contains("text"),
        "{message}"
    );

    let message = refused("quantity > 1 &&\n  unit_name < 5");
    assert!(message.starts_with("line 2, column 3:"), "{message}");
}

#[test]
fn exp_002_each_operator_takes_only_its_types() {
    for (expression, words) in [
        (r#"unit_name + "x""#, "text"),
        (r#"unit_name < "C""#, "text"),
        ("quantity && true", "a number"),
        ("!quantity", "a number"),
        ("-unit_name", "text"),
        ("quantity ? 1 : 2", "a number"),
        (r#"quantity > 1 ? 1 : "one""#, "text"),
        ("date + 1", "a date"),
        ("lines == lines", "records"),
        ("actor.roles == actor.roles", "a list"),
        ("quantity in quantity", "a number"),
        (r#"quantity in ["1"]"#, "text"),
        ("[1, \"one\"]", "text"),
        ("true < false", "true or false"),
    ] {
        let message = refused(expression);
        assert!(
            message.contains(words),
            "{expression}: {message} does not name {words:?}"
        );
    }
}

#[test]
fn exp_002_the_type_of_each_kind_of_expression() {
    for (expression, ty) in [
        ("1 + 2", Type::Number),
        ("amount + 1", support::sgd()),
        ("amount * rate", support::sgd()),
        ("amount / amount", Type::Number),
        ("quantity > 1", Type::Bool),
        (r#"quantity > 1 ? "a" : "b""#, Type::Text),
        (r#"date("2027-01-01")"#, Type::Date),
        ("years_between(join_date, date)", Type::Number),
        ("lines.sum(l, l.amount)", support::sgd()),
        ("lines.count()", Type::Number),
        (
            "lines.min(l, l.item == \"tea\" ? l.quantity : 0)",
            Type::Number,
        ),
        ("lookup(leave_days, grade).days", Type::Number),
        ("actor.roles", Type::List(Box::new(Type::Text))),
        ("[1, 2]", Type::List(Box::new(Type::Number))),
    ] {
        assert_eq!(checked(expression).ty(), &ty, "{expression}");
    }
}

// ---------------------------------------------------------------- EXP-008: money of two currencies

#[test]
fn exp_008_two_currencies_never_meet() {
    for expression in [
        "amount > fee_usd",
        "amount + fee_usd",
        "amount - fee_usd",
        "amount == fee_usd",
        "quantity > 1 ? amount : fee_usd",
        "amount in [fee_usd]",
        "min(amount, fee_usd)",
        "max(fee_usd, amount)",
        "amount / fee_usd",
        "lines.sum(l, l.amount) > fee_usd",
    ] {
        let message = refused(expression);
        assert!(
            message.contains("SGD") && message.contains("USD"),
            "{expression}: {message}"
        );
        assert!(message.starts_with("line 1, column "), "{message}");
    }
}

#[test]
fn a_written_number_takes_the_currency_beside_it_and_must_fit_its_places() {
    assert_eq!(checked("amount > 500.00").ty(), &Type::Bool);
    assert_eq!(checked("amount > 500").ty(), &Type::Bool);
    assert_eq!(checked("500 < amount").ty(), &Type::Bool);
    assert_eq!(checked("min(amount, 1000)").ty(), &support::sgd());
    assert_eq!(checked("amount - -5").ty(), &support::sgd());
    let message = refused("amount > 500.001");
    assert!(
        message.contains("SGD") && message.contains("2 places"),
        "{message}"
    );
    assert!(message.contains("column 10"), "{message}");
}

#[test]
fn a_number_fact_beside_money_is_refused_and_so_are_products_of_money() {
    for expression in [
        "amount > quantity",
        "amount + rate",
        "amount * amount",
        "quantity / amount",
        "quantity > 1 ? amount : quantity",
    ] {
        let message = refused(expression);
        assert!(message.contains("SGD"), "{expression}: {message}");
    }
}

// ---------------------------------------------------------------- EXP-014: a fact that does not exist

#[test]
fn exp_014_an_unknown_fact_is_refused_with_the_facts_it_may_use() {
    let message = refused("amout > 5");
    assert!(message.starts_with("line 1, column 1:"), "{message}");
    assert!(message.contains("`amout`"), "{message}");
    assert!(
        message.contains(
            "actor, amount, date, fee_usd, grade, join_date, lines, no_lines, quantity, rate, unit_name"
        ),
        "{message}"
    );
}

#[test]
fn an_unknown_field_table_or_function_is_refused_with_what_there_is() {
    let message = refused("lines.sum(l, l.amout)");
    assert!(message.contains("`amout`"), "{message}");
    assert!(
        message.contains("account, amount, item, quantity"),
        "{message}"
    );
    assert!(message.contains("column 14"), "{message}");

    let message = refused("actor.name == \"x\"");
    assert!(message.contains("kind, roles"), "{message}");

    let message = refused("lookup(leave, grade).days");
    assert!(
        message.contains("`leave`") && message.contains("gst, leave_days"),
        "{message}"
    );

    let message = refused("lookup(leave_days, grade).hours");
    assert!(
        message.contains("`hours`") && message.contains("days"),
        "{message}"
    );

    let message = refused("sqrt(quantity)");
    assert!(message.contains("`sqrt`"), "{message}");

    let message = refused("lines.average(l, l.amount)");
    assert!(message.contains("`average`"), "{message}");
}

#[test]
fn each_function_takes_its_count_and_types_of_arguments() {
    for expression in [
        "date(1)",
        "date(\"2027-01-01\", \"x\")",
        "years_between(date)",
        "days_between(date, 1)",
        "lookup(leave_days)",
        "lookup(leave_days, 1).days",
        "lookup(leave_days, grade, grade).days",
        "lookup(grade, grade)",
        "round(quantity)",
        "round(quantity, quantity)",
        "round(quantity, 19)",
        "round(quantity, 1.5)",
        "round(unit_name, 2)",
        "min(quantity)",
        "max(quantity, unit_name)",
        "lines.sum(l)",
        "lines.sum(l, l.item)",
        "lines.count(l)",
        "lines.count(l, l.quantity)",
        "lines.all(l, l.amount)",
        "lines.min(l, l.item)",
        "lines.sum(1, 2)",
        "quantity.sum(l, l)",
        "actor.sum(l, l)",
    ] {
        let message = refused(expression);
        assert!(
            message.starts_with("line 1, column "),
            "{expression}: {message}"
        );
    }
}

#[test]
fn the_variable_of_a_function_over_lines_is_its_own() {
    let message = refused("lines.sum(amount, amount)");
    assert!(
        message.contains("`amount`") && message.contains("fact"),
        "{message}"
    );
    let message = refused("lines.sum(l, l.amount) > l.amount");
    assert!(message.contains("`l`"), "{message}");
    assert_eq!(
        checked("lines.sum(l, l.amount) + lines.sum(l, l.amount)").ty(),
        &support::sgd()
    );
}

#[test]
fn an_empty_list_stands_only_on_the_right_of_in() {
    assert_eq!(checked("unit_name in []").ty(), &Type::Bool);
    let message = refused("[]");
    assert!(message.contains("empty list"), "{message}");
}

// ---------------------------------------------------------------- what a checked tree reads, and its words

#[test]
fn a_checked_tree_names_the_facts_and_tables_it_reads() {
    let tree = checked(
        "amount > 500.00 && lines.sum(l, l.amount) > 0 && actor.kind == \"person\" && lookup(leave_days, grade).days > 1",
    );
    assert_eq!(
        tree.facts_read(),
        &set(&["actor.kind", "amount", "grade", "lines", "lines.amount"])
    );
    assert_eq!(tree.tables_read(), &set(&["leave_days"]));
    assert_eq!(checked("1 + 2").facts_read(), &set(&[]));
}

#[test]
fn the_words_of_a_checked_tree_name_the_currency() {
    assert_eq!(
        checked("amount > 500.00").words(),
        "the amount is over SGD 500.00"
    );
    assert_eq!(
        checked("amount < 2000").words(),
        "the amount is under SGD 2000.00"
    );
    assert_eq!(
        checked("quantity > 500").words(),
        "the quantity is over 500",
        "a plain number stays plain"
    );
    assert_eq!(
        checked("lines.any(l, l.amount >= 100)").words(),
        "for some line, the line's amount is at least SGD 100.00"
    );
}

#[test]
fn a_parse_error_comes_through_the_check_with_its_place() {
    let message = refused("quantity >");
    assert!(message.starts_with("line 1, column 11:"), "{message}");
    let small = Limits {
        max_nodes: 2,
        ..Limits::default()
    };
    assert!(check("1 + 2", &schema(), &small).is_err());
}

#[test]
fn a_schema_with_no_facts_lists_none() {
    let message = match check("x > 1", &Schema::new(), &Limits::default()) {
        Ok(_) => panic!("accepted"),
        Err(error) => error.to_string(),
    };
    assert!(
        message.contains("`x`") && message.contains("no facts"),
        "{message}"
    );
}

/// Days are before and after, not under and over; today is no "the today" (M8).
#[test]
fn days_are_said_as_days() {
    for (condition, words) in [
        ("date < join_date", "the day is before the join date"),
        ("date <= join_date", "the day is on or before the join date"),
        ("date > join_date", "the day is after the join date"),
        ("date >= join_date", "the day is on or after the join date"),
        ("quantity < 3", "the quantity is under 3"),
        ("true", "always"),
        ("false", "never"),
    ] {
        assert_eq!(checked(condition).words(), words, "{condition}");
    }
    assert_eq!(
        checked("date < join_date").to_satisfy().as_deref(),
        Some("the day would have to be on or after the join date")
    );
}
