//! The report builder (milestone M7, task 5; design `m7-shared-services.md`, "Task 5 in detail"; decision 0013).
//!
//! A model and a question in; one SQL statement and its binds out, or every fault at once. No database, no clock.
//! - Every identifier of the statement comes from the model, is a plain word, and is quoted.
//! - Every value of the question is a bind: its text never reaches the statement. A dimension's code is a bind too:
//!   it is data of the business.
//! - The statement holds no literal text at all, so a quote in it would be a fault of this file.

use ledger_expr::{
    Checked, Decimal, EvalErrorKind, Facts, Limits, Rows, Schema, Type, Value as X, check,
};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// The most rows a question may ask for, and how many it gets when it does not say.
pub const MOST_ROWS: usize = 10_000;
const ROWS_UNLESS_ASKED: usize = 1_000;

/// What can be asked: the subjects with their measures and groupings, and the business's dimensions.
#[derive(Debug, Clone)]
pub struct Model {
    pub subjects: Vec<Subject>,
    pub dimensions: Vec<String>,
    /// The fields of the business's dictionary on parties and items: each is a grouping (task 5c).
    pub fields: Vec<Field>,
}

/// A field of the business's dictionary: `party.grade`, `item.brand`, `line.unit_cost`, with the class a reader must
/// hold.
#[derive(Debug, Clone)]
pub struct Field {
    pub record_type: String,
    pub name: String,
    pub class: String,
    /// For a field of a line: the slot its values are kept under (`f3`). A line's fields are read by slot (task 5e).
    pub slot: Option<String>,
    /// What a page calls it (M8).
    pub label: Option<String>,
}

/// A subject: a view of the schema `reporting`, and the columns the builder needs by name.
#[derive(Debug, Clone)]
pub struct Subject {
    pub code: String,
    pub view: String,
    pub day_column: String,
    pub unit_column: String,
    pub dims_column: Option<String>,
    /// The columns holding the id of the row's party and of its item, when the subject has them: a record's fields
    /// are joined on them.
    pub party_column: Option<String>,
    pub item_column: Option<String>,
    /// The column holding the id of the row's variant, when the subject has one: a variant's fields are joined on it
    /// (M8, task 8b-3).
    pub variant_column: Option<String>,
    /// The column holding a line's own fields by slot, as the session may see them, when the subject has one.
    pub line_fields_column: Option<String>,
    /// The view's column of a row's moment, for a bound an index can use; none where a view gives only the day.
    pub at_column: Option<String>,
    /// The base measures: what the statement sums.
    pub measures: Vec<Measure>,
    /// The business's own measures: arithmetic over the base measures (task 5b).
    pub business: Vec<BusinessMeasure>,
    pub groupings: Vec<Grouping>,
}

/// A measure of the business's own: an expression over base measures of its subject, a number rounded to its places.
#[derive(Debug, Clone)]
pub struct BusinessMeasure {
    pub code: String,
    pub version: i64,
    pub expression: String,
    pub places: u8,
    /// The words beside an empty value, when the measure divides by zero (M8, task 8a): "No stock in the period".
    pub empty_note: Option<String>,
    pub label: Option<String>,
    pub unit: Option<String>,
}

/// A base measure: an aggregate, a column and a sign. Words, never SQL (decision 0013).
#[derive(Debug, Clone)]
pub struct Measure {
    pub code: String,
    pub version: i64,
    pub aggregate: Aggregate,
    pub column: Option<String>,
    /// A field of the line it reads instead of a column (task 5e): a pack's measure, as `cost_total` over
    /// `line.unit_cost`.
    pub field: Option<Field>,
    pub sign: Sign,
    pub value_kind: ValueKind,
    /// Its own filter, added to a question's filters, never in their place (decision 0017).
    pub filter: Option<OwnFilter>,
    /// Its own days: the period's, unless it says otherwise (decision 0017).
    pub window: Window,
    /// What a page calls it, and what its values are: `pieces` or `percent` (M8). No figure hangs on them.
    pub label: Option<String>,
    pub unit: Option<String>,
}

/// A base measure's own filter, on one of its subject's own groupings (a column's or a unit's): as written, and as
/// read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnFilter {
    pub text: String,
    pub filter: Filter,
}

/// The days a base measure counts (decision 0017).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    /// The question's period, as any measure.
    Period,
    /// From the beginning to the day before the period's first: what was there when it began.
    BeforePeriod,
    /// The n days that end on the last day there is: the period's, or today while it is running (`last_day_there_is`).
    Trailing(u32),
}

/// The most days a trailing window counts back: ten years.
pub const MOST_TRAILING_DAYS: u32 = 3660;

impl Window {
    /// `period`, `before_period` or `trailing:<n>d`, n from 1 to 3660.
    pub fn parse(text: &str) -> Result<Self, String> {
        let not_one = || {
            format!(
                "the window {text} is not one: period, before_period or trailing:<n>d (n days, 1 to {MOST_TRAILING_DAYS})"
            )
        };
        match text {
            "period" => Ok(Self::Period),
            "before_period" => Ok(Self::BeforePeriod),
            _ => {
                let days = text
                    .strip_prefix("trailing:")
                    .and_then(|rest| rest.strip_suffix('d'))
                    .filter(|n| {
                        !n.is_empty() && n.len() <= 4 && n.chars().all(|c| c.is_ascii_digit())
                    })
                    .and_then(|n| n.parse::<u32>().ok())
                    .ok_or_else(not_one)?;
                if days == 0 || days > MOST_TRAILING_DAYS {
                    return Err(not_one());
                }
                Ok(Self::Trailing(days))
            }
        }
    }

    /// As it is written.
    pub fn word(self) -> String {
        match self {
            Self::Period => "period".to_string(),
            Self::BeforePeriod => "before_period".to_string(),
            Self::Trailing(days) => format!("trailing:{days}d"),
        }
    }
}

/// A measure's own filter, read and checked against its subject's groupings: on a column's or a unit's, of the
/// subject's own; a unit's is `=` or `in`, as in a question.
fn own_filter(text: &str, groupings: &[Grouping], subject: &str) -> Result<OwnFilter, String> {
    let filter = filter_of(text.trim())?;
    let Some(grouping) = groupings
        .iter()
        .find(|grouping| grouping.code == filter.grouping)
    else {
        return Err(format!(
            "the filter {text} is not on a grouping of the subject {subject}: {} is not one of its own",
            filter.grouping
        ));
    };
    match grouping.kind {
        GroupingKind::Column => {}
        GroupingKind::Unit if filter.operator != "between" => {}
        GroupingKind::Unit => {
            return Err(format!(
                "the filter {text}: the grouping {} is not between two values: use = or in",
                filter.grouping
            ));
        }
        GroupingKind::Day | GroupingKind::Month | GroupingKind::Year => {
            return Err(format!(
                "the filter {text} is on the days ({}): a measure's days are its window",
                filter.grouping
            ));
        }
    }
    Ok(OwnFilter {
        text: text.trim().to_string(),
        filter,
    })
}

