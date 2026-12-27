//! Tests of the report builder (milestone M7, task 5: cases RPT-009 and RPT-010 as far as a function can show them).
//! Written before the code, from `docs/design/m7-shared-services.md`, "Task 5 in detail", and decision 0013.
//!
//! As these tests use it:
//!   ledger_control::reports::Model::from_json(value) -> the model as the gate reads it: its subjects, each with its
//!     view, its columns for the day, the unit and the dimensions, its measures and its groupings; and the business's
//!     dimensions.
//!   Question::parse(inputs) -> the question, or every fault of its form at once.
//!   build(model, question, business) -> Statement { sql, binds, columns, limit, .. }, or every fault at once.
//!   No database and no clock: a model and a question in, SQL text and its binds out.

use ledger_control::reports::{Model, Question, Statement, build, check_measure};
use serde_json::{Map, Value, json};

const BUSINESS: &str = "00000000-0000-7000-8000-000000000001";
/// Every period of these tests is over by then, but where a test gives a day of its own.
const TODAY: &str = "2099-06-30";

fn model() -> Model {
    Model::from_json(&json!({
        "subjects": [{
            "code": "journal_line",
            "view": "journal_line",
            "day_column": "day",
            "unit_column": "units",
            "dims_column": "dims",
            "measures": [
                {"code": "amount_total", "version": 1, "aggregate": "sum", "column": "amount_minor", "sign": "any", "value_kind": "money"},
                {"code": "amount_in", "version": 1, "aggregate": "sum", "column": "amount_minor", "sign": "positive", "value_kind": "money"},
                {"code": "amount_out", "version": 1, "aggregate": "sum", "column": "amount_minor", "sign": "negative", "value_kind": "money"},
                {"code": "quantity_total", "version": 2, "aggregate": "sum", "column": "quantity", "sign": "any", "value_kind": "quantity"},
                {"code": "line_count", "version": 1, "aggregate": "count", "column": null, "sign": "any", "value_kind": "number"}
            ],
            "groupings": [
                {"code": "account", "kind": "column", "column": "account"},
                {"code": "party", "kind": "column", "column": "party"},
                {"code": "currency", "kind": "column", "column": "currency"},
                {"code": "unit", "kind": "unit", "column": "units"},
                {"code": "day", "kind": "day", "column": "day"},
                {"code": "month", "kind": "month", "column": "day"},
                {"code": "year", "kind": "year", "column": "day"}
            ]
        }],
        "dimensions": ["channel"]
    }))
    .unwrap()
}

fn question(inputs: Value) -> Question {
    Question::parse(inputs.as_object().unwrap()).unwrap_or_else(|faults| panic!("{faults:?}"))
}

fn built(inputs: Value) -> Statement {
    build(&model(), &question(inputs), BUSINESS, TODAY)
        .unwrap_or_else(|faults| panic!("{faults:?}"))
}

fn faults(inputs: Value) -> Vec<String> {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    match Question::parse(&inputs) {
        Err(faults) => faults,
        Ok(question) => build(&model(), &question, BUSINESS, TODAY)
            .err()
            .unwrap_or_default(),
    }
}

fn has(faults: &[String], words: &[&str]) {
    assert!(
        faults
            .iter()
            .any(|fault| words.iter().all(|word| fault.contains(word))),
        "no fault says {words:?}: {faults:#?}"
    );
}

fn codes(statement: &Statement) -> Vec<&str> {
    statement
        .columns
        .iter()
        .map(|column| column.code.as_str())
        .collect()
}

#[test]
fn a_question_is_one_statement_made_of_the_model_s_names() {
    let made =
        built(json!({"measures": ["amount_total"], "group_by": ["account"], "period": "2027-01"}));
    // the columns of the answer: the groupings as asked, the currency a money measure brings, then the measures
    assert_eq!(codes(&made), vec!["account", "currency", "amount_total"]);
    assert_eq!(made.subject, "journal_line");
    // the names are the model's, each quoted; the view is in the schema reporting
    assert!(
        made.sql.contains("from reporting.\"journal_line\""),
        "{}",
        made.sql
    );
    assert!(made.sql.contains("sum(l.\"amount_minor\")"), "{}", made.sql);
    assert!(made.sql.contains("l.\"account\""), "{}", made.sql);
    // the business and the period are binds
    assert_eq!(made.binds, vec![BUSINESS, "2027-01-01", "2027-01-31"]);
    assert_eq!(
        made.period,
        (
            Some("2027-01-01".to_string()),
            Some("2027-01-31".to_string())
        )
    );
    // 1,000 rows unless asked; the statement asks for one more, to say whether there are more
    assert_eq!(made.limit, 1000);
    assert!(made.sql.trim_end().ends_with("limit 1001"), "{}", made.sql);
    // each measure with its version and its definition in words
    let measure = made.columns[2].measure.as_ref().unwrap();
    assert_eq!(
        (measure.version, measure.definition.as_str()),
        (1, "the sum of amount_minor")
    );
    assert_eq!(
        built(json!({"measures": ["quantity_total"]})).columns[0]
            .measure
            .as_ref()
            .unwrap()
            .version,
        2
    );
}

