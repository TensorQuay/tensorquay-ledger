//! A tax return as data (milestone M8, task 7a; design `m8-shop-track.md`, section 26): the boxes of the authority's form over the tax
//! lines of some months. A country's pack says which codes stand in which box, in the authority's words; the core knows no box and no
//! country. Here: whether a definition holds together, the months asked, what is entered in each box, and the return as text. What the
//! papers say is the gate's to read.
//!
//! What the papers say in no box is part of the answer too: a return that leaves something out in silence is a wrong one.

use crate::currencies::{minor_of, minor_unit, written};
use crate::reports::{Day, days_of, last_day};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The most months one return may cover.
const MOST_MONTHS: i64 = 12;
/// How a period is written, for a refusal.
pub const PERIOD_FORM: &str =
    "whole months, twelve at most, such as 2027-01..2027-03, or one, 2027-01";

/// The months asked, as their first and their last day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Months {
    pub from: String,
    pub to: String,
}

fn day_text((year, month, day): Day) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn months(text: &str) -> Result<Months, String> {
    let not_one = || format!("the period {text} is not one: a return is of {PERIOD_FORM}");
    let (first, last) = text.trim().split_once("..").unwrap_or((text, text));
    // a month as such: a year or a day is none, though a report takes them
    let month = |part: &str| {
        (part.trim().len() == 7)
            .then(|| days_of(part.trim()))
            .flatten()
            .ok_or_else(not_one)
    };
    let ((from, _), (_, to)) = (month(first)?, month(last)?);
    let count = (to.0 - from.0) * 12 + i64::from(to.1) - i64::from(from.1) + 1;
    if !(1..=MOST_MONTHS).contains(&count) {
        return Err(not_one());
    }
    Ok(Months {
        from: day_text(from),
        to: day_text(to),
    })
}

/// The last day of the month so many months after a day's: by when a return is filed.
fn month_end_after(day: &str, months: i64) -> Option<String> {
    let ((year, month, _), _) = days_of(day)?;
    let count = year * 12 + i64::from(month) - 1 + months;
    let (year, month) = (
        count.div_euclid(12),
        u32::try_from(count.rem_euclid(12) + 1).ok()?,
    );
    Some(day_text((year, month, last_day(year, month)?)))
}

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

/// `2024-01-31` as "31 January 2024".
fn spoken(day: &str) -> String {
    days_of(day).map_or_else(
        || day.to_string(),
        |((year, month, day), _)| format!("{day} {} {year}", MONTHS[(month as usize - 1) % 12]),
    )
}

fn texts<'a>(value: &'a Value, name: &str) -> Vec<&'a str> {
    value[name]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn word<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value[name].as_array().map_or(&[], Vec::as_slice)
}

/// Whether a line takes its figure from others: what it adds, or what it takes away.
fn is_sum(line: &Value) -> bool {
    line["sum_of"].is_array() || line["less"].is_array()
}

/// Everything wrong in a definition that its inputs' kinds don't say; nothing when it holds together.
pub fn faults(definition: &Value) -> Vec<String> {
    let mut faults = Vec::new();
    let currency = word(definition, "currency");
    if crate::currencies::digits_of(currency).is_none() {
        faults.push(format!(
            "currency: the minor digits of {currency} are not known"
        ));
    }
    if definition["due_months"]
        .as_i64()
        .is_some_and(|months| !(0..=12).contains(&months))
    {
        faults.push("due_months: 0 to 12, the months after the return's own".into());
    }
    // the boxes with a figure so far: a sum adds what stands above it
    let mut figures: BTreeSet<&str> = BTreeSet::new();
    let mut boxes: BTreeSet<&str> = BTreeSet::new();
    let mut taken: BTreeMap<(&str, &str), Vec<(&str, &str)>> = BTreeMap::new();
    for line in list(definition, "lines") {
        let name = word(line, "box");
        let mut fault = |what: String| faults.push(format!("box {name}: {what}"));
        if !boxes.insert(name) {
            fault("it stands there twice".into());
        }
        let sources = [
            line["codes"].is_array(),
            is_sum(line),
            line["accounts_of"].is_array(),
            line["not_covered"].is_string(),
        ];
        if sources.iter().filter(|there| **there).count() != 1 {
            fault(
                "it has one source: codes, sum_of (with less), accounts_of or not_covered".into(),
            );
        }
        let of_codes = line["codes"].is_array();
        if of_codes != line["take"].is_string() || of_codes != line["side"].is_string() {
            fault("codes go with take (value or tax) and side (sale or purchase)".into());
        }
        if of_codes {
            let before = taken
                .entry((word(line, "side"), word(line, "take")))
                .or_default();
            for code in texts(line, "codes") {
                if let Some((_, other)) = before.iter().find(|(taken, _)| *taken == code) {
                    fault(format!(
                        "the {} of {code} is in box {other} already",
                        word(line, "take")
                    ));
                }
                before.push((code, name));
            }
        }
        for other in texts(line, "sum_of").into_iter().chain(texts(line, "less")) {
            if !figures.contains(other) {
                fault(format!("it adds box {other}, which has no figure above it"));
            }
        }
        if line["small"].is_string() != line["small_words"].is_string() {
            fault("small and small_words go together".into());
        } else if let Some(small) = line["small"].as_str()
            && let Err(why) = minor_of(small, currency)
        {
            fault(format!("small: {why}"));
        }
        if !line["not_covered"].is_string() {
            figures.insert(name);
        }
    }
    // a code is in a box or in none on purpose, never both
    for code in texts(definition, "left_out") {
        if let Some((_, name)) = taken.values().flatten().find(|(taken, _)| *taken == code) {
            faults.push(format!("left_out: {code} is in box {name}"));
        }
    }
    faults
}

