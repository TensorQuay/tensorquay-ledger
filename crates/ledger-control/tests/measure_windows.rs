//! Tests of a measure's own filter and window in the report builder (milestone M8, task 8a; decision 0017). Written
//! before the code, from `docs/design/m8-shop-track.md`, section 8.2. No database, no clock.
//!
//! As these tests use them: a base measure of the model may carry `filter` (one filter on a grouping of its subject's
//! own, of a column or a unit) and `window` (`period` unless given, `before_period`, `trailing:<n>d`). Each is summed
//! with its own `FILTER (WHERE ...)`; the question's filters stay in the statement's `WHERE`.

use ledger_control::reports::{Model, Question, Statement, build};
use serde_json::{Value, json};

const BUSINESS: &str = "00000000-0000-7000-8000-000000000001";

fn model_of(extra: Vec<Value>) -> Result<Model, String> {
    let mut measures = vec![
        json!({"code": "quantity_total", "version": 1, "aggregate": "sum", "column": "quantity", "sign": "any", "value_kind": "quantity"}),
        json!({"code": "line_count", "version": 1, "aggregate": "count", "column": null, "sign": "any", "value_kind": "number"}),
    ];
    measures.extend(extra);
    Model::from_json(&json!({
        "subjects": [{
            "code": "journal_line", "view": "journal_line", "day_column": "day", "unit_column": "units",
            "dims_column": "dims",
            "measures": measures,
            "groupings": [
                {"code": "account", "kind": "column", "column": "account"},
                {"code": "account_kind", "kind": "column", "column": "account_kind"},
                {"code": "item", "kind": "column", "column": "item"},
                {"code": "unit", "kind": "unit", "column": "units"},
                {"code": "day", "kind": "day", "column": "day"},
                {"code": "month", "kind": "month", "column": "day"},
                {"code": "year", "kind": "year", "column": "day"}
            ]
        }],
        "dimensions": ["channel"]
    }))
}

fn windowed() -> Model {
    model_of(vec![
        json!({"code": "units_sold", "version": 1, "aggregate": "sum", "column": "quantity", "sign": "any",
               "value_kind": "quantity", "filter": "account = BND-CUSTOMERS", "window": "period"}),
        json!({"code": "came_in", "version": 1, "aggregate": "sum", "column": "quantity", "sign": "positive",
               "value_kind": "quantity", "filter": "unit = SHOP-B", "window": "period"}),
        json!({"code": "on_hand_start", "version": 1, "aggregate": "sum", "column": "quantity", "sign": "any",
               "value_kind": "quantity", "filter": "account_kind = quantity", "window": "before_period"}),
        json!({"code": "sold_4w", "version": 1, "aggregate": "sum", "column": "quantity", "sign": "any",
               "value_kind": "quantity", "filter": "account in BND-CUSTOMERS, \"x'y\"", "window": "trailing:28d"}),
    ])
    .unwrap_or_else(|why| panic!("{why}"))
}

fn question(inputs: Value) -> Question {
    Question::parse(inputs.as_object().unwrap()).unwrap_or_else(|faults| panic!("{faults:?}"))
}

fn built(model: &Model, inputs: Value) -> Statement {
    build(model, &question(inputs), BUSINESS).unwrap_or_else(|faults| panic!("{faults:?}"))
}

fn faults(model: &Model, inputs: Value) -> Vec<String> {
    build(model, &question(inputs), BUSINESS)
        .err()
        .unwrap_or_default()
}

#[test]
fn a_question_of_plain_measures_is_built_as_before() {
    // the statement M7 built, word for word: a measure with neither a filter nor a window changes nothing
    let made = built(
        &windowed(),
        json!({"measures": ["quantity_total", "line_count"], "group_by": ["account"],
                                         "where": "account_kind = quantity", "period": "2027-01"}),
    );
    assert_eq!(made.sql, PLAIN_SQL);
    assert_eq!(
        made.binds,
        vec![BUSINESS, "quantity", "2027-01-01", "2027-01-31"]
    );
}