#[test]
fn a_measure_is_its_aggregate_its_column_and_its_sign() {
    let made = built(json!({"measures": ["amount_in", "amount_out", "line_count"]}));
    assert!(
        made.sql
            .contains("sum(l.\"amount_minor\") filter (where l.\"amount_minor\" > 0)"),
        "{}",
        made.sql
    );
    assert!(
        made.sql
            .contains("-sum(l.\"amount_minor\") filter (where l.\"amount_minor\" < 0)"),
        "{}",
        made.sql
    );
    assert!(made.sql.contains("count(*)"), "{}", made.sql);
    let words: Vec<&str> = made
        .columns
        .iter()
        .filter_map(|c| c.measure.as_ref())
        .map(|m| m.definition.as_str())
        .collect();
    assert_eq!(
        words,
        vec![
            "the sum of amount_minor above zero",
            "the sum of amount_minor below zero, given above zero",
            "how many lines"
        ]
    );
    // a money measure brings its currency, once, and only when it is not asked for
    assert_eq!(
        codes(&made),
        vec!["currency", "amount_in", "amount_out", "line_count"]
    );
    assert_eq!(
        codes(&built(
            json!({"measures": ["amount_total"], "group_by": ["currency", "account"]})
        )),
        vec!["currency", "account", "amount_total"]
    );
    assert_eq!(
        codes(&built(json!({"measures": ["line_count"]}))),
        vec!["line_count"]
    );
    // a quantity keeps its four places, also when it sums nothing; money and a count are whole numbers
    assert!(
        built(json!({"measures": ["quantity_total"]}))
            .sql
            .contains("coalesce(sum(l.\"quantity\"), 0)::numeric(28, 4)::text")
    );
    assert!(
        built(json!({"measures": ["amount_total"]}))
            .sql
            .contains("coalesce(sum(l.\"amount_minor\"), 0)::text")
    );
    // a measure of a column counts only the lines that have it: a quantity line says nothing of an amount
    let money = built(json!({"measures": ["amount_total"]}));
    assert!(
        money.sql.contains("l.\"amount_minor\" is not null"),
        "{}",
        money.sql
    );
    assert!(
        !built(json!({"measures": ["amount_total", "line_count"]}))
            .sql
            .contains("is not null")
    );
}

#[test]
fn rpt_009_every_value_is_a_bind_and_never_text_of_the_statement() {
    let hostile = "x'; drop table kernel.event; --";
    let made = built(json!({"measures": ["line_count"], "group_by": ["account"],
                            "where": format!("account = \"{hostile}\"")}));
    assert!(!made.sql.contains("drop"), "{}", made.sql);
    assert!(
        !made.sql.contains('\''),
        "no literal text at all: {}",
        made.sql
    );
    assert_eq!(made.binds, vec![BUSINESS, hostile]);
    // in a list, between two, in a dimension's value, in a unit's code: all binds
    let made = built(json!({"measures": ["line_count"],
        "where": "account in A, \"B; C\", \"say \"\"hi\"\"\"; day between 2027-01-05 and 2027-01-09; channel = \"web' or 1=1\"; unit = \"RETAIL'--\""}));
    assert_eq!(
        made.binds,
        vec![
            BUSINESS,
            "A",
            "B; C",
            "say \"hi\"",
            "2027-01-05",
            "2027-01-09",
            "channel",
            "web' or 1=1",
            "RETAIL'--"
        ]
    );
    assert!(!made.sql.contains('\''), "{}", made.sql);
    assert!(!made.sql.contains("web"), "{}", made.sql);
    // the filters are given back as they were read
    assert_eq!(made.filters.len(), 4);
    assert_eq!(
        (
            made.filters[0].grouping.as_str(),
            made.filters[0].operator.as_str(),
            made.filters[0].values.len()
        ),
        ("account", "in", 3)
    );
    // a dimension's own code is a bind too: it is data of the business, not a name of the model
    let by_channel = built(json!({"measures": ["line_count"], "group_by": ["channel"]}));
    assert_eq!(by_channel.binds, vec![BUSINESS, "channel"]);
    assert!(!by_channel.sql.contains("channel"), "{}", by_channel.sql);
}

#[test]
fn rpt_010_every_unknown_code_is_named_at_once() {
    let said = faults(
        json!({"measures": ["amount_total", "profit", "margin"], "group_by": ["account", "colour"],
                             "where": "shelf = A1"}),
    );
    has(&said, &["measure", "profit"]);
    has(&said, &["measure", "margin"]);
    has(&said, &["grouping", "colour"]);
    has(&said, &["grouping", "shelf"]);
    assert_eq!(said.len(), 4, "{said:#?}");
    // no measure at all; a measure asked twice; a grouping asked twice
    has(&faults(json!({"measures": []})), &["at least one measure"]);
    has(&faults(json!({})), &["at least one measure"]);
    has(
        &faults(json!({"measures": ["line_count", "line_count"]})),
        &["line_count", "twice"],
    );
    has(
        &faults(json!({"measures": ["line_count"], "group_by": ["account", "account"]})),
        &["account", "twice"],
    );
}

#[test]
fn a_filter_reads_as_equals_in_or_between_and_says_why_when_it_does_not() {
    for (text, words) in [
        ("account", vec!["account", "="]),
        ("account == CASH", vec!["account"]),
        ("account = ", vec!["account", "value"]),
        ("account in ", vec!["account", "value"]),
        ("day between 2027-01-05", vec!["between", "two"]),
        ("day between 2027-01-05 and", vec!["between", "two"]),
        ("account = \"CASH", vec!["quote"]),
        ("unit between A and B", vec!["unit", "between"]),
        ("account = A B", vec!["account", "quotes"]),
    ] {
        let said = faults(json!({"measures": ["line_count"], "where": text}));
        has(&said, &words);
    }
    // spaces and empty parts between semicolons are nothing
    let made =
        built(json!({"measures": ["line_count"], "where": " account = CASH ;; party=P-1 ; "}));
    assert_eq!(made.binds, vec![BUSINESS, "CASH", "P-1"]);
    assert_eq!(made.filters[1].operator, "=");
}

