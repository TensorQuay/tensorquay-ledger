//! Tests of a measure's own filter and window in the report builder (milestone M8, task 8a; decision 0017). Written
//! before the code, from `docs/design/m8-shop-track.md`, section 8.2. No database, no clock.
//!
//! As these tests use them: a base measure of the model may carry `filter` (one filter on a grouping of its subject's
//! own, of a column or a unit) and `window` (`period` unless given, `before_period`, `trailing:<n>d`). Each is summed
//! with its own `FILTER (WHERE ...)`; the question's filters stay in the statement's `WHERE`.

use ledger_control::reports::{Model, Question, Statement, build, window_words};
use serde_json::{Value, json};

const BUSINESS: &str = "00000000-0000-7000-8000-000000000001";
/// Every period of these tests is over by then, but where a test gives a day of its own.
const TODAY: &str = "2099-06-30";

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
                {"code": "currency", "kind": "column", "column": "currency"},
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
    build(model, &question(inputs), BUSINESS, TODAY).unwrap_or_else(|faults| panic!("{faults:?}"))
}

fn faults(model: &Model, inputs: Value) -> Vec<String> {
    build(model, &question(inputs), BUSINESS, TODAY)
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

/// The days a trailing window counts, as the statement has them for a question asked on a day: its first day, its own last
/// day where the statement's goes further, and the day it says it ended on.
fn counted(period: Option<&str>, today: &str) -> (Option<String>, bool, String) {
    let mut inputs = json!({"measures": ["sold_4w"]});
    if let Some(period) = period {
        inputs["period"] = json!(period);
    }
    let made = build(&windowed(), &question(inputs), BUSINESS, today)
        .unwrap_or_else(|faults| panic!("{period:?} on {today}: {faults:?}"));
    let (aggregate, _) = made.sql.split_once(" from ").unwrap();
    // the bind that stands after these words, in the measure's own condition
    let bind = |words: &str| {
        aggregate.split_once(words).map(|(_, rest)| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            made.binds[digits.parse::<usize>().unwrap() - 1].clone()
        })
    };
    let to = made.window_to.clone().unwrap();
    let ends = bind("l.\"day\" <= $");
    assert!(
        ends.as_ref().is_none_or(|end| *end == to),
        "it ends on the day it says: {ends:?}, {to}"
    );
    (bind("l.\"day\" >= $"), ends.is_some(), to)
}

/// "The last 4 weeks" of a month just begun were counted back from the month's end, and held nothing. The days are given
/// here, so the test says the same on any day.
#[test]
fn a_window_ends_today_while_the_period_is_running() {
    for (period, today, first, own_end, to) in [
        // December, asked on the 24th; and the same days written out, as they were right before
        (
            Some("2026-12"),
            "2026-12-24",
            "2026-11-27",
            true,
            "2026-12-24",
        ),
        (
            Some("2026-12-01..2026-12-24"),
            "2026-12-24",
            "2026-11-27",
            false,
            "2026-12-24",
        ),
        (
            Some("2026-12-01..2026-12-29"),
            "2026-12-24",
            "2026-11-27",
            true,
            "2026-12-24",
        ),
        // the first three days of a month, and its last
        (
            Some("2026-12"),
            "2026-12-01",
            "2026-11-04",
            true,
            "2026-12-01",
        ),
        (
            Some("2026-12"),
            "2026-12-02",
            "2026-11-05",
            true,
            "2026-12-02",
        ),
        (
            Some("2026-12"),
            "2026-12-03",
            "2026-11-06",
            true,
            "2026-12-03",
        ),
        (
            Some("2026-12"),
            "2026-12-31",
            "2026-12-04",
            false,
            "2026-12-31",
        ),
        // a month that is over
        (
            Some("2026-12"),
            "2027-01-01",
            "2026-12-04",
            false,
            "2026-12-31",
        ),
        (
            Some("2026-11"),
            "2026-12-24",
            "2026-11-03",
            false,
            "2026-11-30",
        ),
        // a period wholly to come keeps its own end
        (
            Some("2027-01"),
            "2026-12-31",
            "2027-01-04",
            false,
            "2027-01-31",
        ),
        // no first day; no last day; neither; no last day, and still to come
        (
            Some("..2026-12-31"),
            "2026-12-24",
            "2026-11-27",
            true,
            "2026-12-24",
        ),
        (
            Some("2026-12-01.."),
            "2026-12-24",
            "2026-11-27",
            true,
            "2026-12-24",
        ),
        (None, "2026-12-24", "2026-11-27", true, "2026-12-24"),
        (
            Some("2027-01-05.."),
            "2026-12-24",
            "2026-12-09",
            true,
            "2027-01-05",
        ),
    ] {
        assert_eq!(
            counted(period, today),
            (Some(first.to_string()), own_end, to.to_string()),
            "{period:?} on {today}"
        );
    }
}