/// Built by M7's builder at `d38bcac`, before this task, from the question above.
const PLAIN_SQL: &str = "select l.\"account\"::text, coalesce(sum(l.\"quantity\"), 0)::numeric(28, 4)::text, \
coalesce(count(*), 0)::text from reporting.\"journal_line\" l where l.\"business_id\" = $1::uuid and \
l.\"account_kind\"::text = $2 and l.\"day\" >= $3::date and l.\"day\" <= $4::date group by 1 order by 1 limit 1001";

#[test]
fn each_measure_is_summed_over_its_own_filter_and_window() {
    let made = built(
        &windowed(),
        json!({"measures": ["units_sold", "on_hand_start", "sold_4w"],
                                         "where": "unit = SHOP-A", "period": "2027-01"}),
    );
    // every value a bind, the measures' own too: no literal text in the statement
    assert!(!made.sql.contains('\''), "{}", made.sql);
    assert!(!made.sql.contains("BND"), "{}", made.sql);
    for value in [
        "BND-CUSTOMERS",
        "quantity",
        "x'y",
        "SHOP-A",
        "2027-01-01",
        "2027-01-31",
        "2027-01-04",
    ] {
        assert!(
            made.binds.iter().any(|bind| bind == value),
            "{value}: {:?}",
            made.binds
        );
    }
    // each measure with its own condition
    assert_eq!(made.sql.matches("filter (where").count(), 3, "{}", made.sql);
    // before the period: strictly before its first day
    assert!(made.sql.contains("l.\"day\" < $"), "{}", made.sql);
    // the question's filter is in the statement's where, for every measure
    let (_, condition) = made.sql.split_once(" where l.\"business_id\"").unwrap();
    assert!(condition.contains("= any(l.\"units\")"), "{}", made.sql);
    // the days of the where: no first day (before_period reaches back), the period's last day kept
    assert!(!condition.contains("l.\"day\" >= $"), "{}", made.sql);
    assert!(condition.contains("l.\"day\" <= $"), "{}", made.sql);
}

#[test]
fn a_sign_and_a_filter_hold_together() {
    let made = built(
        &windowed(),
        json!({"measures": ["came_in"], "period": "2027-01"}),
    );
    let (aggregate, _) = made.sql.split_once(" from ").unwrap();
    assert!(aggregate.contains("> 0"), "the sign kept: {}", made.sql);
    assert!(
        aggregate.contains("any(l.\"units\")"),
        "the unit kept: {}",
        made.sql
    );
}

#[test]
fn trailing_counts_back_from_the_periods_last_day() {
    let made = built(
        &windowed(),
        json!({"measures": ["sold_4w"], "period": "2027-03"}),
    );
    // 28 days to 31 March: from 4 March
    assert!(
        made.binds.iter().any(|bind| bind == "2027-03-04"),
        "{:?}",
        made.binds
    );
    // across a year's end, and a leap February: 28 days to 10 January 2028 begin on 14 December 2027; 2 to 1 March
    // 2028 begin on 29 February
    let made = built(
        &windowed(),
        json!({"measures": ["sold_4w"], "period": "2028-01-10"}),
    );
    assert!(
        made.binds.iter().any(|bind| bind == "2027-12-14"),
        "{:?}",
        made.binds
    );
    let two = model_of(vec![json!({"code": "two", "version": 1, "aggregate": "sum", "column": "quantity",
                                   "sign": "any", "value_kind": "quantity", "window": "trailing:2d"})])
    .unwrap();
    let made = built(&two, json!({"measures": ["two"], "period": "2028-03-01"}));
    assert!(
        made.binds.iter().any(|bind| bind == "2028-02-29"),
        "{:?}",
        made.binds
    );
}