#[test]
fn a_period_is_a_year_a_month_a_day_or_two_of_them() {
    let period = |text: &str| built(json!({"measures": ["line_count"], "period": text})).period;
    let some = |a: &str, b: &str| (Some(a.to_string()), Some(b.to_string()));
    assert_eq!(period("2027"), some("2027-01-01", "2027-12-31"));
    assert_eq!(period("2027-02"), some("2027-02-01", "2027-02-28"));
    assert_eq!(period("2028-02"), some("2028-02-01", "2028-02-29"));
    assert_eq!(period("2027-01-15"), some("2027-01-15", "2027-01-15"));
    assert_eq!(period("2027-01..2027-03"), some("2027-01-01", "2027-03-31"));
    assert_eq!(
        period("2027-01-10..2027-01-20"),
        some("2027-01-10", "2027-01-20")
    );
    // either side may be left out: a balance as of a day is everything up to it
    assert_eq!(
        period("..2027-01-31"),
        (None, Some("2027-01-31".to_string()))
    );
    assert_eq!(period("2027-01.."), (Some("2027-01-01".to_string()), None));
    let up_to = built(json!({"measures": ["line_count"], "period": "..2027-01-31"}));
    assert_eq!(up_to.binds, vec![BUSINESS, "2027-01-31"]);
    // no period: everything
    assert_eq!(
        built(json!({"measures": ["line_count"]})).period,
        (None, None)
    );
    for text in [
        "January",
        "2027-13",
        "2027-02-30",
        "2027-03..2027-01",
        "..",
        "2027-1",
        "27-01-01",
    ] {
        has(
            &faults(json!({"measures": ["line_count"], "period": text})),
            &["period", text],
        );
    }
}

/// RPT-023: beside the days a question asks for stands a bound on the moments they lie in, in the one form that goes below the
/// views' barrier, `timestamptz` with `timestamptz`; and none where a view gives only the day.
#[test]
fn rpt_023_a_period_bounds_the_moments_it_lies_in() {
    let mut read = serde_json::to_value(json!({"subjects": [{
        "code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units", "at_column": "at",
        "measures": [{"code": "line_count", "version": 1, "aggregate": "count", "column": null, "sign": "any", "value_kind": "number"}],
        "groupings": []}], "dimensions": []}))
    .unwrap();
    let ask = |read: &Value, period: &str| {
        let model = Model::from_json(read).unwrap();
        let asked = question(json!({"measures": ["line_count"], "period": period}));
        build(&model, &asked, BUSINESS, "2027-06-30").unwrap()
    };
    let both = ask(&read, "2027-01");
    for bound in [
        "l.\"at\" >= ($4::date - 2)::timestamptz",
        "l.\"at\" < ($5::date + 3)::timestamptz",
    ] {
        assert!(both.sql.contains(bound), "{bound}: {}", both.sql);
    }
    assert_eq!(
        both.binds[1..],
        ["2027-01-01", "2027-01-31", "2027-01-01", "2027-01-31"]
    );
    let open = ask(&read, "..2027-01-31");
    assert!(!open.sql.contains("\"at\" >="), "{}", open.sql);
    assert!(open.sql.contains("\"at\" <"), "{}", open.sql);
    // the page's other question, whether anything stands before the first day, reads nothing after it either
    let before = "l.\"day\" < $2::date and l.\"at\" < ($2::date + 3)::timestamptz";
    assert!(
        both.nothing_before.contains(before),
        "{}",
        both.nothing_before
    );
    read["subjects"][0]["at_column"] = Value::Null;
    let plain = ask(&read, "2027-01");
    assert!(!plain.sql.contains("timestamptz") && !plain.nothing_before.contains("timestamptz"));
}

#[test]
fn units_roll_up_to_a_depth_and_a_unit_s_filter_takes_all_under_it() {
    // the view gives the codes from the root down to the line's unit: its own is the last, depth 1 the second
    let alone = built(json!({"measures": ["line_count"], "group_by": ["unit"]}));
    assert!(
        alone.sql.contains("l.\"units\"[cardinality(l.\"units\")]"),
        "{}",
        alone.sql
    );
    let rolled = built(json!({"measures": ["line_count"], "group_by": ["unit"], "unit_level": 1}));
    assert!(
        rolled
            .sql
            .contains("l.\"units\"[least(2, cardinality(l.\"units\"))]"),
        "{}",
        rolled.sql
    );
    let under = built(json!({"measures": ["line_count"], "where": "unit in RETAIL, WHOLESALE"}));
    assert_eq!(
        under.sql.matches(" = any(l.\"units\")").count(),
        2,
        "{}",
        under.sql
    );
    assert_eq!(under.binds, vec![BUSINESS, "RETAIL", "WHOLESALE"]);
    for (inputs, words) in [
        (
            json!({"measures": ["line_count"], "unit_level": -1}),
            vec!["unit_level"],
        ),
        (
            json!({"measures": ["line_count"], "unit_level": "one"}),
            vec!["unit_level"],
        ),
        (
            json!({"measures": ["line_count"], "limit": 0}),
            vec!["limit", "10000"],
        ),
        (
            json!({"measures": ["line_count"], "limit": 10001}),
            vec!["limit", "10000"],
        ),
    ] {
        has(&faults(inputs), &words);
    }
    assert_eq!(
        built(json!({"measures": ["line_count"], "limit": 5})).limit,
        5
    );
}

#[test]
fn a_name_that_is_not_a_plain_word_never_reaches_the_statement() {
    // the tables check every name; the builder checks again, and refuses the whole model
    for (path, name) in [
        ("/subjects/0/view", "journal_line; drop table x"),
        ("/subjects/0/day_column", "day\" or \"1"),
        ("/subjects/0/measures/0/column", "amount_minor) from x --"),
        ("/subjects/0/groupings/0/column", "Account"),
        ("/subjects/0/measures/0/aggregate", "sum(1); select"),
        ("/subjects/0/measures/0/sign", "up"),
        ("/subjects/0/groupings/0/kind", "anything"),
    ] {
        let mut value = json!({
            "subjects": [{
                "code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units",
                "dims_column": "dims",
                "measures": [{"code": "amount_total", "version": 1, "aggregate": "sum", "column": "amount_minor", "sign": "any", "value_kind": "money"}],
                "groupings": [{"code": "account", "kind": "column", "column": "account"},
                              {"code": "currency", "kind": "column", "column": "currency"}]
            }],
            "dimensions": []
        });
        *value.pointer_mut(path).unwrap() = json!(name);
        let refused = Model::from_json(&value)
            .err()
            .unwrap_or_else(|| panic!("{path} = {name} was taken"));
        assert!(refused.contains(name), "{refused}");
    }
}