/// An amount in minor units with its thousands apart and its sign: `-1,234.50`.
fn figure(minor: i64, currency: &str) -> String {
    let plain = written(minor, currency);
    let (whole, places) = plain.split_once('.').unwrap_or((plain.as_str(), ""));
    let mut said = String::new();
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at).is_multiple_of(3) {
            said.push(',');
        }
        said.push(digit);
    }
    let sign = if minor < 0 { "-" } else { "" };
    if places.is_empty() {
        format!("{sign}{said}")
    } else {
        format!("{sign}{said}.{places}")
    }
}

/// What is typed into the form, as it takes it: no thousands apart, whole units without their places.
fn typed(minor: i64, currency: &str, cents: bool) -> String {
    let plain = written(minor, currency);
    let plain = if cents {
        plain.as_str()
    } else {
        plain
            .split_once('.')
            .map_or(plain.as_str(), |(whole, _)| whole)
    };
    // -0.40 without its cents is 0
    let sign = if minor < 0
        && plain
            .chars()
            .any(|digit| digit.is_ascii_digit() && digit != '0')
    {
        "-"
    } else {
        ""
    };
    format!("{sign}{plain}")
}

/// The return from its definition and what the gate read of the papers (`facts`): each box with its exact figure and what is entered.
/// Cents are dropped, not rounded, and a sum adds what was entered above it, as the authority's form does.
pub fn worked(definition: &Value, facts: &Value) -> Value {
    let currency = word(definition, "currency");
    let unit = 10_i64.pow(minor_unit(currency));
    let mut figures: BTreeMap<&str, (i64, i64)> = BTreeMap::new(); // exact, entered
    let mut lines = Vec::new();
    for line in list(definition, "lines") {
        let name = word(line, "box");
        let mut said = json!({"box": name, "words": line["words"]});
        if let Some(why) = line["not_covered"].as_str() {
            said["not_covered"] = json!(why);
            lines.push(said);
            continue;
        }
        let cents = line["enter"] == "cents";
        let cut = |minor: i64| if cents { minor } else { minor / unit * unit };
        let (exact, entered) = if is_sum(line) {
            let sum = |of: &str| {
                texts(line, of)
                    .iter()
                    .filter_map(|other| figures.get(other))
                    .fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
            };
            let (more, less) = (sum("sum_of"), sum("less"));
            (more.0 - less.0, cut(more.1 - less.1))
        } else {
            let found = list(facts, "boxes").iter().find(|one| one["box"] == name);
            let exact = found
                .and_then(|one| one["exact_minor"].as_i64())
                .unwrap_or(0);
            if let Some(papers) = found.and_then(|one| one["papers"].as_i64()) {
                said["papers"] = json!(papers);
            }
            (exact, cut(exact))
        };
        figures.insert(name, (exact, entered));
        said["exact_minor"] = json!(exact);
        if entered < 0 && line["negative"] == false {
            said["note"] = json!("below zero, and this box takes no negative amount");
        } else {
            said["enter"] = json!(typed(entered, currency, cents));
        }
        if let Some(small) = line["small"]
            .as_str()
            .and_then(|text| minor_of(text, currency).ok())
            && entered != 0
            && entered.abs() < small
        {
            said["note"] = line["small_words"].clone();
        }
        lines.push(said);
    }
    let day = |name: &str| word(facts, name);
    let ends = day("to") < day("asked_to");
    let mut answer = json!({
        "code": definition["code"], "name": definition["name"], "currency": currency,
        "from": facts["from"], "to": facts["to"], "lines": lines, "apart": facts["apart"],
        "begins_with_registration": day("from") > day("asked_from"), "ends_with_registration": ends,
        "running": day("today") <= day("to"), "review": facts["review"],
    });
    // a last return has a day of its own, which the pack's words say
    if !ends && let Some(months) = definition["due_months"].as_i64() {
        answer["file_by"] = json!(month_end_after(day("asked_to"), months));
    }
    answer["text"] = json!(as_text(definition, facts, &answer));
    answer
}