/// A measure's own filter and window, as `measure.install` is given them, checked against the subject's groupings
/// (M8, task 8a): the words of what is wrong, or nothing.
pub fn check_filter_and_window(
    model: &Model,
    subject: &str,
    filter: Option<&str>,
    window: Option<&str>,
) -> Result<(), String> {
    let Some(of) = model.subjects.iter().find(|of| of.code == subject) else {
        return Err(format!("there is no subject {subject}"));
    };
    if let Some(text) = filter.filter(|text| !text.trim().is_empty()) {
        own_filter(text, &of.groupings, subject)?;
    }
    if let Some(text) = window {
        Window::parse(text)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aggregate {
    Sum,
    Count,
    Min,
    Max,
    Avg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Any,
    Positive,
    Negative,
}

/// What a measure's value is: money in minor units, a quantity, or a plain number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Money,
    Quantity,
    Number,
}

impl ValueKind {
    /// The word the model stores, and `measure.list` and an answer give.
    pub fn word(self) -> &'static str {
        match self {
            Self::Money => "money",
            Self::Quantity => "quantity",
            Self::Number => "number",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Grouping {
    pub code: String,
    pub kind: GroupingKind,
    pub column: String,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupingKind {
    /// The column's own value.
    Column,
    /// A unit of organisation, from a column holding the codes from the root down to the row's own unit: rolled up
    /// to a depth, filtered with everything under it.
    Unit,
    Day,
    Month,
    Year,
}

/// The days a question asks for. Words are kept as words, in a saved report too, and become days when it is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Period {
    /// The first and the last day, each or both left out.
    Days(Option<String>, Option<String>),
    /// `this-month`: the whole month it is, also the days to come, as the month written out is.
    ThisMonth,
    /// `last-month`: the whole month before it.
    LastMonth,
    /// `last:<n>d`: the n days that end today.
    Last(u32),
}

impl Period {
    /// The first and the last day, on this day; and the words that were asked, when it was words.
    fn days(&self, today: &str) -> (Option<String>, Option<String>, Option<String>) {
        let month = |day: Option<Day>| {
            let days = day.and_then(|(year, month, _)| days_of(&format!("{year:04}-{month:02}")));
            (
                days.map(|(first, _)| written(first)),
                days.map(|(_, last)| written(last)),
            )
        };
        let now = days_of(today).map(|(day, _)| day);
        match self {
            Self::Days(from, to) => (from.clone(), to.clone(), None),
            Self::ThisMonth => {
                let (from, to) = month(now);
                (from, to, Some("this-month".into()))
            }
            Self::LastMonth => {
                let before =
                    now.map(|(year, month, _)| day_of_number(day_number((year, month, 1)) - 1));
                let (from, to) = month(before);
                (from, to, Some("last-month".into()))
            }
            Self::Last(days) => (
                days_before(today, days - 1),
                Some(today.to_string()),
                Some(format!("last:{days}d")),
            ),
        }
    }
}

/// A question, read from the inputs of `report.query`.
#[derive(Debug, Clone)]
pub struct Question {
    pub measures: Vec<String>,
    pub group_by: Vec<String>,
    pub filters: Vec<Filter>,
    pub period: Period,
    pub unit_level: Option<u32>,
    pub limit: usize,
    /// Heads of the report's own, by the code of a column: `account = Place`, where a bookkeeper's page says "Account".
    pub heads: Vec<(String, String)>,
}

/// One filter: a grouping, an operator (`=`, `in`, `between`) and its values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub grouping: String,
    pub operator: String,
    pub values: Vec<String>,
}

/// The statement of a question.
#[derive(Debug, Clone)]
pub struct Statement {
    pub subject: String,
    pub sql: String,
    /// The binds, in the order of their numbers: the business first.
    pub binds: Vec<String>,
    /// The columns of each row, in order: the groupings, then the measures.
    pub columns: Vec<Column>,
    pub filters: Vec<Filter>,
    /// The days it was asked for; words have become days.
    pub period: (Option<String>, Option<String>),
    /// Whether the reader's books hold nothing before a day: the business is its first bind, the day its second.
    pub nothing_before: String,
    /// The words the period was asked in, when it was words: `last:90d`.
    pub period_asked: Option<String>,
    /// The most rows of the answer. The statement asks for one more, to say whether there are more.
    pub limit: usize,
    /// The day the windows that count back end on, when a measure of the question has one (`last_day_there_is`).
    pub window_to: Option<String>,
    /// How many days each of them counts back, each once, the fewest first.
    pub window_days: Vec<u32>,
    /// The day a record's fields are read as of, when the question names one: the same last day.
    pub fields_on: Option<String>,
    /// The fields the question reads, each with the class its asker must hold.
    pub needs: Vec<(String, String)>,
    /// The day before which the statement takes what was there from the balances, not from the lines since the beginning.
    pub standing: Option<String>,
    /// How many of the columns are groupings: they come first in a row of the database.
    groupings: usize,
    /// The base measures the statement sums, in the order of a row of the database after the groupings; and whether
    /// each is over a field, whose value is a decimal and stays text (a whole zero beside `71.00` would be two shapes).
    summed: Vec<(String, ValueKind, bool)>,
    /// The business's measures of the answer: each is worked out from the row's base values.
    worked: Vec<Worked>,
}

/// A business measure of an answer: its checked expression, the base measures it reads, its places.
#[derive(Debug, Clone)]
struct Worked {
    code: String,
    checked: Checked,
    reads: Vec<String>,
    places: u8,
    empty_note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Column {
    pub code: String,
    /// What a measure's value is; `None` for a grouping.
    pub value_kind: Option<ValueKind>,
    pub measure: Option<Used>,
    /// The label it was given, by the report itself or by who defined it; and a measure's unit.
    pub label: Option<String>,
    pub unit: Option<String>,
    /// Whether its rows may be added up: a sum and a count may, a share, an average or a highest may not.
    pub adds: bool,
}

/// What a page writes over a column, and what its values are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    pub label: String,
    pub unit: Option<String>,
}

/// A head made from a code, where nobody gave a label: `on_hand_end` is "On hand end", `variant.size` is "Size".
fn made_label(code: &str) -> String {
    let words = code
        .rsplit('.')
        .next()
        .unwrap_or(code)
        .replace(['_', '-'], " ");
    let mut letters = words.chars();
    letters.next().map_or(words.clone(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// A measure as it was used: its version, and its definition in words (a business measure's is its expression).
#[derive(Debug, Clone)]
pub struct Used {
    pub version: i64,
    pub definition: String,
    /// The base measures a business measure read, each with its version; none for a base measure.
    pub uses: Vec<(String, i64)>,
    /// The places a business measure is rounded to; none for a base measure.
    pub places: Option<u8>,
}

/// Whether a measure is made of others by plus and minus alone, "on_hand_start + on_hand_change": then its rows may be added up as
/// theirs may. A product or a share may not.
fn plus_and_minus(expression: &str) -> bool {
    let terms: Vec<&str> = expression.split(['+', '-']).map(str::trim).collect();
    let (first, others) = terms.split_first().unwrap_or((&"", &[]));
    // "0 - received" and "-received" turn a sign, and add nothing
    (plain(first) || ["", "0"].contains(first)) && others.iter().all(|term| plain(term))
}

/// The sum of a column's values, whole numbers or decimals written as text, with as many places as the longest has; what is not there
/// adds nothing. None when no row has a value, or one isn't a number: then no sum is said.
fn added<'a>(values: impl Iterator<Item = &'a Value>) -> Option<Value> {
    let (mut sum, mut places, mut texts, mut any) = (0_i128, 0_u32, false, false);
    for value in values.filter(|value| !value.is_null()) {
        any = true;
        let (digits, of) = match value.as_str() {
            None => (i128::from(value.as_i64()?), 0),
            Some(text) => {
                texts = true;
                let (whole, part) = text.split_once('.').unwrap_or((text, ""));
                (
                    format!("{whole}{part}").parse().ok()?,
                    u32::try_from(part.len()).ok()?,
                )
            }
        };
        let most = places.max(of);
        let raised =
            |number: i128, from: u32| number.checked_mul(10_i128.checked_pow(most - from)?);
        sum = raised(sum, places)?.checked_add(raised(digits, of)?)?;
        places = most;
    }
    if !any {
        return None;
    }
    if !texts {
        return i64::try_from(sum).ok().map(Value::from);
    }
    let (sign, digits) = (
        if sum < 0 { "-" } else { "" },
        sum.unsigned_abs().to_string(),
    );
    let places = places as usize;
    let digits = format!("{digits:0>width$}", width = places + 1);
    let (whole, part) = digits.split_at(digits.len() - places);
    let point = if part.is_empty() { "" } else { "." };
    Some(Value::String(format!("{sign}{whole}{point}{part}")))
}

/// Whether a name may stand in a statement: a plain lower-case word.
fn plain(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && name.len() <= 63
}

fn named(value: &Value, field: &str, of: &str) -> Result<String, String> {
    let name = value[field]
        .as_str()
        .ok_or_else(|| format!("{of} has no {field}"))?;
    if plain(name) {
        Ok(name.to_string())
    } else {
        Err(format!(
            "{of}: the name {name} is not a plain word (lower-case letters, digits and _)"
        ))
    }
}

/// A field as the model gives it: its record type, name and class; for a line's field its slot, `f` and a number.
fn field_of(value: &Value) -> Result<Field, String> {
    let record_type = word(value, "record_type", "a field")?;
    if !matches!(record_type.as_str(), "party" | "item" | "variant" | "line") {
        return Err(format!(
            "a field of {record_type}: a field read by a report is of a party, an item, a variant or a line"
        ));
    }
    let slot = match value["slot"].as_str() {
        None => None,
        Some(slot) => {
            let numbered = slot.strip_prefix('f').is_some_and(|digits| {
                !digits.is_empty()
                    && digits.len() <= 9
                    && digits.chars().all(|c| c.is_ascii_digit())
            });
            if !numbered {
                return Err(format!(
                    "a field of {record_type}: the slot {slot} is not f and a number"
                ));
            }
            Some(slot.to_string())
        }
    };
    if record_type == "line" && slot.is_none() {
        return Err("a field of a line has a slot".to_string());
    }
    Ok(Field {
        name: named(value, "name", &format!("a field of {record_type}"))?,
        class: word(value, "class", "a field")?,
        record_type,
        slot,
        label: said(value, "label"),
    })
}

fn said(value: &Value, word: &str) -> Option<String> {
    value[word].as_str().map(str::to_string)
}

fn word(value: &Value, field: &str, of: &str) -> Result<String, String> {
    value[field]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{of} has no {field}"))
}

impl Model {
    /// The model as the gate reads it from the database. Every name is checked again here: a name that is not a plain
    /// word refuses the whole model, whatever the tables let through.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let mut subjects = Vec::new();
        for subject in value["subjects"].as_array().into_iter().flatten() {
            let code = word(subject, "code", "a subject")?;
            let of = format!("the subject {code}");
            let mut groupings = Vec::new();
            for grouping in subject["groupings"].as_array().into_iter().flatten() {
                let grouping_code = word(grouping, "code", "a grouping")?;
                let of = format!("the grouping {grouping_code}");
                let kind = match word(grouping, "kind", &of)?.as_str() {
                    "column" => GroupingKind::Column,
                    "unit" => GroupingKind::Unit,
                    "day" => GroupingKind::Day,
                    "month" => GroupingKind::Month,
                    "year" => GroupingKind::Year,
                    other => {
                        return Err(format!(
                            "{of}: the kind {other} is not one of column, unit, day, month, year"
                        ));
                    }
                };
                groupings.push(Grouping {
                    code: grouping_code,
                    kind,
                    column: named(grouping, "column", &of)?,
                    label: said(grouping, "label"),
                });
            }
            let (mut measures, mut business) = (Vec::new(), Vec::new());
            for measure in subject["measures"].as_array().into_iter().flatten() {
                let measure_code = word(measure, "code", "a measure")?;
                let of = format!("the measure {measure_code}");
                if measure["kind"].as_str() == Some("business") {
                    let expression = word(measure, "expression", &of)?;
                    let places = measure["places"].as_u64().unwrap_or(2);
                    if expression.trim().is_empty() || places > 6 {
                        return Err(format!(
                            "{of}: a business measure has an expression, and 0 to 6 places"
                        ));
                    }
                    business.push(BusinessMeasure {
                        code: measure_code,
                        version: measure["version"].as_i64().unwrap_or(1),
                        expression,
                        places: places as u8,
                        empty_note: said(measure, "empty_note"),
                        label: said(measure, "label"),
                        unit: said(measure, "unit"),
                    });
                    continue;
                }
                let aggregate = match word(measure, "aggregate", &of)?.as_str() {
                    "sum" => Aggregate::Sum,
                    "count" => Aggregate::Count,
                    "min" => Aggregate::Min,
                    "max" => Aggregate::Max,
                    "avg" => Aggregate::Avg,
                    other => {
                        return Err(format!(
                            "{of}: the aggregate {other} is not one of sum, count, min, max, avg"
                        ));
                    }
                };
                let sign = match word(measure, "sign", &of)?.as_str() {
                    "any" => Sign::Any,
                    "positive" => Sign::Positive,
                    "negative" => Sign::Negative,
                    other => {
                        return Err(format!(
                            "{of}: the sign {other} is not one of any, positive, negative"
                        ));
                    }
                };
                let value_kind = match word(measure, "value_kind", &of)?.as_str() {
                    "money" => ValueKind::Money,
                    "quantity" => ValueKind::Quantity,
                    "number" => ValueKind::Number,
                    other => {
                        return Err(format!(
                            "{of}: the kind of value {other} is not one of money, quantity, number"
                        ));
                    }
                };
                let column = if measure["column"].is_null() {
                    None
                } else {
                    Some(named(measure, "column", &of)?)
                };
                let field = if measure["field"].is_object() {
                    Some(field_of(&measure["field"])?)
                } else {
                    None
                };
                if column.is_some() && field.is_some() {
                    return Err(format!(
                        "{of}: a measure reads a column or a field, not both"
                    ));
                }
                if column.is_none() && field.is_none() && aggregate != Aggregate::Count {
                    return Err(format!("{of}: only a count needs no column"));
                }
                // its own filter and window (decision 0017): one that does not read refuses the model, as any word
                let filter = match measure["filter"].as_str() {
                    Some(text) => Some(
                        own_filter(text, &groupings, &code)
                            .map_err(|why| format!("{of}: {why}"))?,
                    ),
                    None => None,
                };
                let window = match measure["window"].as_str() {
                    Some(text) => Window::parse(text).map_err(|why| format!("{of}: {why}"))?,
                    None => Window::Period,
                };
                measures.push(Measure {
                    code: measure_code,
                    version: measure["version"].as_i64().unwrap_or(1),
                    aggregate,
                    column,
                    field,
                    sign,
                    value_kind,
                    filter,
                    window,
                    label: said(measure, "label"),
                    unit: said(measure, "unit"),
                });
            }
            subjects.push(Subject {
                view: named(subject, "view", &of)?,
                day_column: named(subject, "day_column", &of)?,
                unit_column: named(subject, "unit_column", &of)?,
                dims_column: if subject["dims_column"].is_null() {
                    None
                } else {
                    Some(named(subject, "dims_column", &of)?)
                },
                party_column: if subject["party_column"].is_null() {
                    None
                } else {
                    Some(named(subject, "party_column", &of)?)
                },
                item_column: if subject["item_column"].is_null() {
                    None
                } else {
                    Some(named(subject, "item_column", &of)?)
                },
                variant_column: if subject["variant_column"].is_null() {
                    None
                } else {
                    Some(named(subject, "variant_column", &of)?)
                },
                line_fields_column: if subject["line_fields_column"].is_null() {
                    None
                } else {
                    Some(named(subject, "line_fields_column", &of)?)
                },
                at_column: if subject["at_column"].is_null() {
                    None
                } else {
                    Some(named(subject, "at_column", &of)?)
                },
                code,
                measures,
                business,
                groupings,
            });
        }
        let dimensions = value["dimensions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|code| code.as_str().map(str::to_string))
            .collect();
        let mut fields = Vec::new();
        for field in value["fields"].as_array().into_iter().flatten() {
            fields.push(field_of(field)?);
        }
        Ok(Self {
            subjects,
            dimensions,
            fields,
        })
    }
}

impl Measure {
    /// The definition in words, as the answer gives it.
    pub fn definition(&self) -> String {
        let of_field = self
            .field
            .as_ref()
            .map(|field| format!("{}.{}", field.record_type, field.name));
        let column = self
            .column
            .as_deref()
            .or(of_field.as_deref())
            .unwrap_or("lines");
        let what = match (
            self.aggregate,
            self.column.is_some() || self.field.is_some(),
        ) {
            (Aggregate::Count, false) => "how many lines".to_string(),
            (Aggregate::Count, true) => format!("how many lines have {column}"),
            (Aggregate::Sum, _) => format!("the sum of {column}"),
            (Aggregate::Min, _) => format!("the least {column}"),
            (Aggregate::Max, _) => format!("the greatest {column}"),
            (Aggregate::Avg, _) => format!("the average of {column}"),
        };
        let counted =
            self.aggregate == Aggregate::Count && self.column.is_none() && self.field.is_none();
        let mut words = match self.sign {
            // a count of the lines has no sign to say
            _ if counted => what,
            Sign::Any => what,
            Sign::Positive => format!("{what} above zero"),
            Sign::Negative => format!("{what} below zero, given above zero"),
        };
        // its own filter and days, when it has them (decision 0017)
        if let Some(own) = &self.filter {
            words.push_str(&format!(", where {}", own.text));
        }
        match self.window {
            Window::Period => {}
            Window::BeforePeriod => words.push_str(", before the period"),
            Window::Trailing(1) => {
                words.push_str(", on the period's last day, or today while it is running")
            }
            Window::Trailing(days) => words.push_str(&format!(
                ", over the {days} days to the period's last day, or to today while it is running"
            )),
        }
        words
    }

    /// The aggregate as SQL, over the lines `l`: made of the three words and the value it measures, nothing else.
    /// `value` is what it measures as SQL: its column, or a line's field read by its slot and taken as a number.
    /// Its aggregate as SQL, over the value it reads; with its own conditions (its filter and its days, decision
    /// 0017), when it has any, beside its sign's.
    fn sql(&self, value: Option<&str>, own: &[String]) -> String {
        let amount = self.amount(value, own);
        match (self.aggregate, self.value_kind) {
            // a quantity keeps its four places, also when there is nothing to sum (found in task 5d: "0" beside "3.0000")
            (Aggregate::Sum, ValueKind::Quantity) => {
                format!("coalesce({amount}, 0)::numeric(28, 4)::text")
            }
            (Aggregate::Sum | Aggregate::Count, _) => format!("coalesce({amount}, 0)::text"),
            _ => format!("({amount})::text"),
        }
    }

    /// What a line must be to count for it: its sign's condition, and its own.
    fn counts(&self, value: Option<&str>, own: &[String]) -> Vec<String> {
        let mut conditions: Vec<String> = match (self.sign, value) {
            (Sign::Positive, Some(c)) => vec![format!("{c} > 0")],
            (Sign::Negative, Some(c)) => vec![format!("{c} < 0")],
            _ => Vec::new(),
        };
        conditions.extend(own.iter().cloned());
        conditions
    }

    /// The aggregate itself, a number, empty where nothing counted.
    fn amount(&self, value: Option<&str>, own: &[String]) -> String {
        let over = value.unwrap_or("*");
        let function = match self.aggregate {
            Aggregate::Sum => "sum",
            Aggregate::Count => "count",
            Aggregate::Min => "min",
            Aggregate::Max => "max",
            Aggregate::Avg => "avg",
        };
        let conditions = self.counts(value, own);
        let aggregate = if conditions.is_empty() {
            format!("{function}({over})")
        } else {
            format!(
                "{function}({over}) filter (where {})",
                conditions.join(" and ")
            )
        };
        // a sum below zero is given above zero; a sum or a count of nothing is zero, not empty
        match (self.sign, self.aggregate) {
            (Sign::Negative, Aggregate::Sum | Aggregate::Min | Aggregate::Max | Aggregate::Avg) => {
                format!("-{aggregate}")
            }
            _ => aggregate,
        }
    }
}

const FILTER_FORM: &str = "a filter is <grouping> = <value>, <grouping> in <value>, <value>, or <grouping> between <a> and <b>";
const PERIOD_FORM: &str = "write a year (2027), a month (2027-01), a day (2027-01-15), or two of them joined by .. (2027-01..2027-03), \
                           this-month, last-month, or last:<n>d (the n days that end today, 1 to 3660)";

/// The parts of a text between a separator, outside double quotes. `None` when a quote is not closed.
fn parts(text: &str, separator: &str) -> Option<Vec<String>> {
    let (mut found, mut part, mut quoted) = (Vec::new(), String::new(), false);
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '"' {
            quoted = !quoted;
        }
        if !quoted && rest.starts_with(separator) {
            found.push(std::mem::take(&mut part));
            rest = &rest[separator.len()..];
            continue;
        }
        part.push(c);
        rest = &rest[c.len_utf8()..];
    }
    if quoted {
        return None;
    }
    found.push(part);
    Some(found)
}

/// One value: bare, or in double quotes with a quote inside doubled.
fn value_of(text: &str, grouping: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("the filter on {grouping} has no value"));
    }
    if let Some(inner) = text.strip_prefix('"') {
        let Some(inner) = inner.strip_suffix('"') else {
            return Err(format!(
                "the filter on {grouping}: a quote is not closed, or text follows it"
            ));
        };
        // inside, a quote stands only doubled
        if inner.replace("\"\"", "").contains('"') {
            return Err(format!(
                "the filter on {grouping}: a quote inside a value is doubled"
            ));
        }
        return Ok(inner.replace("\"\"", "\""));
    }
    if text.contains(char::is_whitespace) || text.contains('"') {
        return Err(format!(
            "the filter on {grouping}: a value with a space or a quote is written in double quotes"
        ));
    }
    Ok(text.to_string())
}

fn filter_of(text: &str) -> Result<Filter, String> {
    let unread = || format!("the filter \"{text}\" does not read: {FILTER_FORM}");
    let name_end = text
        .find(|c: char| c.is_whitespace() || c == '=')
        .ok_or_else(unread)?;
    let grouping = text[..name_end].to_string();
    if grouping.is_empty() {
        return Err(unread());
    }
    let rest = text[name_end..].trim_start();
    let between = |rest: &str| -> Result<Vec<String>, String> {
        let two = || {
            format!(
                "the filter on {grouping}: between takes two values, as in {grouping} between A and B"
            )
        };
        let sides = parts(rest, " and ")
            .ok_or_else(|| format!("the filter on {grouping}: a quote is not closed"))?;
        if sides.len() != 2 || sides.iter().any(|side| side.trim().is_empty()) {
            return Err(two());
        }
        sides.iter().map(|side| value_of(side, &grouping)).collect()
    };
    let (operator, values) = if let Some(rest) = rest.strip_prefix('=') {
        ("=", vec![value_of(rest, &grouping)?])
    } else if let Some(rest) = rest
        .strip_prefix("in ")
        .or(rest.strip_suffix("in").filter(|r| r.is_empty()))
    {
        let listed = parts(rest, ",")
            .ok_or_else(|| format!("the filter on {grouping}: a quote is not closed"))?;
        let values: Result<Vec<String>, String> =
            listed.iter().map(|one| value_of(one, &grouping)).collect();
        ("in", values?)
    } else if let Some(rest) = rest.strip_prefix("between ") {
        ("between", between(&format!(" {rest} "))?)
    } else if rest == "between" {
        ("between", between("")?)
    } else {
        return Err(unread());
    };
    Ok(Filter {
        grouping,
        operator: operator.to_string(),
        values,
    })
}

/// A day of the calendar: year, month, day.
pub(crate) type Day = (i64, u32, u32);

/// The last day of a month of the calendar; `None` when there is no such month.
pub(crate) fn last_day(year: i64, month: u32) -> Option<u32> {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if leap { 29 } else { 28 }),
        _ => None,
    }
}