/// The model with a business measure: `avg_line`, version 3, to two places.
fn model_with(expression: &str, places: u64) -> Model {
    let mut value = json!({
        "subjects": [{
            "code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units",
            "dims_column": "dims",
            "measures": [
                {"code": "amount_total", "version": 1, "kind": "base", "aggregate": "sum", "column": "amount_minor", "sign": "any", "value_kind": "money"},
                {"code": "line_count", "version": 2, "kind": "base", "aggregate": "count", "column": null, "sign": "any", "value_kind": "number"},
                {"code": "quantity_total", "version": 1, "kind": "base", "aggregate": "sum", "column": "quantity", "sign": "any", "value_kind": "quantity"}
            ],
            "groupings": [{"code": "account", "kind": "column", "column": "account"},
                          {"code": "currency", "kind": "column", "column": "currency"}]
        }],
        "dimensions": []
    });
    value["subjects"][0]["measures"].as_array_mut().unwrap().push(
        json!({"code": "avg_line", "version": 3, "kind": "business", "expression": expression, "places": places}),
    );
    Model::from_json(&value).unwrap()
}

fn texts(values: &[Option<&str>]) -> Vec<Option<String>> {
    values
        .iter()
        .map(|value| value.map(str::to_string))
        .collect()
}

#[test]
fn rpt_007_a_business_measure_is_worked_out_from_the_base_measures_it_reads() {
    let model = model_with("amount_total / line_count", 2);
    let asked = question(json!({"measures": ["avg_line"], "group_by": ["account"]}));
    let made = build(&model, &asked, BUSINESS, TODAY).unwrap_or_else(|faults| panic!("{faults:?}"));
    // the answer's columns are the question's own; the money it reads brings its currency
    assert_eq!(codes(&made), vec!["account", "currency", "avg_line"]);
    // the statement sums each base measure it reads, once
    assert_eq!(
        made.sql.matches("sum(l.\"amount_minor\")").count(),
        1,
        "{}",
        made.sql
    );
    assert_eq!(made.sql.matches("count(*)").count(), 1, "{}", made.sql);
    assert!(
        !made.sql.contains("avg_line") && !made.sql.contains('/'),
        "the expression never reaches SQL: {}",
        made.sql
    );
    // a row: the groupings, then what the database summed; money enters in its currency's major units (task 5g:
    // S$225.00 over four lines is S$56.25, not 5625.00); the value is rounded half to even to its places
    let (row, problems) = made.row(&texts(&[
        Some("CASH"),
        Some("SGD"),
        Some("22500"),
        Some("4"),
    ]));
    assert_eq!(
        Value::Object(row),
        json!({"account": "CASH", "currency": "SGD", "avg_line": "56.25"})
    );
    assert!(problems.is_empty(), "{problems:?}");
    let (row, _) = made.row(&texts(&[
        Some("SALES"),
        Some("SGD"),
        Some("-1000"),
        Some("3"),
    ]));
    assert_eq!(row["avg_line"], "-3.33");
    let (row, _) = made.row(&texts(&[Some("X"), Some("SGD"), Some("125"), Some("2")]));
    assert_eq!(row["avg_line"], "0.62", "0.625 rounds half to even");
    // it names what it used: its own version and expression, and each base measure with its version
    let used = made.columns[2].measure.as_ref().unwrap();
    assert_eq!(
        (used.version, used.definition.as_str()),
        (3, "amount_total / line_count")
    );
    assert_eq!(
        used.uses,
        vec![
            ("amount_total".to_string(), 1),
            ("line_count".to_string(), 2)
        ]
    );
    assert!(made.columns[1].measure.is_none());

    // asked with the measures it reads, in any order: each is summed once, and the columns are in the order asked
    let asked = question(json!({"measures": ["line_count", "avg_line", "amount_total"]}));
    let made = build(&model, &asked, BUSINESS, TODAY).unwrap();
    assert_eq!(
        codes(&made),
        vec!["currency", "line_count", "avg_line", "amount_total"]
    );
    assert_eq!(made.sql.matches("count(*)").count(), 1, "{}", made.sql);
    let (row, _) = made.row(&texts(&[Some("SGD"), Some("4"), Some("22500")]));
    assert_eq!(
        Value::Object(row),
        json!({"currency": "SGD", "line_count": 4, "avg_line": "56.25", "amount_total": 22500})
    );
    // no places: a whole number
    let whole = build(
        &model_with("amount_total * 2 - line_count", 0),
        &question(json!({"measures": ["avg_line"]})),
        BUSINESS,
        TODAY,
    )
    .unwrap();
    assert_eq!(
        whole
            .row(&texts(&[Some("SGD"), Some("22500"), Some("4")]))
            .0["avg_line"],
        "446"
    );
}