fn papers(count: i64) -> String {
    format!("{count} paper{}", if count == 1 { "" } else { "s" })
}

/// One line on what stands in no box, in words.
fn apart_line(definition: &Value, one: &Value) -> String {
    let currency = word(definition, "currency");
    let tax_name = word(definition, "tax_name");
    let own = one["currency"].as_str().unwrap_or(currency);
    let amount = |name: &str| figure(one[name].as_i64().unwrap_or(0), own);
    let count = one["papers"].as_i64().unwrap_or(0);
    let codes = texts(one, "codes").join(", ");
    // the first of them by number; how many more there are
    let numbers = texts(one, "documents");
    let more = count - numbers.len() as i64;
    let named = match (numbers.is_empty(), more > 0) {
        (true, _) => String::new(),
        (false, true) => format!(" ({} and {more} more)", numbers.join(", ")),
        (false, false) => format!(" ({})", numbers.join(", ")),
    };
    let said = |name: &str| {
        definition[name]
            .as_str()
            .map_or(String::new(), |words| format!(" {words}"))
    };
    match word(one, "what") {
        "in-no-box" => format!(
            "{codes}: {}{named}, worth {} and {tax_name} {}, in no box: this return doesn't know the code, or the paper is of a day without a registration.",
            papers(count),
            amount("value_minor"),
            amount("tax_minor")
        ),
        "before-registration" => format!(
            "{tax_name} {} on {}{named} from before the registration, in no box.{}",
            amount("tax_minor"),
            papers(count),
            said("before_words")
        ),
        "after-registration" => format!(
            "{tax_name} {} on {}{named} from after the registration ended, in no box.{}",
            amount("tax_minor"),
            papers(count),
            said("after_words")
        ),
        "bought-before-registration" => format!(
            "{tax_name} {} paid on {}{named} from before the registration, not claimed here.{}",
            amount("tax_minor"),
            papers(count),
            said("bought_before_words")
        ),
        "bought-after-registration" => format!(
            "{tax_name} {} paid on {}{named} from after the registration ended, not claimed here.",
            amount("tax_minor"),
            papers(count)
        ),
        "other-currency" => format!(
            "{}{named} in {own}, worth {} and {tax_name} {}, in no box: this return is in {currency}. Work them out yourself.",
            papers(count),
            amount("value_minor"),
            amount("tax_minor")
        ),
        "journals-on-tax-accounts" => format!(
            "{}{named} moved the tax accounts without a tax code: output tax {}, input tax {}. They are in no box. Add them yourself where \
             they belong.",
            papers(count),
            amount("output_minor"),
            amount("input_minor")
        ),
        "without-tax" => format!(
            "{}{named} moved the accounts behind box {box_name} without a tax code: {}, in box {box_name} only. Was {tax_name} charged on it? Then \
             add it yourself where it belongs.",
            papers(count),
            amount("value_minor"),
            box_name = word(one, "box")
        ),
        // each with the day it counted on before
        "moved" => {
            let days = texts(one, "days");
            let each: Vec<String> = numbers
                .iter()
                .zip(&days)
                .map(|(number, day)| format!("{number} on {}", spoken(day)))
                .collect();
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            format!(
                "{} of goods received, worth {} and {tax_name} {}, counted on another day until the tax invoice was said: {}{more}. Did you file a \
                 return with them? Then they are claimed twice: compare your copy of it.",
                papers(count),
                amount("value_minor"),
                amount("tax_minor"),
                each.join(", ")
            )
        }
        "no-invoice" => format!(
            "{}{named} of goods received, worth {} and {tax_name} {}: nobody has said the day of the supplier's tax invoice, so the day the \
             goods came counts. The invoice's day decides: tql stock invoice --receipt {} --invoice <number> --invoiced-on <day>",
            papers(count),
            amount("value_minor"),
            amount("tax_minor"),
            numbers.first().copied().unwrap_or("<number>")
        ),
        "without-code" => {
            let kind = list(definition, "uncoded")
                .iter()
                .find(|kind| kind["doc_type"] == one["doc_type"]);
            let word_of = |name: &str| kind.map_or("", |kind| word(kind, name));
            format!(
                "{count} {}{named}, worth {}: {}",
                word_of(if count == 1 { "one" } else { "many" }),
                amount("value_minor"),
                word_of("words")
            )
        }
        _ => format!(
            "{}{named} under {codes}, worth {}.",
            papers(count),
            amount("value_minor")
        ),
    }
}