#[test]
fn a_window_needs_its_days_and_is_not_grouped_by_time() {
    let model = windowed();
    let said = |inputs: Value, words: &[&str]| {
        let found = faults(&model, inputs.clone());
        assert!(
            found
                .iter()
                .any(|fault| words.iter().all(|word| fault.contains(word))),
            "{inputs}: no fault says {words:?}: {found:?}"
        );
    };
    said(
        json!({"measures": ["on_hand_start"], "period": "..2027-01-31"}),
        &["on_hand_start", "first day"],
    );
    said(
        json!({"measures": ["sold_4w"], "period": "2027-01.."}),
        &["sold_4w", "last day"],
    );
    said(
        json!({"measures": ["on_hand_start"], "group_by": ["month"], "period": "2027"}),
        &["on_hand_start", "month"],
    );
    said(
        json!({"measures": ["sold_4w"], "group_by": ["year"], "period": "2027"}),
        &["sold_4w", "year"],
    );
    // the period's window, with a filter, is grouped by month as any measure is
    assert!(
        faults(
            &model,
            json!({"measures": ["units_sold"], "group_by": ["month"], "period": "2027"})
        )
        .is_empty()
    );
}

#[test]
fn a_measure_says_its_filter_and_window_in_words() {
    let made = built(
        &windowed(),
        json!({"measures": ["units_sold", "came_in", "on_hand_start", "sold_4w"],
                                         "period": "2027-01"}),
    );
    let words: Vec<&str> = made
        .columns
        .iter()
        .filter_map(|column| column.measure.as_ref().map(|used| used.definition.as_str()))
        .collect();
    assert_eq!(
        words,
        vec![
            "the sum of quantity, where account = BND-CUSTOMERS",
            "the sum of quantity above zero, where unit = SHOP-B",
            "the sum of quantity, where account_kind = quantity, before the period",
            "the sum of quantity, where account in BND-CUSTOMERS, \"x'y\", over the 28 days to the period's end",
        ]
    );
}

#[test]
fn a_filter_or_window_that_is_not_one_refuses_the_model() {
    for (filter, window) in [
        ("item.season = AW26", "period"),
        ("channel = shop", "period"),
        ("day = 2027-01-01", "period"),
        ("shelf = A1", "period"),
        ("account", "period"),
        ("account = A", "last_week"),
        ("account = A", "trailing:0d"),
        ("account = A", "trailing:3661d"),
        ("account = A", "trailing:28"),
    ] {
        let model = model_of(vec![
            json!({"code": "bad", "version": 1, "aggregate": "sum", "column": "quantity",
                                         "sign": "any", "value_kind": "quantity", "filter": filter,
                                         "window": window}),
        ]);
        assert!(model.is_err(), "{filter} / {window}: taken");
    }
}

/// A model built by hand, not read: a measure's own filter that names no grouping of its subject, or that holds too
/// few values for its operator, is a fault of the question, never a wider sum, never a panic (M8, task 8b-1: the
/// lead's review of 8a). `Model::from_json` refuses both; the builder must not lean on it.
#[test]
fn a_filter_the_model_does_not_hold_is_a_fault_not_a_wider_sum() {
    for (grouping, operator, values) in [
        ("shelf", "=", vec!["A1"]),
        ("account", "between", vec!["A"]),
        ("account", "=", vec![]),
        ("unit", "in", vec![]),
    ] {
        let mut model = windowed();
        let measure = model.subjects[0]
            .measures
            .iter_mut()
            .find(|measure| measure.code == "units_sold")
            .unwrap();
        let filter = measure.filter.as_mut().unwrap();
        filter.filter.grouping = grouping.into();
        filter.filter.operator = operator.into();
        filter.filter.values = values.iter().map(|v| v.to_string()).collect();
        let found = faults(
            &model,
            json!({"measures": ["units_sold"], "from": "2027-01-01", "to": "2027-01-31"}),
        );
        assert!(
            found
                .iter()
                .any(|fault| fault.contains("units_sold") && fault.contains("filter")),
            "{grouping} {operator} {values:?}: {found:?}"
        );
    }
}