/// RPT-015 (task 5g): money enters a business measure in its own currency's major units, by that currency's places;
/// a count and a base money measure are as summed; a row with money and no currency has no value, never a guess.
#[test]
fn rpt_015_a_business_measure_over_money_reads_in_its_currency() {
    let model = model_with("amount_total / line_count", 2);
    let asked = question(
        json!({"measures": ["amount_total", "avg_line", "line_count"], "group_by": ["account"]}),
    );
    let made = build(&model, &asked, BUSINESS, TODAY).unwrap_or_else(|faults| panic!("{faults:?}"));
    assert_eq!(
        codes(&made),
        vec![
            "account",
            "currency",
            "amount_total",
            "avg_line",
            "line_count"
        ]
    );
    // dollars: two places; the base money measure beside it stays whole minor units, the count as counted
    let (row, problems) = made.row(&texts(&[
        Some("CASH"),
        Some("SGD"),
        Some("22500"),
        Some("4"),
    ]));
    assert_eq!(
        Value::Object(row),
        json!({"account": "CASH", "currency": "SGD", "amount_total": 22500, "avg_line": "56.25", "line_count": 4})
    );
    assert!(problems.is_empty(), "{problems:?}");
    // the dong has no places: its minor unit is the dong, so nothing is divided
    let (row, _) = made.row(&texts(&[
        Some("CASH-VN"),
        Some("VND"),
        Some("1350000"),
        Some("4"),
    ]));
    assert_eq!(row["avg_line"], "337500.00");
    // the dinar has three
    let (row, _) = made.row(&texts(&[
        Some("CASH-BH"),
        Some("BHD"),
        Some("22500"),
        Some("4"),
    ]));
    assert_eq!(
        row["avg_line"], "5.62",
        "22.500 over four is 5.625, half to even"
    );
    // a margin over money and a number: in the currency's units, with no hundred written into it
    let model = model_with("amount_total - line_count", 2);
    let made = build(
        &model,
        &question(json!({"measures": ["avg_line"], "group_by": ["account"]})),
        BUSINESS,
        TODAY,
    )
    .unwrap();
    let (row, _) = made.row(&texts(&[
        Some("CASH"),
        Some("SGD"),
        Some("22500"),
        Some("4"),
    ]));
    assert_eq!(row["avg_line"], "221.00");

    // a subject whose rows bring no currency: money has no value there, and the answer says why
    let mut value = json!({
        "subjects": [{
            "code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units",
            "dims_column": "dims",
            "measures": [
                {"code": "amount_total", "version": 1, "kind": "base", "aggregate": "sum", "column": "amount_minor", "sign": "any", "value_kind": "money"},
                {"code": "line_count", "version": 2, "kind": "base", "aggregate": "count", "column": null, "sign": "any", "value_kind": "number"}
            ],
            "groupings": [{"code": "account", "kind": "column", "column": "account"}]
        }],
        "dimensions": []
    });
    value["subjects"][0]["measures"].as_array_mut().unwrap().push(
        json!({"code": "avg_line", "version": 3, "kind": "business", "expression": "amount_total / line_count", "places": 2}),
    );
    let model = Model::from_json(&value).unwrap();
    let made = build(
        &model,
        &question(json!({"measures": ["avg_line"], "group_by": ["account"]})),
        BUSINESS,
        TODAY,
    )
    .unwrap();
    assert_eq!(codes(&made), vec!["account", "avg_line"]);
    let (row, problems) = made.row(&texts(&[Some("CASH"), Some("22500"), Some("4")]));
    assert_eq!(row["avg_line"], Value::Null, "never read at two places");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].0, "avg_line");
    assert!(
        problems[0].1.contains("amount_total") && problems[0].1.contains("currency"),
        "{problems:?}"
    );
}

#[test]
fn a_row_a_measure_cannot_be_worked_out_for_has_no_value_and_says_why() {
    let model = model_with("amount_total / line_count", 2);
    let made = build(
        &model,
        &question(json!({"measures": ["avg_line", "line_count"], "group_by": ["account"]})),
        BUSINESS,
        TODAY,
    )
    .unwrap();
    // nothing to divide by: no value for that measure, and why; the row's other values stand
    let (row, problems) = made.row(&texts(&[Some("CASH"), Some("SGD"), Some("0"), Some("0")]));
    assert_eq!(
        Value::Object(row),
        json!({"account": "CASH", "currency": "SGD", "avg_line": null, "line_count": 0})
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].0, "avg_line");
    assert!(problems[0].1.contains("zero"), "{problems:?}");
    // a base measure with no value at all (a row of the database: the groupings, line_count as asked, then the
    // amount_total the business measure reads)
    let (row, problems) = made.row(&texts(&[Some("CASH"), Some("SGD"), Some("2"), None]));
    assert_eq!(row["avg_line"], Value::Null);
    assert!(problems[0].1.contains("amount_total"), "{problems:?}");
}

#[test]
fn rpt_008_a_business_measure_reads_base_measures_and_nothing_else() {
    let model = model_with("amount_total / line_count", 2);
    // what it reads, and of which subject
    let checked = check_measure(&model, "share", "amount_total / line_count * 100").unwrap();
    assert_eq!(checked.subject, "journal_line");
    assert_eq!(
        checked.uses,
        vec!["amount_total".to_string(), "line_count".to_string()]
    );
    assert_eq!(
        check_measure(&model, "double", "quantity_total + quantity_total")
            .unwrap()
            .uses,
        vec!["quantity_total".to_string()]
    );
    // a column, a table, a function that is not of the language, SQL: each is refused, and named
    for (expression, word) in [
        ("amount_minor * 2", "amount_minor"),
        ("kernel.event", "kernel"),
        ("pg_sleep(1)", "pg_sleep"),
        ("amount_total + (select 1)", "line 1"),
        ("amount_total; drop table kernel.event", "line 1"),
        ("record.grade", "record"),
        ("avg_line + 1", "avg_line"),
    ] {
        let refused = check_measure(&model, "mine", expression)
            .err()
            .unwrap_or_else(|| panic!("{expression} was taken"));
        assert!(refused.contains(word), "{expression}: {refused}");
    }
    // it is a number, and it reads at least one measure
    for (expression, word) in [
        ("amount_total > 0", "number"),
        ("\"text\"", "number"),
        ("1 + 2", "at least one measure"),
    ] {
        let refused = check_measure(&model, "mine", expression)
            .err()
            .unwrap_or_else(|| panic!("{expression} was taken"));
        assert!(refused.contains(word), "{expression}: {refused}");
    }
    // RPT-014: a base measure's code is the installer's; a code is a plain word
    for (code, word) in [
        ("amount_total", "installer"),
        ("line_count", "installer"),
        ("Avg Line", "plain word"),
        ("", "plain word"),
    ] {
        let refused = check_measure(&model, code, "amount_total / line_count")
            .err()
            .unwrap_or_else(|| panic!("{code} was taken"));
        assert!(refused.contains(word), "{code}: {refused}");
    }
    // its own code is free to define again: the next version
    check_measure(&model, "avg_line", "amount_total").unwrap();
}