/// The other windows are what they were in a month that is running, and an answer without a window that counts back says
/// nothing of one.
#[test]
fn only_a_window_that_counts_back_ends_today() {
    let ask = |today: &str| {
        build(
            &windowed(),
            &question(json!({"measures": ["units_sold", "on_hand_start"], "period": "2026-12"})),
            BUSINESS,
            today,
        )
        .unwrap()
    };
    let (running, over) = (ask("2026-12-24"), ask(TODAY));
    assert_eq!((&running.sql, &running.binds), (&over.sql, &over.binds));
    assert_eq!((running.window_to, running.window_days), (None, vec![]));
}

/// Several windows of one question: their days once each, the fewest first.
#[test]
fn the_days_of_several_windows_are_said_once_each() {
    let of = |code: &str, days: u32| {
        json!({"code": code, "version": 1, "aggregate": "sum", "column": "quantity", "sign": "any",
               "value_kind": "quantity", "window": format!("trailing:{days}d")})
    };
    let model = model_of(vec![of("a", 28), of("b", 7), of("c", 28), of("d", 14)]).unwrap();
    let made = built(
        &model,
        json!({"measures": ["a", "b", "c", "d"], "period": "2026-12"}),
    );
    assert_eq!(made.window_days, vec![7, 14, 28]);
    assert_eq!(made.window_to.as_deref(), Some("2026-12-31"));
}