/// The number of a day of the calendar, counted from 1 January 1970 (the proleptic Gregorian calendar).
fn day_number((year, month, day): Day) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let of_era = year - era * 400;
    let month = i64::from(month);
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

/// The day of the calendar of a day's number.
fn day_of_number(number: i64) -> Day {
    let shifted = number + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let of_cycle = shifted - era * 146_097;
    let of_era = (of_cycle - of_cycle / 1460 + of_cycle / 36_524 - of_cycle / 146_096) / 365;
    let of_year = of_cycle - (365 * of_era + of_era / 4 - of_era / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u32;
    let year = of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The day `back` days before a day written `YYYY-MM-DD`, written the same way.
/// The last day there is of a period: its last day; today while it is running, as nothing is known of the days to come (M8:
/// "the last 4 weeks" of a month just begun were counted back from its end, and held nothing). A period wholly to come keeps
/// its own last day. One without a last day ends today, or on its first day if that is still to come.
fn last_day_there_is((from, to): &(Option<String>, Option<String>), today: &str) -> String {
    let begun = from.as_deref().is_none_or(|from| from <= today);
    match (to.as_deref(), begun) {
        (Some(to), true) => to.min(today),
        (Some(to), false) => to,
        (None, true) => today,
        (None, false) => from.as_deref().unwrap_or(today),
    }
    .to_string()
}

/// The days that windows count, in words: `4 weeks to 24 December 2026`.
pub fn window_words(days: &[u32], to: &str) -> Option<String> {
    let to = day_words(to)?;
    let spans: Vec<String> = days
        .iter()
        .map(|days| match days {
            1 => "1 day".to_string(),
            n if n % 7 == 0 && *n > 7 => format!("{} weeks", n / 7),
            n => format!("{n} days"),
        })
        .collect();
    (!spans.is_empty()).then(|| format!("{} to {to}", spans.join(", ")))
}

/// A day in words: `24 December 2026`.
pub fn day_words(day: &str) -> Option<String> {
    let ((year, month, day), _) = days_of(day)?;
    let month = [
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
    ]
    .get(month as usize - 1)?;
    Some(format!("{day} {month} {year}"))
}

fn days_before(text: &str, back: u32) -> Option<String> {
    let ((year, month, day), _) = days_of(text)?;
    let (year, month, day) = day_of_number(day_number((year, month, day)) - i64::from(back));
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

/// One side of a period: a year, a month or a day, as its first and its last day.
pub(crate) fn days_of(text: &str) -> Option<(Day, Day)> {
    let numbers: Vec<&str> = text.split('-').collect();
    let digits = |part: &str, n: usize| part.len() == n && part.chars().all(|c| c.is_ascii_digit());
    if !digits(numbers.first()?, 4) || numbers[1..].iter().any(|part| !digits(part, 2)) {
        return None;
    }
    let year: i64 = numbers[0].parse().ok()?;
    match numbers.len() {
        1 => Some(((year, 1, 1), (year, 12, 31))),
        2 => {
            let month: u32 = numbers[1].parse().ok()?;
            Some(((year, month, 1), (year, month, last_day(year, month)?)))
        }
        3 => {
            let (month, day): (u32, u32) = (numbers[1].parse().ok()?, numbers[2].parse().ok()?);
            if day == 0 || day > last_day(year, month)? {
                return None;
            }
            Some(((year, month, day), (year, month, day)))
        }
        _ => None,
    }
}

fn written((year, month, day): Day) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

fn period_of(text: &str) -> Result<Period, String> {
    let not_one = || format!("the period {text} is not one: {PERIOD_FORM}");
    match text.trim() {
        "this-month" => return Ok(Period::ThisMonth),
        "last-month" => return Ok(Period::LastMonth),
        words if words.starts_with("last:") => {
            let days = &words["last:".len()..];
            return days
                .strip_suffix('d')
                .filter(|n| !n.is_empty() && n.len() <= 4 && n.chars().all(|c| c.is_ascii_digit()))
                .and_then(|n| n.parse().ok())
                .filter(|n| (1..=MOST_TRAILING_DAYS).contains(n))
                .map(Period::Last)
                .ok_or_else(not_one);
        }
        _ => {}
    }
    let (from, to) = match text.split_once("..") {
        None => {
            let (first, last) = days_of(text.trim()).ok_or_else(not_one)?;
            (Some(first), Some(last))
        }
        Some((from, to)) => {
            let side = |part: &str, first: bool| -> Result<Option<Day>, String> {
                if part.trim().is_empty() {
                    return Ok(None);
                }
                let (begins, ends) = days_of(part.trim()).ok_or_else(not_one)?;
                Ok(Some(if first { begins } else { ends }))
            };
            (side(from, true)?, side(to, false)?)
        }
    };
    match (from, to) {
        (None, None) => Err(not_one()),
        (Some(from), Some(to)) if from > to => {
            Err(format!("the period {text} ends before it begins"))
        }
        _ => Ok(Period::Days(from.map(written), to.map(written))),
    }
}

impl Question {
    /// The question from the inputs of `report.query`, or every fault of its form at once.
    pub fn parse(inputs: &Map<String, Value>) -> Result<Self, Vec<String>> {
        let mut faults = Vec::new();
        let listed = |name: &str, what: &str, faults: &mut Vec<String>| -> Vec<String> {
            let mut codes: Vec<String> = Vec::new();
            for code in inputs
                .get(name)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|code| !code.trim().is_empty())
            {
                if codes.iter().any(|seen| seen == code) {
                    faults.push(format!("the {what} {code} is asked twice"));
                } else {
                    codes.push(code.to_string());
                }
            }
            codes
        };
        let measures = listed("measures", "measure", &mut faults);
        let group_by = listed("group_by", "grouping", &mut faults);
        if measures.is_empty() {
            faults.push("a question names at least one measure".to_string());
        }
        let mut filters = Vec::new();
        if let Some(text) = inputs.get("where").and_then(Value::as_str) {
            match parts(text, ";") {
                None => faults.push("a filter: a quote is not closed".to_string()),
                Some(each) => {
                    for part in each
                        .iter()
                        .map(|part| part.trim())
                        .filter(|p| !p.is_empty())
                    {
                        match filter_of(part) {
                            Ok(filter) => filters.push(filter),
                            Err(fault) => faults.push(fault),
                        }
                    }
                }
            }
        }
        let period = match inputs.get("period").and_then(Value::as_str) {
            None => Period::Days(None, None),
            Some(text) => period_of(text).unwrap_or_else(|fault| {
                faults.push(fault);
                Period::Days(None, None)
            }),
        };
        let unit_level = match inputs.get("unit_level") {
            None | Some(Value::Null) => None,
            Some(level) => {
                match level.as_u64().and_then(|n| u32::try_from(n).ok()) {
                    Some(depth) if depth <= 64 => Some(depth),
                    _ => {
                        faults.push("unit_level is a whole number: 0 for the root, 1 for the units under it".into());
                        None
                    }
                }
            }
        };
        let limit = match inputs.get("limit") {
            None | Some(Value::Null) => ROWS_UNLESS_ASKED,
            Some(limit) => match limit.as_u64().and_then(|n| usize::try_from(n).ok()) {
                Some(rows) if (1..=MOST_ROWS).contains(&rows) => rows,
                _ => {
                    faults.push(format!("limit is from 1 to {MOST_ROWS}"));
                    ROWS_UNLESS_ASKED
                }
            },
        };
        let mut heads: Vec<(String, String)> = Vec::new();
        for part in inputs
            .get("heads")
            .and_then(Value::as_str)
            .into_iter()
            .flat_map(|text| text.split(';'))
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            let (code, label) = part.split_once('=').unwrap_or((part, ""));
            let (code, label) = (code.trim(), label.trim());
            if !measures.iter().chain(&group_by).any(|asked| asked == code) {
                faults.push(format!(
                    "a head for {code}, which is no column of the question"
                ));
            } else if label.is_empty()
                || label.chars().count() > 40
                || label.chars().any(char::is_control)
            {
                faults.push(format!(
                    "the head for {code} is not one: write <column> = <label>, on one line, at most 40 characters"
                ));
            } else {
                heads.push((code.to_string(), label.to_string()));
            }
        }
        if faults.is_empty() {
            Ok(Self {
                heads,
                measures,
                group_by,
                filters,
                period,
                unit_level,
                limit,
            })
        } else {
            Err(faults)
        }
    }
}

/// What a grouping of the question is in the model: one of the subject's own, a dimension of the business, or a field
/// of its dictionary.
enum Found<'a> {
    Own(&'a Grouping),
    Dimension(&'a str),
    /// A field of the row's party, item or variant, and the subject's column that holds that record's id.
    Field(&'a Field, &'a str),
    /// A field of the line itself, and the subject's column that holds a line's fields by slot.
    LineField(&'a Field, &'a str),
}

/// The binds of a statement, numbered as they are added.
struct Binds(Vec<String>);

impl Binds {
    fn add(&mut self, value: &str) -> String {
        self.0.push(value.to_string());
        format!("${}", self.0.len())
    }
}

/// A measure of an answer: a base measure, or a business measure with its checked expression and what it reads.
enum Shown<'a> {
    Base(&'a Measure),
    Business(&'a BusinessMeasure, Box<Checked>, Vec<&'a Measure>),
}

fn base_measure<'a>(model: &'a Model, code: &str) -> Option<(&'a Subject, &'a Measure)> {
    model.subjects.iter().find_map(|subject| {
        subject
            .measures
            .iter()
            .find(|measure| measure.code == code)
            .map(|measure| (subject, measure))
    })
}

fn business_measure<'a>(
    model: &'a Model,
    code: &str,
) -> Option<(&'a Subject, &'a BusinessMeasure)> {
    model.subjects.iter().find_map(|subject| {
        subject
            .business
            .iter()
            .find(|measure| measure.code == code)
            .map(|measure| (subject, measure))
    })
}