#[test]
fn a_business_measure_whose_base_measure_is_gone_is_a_fault_when_it_is_asked() {
    // the model as it is after the installer retired line_count: the expression no longer checks
    let mut model = model_with("amount_total / line_count", 2);
    model.subjects[0]
        .measures
        .retain(|measure| measure.code != "line_count");
    let said = build(
        &model,
        &question(json!({"measures": ["avg_line"]})),
        BUSINESS,
        TODAY,
    )
    .unwrap_err();
    has(&said, &["avg_line", "line_count"]);
    // a model whose business measure has no expression, or places beyond six, is refused whole
    for (field, value) in [("expression", json!(null)), ("places", json!(7))] {
        let mut read = json!({"subjects": [{"code": "s", "view": "v", "day_column": "day", "unit_column": "units", "dims_column": null,
            "measures": [{"code": "m", "version": 1, "kind": "business", "expression": "1", "places": 2}], "groupings": []}], "dimensions": []});
        read["subjects"][0]["measures"][0][field] = value;
        assert!(Model::from_json(&read).is_err(), "{field}");
    }
}

/// The model with the business's fields: on parties a grade (public), a rating (cost) and an identity number
/// (personal); on items a brand (internal).
fn model_with_fields() -> Model {
    Model::from_json(&json!({
        "subjects": [{
            "code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units",
            "dims_column": "dims", "party_column": "party_id", "item_column": "item_id",
            "measures": [
                {"code": "line_count", "version": 1, "kind": "base", "aggregate": "count", "column": null, "sign": "any", "value_kind": "number"}
            ],
            "groupings": [{"code": "account", "kind": "column", "column": "account"}]
        }],
        "dimensions": ["channel"],
        "fields": [
            {"record_type": "party", "name": "grade", "class": "public"},
            {"record_type": "party", "name": "rating", "class": "cost"},
            {"record_type": "party", "name": "nric_last4", "class": "personal"},
            {"record_type": "item", "name": "brand", "class": "internal"}
        ]
    }))
    .unwrap()
}

fn with_fields(inputs: Value) -> Result<Statement, Vec<String>> {
    build(&model_with_fields(), &question(inputs), BUSINESS, TODAY)
}

#[test]
fn rpt_002_a_record_s_field_is_a_grouping_read_as_of_the_period_s_last_day() {
    let made = with_fields(json!({"measures": ["line_count"], "group_by": ["party.grade", "account"], "period": "2027-01..2027-06"})).unwrap();
    assert_eq!(codes(&made), vec!["party.grade", "account", "line_count"]);
    // the parties' fields as they stand on the period's last day, joined once on the subject's party column
    assert_eq!(
        made.sql
            .matches("left join control.record_fields_on(")
            .count(),
        1,
        "{}",
        made.sql
    );
    assert!(
        made.sql.contains("on f_party.record_id = l.\"party_id\""),
        "{}",
        made.sql
    );
    assert!(made.sql.contains("(f_party.fields ->> $"), "{}", made.sql);
    // the kind, the day and the field's name are binds, as a dimension's code is
    assert_eq!(
        made.binds,
        vec![
            BUSINESS,
            "party",
            "2027-06-30",
            "grade",
            "2027-01-01",
            "2027-06-30"
        ]
    );
    assert!(
        !made.sql.contains('\'') && !made.sql.contains("grade"),
        "{}",
        made.sql
    );
    assert_eq!(made.fields_on.as_deref(), Some("2027-06-30"));
    // what the asker must hold: each field with its class
    assert_eq!(
        made.needs,
        vec![("party.grade".to_string(), "public".to_string())]
    );

    // no end to the period: the day it is where the business is
    let today = with_fields(
        json!({"measures": ["line_count"], "group_by": ["party.grade"], "period": "2027-01.."}),
    )
    .unwrap();
    assert_eq!(
        today.binds,
        vec![BUSINESS, "party", TODAY, "grade", "2027-01-01"]
    );
    assert_eq!(today.fields_on.as_deref(), Some(TODAY));
    // while the period is running, the same day: not one still to come
    let running = question(
        json!({"measures": ["line_count"], "group_by": ["party.grade"], "period": "2027"}),
    );
    let running = build(&model_with_fields(), &running, BUSINESS, "2027-06-30").unwrap();
    assert_eq!(
        running.binds,
        vec![
            BUSINESS,
            "party",
            "2027-06-30",
            "grade",
            "2027-01-01",
            "2027-12-31"
        ]
    );
    assert_eq!(running.fields_on.as_deref(), Some("2027-06-30"));
    // a question with no field says nothing of fields
    let none = with_fields(json!({"measures": ["line_count"], "group_by": ["account"]})).unwrap();
    assert_eq!((none.fields_on.as_deref(), none.needs.len()), (None, 0));
    assert!(!none.sql.contains("record_fields_on"), "{}", none.sql);

    // two fields of a party: one join; a party's and an item's: one each, on its own column
    let two = with_fields(json!({"measures": ["line_count"], "group_by": ["party.grade", "party.rating", "item.brand"],
                                 "where": "party.grade in G2, G3; item.brand = Acme", "period": "..2027-06-30"}))
    .unwrap();
    assert_eq!(
        two.sql
            .matches("left join control.record_fields_on(")
            .count(),
        2,
        "{}",
        two.sql
    );
    assert!(
        two.sql.contains("on f_item.record_id = l.\"item_id\""),
        "{}",
        two.sql
    );
    assert_eq!(
        two.binds,
        vec![
            BUSINESS,
            "party",
            "2027-06-30",
            "grade",
            "rating",
            "item",
            "2027-06-30",
            "brand",
            "grade",
            "G2",
            "G3",
            "brand",
            "Acme",
            "2027-06-30"
        ]
    );
    assert_eq!(
        two.needs,
        vec![
            ("party.grade".to_string(), "public".to_string()),
            ("party.rating".to_string(), "cost".to_string()),
            ("item.brand".to_string(), "internal".to_string())
        ]
    );
    // a field only filtered on is needed too
    let filtered =
        with_fields(json!({"measures": ["line_count"], "where": "party.rating = A"})).unwrap();
    assert_eq!(
        filtered.needs,
        vec![("party.rating".to_string(), "cost".to_string())]
    );
    assert_eq!(codes(&filtered), vec!["line_count"]);
}