/// The return as its owner reads it.
fn as_text(definition: &Value, facts: &Value, answer: &Value) -> String {
    let currency = word(definition, "currency");
    let (from, to) = (word(answer, "from"), word(answer, "to"));
    let mut said = vec![format!(
        "{}: {} to {}",
        word(definition, "name"),
        spoken(from),
        spoken(to)
    )];
    if answer["begins_with_registration"] == true {
        said.push(format!(
            "It begins with your registration, on {}.",
            spoken(from)
        ));
    }
    if answer["ends_with_registration"] == true {
        let words = definition["last_words"].as_str().unwrap_or_default();
        said.push(
            format!("Your registration ended on {}. {words}", spoken(to))
                .trim_end()
                .to_string(),
        );
    }
    let at = definition["file_at"]
        .as_str()
        .map_or(String::new(), |place| format!(", {place}"));
    said.push(match answer["file_by"].as_str() {
        Some(day) => format!("File and pay by {}{at}. This files nothing.", spoken(day)),
        None => "This files nothing.".into(),
    });
    if answer["running"] == true {
        said.push("These days aren't over yet: more papers will come.".into());
    }
    said.push(
        "These figures can still change when a paper of these months is recorded later. Keep a copy of what you filed.".into(),
    );
    if let Some(review) = facts["review"].as_str() {
        said.push(review.to_string());
    }
    let lines = list(answer, "lines");
    let covered: Vec<&Value> = lines
        .iter()
        .filter(|line| line["not_covered"].is_null())
        .collect();
    let wide = covered
        .iter()
        .map(|line| word(line, "words").chars().count())
        .max()
        .unwrap_or(0)
        .max(20);
    said.push(String::new());
    said.push(format!(
        "{:<4}{:<wide$}{:>14}{:>16}{:>9}",
        "Box", "", "Enter", "Exact", "Papers"
    ));
    for line in &covered {
        let exact = figure(line["exact_minor"].as_i64().unwrap_or(0), currency);
        let papers = line["papers"]
            .as_i64()
            .map(|count| count.to_string())
            .unwrap_or_default();
        let row = format!(
            "{:<4}{:<wide$}{:>14}{exact:>16}{papers:>9}",
            word(line, "box"),
            word(line, "words"),
            line["enter"].as_str().unwrap_or("-")
        );
        said.push(row.trim_end().to_string());
        if let Some(note) = line["note"].as_str() {
            said.push(format!("    {note}"));
        }
    }
    said.push(String::new());
    for note in texts(definition, "notes") {
        said.push(note.to_string());
    }
    if let Some(first) = covered.iter().find(|line| line["papers"].is_number()) {
        said.push(format!(
            "The papers behind a box: tql taxreturn get --period {}..{} --box {}",
            &word(facts, "asked_from")[..7],
            &word(facts, "asked_to")[..7],
            word(first, "box")
        ));
    }
    let mut open: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in lines.iter().filter(|line| line["not_covered"].is_string()) {
        let why = word(line, "not_covered");
        match open.iter_mut().find(|(other, _)| *other == why) {
            Some((_, boxes)) => boxes.push(word(line, "box")),
            None => open.push((why, vec![word(line, "box")])),
        }
    }
    if !open.is_empty() {
        said.push(String::new());
        said.push("Not covered. Answer these on the form yourself:".into());
        said.extend(
            open.iter()
                .map(|(why, boxes)| format!("{}: {why}", boxes.join(", "))),
        );
    }
    let (purpose, look): (Vec<&Value>, Vec<&Value>) = list(answer, "apart")
        .iter()
        .partition(|one| one["what"] == "left-out");
    if !look.is_empty() {
        said.push(String::new());
        said.push("Look at this before you file:".into());
        said.extend(
            look.iter()
                .map(|one| format!("- {}", apart_line(definition, one))),
        );
    }
    if !purpose.is_empty() {
        said.push(String::new());
        said.push("In no box, on purpose:".into());
        said.extend(
            purpose
                .iter()
                .map(|one| format!("- {}", apart_line(definition, one))),
        );
    }
    said.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Value {
        json!({
            "code": "ref", "name": "Tax return", "tax_name": "VAT", "currency": "SGD", "due_months": 1, "left_out": ["OS"],
            "uncoded": [{"doc_type": "stock_receipt", "one": "receipt of goods", "many": "receipts of goods", "words": "look at them."}],
            "lines": [
                {"box": "1", "words": "Sold at the rate", "side": "sale", "take": "value", "codes": ["SR"]},
                {"box": "2", "words": "Sold at 0%", "side": "sale", "take": "value", "codes": ["ZR"]},
                {"box": "4", "words": "Sold", "sum_of": ["1", "2"]},
                {"box": "6", "words": "Tax due", "side": "sale", "take": "tax", "codes": ["SR"], "enter": "cents"},
                {"box": "7", "words": "Tax claimed", "side": "purchase", "take": "tax", "codes": ["TX"], "enter": "cents"},
                {"box": "8", "words": "Net", "sum_of": ["6"], "less": ["7"], "enter": "cents", "small": "5.00",
                 "small_words": "Under 5.00: nothing to pay."},
                {"box": "9", "words": "Imports", "not_covered": "only with a scheme"},
                {"box": "13", "words": "Revenue", "accounts_of": ["sales.sales_account"], "negative": false}
            ]
        })
    }

    fn facts(boxes: &[(&str, i64)]) -> Value {
        let boxes: Vec<Value> = boxes
            .iter()
            .map(|(name, minor)| json!({"box": name, "exact_minor": minor, "papers": 1}))
            .collect();
        json!({"asked_from": "2024-01-01", "asked_to": "2024-03-31", "from": "2024-01-01", "to": "2024-03-31",
               "today": "2024-04-02", "boxes": boxes, "apart": []})
    }

    fn line(answer: &Value, name: &str) -> Value {
        list(answer, "lines")
            .iter()
            .find(|line| line["box"] == name)
            .unwrap()
            .clone()
    }

    #[test]
    fn whole_months_and_no_others() {
        let days = |text: &str| months(text).map(|months| (months.from, months.to));
        let one = |from: &str, to: &str| Ok((from.to_string(), to.to_string()));
        assert_eq!(days("2023-11..2024-01"), one("2023-11-01", "2024-01-31"));
        assert_eq!(days("2024-02"), one("2024-02-01", "2024-02-29"));
        assert!(days("2024-01..2024-12").is_ok());
        for not_one in [
            "2024",
            "2024-01-01..2024-03-31",
            "2024-03..2024-01",
            "2023-12..2024-12",
            "2024-13",
            "..2024-01",
            "",
            "this-month",
        ] {
            assert!(days(not_one).is_err(), "{not_one}");
        }
    }

    #[test]
    fn filed_by_the_end_of_the_month_after() {
        assert_eq!(
            month_end_after("2024-01-31", 1).as_deref(),
            Some("2024-02-29")
        );
        assert_eq!(
            month_end_after("2023-12-31", 1).as_deref(),
            Some("2024-01-31")
        );
        assert_eq!(
            month_end_after("2024-03-31", 0).as_deref(),
            Some("2024-03-31")
        );
    }

    /// Cents go, they aren't rounded; a sum adds what was entered: 177 + 30, not 208.09 without its cents.
    #[test]
    fn a_sum_adds_what_is_entered() {
        let answer = worked(
            &form(),
            &facts(&[
                ("1", 17754),
                ("2", 3055),
                ("6", 1599),
                ("7", 90),
                ("13", 20809),
            ]),
        );
        let entered = |name: &str| line(&answer, name)["enter"].as_str().unwrap().to_string();
        assert_eq!(
            ["1", "2", "4", "6", "7", "8", "13"].map(entered),
            ["177", "30", "207", "15.99", "0.90", "15.09", "208"]
        );
        assert_eq!(line(&answer, "4")["exact_minor"], 20809);
        assert_eq!(answer["file_by"], "2024-04-30");
        assert!(
            line(&answer, "9")["exact_minor"].is_null() && line(&answer, "9")["enter"].is_null()
        );
    }

    #[test]
    fn below_zero_and_under_the_small_sum() {
        let net = |minor: i64| line(&worked(&form(), &facts(&[("6", minor)])), "8");
        for (minor, noted) in [
            (499, true),
            (500, false),
            (-499, true),
            (-500, false),
            (0, false),
        ] {
            assert_eq!(net(minor)["note"].is_string(), noted, "{minor}");
        }
        assert_eq!(net(-499)["enter"], "-4.99");
        let answer = worked(&form(), &facts(&[("1", -5544), ("2", -40), ("13", -5584)]));
        assert_eq!(
            (
                line(&answer, "1")["enter"].clone(),
                line(&answer, "2")["enter"].clone()
            ),
            (json!("-55"), json!("0"))
        );
        assert!(line(&answer, "13")["enter"].is_null() && line(&answer, "13")["note"].is_string());
    }

    #[test]
    fn what_a_definition_may_not_say() {
        assert_eq!(faults(&form()), Vec::<String>::new());
        let wrong = |at: usize, name: &str, value: Value, part: &str| {
            let mut form = form();
            form["lines"][at][name] = value;
            let found = faults(&form);
            assert!(
                found.iter().any(|fault| fault.contains(part)),
                "{part}: {found:?}"
            );
        };
        wrong(0, "box", json!("2"), "stands there twice");
        wrong(0, "not_covered", json!("why"), "one source");
        wrong(0, "take", Value::Null, "codes go with take");
        wrong(
            1,
            "codes",
            json!(["SR"]),
            "the value of SR is in box 1 already",
        );
        wrong(2, "sum_of", json!(["1", "8"]), "adds box 8");
        wrong(2, "sum_of", json!(["1", "4"]), "adds box 4");
        wrong(5, "small", json!("5.001"), "small:");
        wrong(5, "small_words", Value::Null, "go together");
        wrong(0, "codes", json!(["SR", "OS"]), "left_out: OS is in box 1");
    }

    #[test]
    fn the_text_says_what_is_in_no_box() {
        let mut facts = facts(&[("1", 123_456_700)]);
        facts["to"] = json!("2024-03-15");
        facts["apart"] = json!([
            {"what": "left-out", "codes": ["OS"], "papers": 1, "value_minor": 1000, "documents": ["S-1"]},
            {"what": "in-no-box", "codes": ["XX"], "papers": 12, "value_minor": 4000, "tax_minor": 0, "documents": ["S-2", "S-3"]},
            {"what": "without-code", "doc_type": "stock_receipt", "papers": 1, "value_minor": 200_000},
            {"what": "without-tax", "box": "13", "papers": 1, "value_minor": 50_000, "documents": ["J-1"]},
            {"what": "no-invoice", "papers": 2, "value_minor": 30_000, "tax_minor": 2_700, "documents": ["GR-1", "GR-2"]},
            {"what": "moved", "papers": 3, "value_minor": 8_000, "tax_minor": 720, "documents": ["GR-3", "GR-4"], "days": ["2024-03-05", "2024-02-29"]}
        ]);
        let answer = worked(&form(), &facts);
        let text = word(&answer, "text");
        for said in [
            "1,234,567.00",
            "XX: 12 papers (S-2, S-3 and 10 more)",
            "1 receipt of goods, worth 2,000.00: look at them.",
            "1 paper (J-1) moved the accounts behind box 13 without a tax code: 500.00, in box 13 only.",
            "2 papers (GR-1, GR-2) of goods received, worth 300.00 and VAT 27.00: nobody has said the day",
            "tql stock invoice --receipt GR-1 --invoice",
            "worth 80.00 and VAT 7.20, counted on another day until the tax invoice was said: GR-3 on 5 March 2024, GR-4 on 29 February 2024 and 1 more.",
            "9: only with a scheme",
            "Your registration ended on 15 March 2024",
            "This files nothing",
            "Keep a copy",
        ] {
            assert!(text.contains(said), "{said}: {text}");
        }
        assert!(
            answer["file_by"].is_null(),
            "a last return has its own day: {answer}"
        );
        let (look, purpose) = (
            text.find("Look at this").unwrap(),
            text.find("on purpose").unwrap(),
        );
        assert!(
            look < purpose && text.find("OS").unwrap() > purpose,
            "{text}"
        );
    }
}