/// An expression checked as a business measure: its only facts are the base measures, each a number; it is a number;
/// it reads at least one measure, and all it reads are of one subject. The error names its line and column, and what
/// is unknown.
fn checked_against<'a>(
    model: &'a Model,
    expression: &str,
) -> Result<(Checked, &'a Subject, Vec<&'a Measure>), String> {
    let schema = model
        .subjects
        .iter()
        .flat_map(|subject| subject.measures.iter())
        .fold(Schema::new(), |schema, measure| {
            schema.fact(&measure.code, Type::Number)
        });
    let checked =
        check(expression, &schema, &Limits::default()).map_err(|error| error.to_string())?;
    if checked.ty() != &Type::Number {
        return Err(format!(
            "line 1, column 1: a measure is a number, not {}",
            checked.ty().said()
        ));
    }
    let reads: Vec<(&Subject, &Measure)> = checked
        .facts_read()
        .iter()
        .filter_map(|code| base_measure(model, code))
        .collect();
    let Some((subject, _)) = reads.first() else {
        return Err("a measure reads at least one measure: this expression names none".to_string());
    };
    if let Some((other, measure)) = reads.iter().find(|(of, _)| of.code != subject.code) {
        return Err(format!(
            "the measure {} is of the subject {}, the others of {}: a measure is of one subject",
            measure.code, other.code, subject.code
        ));
    }
    Ok((
        checked,
        subject,
        reads.iter().map(|(_, measure)| *measure).collect(),
    ))
}