#[test]
fn a_field_that_is_not_one_or_is_personal_is_not_a_grouping() {
    has(
        &with_fields(json!({"measures": ["line_count"], "group_by": ["party.colour"]}))
            .unwrap_err(),
        &["grouping", "party.colour"],
    );
    has(
        &with_fields(json!({"measures": ["line_count"], "group_by": ["line.note"]})).unwrap_err(),
        &["grouping", "line.note"],
    );
    has(
        &with_fields(json!({"measures": ["line_count"], "where": "item.grade = G3"})).unwrap_err(),
        &["grouping", "item.grade"],
    );
    has(
        &with_fields(json!({"measures": ["line_count"], "group_by": ["party.nric_last4"]}))
            .unwrap_err(),
        &["party.nric_last4", "personal", "not a grouping"],
    );
    // a subject that has no column for the record's id cannot be grouped by its fields
    let mut read = json!({
        "subjects": [{"code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units", "dims_column": null,
            "measures": [{"code": "line_count", "version": 1, "kind": "base", "aggregate": "count", "column": null, "sign": "any", "value_kind": "number"}],
            "groupings": []}],
        "dimensions": [],
        "fields": [{"record_type": "party", "name": "grade", "class": "public"}]
    });
    let without = Model::from_json(&read).unwrap();
    has(
        &build(
            &without,
            &question(json!({"measures": ["line_count"], "group_by": ["party.grade"]})),
            BUSINESS,
            TODAY,
        )
        .unwrap_err(),
        &["journal_line", "party"],
    );
    // a name of the model that is not a plain word is refused, here too
    read["subjects"][0]["party_column"] = json!("party_id\" or \"1");
    assert!(Model::from_json(&read).is_err());
}

/// The model with a pack's measure over a line's field: `cost_total` sums `line.unit_cost`, of the class cost. And a
/// business measure that reads it.
fn model_with_cost() -> Model {
    Model::from_json(&json!({
        "subjects": [{
            "code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units",
            "dims_column": "dims", "party_column": "party_id", "item_column": "item_id", "line_fields_column": "line_fields",
            "measures": [
                {"code": "amount_total", "version": 1, "kind": "base", "aggregate": "sum", "column": "amount_minor", "sign": "any", "value_kind": "money"},
                {"code": "line_count", "version": 1, "kind": "base", "aggregate": "count", "column": null, "sign": "any", "value_kind": "number"},
                {"code": "cost_total", "version": 2, "kind": "base", "aggregate": "sum", "column": null, "sign": "any", "value_kind": "number",
                 "field": {"record_type": "line", "name": "unit_cost", "slot": "f3", "class": "cost"}},
                {"code": "cost_per_line", "version": 1, "kind": "business", "expression": "cost_total / line_count", "places": 2}
            ],
            "groupings": [{"code": "account", "kind": "column", "column": "account"},
                          {"code": "currency", "kind": "column", "column": "currency"}]
        }],
        "dimensions": [],
        "fields": [
            {"record_type": "line", "name": "unit_cost", "class": "cost", "slot": "f3"},
            {"record_type": "line", "name": "cost_centre", "class": "public", "slot": "f4"},
            {"record_type": "party", "name": "grade", "class": "public"}
        ]
    }))
    .unwrap()
}

fn with_cost(inputs: Value) -> Result<Statement, Vec<String>> {
    build(&model_with_cost(), &question(inputs), BUSINESS, TODAY)
}

#[test]
fn rpt_006_a_measure_over_a_line_s_field_needs_the_field_s_class() {
    let made = with_cost(json!({"measures": ["cost_total"], "group_by": ["account"]})).unwrap();
    assert_eq!(codes(&made), vec!["account", "cost_total"]);
    // the field is read from the line's fields by its slot, a bind, and summed as a number
    assert!(
        made.sql
            .contains("sum((l.\"line_fields\" ->> $2)::numeric)"),
        "{}",
        made.sql
    );
    assert_eq!(made.binds, vec![BUSINESS, "f3"]);
    assert!(
        !made.sql.contains('\'') && !made.sql.contains("unit_cost"),
        "{}",
        made.sql
    );
    // only the lines that have the field say something of it
    assert!(
        made.sql.contains("(l.\"line_fields\" ->> $2) is not null"),
        "{}",
        made.sql
    );
    // what the asker must hold: the field's class, said with the measure that reads it
    assert_eq!(
        made.needs,
        vec![(
            "line.unit_cost (read by the measure cost_total)".to_string(),
            "cost".to_string()
        )]
    );
    assert_eq!(
        made.columns[1].measure.as_ref().unwrap().definition,
        "the sum of line.unit_cost"
    );
    // a business measure over it needs the same class, and sums it once
    let over = with_cost(json!({"measures": ["cost_per_line", "cost_total"]})).unwrap();
    assert_eq!(
        over.needs,
        vec![(
            "line.unit_cost (read by the measure cost_total)".to_string(),
            "cost".to_string()
        )]
    );
    assert_eq!(
        over.sql.matches("sum((l.\"line_fields\" ->> ").count(),
        1,
        "{}",
        over.sql
    );
    let (row, problems) = over.row(&texts(&[Some("71.00"), Some("4")]));
    assert_eq!(
        Value::Object(row),
        json!({"cost_per_line": "17.75", "cost_total": "71.00"})
    );
    assert!(problems.is_empty());
    // a field's value is a decimal and stays text, also when it is a whole zero
    let (row, _) = over.row(&texts(&[Some("0"), Some("4")]));
    assert_eq!(
        Value::Object(row),
        json!({"cost_per_line": "0.00", "cost_total": "0"})
    );
    // a measure that reads no field needs nothing
    assert!(
        with_cost(json!({"measures": ["amount_total"]}))
            .unwrap()
            .needs
            .is_empty()
    );
    // a line's field is a grouping and a filter too, read by its slot
    let by_centre = with_cost(json!({"measures": ["line_count"], "group_by": ["line.cost_centre"], "where": "line.cost_centre = A"})).unwrap();
    assert_eq!(by_centre.binds, vec![BUSINESS, "f4", "f4", "A"]);
    assert_eq!(
        by_centre.needs,
        vec![("line.cost_centre".to_string(), "public".to_string())]
    );
    assert!(
        by_centre.sql.contains("(l.\"line_fields\" ->> $2)")
            && !by_centre.sql.contains("record_fields_on"),
        "{}",
        by_centre.sql
    );
    assert_eq!(
        by_centre.fields_on, None,
        "a line's field has no day: it is the line's own"
    );
    // a line's field of a class is needed as a grouping too
    let by_cost =
        with_cost(json!({"measures": ["line_count"], "group_by": ["line.unit_cost"]})).unwrap();
    assert_eq!(
        by_cost.needs,
        vec![("line.unit_cost".to_string(), "cost".to_string())]
    );
}

