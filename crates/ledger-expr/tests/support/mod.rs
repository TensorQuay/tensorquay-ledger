//! The fixed schema, facts and rate rows that the tests of task 3 share (M5 design, "Task 3 in detail").
//!
//! One shop's command, as the gate will give it: an amount in SGD, a fee in USD, a quantity, a rate, the unit, the
//! actor, three lines (and a list of none), two dates and a grade; and two rate tables, leave days by grade and GST
//! by year.

#![allow(dead_code)]

use std::collections::BTreeMap;

use ledger_expr::{
    Checked, Date, Decimal, EvalError, Facts, Limits, Row, Rows, Schema, Table, Type, Value, check,
};

pub fn sgd() -> Type {
    Type::money("SGD", 2)
}

pub fn line_fields() -> BTreeMap<String, Type> {
    BTreeMap::from([
        ("account".to_string(), Type::Text),
        ("item".to_string(), Type::Text),
        ("quantity".to_string(), Type::Number),
        ("amount".to_string(), sgd()),
    ])
}

pub fn schema() -> Schema {
    Schema::new()
        .fact("amount", sgd())
        .fact("fee_usd", Type::money("USD", 2))
        .fact("quantity", Type::Number)
        .fact("rate", Type::Number)
        .fact("unit_name", Type::Text)
        .fact("grade", Type::Text)
        .fact("date", Type::Date)
        .fact("join_date", Type::Date)
        .fact(
            "actor",
            Type::Record(BTreeMap::from([
                ("kind".to_string(), Type::Text),
                ("roles".to_string(), Type::List(Box::new(Type::Text))),
            ])),
        )
        .fact("lines", Type::Records(line_fields()))
        .fact("no_lines", Type::Records(line_fields()))
        .table(
            "leave_days",
            Table::new()
                .key("grade", Type::Text)
                .value("days", Type::Number),
        )
        .table(
            "gst",
            Table::new()
                .key("year", Type::Number)
                .value("rate", Type::Number),
        )
}

pub fn number(text: &str) -> Value {
    Value::Number(Decimal::parse(text).unwrap())
}

pub fn money(code: &str, text: &str) -> Value {
    Value::Money {
        amount: Decimal::parse(text).unwrap(),
        currency: code.to_string(),
    }
}

pub fn text(value: &str) -> Value {
    Value::Text(value.to_string())
}

pub fn date(value: &str) -> Value {
    Value::Date(Date::parse(value).unwrap())
}

pub fn line(item: &str, quantity: &str, amount: &str) -> BTreeMap<String, Value> {
    BTreeMap::from([
        ("account".to_string(), text("sales")),
        ("item".to_string(), text(item)),
        ("quantity".to_string(), number(quantity)),
        ("amount".to_string(), money("SGD", amount)),
    ])
}

pub fn facts() -> Facts {
    Facts::from([
        ("amount".to_string(), money("SGD", "1234.50")),
        ("fee_usd".to_string(), money("USD", "20.00")),
        ("quantity".to_string(), number("12")),
        ("rate".to_string(), number("0.075")),
        ("unit_name".to_string(), text("Bugis")),
        ("grade".to_string(), text("B")),
        ("date".to_string(), date("2027-01-01")),
        ("join_date".to_string(), date("2025-03-15")),
        (
            "actor".to_string(),
            Value::Record(BTreeMap::from([
                ("kind".to_string(), text("person")),
                (
                    "roles".to_string(),
                    Value::List(vec![text("accountant"), text("approver")]),
                ),
            ])),
        ),
        (
            "lines".to_string(),
            Value::Records(vec![
                line("tea", "2", "10.00"),
                line("cake", "1", "4.50"),
                line("tea", "3", "15.00"),
            ]),
        ),
        ("no_lines".to_string(), Value::Records(Vec::new())),
    ])
}

pub fn row(keys: Vec<Value>, name: &str, value: Value) -> Row {
    Row {
        keys,
        values: BTreeMap::from([(name.to_string(), value)]),
    }
}

pub fn rows() -> Rows {
    Rows::from([
        (
            "leave_days".to_string(),
            vec![
                row(vec![text("A")], "days", number("14")),
                row(vec![text("B")], "days", number("15")),
                row(vec![text("C")], "days", number("17")),
            ],
        ),
        (
            "gst".to_string(),
            vec![row(vec![number("2027")], "rate", number("0.09"))],
        ),
    ])
}

pub fn checked(expression: &str) -> Checked {
    check(expression, &schema(), &Limits::default())
        .unwrap_or_else(|error| panic!("{expression:?} is refused: {error}"))
}

pub fn refused(expression: &str) -> String {
    match check(expression, &schema(), &Limits::default()) {
        Ok(checked) => panic!("{expression:?} was accepted, of type {:?}", checked.ty()),
        Err(error) => error.to_string(),
    }
}

pub fn value(expression: &str) -> Value {
    checked(expression)
        .evaluate(&facts(), &rows(), &Limits::default())
        .unwrap_or_else(|error| panic!("{expression:?} did not evaluate: {error}"))
}

pub fn printed(expression: &str) -> String {
    value(expression).to_string()
}

pub fn failed(expression: &str) -> EvalError {
    match checked(expression).evaluate(&facts(), &rows(), &Limits::default()) {
        Ok(value) => panic!("{expression:?} evaluated to {value}"),
        Err(error) => error,
    }
}