/// What `measure.define` may write: the subject of a business measure and the base measures it reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedMeasure {
    pub subject: String,
    pub uses: Vec<String>,
}

/// A business measure checked before it is defined (task 5b): its code is a plain word and not a base measure's (a
/// base measure is the installer's); its expression checks against the base measures.
pub fn check_measure(
    model: &Model,
    code: &str,
    expression: &str,
) -> Result<CheckedMeasure, String> {
    if !plain(code) {
        return Err(format!(
            "the code {code} is not a plain word (lower-case letters, digits and _)"
        ));
    }
    if base_measure(model, code).is_some() {
        return Err(format!(
            "{code} is a base measure: a base measure is the installer's, and no command writes one"
        ));
    }
    let (_, subject, reads) = checked_against(model, expression)?;
    Ok(CheckedMeasure {
        subject: subject.code.clone(),
        uses: reads.iter().map(|measure| measure.code.clone()).collect(),
    })
}

/// Whole minor units as the currency's major units, exactly: `22500` at two places is `225.00`; at none, as it is.
fn major_units(minor: &str, places: u32) -> Option<String> {
    let amount: i128 = minor.trim().parse().ok()?;
    if places == 0 {
        return Some(amount.to_string());
    }
    let scale = 10i128.checked_pow(places)?;
    let sign = if amount < 0 { "-" } else { "" };
    let whole = amount.unsigned_abs();
    Some(format!(
        "{sign}{}.{:0width$}",
        whole / scale.unsigned_abs(),
        whole % scale.unsigned_abs(),
        width = places as usize
    ))
}