#[test]
fn the_days_a_window_counted_in_words() {
    for (days, to, words) in [
        (vec![28], "2026-12-24", Some("4 weeks to 24 December 2026")),
        (
            vec![7, 28, 30],
            "2027-01-01",
            Some("7 days, 4 weeks, 30 days to 1 January 2027"),
        ),
        (vec![1], "2026-02-28", Some("1 day to 28 February 2026")),
        (vec![], "2026-12-24", None),
        (vec![28], "soon", None),
    ] {
        assert_eq!(window_words(&days, to).as_deref(), words, "{days:?} {to}");
    }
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
            "the sum of quantity, where account in BND-CUSTOMERS, \"x'y\", over the 28 days to the period's last day, or to today while it is running",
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

/// The days a period in words becomes on a day, and the words the answer says it was asked in.
fn days(words: &str, today: &str) -> (Option<String>, Option<String>) {
    let inputs = json!({"measures": ["quantity_total"], "period": words});
    let made = build(&windowed(), &question(inputs), BUSINESS, today)
        .unwrap_or_else(|faults| panic!("{words} on {today}: {faults:?}"));
    assert_eq!(made.period_asked.as_deref(), Some(words));
    // the statement counts the days it says
    for day in [&made.period.0, &made.period.1] {
        assert!(
            made.binds.contains(day.as_ref().unwrap()),
            "{:?}",
            made.binds
        );
    }
    made.period
}

fn from_to(from: &str, to: &str) -> (Option<String>, Option<String>) {
    (Some(from.into()), Some(to.into()))
}

/// A saved report says `this-month` and is asked for years (M8): the words become days when it is asked, never when it is saved.
#[test]
fn on_the_first_of_a_month() {
    assert_eq!(
        days("this-month", "2026-12-01"),
        from_to("2026-12-01", "2026-12-31")
    );
    assert_eq!(
        days("last-month", "2026-12-01"),
        from_to("2026-11-01", "2026-11-30")
    );
    assert_eq!(
        days("last:1d", "2026-12-01"),
        from_to("2026-12-01", "2026-12-01")
    );
    // what counts back in a month that is one day old ends today
    let inputs = json!({"measures": ["sold_4w"], "period": "this-month"});
    let made = build(&windowed(), &question(inputs), BUSINESS, "2026-12-01").unwrap();
    assert_eq!(made.window_to.as_deref(), Some("2026-12-01"));
}

#[test]
fn a_year_that_ends() {
    assert_eq!(
        days("last-month", "2027-01-01"),
        from_to("2026-12-01", "2026-12-31")
    );
    assert_eq!(
        days("this-month", "2026-12-31"),
        from_to("2026-12-01", "2026-12-31")
    );
    assert_eq!(
        days("last:2d", "2027-01-01"),
        from_to("2026-12-31", "2027-01-01")
    );
    // a leap February, and the day after it
    assert_eq!(
        days("this-month", "2028-02-10"),
        from_to("2028-02-01", "2028-02-29")
    );
    assert_eq!(
        days("last-month", "2028-03-31"),
        from_to("2028-02-01", "2028-02-29")
    );
}

#[test]
fn the_last_90_days_end_today() {
    assert_eq!(
        days("last:90d", "2026-12-25"),
        from_to("2026-09-27", "2026-12-25")
    );
    assert_eq!(
        days("last:3660d", "2026-12-25").1.as_deref(),
        Some("2026-12-25")
    );
}

#[test]
fn a_period_in_other_words_is_refused_with_the_words_there_are() {
    for words in [
        "last:0d",
        "last:3661d",
        "last:90",
        "last:d",
        "last:+9d",
        "last:-9d",
        "this-year",
        "this-month..",
        "yesterday",
    ] {
        let inputs = json!({"measures": ["quantity_total"], "period": words});
        let faults = Question::parse(inputs.as_object().unwrap())
            .unwrap_err()
            .join("; ");
        assert!(
            faults.contains(&format!("the period {words} is not one"))
                && faults.contains("this-month, last-month, or last:<n>d"),
            "{words}: {faults}"
        );
    }
    // days written out carry no words
    let made = built(
        &windowed(),
        json!({"measures": ["quantity_total"], "period": "2027-01"}),
    );
    assert_eq!(made.period_asked, None);
}

fn having(inputs: Value) -> Option<String> {
    let sql = built(&windowed(), inputs).sql;
    let (_, after) = sql.split_once(" having ")?;
    Some(after.split_once(" order by ").unwrap().0.to_string())
}

/// A row stays when a line of the asked days belongs to one of its measures, or when one of its values isn't 0 (M8). What was
/// there before the period keeps a row by its value alone: else what sold out years ago would stand there for ever.
#[test]
fn a_row_that_says_nothing_is_left_out() {
    let kept = having(json!({"measures": ["units_sold", "on_hand_start"], "group_by": ["account"], "period": "2027-01"})).unwrap();
    let (fell_in, values) = kept.split_once(" > 0").unwrap();
    assert_eq!(fell_in.matches("filter (where").count(), 1, "{kept}");
    assert!(
        fell_in.contains("is not null") && !fell_in.contains("l.\"day\" < $"),
        "{kept}"
    );
    assert_eq!(values.matches(" <> 0").count(), 2, "{kept}");
    // only what was there before: by its value
    let before = having(
        json!({"measures": ["on_hand_start"], "group_by": ["account"], "period": "2027-01"}),
    )
    .unwrap();
    assert!(
        !before.contains("count(*)") && before.contains(" <> 0"),
        "{before}"
    );
    // what counts back keeps a row by the asked days, not by all of its own
    let back =
        having(json!({"measures": ["sold_4w"], "group_by": ["account"], "period": "last:3d"}))
            .unwrap();
    let (fell_in, _) = back.split_once(" > 0").unwrap();
    assert_eq!(fell_in.matches("l.\"day\" >= $").count(), 2, "{back}");
}

/// "How many pieces were sold on 3 March?" has an answer, also when it is 0; and measures without conditions are as they were.
#[test]
fn a_question_without_a_grouping_answers_nought() {
    assert_eq!(
        having(json!({"measures": ["units_sold"], "period": "2027-03-03"})),
        None
    );
    assert_eq!(
        having(json!({"measures": ["quantity_total", "line_count"], "group_by": ["account"]})),
        None
    );
}

fn heads(inputs: Value, extra: Vec<Value>) -> Vec<String> {
    let model = model_of(extra).unwrap();
    let made = build(&model, &question(inputs), BUSINESS, TODAY)
        .unwrap_or_else(|faults| panic!("{faults:?}"));
    made.heads()
        .into_iter()
        .map(|(_, head)| head.label)
        .collect()
}

fn measure(code: &str, label: Option<&str>) -> Value {
    json!({"code": code, "version": 1, "aggregate": "sum", "column": "quantity", "sign": "any", "value_kind": "quantity",
           "label": label})
}

/// No page shows a program's name (M8): a label where there is one, else one made from the code; and no two heads alike.
#[test]
fn every_column_has_a_head_a_person_reads() {
    let asked = |measures: &[&str]| json!({"measures": measures, "group_by": ["account_kind"]});
    let extra = || {
        vec![
            measure("on_hand_end", None),
            measure("sold", Some("Sold")),
            measure("sold_here", Some("sold")),
        ]
    };
    assert_eq!(
        heads(asked(&["on_hand_end", "sold"]), extra()),
        ["Account kind", "On hand end", "Sold"]
    );
    assert_eq!(
        heads(asked(&["sold", "sold_here"]), extra()),
        ["Account kind", "Sold", "sold (2)"]
    );
    // a report's own head goes before the measure's
    let mut own = asked(&["sold"]);
    own["heads"] = json!("account_kind = Place; sold = Gone");
    assert_eq!(heads(own, extra()), ["Place", "Gone"]);
    for wrong in ["party = Who", "sold", "sold = ", "sold = a\nb"] {
        let mut inputs = asked(&["sold"]);
        inputs["heads"] = json!(wrong);
        assert!(
            Question::parse(inputs.as_object().unwrap()).is_err(),
            "{wrong:?}"
        );
    }
}

/// What stands under a column (M8): the sum of what may be added up, exactly, one for each currency; none under a share, and none
/// where one row would be said twice.
#[test]
fn the_rows_are_added_up_where_they_may_be() {
    let share = json!({"code": "share", "version": 1, "kind": "business", "expression": "sold / on_hand_end", "places": 4});
    let model = model_of(vec![
        measure("on_hand_end", None),
        measure("sold", None),
        json!({"code": "amount_total", "version": 1, "aggregate": "sum", "column": "amount_minor", "sign": "any", "value_kind": "money"}),
        json!({"code": "there", "version": 1, "kind": "business", "expression": "on_hand_end + sold", "places": 0}),
        share,
    ])
    .unwrap();
    let asked =
        json!({"measures": ["on_hand_end", "sold", "there", "share"], "group_by": ["account"]});
    let made = build(&model, &question(asked), BUSINESS, TODAY).unwrap_or_else(|f| panic!("{f:?}"));
    let row = |place: &str, there: Value, sold: Value| json!({"account": place, "on_hand_end": there, "sold": sold, "there": "2", "share": "0.5000"});
    let rows = [
        row("A", json!("0.1000"), json!("2.0000")),
        row("B", json!("0.2000"), Value::Null),
        row("C", json!("-1.05"), json!("1")),
    ];
    assert_eq!(
        made.sums(&rows),
        [json!({"rows": 3, "values": {"on_hand_end": "-0.7500", "sold": "3.0000", "there": "6"}})]
    );
    assert!(made.sums(&rows[..1]).is_empty(), "one row is its own sum");
    let money = json!({"measures": ["amount_total"], "group_by": ["account"]});
    let made = build(&model, &question(money), BUSINESS, TODAY).unwrap_or_else(|f| panic!("{f:?}"));
    let row = |place: &str, currency: &str, amount: i64| json!({"account": place, "currency": currency, "amount_total": amount});
    let rows = [
        row("A", "SGD", 1050),
        row("B", "SGD", -50),
        row("A", "JPY", 700),
    ];
    assert_eq!(
        made.sums(&rows),
        [json!({"currency": "SGD", "rows": 2, "values": {"amount_total": 1000}})],
        "two currencies are never one sum, and one row of yen is its own"
    );
}

/// What was there before the period is taken from the balances where they can tell it (M8), and only there; each question with the day it
/// asks the balances for, the kinds of account, and whether it names a unit.
#[test]
fn what_was_there_comes_from_the_balances_where_they_can_tell_it() {
    let before = |code: &str, aggregate: &str, column: Value, sign: &str| {
        json!({"code": code, "version": 1, "aggregate": aggregate, "column": column, "sign": sign, "value_kind": "quantity",
               "window": "before_period"})
    };
    let mut in_a_shop = before("in_a_shop", "sum", json!("quantity"), "any");
    in_a_shop["filter"] = json!("unit = SHOP-A");
    let mut goods = before("goods", "sum", json!("quantity"), "any");
    goods["filter"] = json!("account_kind = quantity");
    let model = model_of(vec![
        goods,
        in_a_shop,
        before("all", "sum", json!("quantity"), "any"),
        before("came", "sum", json!("quantity"), "positive"),
        before("lines", "count", Value::Null, "any"),
        before("least", "min", json!("quantity"), "any"),
        json!({"code": "sold_4w", "version": 1, "aggregate": "sum", "column": "quantity", "sign": "any",
               "value_kind": "quantity", "filter": "account = BND-CUSTOMERS", "window": "trailing:28d"}),
    ])
    .unwrap();
    let first = "2027-01-10";
    for (measures, group_by, filter, asked) in [
        (
            vec!["goods"],
            vec!["account", "item"],
            None,
            Some((first, "array[", false)),
        ),
        // the period's own lines are read as they are, whatever is asked of them
        (
            vec!["goods", "quantity_total", "line_count"],
            vec![],
            None,
            Some((first, "array[", false)),
        ),
        // each account's past, when one measure doesn't say which
        (
            vec!["goods", "all"],
            vec!["currency"],
            Some("account = CASH"),
            Some((first, "null", false)),
        ),
        // 28 days to 31 January begin on the 4th, before the period
        (
            vec!["goods", "sold_4w"],
            vec!["item"],
            None,
            Some(("2027-01-04", "array[", false)),
        ),
        // a unit is named: to group by, to filter by, in a measure
        (
            vec!["goods"],
            vec!["unit"],
            None,
            Some((first, "array[", true)),
        ),
        (
            vec!["goods"],
            vec![],
            Some("unit = SHOP-A"),
            Some((first, "array[", true)),
        ),
        (vec!["in_a_shop"], vec![], None, Some((first, "null", true))),
        // what a balance can't tell
        (vec!["goods"], vec!["channel"], None, None),
        (vec!["goods"], vec![], Some("channel = shop"), None),
        (vec!["goods"], vec![], Some("month = 2027-01"), None),
        (vec!["came"], vec![], None, None),
        (vec!["lines"], vec![], None, None),
        (vec!["least"], vec![], None, None),
        (vec!["goods", "lines"], vec![], None, None),
        // nothing of before is asked
        (vec!["quantity_total", "sold_4w"], vec![], None, None),
    ] {
        let mut inputs =
            json!({"measures": measures, "group_by": group_by, "period": "2027-01-10..2027-01-31"});
        if let Some(filter) = filter {
            inputs["where"] = json!(filter);
        }
        let made = built(&model, inputs.clone());
        assert_eq!(
            made.standing.as_deref(),
            asked.map(|(first, _, _)| first),
            "{inputs}"
        );
        let (_, source) = made.sql.split_once(" from ").unwrap();
        let (source, _) = source.split_once(" l where ").unwrap();
        match asked {
            Some((_, kinds, by_unit)) => {
                let (lines, stood) = source.split_once(" union all ").unwrap();
                assert!(
                    lines.contains(" from reporting.\"journal_line\" where day >= $"),
                    "{lines}"
                );
                let (_, stood) = stood.split_once("\"journal_line_standing\"(").unwrap();
                assert!(
                    stood.contains(&format!("::date, {kinds}"))
                        && stood.ends_with(&format!("{by_unit}))")),
                    "{inputs}: {stood}"
                );
            }
            None => assert_eq!(source, "reporting.\"journal_line\"", "{inputs}"),
        }
    }
}