#[test]
fn a_measure_over_a_field_needs_a_subject_that_gives_a_line_s_fields() {
    let mut read = json!({
        "subjects": [{"code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units", "dims_column": null,
            "measures": [{"code": "cost_total", "version": 1, "kind": "base", "aggregate": "sum", "column": null, "sign": "any", "value_kind": "number",
                          "field": {"record_type": "line", "name": "unit_cost", "slot": "f3", "class": "cost"}}],
            "groupings": []}],
        "dimensions": [],
        "fields": [{"record_type": "line", "name": "unit_cost", "class": "cost", "slot": "f3"}]
    });
    let without = Model::from_json(&read).unwrap();
    has(
        &build(
            &without,
            &question(json!({"measures": ["cost_total"]})),
            BUSINESS,
            TODAY,
        )
        .unwrap_err(),
        &["cost_total", "line"],
    );
    has(
        &build(
            &without,
            &question(json!({"measures": ["cost_total"], "group_by": ["line.unit_cost"]})),
            BUSINESS,
            TODAY,
        )
        .unwrap_err(),
        &["line.unit_cost"],
    );
    // a slot is f and a number, whatever the table let through; a measure reads a column or a field, not both
    read["subjects"][0]["measures"][0]["field"]["slot"] = json!("f3' or '1");
    assert!(Model::from_json(&read).is_err());
    read["subjects"][0]["measures"][0]["field"]["slot"] = json!("f3");
    read["subjects"][0]["measures"][0]["column"] = json!("amount_minor");
    assert!(Model::from_json(&read).is_err());
}

/// The model of 8b-3 (M8; design `m8-shop-track.md`, section 25.2.1): the journal with a variant column and the core
/// grouping `item_code`, a second subject without one; on variants a size (public) and a fit (internal).
fn model_with_variants() -> Model {
    Model::from_json(&json!({
        "subjects": [
            {"code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units",
             "dims_column": "dims", "party_column": "party_id", "item_column": "item_id", "variant_column": "variant_id",
             "measures": [
                 {"code": "quantity_total", "version": 1, "kind": "base", "aggregate": "sum", "column": "quantity", "sign": "any", "value_kind": "quantity"}
             ],
             "groupings": [{"code": "item_code", "kind": "column", "column": "item_code"}]},
            {"code": "purchase", "view": "purchase", "day_column": "day", "unit_column": "units",
             "dims_column": null, "party_column": "party_id", "item_column": "item_id",
             "measures": [
                 {"code": "bought_qty", "version": 1, "kind": "base", "aggregate": "sum", "column": "quantity", "sign": "any", "value_kind": "quantity"}
             ],
             "groupings": []}
        ],
        "dimensions": [],
        "fields": [
            {"record_type": "item", "name": "season", "class": "public"},
            {"record_type": "variant", "name": "size", "class": "public"},
            {"record_type": "variant", "name": "fit", "class": "internal"}
        ]
    }))
    .unwrap()
}

#[test]
fn variant_field_binds_its_name() {
    let model = model_with_variants();
    let made = build(
        &model,
        &question(
            json!({"measures": ["quantity_total"], "group_by": ["variant.size", "item_code"],
                         "where": "variant.fit = slim", "period": "2027-01"}),
        ),
        BUSINESS,
        TODAY,
    )
    .unwrap();
    assert_eq!(
        codes(&made),
        vec!["variant.size", "item_code", "quantity_total"]
    );
    // the variants' fields joined once, with a left join, on the subject's variant column
    assert_eq!(
        made.sql
            .matches("left join control.record_fields_on(")
            .count(),
        1,
        "{}",
        made.sql
    );
    assert!(
        made.sql
            .contains("on f_variant.record_id = l.\"variant_id\""),
        "{}",
        made.sql
    );
    assert!(made.sql.contains("(f_variant.fields ->> $"), "{}", made.sql);
    // the record type and the fields' names are binds, never the SQL's text
    assert!(
        made.binds.iter().any(|bind| bind == "variant")
            && made.binds.iter().any(|bind| bind == "size")
            && made.binds.iter().any(|bind| bind == "fit"),
        "{:?}",
        made.binds
    );
    assert!(
        !made.sql.contains("size") && !made.sql.contains("fit") && !made.sql.contains('\''),
        "{}",
        made.sql
    );
    // what the asker must hold: each field with its class
    assert_eq!(
        made.needs,
        vec![
            ("variant.size".to_string(), "public".to_string()),
            ("variant.fit".to_string(), "internal".to_string())
        ]
    );
    // a subject with no variant column: said so, in its own words
    let said = build(
        &model,
        &question(json!({"measures": ["bought_qty"], "group_by": ["variant.size"]})),
        BUSINESS,
        TODAY,
    )
    .unwrap_err();
    has(
        &said,
        &["the subject purchase has no variant to read a field of"],
    );
    // a variant field is not an item's, nor an item field a variant's
    let said = build(
        &model,
        &question(
            json!({"measures": ["quantity_total"], "group_by": ["item.size", "variant.season"]}),
        ),
        BUSINESS,
        TODAY,
    )
    .unwrap_err();
    has(&said, &["item.size"]);
    has(&said, &["variant.season"]);
}