impl Worked {
    /// The value for one row, from the row's base values: rounded half to even to its places; or why not. A money
    /// value enters in its currency's major units (task 5g): the row's currency, never a guess at two places.
    fn value(
        &self,
        summed: &BTreeMap<&str, Option<&String>>,
        kinds: &BTreeMap<&str, ValueKind>,
        currency: Option<&str>,
    ) -> Result<String, String> {
        let mut facts = Facts::new();
        for code in &self.reads {
            let text = summed
                .get(code.as_str())
                .copied()
                .flatten()
                .ok_or_else(|| format!("{code} has no value in this row"))?;
            let read = if kinds.get(code.as_str()) == Some(&ValueKind::Money) {
                let currency = currency.ok_or_else(|| {
                    format!("{code} is money without its currency in this row: no value")
                })?;
                major_units(text, crate::currencies::minor_unit(currency)).ok_or_else(|| {
                    format!(
                        "{code} is {text}, which is not a whole amount of {currency} it can read"
                    )
                })?
            } else {
                text.clone()
            };
            let number = Decimal::parse(&read)
                .map_err(|_| format!("{code} is {text}, which is not a number it can read"))?;
            facts.insert(code.clone(), X::Number(number));
        }
        match self
            .checked
            .evaluate(&facts, &Rows::new(), &Limits::default())
        {
            Ok(X::Number(value)) => value
                .rounded(self.places)
                .map(|rounded| rounded.to_string())
                .map_err(|error| error.to_string()),
            Ok(other) => Err(format!("it gave {other}, not a number")),
            // nothing to divide by: the measure's own words, when it has them (M8, task 8a)
            Err(error)
                if error.kind == EvalErrorKind::DivisionByZero && self.empty_note.is_some() =>
            {
                Err(self.empty_note.clone().unwrap_or_default())
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

impl Statement {
    /// The head of each column, by its code. Two never read the same: a field says what it is of, "Size (variant)" beside
    /// "Size (item)", and what is still the same is numbered.
    pub fn heads(&self) -> Vec<(String, Head)> {
        let mut labels: Vec<String> = self
            .columns
            .iter()
            .map(|column| {
                column
                    .label
                    .clone()
                    .unwrap_or_else(|| made_label(&column.code))
            })
            .collect();
        let alike = |labels: &[String], at: usize| {
            labels.iter().enumerate().any(|(other, label)| {
                other != at && label.to_lowercase() == labels[at].to_lowercase()
            })
        };
        let before = labels.clone();
        for (at, column) in self.columns.iter().enumerate() {
            if let (true, Some((of, _))) = (alike(&before, at), column.code.split_once('.')) {
                labels[at] = format!("{} ({of})", before[at]);
            }
        }
        for at in 1..labels.len() {
            let (plain, mut n) = (labels[at].clone(), 1);
            while labels[..at]
                .iter()
                .any(|label| label.to_lowercase() == labels[at].to_lowercase())
            {
                n += 1;
                labels[at] = format!("{plain} ({n})");
            }
        }
        self.columns
            .iter()
            .zip(labels)
            .map(|(column, label)| {
                let unit = column.unit.clone();
                (column.code.clone(), Head { label, unit })
            })
            .collect()
    }

    /// What the rows of the whole answer come to: `[{"currency", "rows", "values": {<measure>: <sum>}}]`, one for each currency where
    /// they have one, in their order. Exact, in the shape of the rows' own values. None for a currency with a single row.
    pub fn sums(&self, rows: &[Value]) -> Vec<Value> {
        let by_currency = self
            .columns
            .iter()
            .take(self.groupings)
            .any(|column| column.code == "currency");
        let mut parts: Vec<(Option<&str>, Vec<&Value>)> = Vec::new();
        for row in rows {
            let currency = row["currency"].as_str().filter(|_| by_currency);
            match parts.iter_mut().find(|(of, _)| *of == currency) {
                Some((_, those)) => those.push(row),
                None => parts.push((currency, vec![row])),
            }
        }
        parts
            .iter()
            .filter(|(_, rows)| rows.len() > 1)
            .filter_map(|(currency, rows)| {
                let values: Map<String, Value> = self
                    .columns
                    .iter()
                    .filter(|column| column.adds)
                    .filter_map(|column| {
                        let sum = added(rows.iter().map(|row| &row[column.code.as_str()]))?;
                        Some((column.code.clone(), sum))
                    })
                    .collect();
                if values.is_empty() {
                    return None;
                }
                let mut sum = json!({"rows": rows.len(), "values": values});
                if let Some(currency) = currency {
                    sum["currency"] = json!(currency);
                }
                Some(sum)
            })
            .collect()
    }

    /// One row of the answer from one row of the database (every value as text, or none): the groupings, then each
    /// measure in the order asked. With it, each business measure that could not be worked out for this row, and why.
    pub fn row(&self, texts: &[Option<String>]) -> (Map<String, Value>, Vec<(String, String)>) {
        let summed: BTreeMap<&str, Option<&String>> = self
            .summed
            .iter()
            .enumerate()
            .map(|(at, (code, _, _))| {
                (
                    code.as_str(),
                    texts.get(self.groupings + at).and_then(Option::as_ref),
                )
            })
            .collect();
        let kinds: BTreeMap<&str, ValueKind> = self
            .summed
            .iter()
            .map(|(code, kind, _)| (code.as_str(), *kind))
            .collect();
        // the row's currency, when the statement groups by it (a money measure brings it: task 5)
        let currency = self
            .columns
            .iter()
            .take(self.groupings)
            .position(|column| column.code == "currency")
            .and_then(|at| texts.get(at))
            .and_then(Option::as_deref);
        let (mut row, mut problems) = (Map::new(), Vec::new());
        for (at, column) in self.columns.iter().enumerate() {
            let value = if at < self.groupings {
                texts
                    .get(at)
                    .cloned()
                    .flatten()
                    .map_or(Value::Null, Value::String)
            } else if let Some(worked) =
                self.worked.iter().find(|worked| worked.code == column.code)
            {
                match worked.value(&summed, &kinds, currency) {
                    Ok(text) => Value::String(text),
                    Err(why) => {
                        problems.push((column.code.clone(), why));
                        Value::Null
                    }
                }
            } else {
                let decimal = self
                    .summed
                    .iter()
                    .any(|(code, _, decimal)| *decimal && code == &column.code);
                match (
                    summed.get(column.code.as_str()).copied().flatten(),
                    column.value_kind.filter(|_| !decimal),
                ) {
                    (None, _) => Value::Null,
                    // money in minor units and a count are whole numbers; a quantity keeps its places as text
                    (Some(text), Some(ValueKind::Money | ValueKind::Number)) => text
                        .parse::<i64>()
                        .map(Value::from)
                        .unwrap_or_else(|_| Value::String(text.clone())),
                    (Some(text), _) => Value::String(text.clone()),
                }
            };
            row.insert(column.code.clone(), value);
        }
        (row, problems)
    }
}

/// The statement of a question on a model, for one business; or every fault at once.
/// `today` is the day it is where the business is, as `YYYY-MM-DD`: a period that is running ends there, for what is read as
/// of its last day.
/// The moments some days lie in, for an index to find them beside a condition on the days themselves, which decide: two days
/// wider at each end, more than any two time zones lie apart (26 hours). Each bound compares two `timestamptz`: a view that is a
/// security barrier lets a condition through only where its operator is known to leak nothing, and `timestamptz >= date` is not
/// (core migration 0095). `from` and `to` are the statement's own places, `$2`; none is set where there is no day, as a condition
/// "no day or ..." is one no index serves.
pub fn moments(at: &str, from: Option<&str>, to: Option<&str>) -> Vec<String> {
    let first = from.map(|from| format!("{at} >= ({from}::date - 2)::timestamptz"));
    let last = to.map(|to| format!("{at} < ({to}::date + 3)::timestamptz"));
    first.into_iter().chain(last).collect()
}

/// The columns of `reporting.journal_line` that a balance knows too (core migration 0114). A line's document, its dimensions
/// and its own fields are not among them: what was there before a day can't be told by those from a balance.
const OF_A_BALANCE: [&str; 12] = [
    "account",
    "account_kind",
    "item",
    "item_code",
    "party",
    "units",
    "currency",
    "amount_minor",
    "quantity",
    "party_id",
    "item_id",
    "variant_id",
];

/// Whether a grouping or a filter asks for what a balance knows. A day, a month or a year it doesn't.
fn of_a_balance(found: &Found<'_>) -> bool {
    match found {
        Found::Own(grouping) => OF_A_BALANCE.contains(&grouping.column.as_str()),
        Found::Field(_, column) => OF_A_BALANCE.contains(column),
        Found::Dimension(_) | Found::LineField(..) => false,
    }
}

/// Whether a measure can be worked out from the balances and the lines since a day: what was there before is a sum of amounts or
/// of quantities, whatever their sign, and every column read is one a balance knows.
fn from_balances(subject: &Subject, one: &Measure) -> bool {
    let known = |column: &str| OF_A_BALANCE.contains(&column);
    let filter = one.filter.as_ref().is_none_or(|own| {
        subject
            .groupings
            .iter()
            .any(|g| g.code == own.filter.grouping && of_a_balance(&Found::Own(g)))
    });
    let read = one.field.is_none() && one.column.as_deref().is_none_or(known);
    let past = one.window != Window::BeforePeriod
        || (one.aggregate == Aggregate::Sum
            && one.sign == Sign::Any
            && matches!(one.column.as_deref(), Some("quantity" | "amount_minor")));
    filter && read && past
}

/// The day before which a question takes what was there from the balances; none when it asks for nothing before its period, or
/// for what a balance can't tell. A window that counts back may begin before the period: from its first day on, each line is
/// read as it is.
fn standing_from(
    subject: &Subject,
    measures: &[&Measure],
    named: &[Found<'_>],
    from: Option<&str>,
    last_day: &str,
) -> Option<String> {
    let past = |one: &&Measure| one.window == Window::BeforePeriod;
    if subject.view != "journal_line"
        || !measures.iter().any(past)
        || !measures.iter().all(|one| from_balances(subject, one))
        || !named.iter().all(of_a_balance)
    {
        return None;
    }
    let mut first = from?.to_string();
    for one in measures {
        if let Window::Trailing(back) = one.window {
            first = first.min(days_before(last_day, back - 1)?);
        }
    }
    Some(first)
}

/// The kinds of account whose past the measures ask for, when each of them names its own: the others' are not read.
fn kinds_before(subject: &Subject, measures: &[&Measure]) -> Option<Vec<String>> {
    let mut kinds = Vec::new();
    for one in measures {
        if one.window != Window::BeforePeriod {
            continue;
        }
        let own = &one.filter.as_ref()?.filter;
        let by_kind = subject
            .groupings
            .iter()
            .any(|g| g.code == own.grouping && g.column == "account_kind");
        if !by_kind || own.operator == "between" {
            return None;
        }
        kinds.extend(own.values.iter().cloned());
    }
    kinds.sort_unstable();
    kinds.dedup();
    Some(kinds)
}

pub fn build(
    model: &Model,
    question: &Question,
    business: &str,
    today: &str,
) -> Result<Statement, Vec<String>> {
    let (from, to, period_asked) = question.period.days(today);
    let period = (from, to);
    let last_day = last_day_there_is(&period, today);
    let mut faults = Vec::new();
    // the measures, and the one subject they are of: a base measure is summed; a business measure is worked out from
    // the base measures it reads, which the statement sums whether or not they were asked for
    let mut measures: Vec<&Measure> = Vec::new();
    let mut shown: Vec<Shown<'_>> = Vec::new();
    let mut subject: Option<&Subject> = None;
    for code in &question.measures {
        let (of, entry) = if let Some((of, measure)) = base_measure(model, code) {
            (of, Shown::Base(measure))
        } else if let Some((of, measure)) = business_measure(model, code) {
            match checked_against(model, &measure.expression) {
                Ok((checked, _, reads)) => (of, Shown::Business(measure, Box::new(checked), reads)),
                Err(why) => {
                    faults.push(format!("the measure {code} no longer checks: {why}"));
                    continue;
                }
            }
        } else {
            faults.push(format!("there is no measure {code}"));
            continue;
        };
        match subject {
            Some(first) if first.code != of.code => faults.push(format!(
                "the measure {code} is of the subject {}, the others of {}: a question is of one subject",
                of.code, first.code
            )),
            _ => subject = Some(of),
        }
        shown.push(entry);
    }
    // what the statement sums: the base measures asked for, in the order asked, then those a business measure reads
    for entry in &shown {
        if let Shown::Base(measure) = entry {
            measures.push(measure);
        }
    }
    for entry in &shown {
        if let Shown::Business(_, _, reads) = entry {
            for read in reads {
                if !measures.iter().any(|summed| summed.code == read.code) {
                    measures.push(read);
                }
            }
        }
    }
    let Some(subject) = subject.or(model.subjects.first()) else {
        faults.push("there is no subject to ask".to_string());
        return Err(faults);
    };
    let find = |code: &str| -> Option<Found<'_>> {
        if let Some(own) = subject
            .groupings
            .iter()
            .find(|grouping| grouping.code == code)
        {
            return Some(Found::Own(own));
        }
        if let Some((record_type, name)) = code.split_once('.') {
            if record_type == "line" {
                return model
                    .fields
                    .iter()
                    .find(|field| {
                        field.record_type == "line" && field.name == name && field.slot.is_some()
                    })
                    .zip(subject.line_fields_column.as_deref())
                    .map(|(field, column)| Found::LineField(field, column));
            }
            let column = match record_type {
                "party" => subject.party_column.as_deref(),
                "item" => subject.item_column.as_deref(),
                "variant" => subject.variant_column.as_deref(),
                _ => None,
            };
            return model
                .fields
                .iter()
                .find(|field| {
                    field.record_type == record_type
                        && field.name == name
                        && field.class != "personal"
                })
                .zip(column)
                .map(|(field, column)| Found::Field(field, column));
        }
        (subject.dims_column.is_some())
            .then(|| model.dimensions.iter().find(|dimension| *dimension == code))
            .flatten()
            .map(|dimension| Found::Dimension(dimension))
    };

    // why a field of the dictionary is not a grouping here, when it is not: said in its own words
    let not_a_grouping = |code: &str| -> Option<String> {
        let (record_type, name) = code.split_once('.')?;
        let field = model
            .fields
            .iter()
            .find(|field| field.record_type == record_type && field.name == name)?;
        if field.class == "personal" {
            return Some(format!(
                "{code} is of the class personal: a personal field is not a grouping (reading one is logged, record by record)"
            ));
        }
        let has_column = match record_type {
            "party" => subject.party_column.is_some(),
            "line" => subject.line_fields_column.is_some(),
            "variant" => subject.variant_column.is_some(),
            _ => subject.item_column.is_some(),
        };
        (!has_column).then(|| {
            format!(
                "the subject {} has no {record_type} to read a field of: {code} is not a grouping of it",
                subject.code
            )
        })
    };

    let mut binds = Binds(Vec::new());
    let of_business = binds.add(business);
    // a record's fields are joined once for each record type, as they stand on the last day there is
    let mut joins: Vec<String> = Vec::new();
    let mut needs: Vec<(String, String)> = Vec::new();
    // whether a party's or an item's field is read: those are read as of a day; a line's field is the line's own
    let mut dated = false;
    // a grouping as SQL: the model's own column, or a dimension's value by its code (a bind)
    let expression = |found: &Found<'_>, binds: &mut Binds, joins: &mut Vec<String>| -> String {
        match found {
            Found::Own(grouping) => {
                let column = format!("l.\"{}\"", grouping.column);
                match grouping.kind {
                    GroupingKind::Column | GroupingKind::Day => format!("{column}::text"),
                    GroupingKind::Month => format!("left({column}::text, 7)"),
                    GroupingKind::Year => format!("left({column}::text, 4)"),
                    // the codes from the root down to the line's unit: the one at the depth asked, or its own
                    GroupingKind::Unit => match question.unit_level {
                        Some(depth) => {
                            format!("{column}[least({}, cardinality({column}))]", depth + 1)
                        }
                        None => format!("{column}[cardinality({column})]"),
                    },
                }
            }
            Found::Dimension(code) => {
                let dims = subject.dims_column.as_deref().unwrap_or_default();
                format!("(l.\"{dims}\" ->> {})", binds.add(code))
            }
            Found::Field(field, column) => {
                let alias = format!("f_{}", field.record_type);
                let joined = format!(") {alias} on ");
                if !joins.iter().any(|join| join.contains(&joined)) {
                    let kind = binds.add(&field.record_type);
                    let day = binds.add(&last_day);
                    joins.push(format!(
                        " left join control.record_fields_on({kind}, {day}{joined}{alias}.record_id = l.\"{column}\""
                    ));
                }
                format!("({alias}.fields ->> {})", binds.add(&field.name))
            }
            Found::LineField(field, column) => {
                let slot = field.slot.as_deref().unwrap_or_default();
                format!("(l.\"{column}\" ->> {})", binds.add(slot))
            }
        }
    };

    // the columns: the groupings as asked, the currency a money measure brings, then the measures
    let mut asked: Vec<String> = question.group_by.clone();
    let money = measures
        .iter()
        .any(|measure| measure.value_kind == ValueKind::Money);
    if money
        && !asked.iter().any(|code| code == "currency")
        && subject
            .groupings
            .iter()
            .any(|grouping| grouping.code == "currency")
    {
        asked.push("currency".to_string());
    }
    let (mut selected, mut columns) = (Vec::new(), Vec::new());
    for code in &asked {
        if let Some(fault) = not_a_grouping(code) {
            faults.push(fault);
            continue;
        }
        match find(code) {
            None => faults.push(format!("there is no grouping {code}")),
            Some(found) => {
                if let Found::Field(field, _) = &found {
                    needs.push((code.clone(), field.class.clone()));
                    dated = true;
                }
                if let Found::LineField(field, _) = &found {
                    let of_the_line = (code.clone(), field.class.clone());
                    needs.push(of_the_line);
                }
                selected.push(expression(&found, &mut binds, &mut joins));
                let label = match &found {
                    Found::Own(grouping) => grouping.label.clone(),
                    Found::Field(field, _) | Found::LineField(field, _) => field.label.clone(),
                    Found::Dimension(_) => None,
                };
                columns.push(Column {
                    code: code.clone(),
                    value_kind: None,
                    measure: None,
                    label,
                    unit: None,
                    adds: false,
                });
            }
        }
    }
    let groupings = selected.len();
    // a measure's own days (decision 0017): a window needs the side of the period it counts from, and gives one
    // figure for the question, so it is not grouped by a day, a month or a year
    let (from, to) = (&period.0, &period.1);
    let windowed = measures
        .iter()
        .any(|measure| measure.window != Window::Period);
    for measure in &measures {
        match measure.window {
            Window::BeforePeriod if from.is_none() => faults.push(format!(
                "the measure {} counts the days before the period: it needs a period with a first day",
                measure.code
            )),
            _ => {}
        }
        if measure.window != Window::Period {
            for code in &asked {
                let by_time = subject.groupings.iter().any(|grouping| {
                    &grouping.code == code
                        && matches!(
                            grouping.kind,
                            GroupingKind::Day | GroupingKind::Month | GroupingKind::Year
                        )
                });
                if by_time {
                    faults.push(format!(
                        "the measure {} has the window {}: it gives one figure for the question, and is not grouped by {code}",
                        measure.code,
                        measure.window.word()
                    ));
                }
            }
        }
    }
    let day = format!("l.\"{}\"", subject.day_column);
    let at = subject.at_column.as_ref().map(|at| format!("l.\"{at}\""));
    // what each base measure measures: its column, or a line's field by its slot, taken as a number. A field brings
    // the class its reader must hold.
    let mut values: Vec<Option<(String, String)>> = Vec::new();
    // for each: when a line of the asked days belongs to it, and its amount. A row with neither says nothing (M8).
    let mut fell_in: Vec<String> = Vec::new();
    let mut amounts: Vec<String> = Vec::new();
    for measure in &measures {
        // its own conditions, beside its sign's: its filter, on a grouping of the subject's own; and its days, when
        // the question's days are not its own (another measure of the question reaches further back)
        let mut own: Vec<String> = Vec::new();
        if let Some(OwnFilter { filter, .. }) = &measure.filter {
            // a model read by from_json holds no other; one built by hand is never a wider sum (task 8b-1)
            let wanted = match filter.operator.as_str() {
                "between" => filter.values.len() == 2,
                "in" => !filter.values.is_empty(),
                _ => filter.values.len() == 1,
            };
            let found = subject
                .groupings
                .iter()
                .find(|grouping| grouping.code == filter.grouping)
                .filter(|_| wanted);
            match found {
                None => faults.push(format!(
                    "the measure {} has the filter {} {} {}: not one its subject {} can read",
                    measure.code,
                    filter.grouping,
                    filter.operator,
                    filter.values.join(", "),
                    subject.code
                )),
                Some(grouping) => own.push(if grouping.kind == GroupingKind::Unit {
                    let under: Vec<String> = filter
                        .values
                        .iter()
                        .map(|code| format!("{} = any(l.\"{}\")", binds.add(code), grouping.column))
                        .collect();
                    format!("({})", under.join(" or "))
                } else {
                    let value = expression(&Found::Own(grouping), &mut binds, &mut joins);
                    let placed: Vec<String> = filter.values.iter().map(|v| binds.add(v)).collect();
                    match filter.operator.as_str() {
                        "between" => {
                            format!("({value} >= {} and {value} <= {})", placed[0], placed[1])
                        }
                        "in" => format!("{value} in ({})", placed.join(", ")),
                        _ => format!("{value} = {}", placed[0]),
                    }
                }),
            }
        }
        match measure.window {
            Window::Period if windowed => {
                if let Some(from) = from {
                    own.push(format!("{day} >= {}::date", binds.add(from)));
                }
            }
            Window::Period => {}
            Window::BeforePeriod => {
                if let Some(from) = from {
                    own.push(format!("{day} < {}::date", binds.add(from)));
                }
            }
            Window::Trailing(days) => {
                if let Some(first) = days_before(&last_day, days - 1) {
                    own.push(format!("{day} >= {}::date", binds.add(&first)));
                }
                // it ends there too: a posting may be dated ahead, and the statement's days go on to the period's last
                if to.as_deref() != Some(last_day.as_str()) {
                    own.push(format!("{day} <= {}::date", binds.add(&last_day)));
                }
            }
        }
        let value = match (&measure.column, &measure.field) {
            (Some(column), _) => {
                let column = format!("l.\"{column}\"");
                Some((column.clone(), column))
            }
            (None, Some(field)) => match &subject.line_fields_column {
                Some(column) => {
                    let read = format!(
                        "(l.\"{column}\" ->> {})",
                        binds.add(field.slot.as_deref().unwrap_or_default())
                    );
                    let what = format!(
                        "{}.{} (read by the measure {})",
                        field.record_type, field.name, measure.code
                    );
                    if !needs.iter().any(|(code, _)| code == &what) {
                        needs.push((what, field.class.clone()));
                    }
                    Some((read.clone(), format!("{read}::numeric")))
                }
                None => {
                    faults.push(format!(
                        "the measure {} reads a field of a line, and the subject {} gives no line's fields",
                        measure.code, subject.code
                    ));
                    None
                }
            },
            (None, None) => None,
        };
        let taken = value.as_ref().map(|(_, taken)| taken.as_str());
        selected.push(measure.sql(taken, &own));
        amounts.push(measure.amount(taken, &own));
        // what was there before the period fell in before it: only its amount keeps a row
        if measure.window != Window::BeforePeriod {
            let mut belongs = measure.counts(taken, &own);
            belongs.extend(value.iter().map(|(read, _)| format!("{read} is not null")));
            if let (Window::Trailing(_), Some(from)) = (measure.window, from) {
                belongs.push(format!("{day} >= {}::date", binds.add(from)));
            }
            fell_in.push(if belongs.is_empty() {
                "true".into()
            } else {
                belongs.join(" and ")
            });
        }
        values.push(value);
    }
    let mut worked = Vec::new();
    for entry in &shown {
        match entry {
            Shown::Base(measure) => columns.push(Column {
                code: measure.code.clone(),
                value_kind: Some(measure.value_kind),
                measure: Some(Used {
                    version: measure.version,
                    definition: measure.definition(),
                    uses: Vec::new(),
                    places: None,
                }),
                label: measure.label.clone(),
                unit: measure.unit.clone(),
                adds: matches!(measure.aggregate, Aggregate::Sum | Aggregate::Count),
            }),
            Shown::Business(measure, checked, reads) => {
                columns.push(Column {
                    code: measure.code.clone(),
                    value_kind: Some(ValueKind::Number),
                    measure: Some(Used {
                        version: measure.version,
                        definition: measure.expression.clone(),
                        uses: reads
                            .iter()
                            .map(|read| (read.code.clone(), read.version))
                            .collect(),
                        places: Some(measure.places),
                    }),
                    label: measure.label.clone(),
                    unit: measure.unit.clone(),
                    adds: plus_and_minus(&measure.expression)
                        && reads.iter().all(|read| {
                            matches!(read.aggregate, Aggregate::Sum | Aggregate::Count)
                        }),
                });
                worked.push(Worked {
                    code: measure.code.clone(),
                    checked: (**checked).clone(),
                    reads: reads.iter().map(|read| read.code.clone()).collect(),
                    places: measure.places,
                    empty_note: measure.empty_note.clone(),
                });
            }
        }
    }

    // where: the business; the lines a measure can say something of; the filters; the period
    let mut conditions = vec![format!("l.\"business_id\" = {of_business}::uuid")];
    if !values.is_empty() && values.iter().all(Option::is_some) {
        let mut having: Vec<String> = Vec::new();
        for (read, _) in values.iter().flatten() {
            let present = format!("{read} is not null");
            if !having.contains(&present) {
                having.push(present);
            }
        }
        conditions.push(format!("({})", having.join(" or ")));
    }
    for filter in &question.filters {
        if let Some(fault) = not_a_grouping(&filter.grouping) {
            if !faults.contains(&fault) {
                faults.push(fault);
            }
            continue;
        }
        let Some(found) = find(&filter.grouping) else {
            let fault = format!("there is no grouping {}", filter.grouping);
            if !faults.contains(&fault) {
                faults.push(fault);
            }
            continue;
        };
        if let Found::Own(Grouping {
            kind: GroupingKind::Unit,
            column,
            ..
        }) = found
        {
            // a unit takes everything under it
            if filter.operator == "between" {
                faults.push(format!(
                    "the grouping {} is not between two values: use = or in",
                    filter.grouping
                ));
                continue;
            }
            let under: Vec<String> = filter
                .values
                .iter()
                .map(|code| format!("{} = any(l.\"{column}\")", binds.add(code)))
                .collect();
            conditions.push(format!("({})", under.join(" or ")));
            continue;
        }
        if let Found::Field(field, _) | Found::LineField(field, _) = &found {
            dated = dated || matches!(found, Found::Field(..));
            if !needs.iter().any(|(code, _)| code == &filter.grouping) {
                needs.push((filter.grouping.clone(), field.class.clone()));
            }
        }
        let value = expression(&found, &mut binds, &mut joins);
        let placed: Vec<String> = filter.values.iter().map(|v| binds.add(v)).collect();
        conditions.push(match filter.operator.as_str() {
            "between" => format!("({value} >= {} and {value} <= {})", placed[0], placed[1]),
            "in" => format!("{value} in ({})", placed.join(", ")),
            _ => format!("{value} = {}", placed[0]),
        });
    }
    // the days of the statement: the period's; with a window, from the earliest day a measure counts (none, when
    // one counts from the beginning), each measure keeping to its own days by its own condition
    let first = if !windowed {
        from.clone()
    } else if measures
        .iter()
        .any(|measure| measure.window == Window::BeforePeriod)
    {
        None
    } else {
        let mut firsts: Vec<Option<String>> = Vec::new();
        for measure in &measures {
            firsts.push(match measure.window {
                Window::Trailing(days) => days_before(&last_day, days - 1),
                _ => from.clone(),
            });
        }
        firsts
            .into_iter()
            .collect::<Option<Vec<String>>>()
            .and_then(|days| days.into_iter().min())
    };
    if let Some(from) = &first {
        conditions.push(format!("{day} >= {}::date", binds.add(from)));
    }
    if let Some(to) = to {
        conditions.push(format!("{day} <= {}::date", binds.add(to)));
    }
    // and the moments they lie in, so that an index finds them
    if let Some(at) = &at {
        let first = first.as_ref().map(|from| binds.add(from));
        let last = to.as_ref().map(|to| binds.add(to));
        conditions.extend(moments(at, first.as_deref(), last.as_deref()));
    }
    if !faults.is_empty() {
        return Err(faults);
    }
    for column in &mut columns {
        if let Some((_, label)) = question.heads.iter().find(|(code, _)| *code == column.code) {
            column.label = Some(label.clone());
        }
    }

    let mut window_days: Vec<u32> = measures
        .iter()
        .filter_map(|measure| match measure.window {
            Window::Trailing(days) => Some(days),
            _ => None,
        })
        .collect();
    window_days.sort_unstable();
    window_days.dedup();
    let ordinals: Vec<String> = (1..=groupings).map(|n| n.to_string()).collect();
    // what was there before the period: from the balances where they can tell it, not from every line since the beginning (M8)
    let mut source = format!("reporting.\"{}\"", subject.view);
    let named: Vec<Found<'_>> = asked
        .iter()
        .chain(question.filters.iter().map(|filter| &filter.grouping))
        .filter_map(|code| find(code))
        .collect();
    let standing = standing_from(subject, &measures, &named, from.as_deref(), &last_day);
    if let Some(first) = &standing {
        let kinds = kinds_before(subject, &measures).map_or("null".to_string(), |kinds| {
            let placed: Vec<String> = kinds.iter().map(|kind| binds.add(kind)).collect();
            format!("array[{}]", placed.join(", "))
        });
        // an account of no place stands under the units of its entries, which its balance doesn't know
        let by_unit = named
            .iter()
            .any(|found| matches!(found, Found::Own(g) if g.kind == GroupingKind::Unit))
            || measures
                .iter()
                .filter_map(|measure| measure.filter.as_ref())
                .any(|own| {
                    subject
                        .groupings
                        .iter()
                        .any(|g| g.code == own.filter.grouping && g.kind == GroupingKind::Unit)
                });
        // from that day on each line as it is, through the view, where the question's own conditions find them; and on a day before all
        // others what stood when it began
        let (day, columns) = (binds.add(first), OF_A_BALANCE.join(", "));
        let columns = format!("business_id, day, at, {columns}");
        source = format!(
            "(select {columns} from reporting.\"journal_line\" where day >= {day}::date and at >= ({day}::date - 2)::timestamptz \
             union all select {columns} from reporting.\"journal_line_standing\"({day}::date, {kinds}::text[], {by_unit}))"
        );
    }
    let mut sql = format!(
        "select {} from {source} l{} where {}",
        selected.join(", "),
        joins.concat(),
        conditions.join(" and ")
    );
    if groupings > 0 {
        sql.push_str(&format!(" group by {}", ordinals.join(", ")));
        // The sum of nothing is written as 0, and so is what sold out: the first says nothing and goes, the second is what
        // an owner looks for and stays. A measure without conditions of its own has a line for every row there is.
        if measures.iter().any(|measure| {
            measure.filter.is_some()
                || measure.sign != Sign::Any
                || measure.window != Window::Period
        }) {
            let mut kept: Vec<String> = Vec::new();
            if !fell_in.is_empty() {
                kept.push(format!(
                    "count(*) filter (where ({})) > 0",
                    fell_in.join(") or (")
                ));
            }
            kept.extend(amounts.iter().map(|amount| format!("{amount} <> 0")));
            sql.push_str(&format!(" having ({})", kept.join(" or ")));
        }
        sql.push_str(&format!(" order by {}", ordinals.join(", ")));
    }
    sql.push_str(&format!(" limit {}", question.limit + 1));
    Ok(Statement {
        subject: subject.code.clone(),
        sql,
        binds: binds.0,
        columns,
        filters: question.filters.clone(),
        period: period.clone(),
        nothing_before: format!(
            "select not exists (select 1 from reporting.\"{}\" l where l.\"business_id\" = $1::uuid and {day} < $2::date{})",
            subject.view,
            at.iter()
                .flat_map(|at| moments(at, None, Some("$2")))
                .map(|bound| format!(" and {bound}"))
                .collect::<String>()
        ),
        period_asked,
        limit: question.limit,
        window_to: (!window_days.is_empty()).then(|| last_day.clone()),
        window_days,
        fields_on: dated.then_some(last_day),
        needs,
        standing,
        groupings,
        summed: measures
            .iter()
            .map(|measure| {
                // a field's sum is a decimal and stays text; a count of lines is a whole number whatever it counts
                let decimal = measure.field.is_some() && measure.aggregate != Aggregate::Count;
                (measure.code.clone(), measure.value_kind, decimal)
            })
            .collect(),
        worked,
    })
}
