//! A document's template (milestone M8, task 3; design `m8-shop-track.md`, sections 7.5 and 20.2.4).
//!
//! A pack's template is data, never code or markup: the document types it serves, a condition that picks it (an
//! expression of the M5 language over the document's facts), a title, the header's fields, the lines' columns, the
//! totals and fixed lines of text, each name from the fixed lists here. The first template whose condition holds is
//! used. The text form is drawn here; the page form, from the same parts, by `ledger-services`.

use ledger_expr::{Date, Decimal, Facts, Limits, Rows, Schema, Type, Value as X, check};
use serde_json::{Value, json};

/// The header's fields a template may name (section 7.5).
pub const HEADER: &[&str] = &[
    "number",
    "date",
    "business_name",
    "business_address",
    "business_gst_no",
    "customer",
    "customer_address",
    "customer_uen",
    "credit_of",
];
/// The lines' columns.
pub const COLUMNS: &[&str] = &[
    "description",
    "sku",
    "quantity",
    "unit_price",
    "tax_code",
    "tax_rate",
    "tax",
    "line_total",
];
/// The totals.
pub const TOTALS: &[&str] = &[
    "before_tax",
    "discount",
    "tax_by_rate",
    "tax_included",
    "total",
    "other_supplies",
    "cash_rounding",
];

/// Each name of a template's `header`, `columns` and `totals` that nobody knows, in words, naming it and what the list
/// takes. A header and the totals may also name what a module prints of its own documents (`printed`, each with its part:
/// `header`, `sales.due_on`). What it `requires` is in its own header. Empty when every name is known.
pub fn unknown_names(template: &Value, printed: &[(&str, &str)]) -> Vec<String> {
    let mut found = Vec::new();
    for (part, known) in [("header", HEADER), ("columns", COLUMNS), ("totals", TOTALS)] {
        let of_modules: Vec<&str> = printed
            .iter()
            .filter(|(of, _)| *of == part)
            .map(|(_, name)| *name)
            .collect();
        for name in template[part].as_array().into_iter().flatten() {
            let name = name.as_str().unwrap_or_default();
            if !known.contains(&name) && !of_modules.contains(&name) {
                found.push(format!(
                    "{part}: {name} is not a field a template may name; it names {}",
                    [known, of_modules.as_slice()].concat().join(", ")
                ));
            }
        }
    }
    let header = template["header"].as_array();
    for name in template["requires"].as_array().into_iter().flatten() {
        if !header.is_some_and(|header| header.contains(name)) {
            found.push(format!(
                "requires: {} is not in the template's header: what a paper can't be without is printed on it",
                name.as_str().unwrap_or_default()
            ));
        }
    }
    found
}

/// The facts of a document a template's condition may read.
fn schema() -> Schema {
    [
        ("number", Type::Text),
        ("doc_type", Type::Text),
        ("currency", Type::Text),
        ("date", Type::Date),
        ("total_with_tax", Type::Number),
        ("tax", Type::Number),
        ("before_tax", Type::Number),
        ("line_count", Type::Number),
        ("registered", Type::Bool),
        ("has_customer", Type::Bool),
        ("customer_known", Type::Bool),
        ("corrects_type", Type::Text),
        ("corrects_total", Type::Number),
    ]
    .into_iter()
    .fold(Schema::new(), |schema, (name, ty)| schema.fact(name, ty))
}

/// A template's condition, checked against a document's facts: true or false. The error names its line and column.
pub fn check_condition(text: &str) -> Result<(), String> {
    let checked = check(text, &schema(), &Limits::default()).map_err(|error| error.to_string())?;
    if checked.ty() != &Type::Bool {
        return Err(format!(
            "line 1, column 1: a condition is true or false, not {}",
            checked.ty().said()
        ));
    }
    Ok(())
}

fn minor(value: &Value) -> Decimal {
    value
        .as_i64()
        .and_then(|units| Decimal::new(i128::from(units), 2).ok())
        .unwrap_or_else(|| Decimal::zero(2))
}

/// A document as `document.render` reads it: number, type, day, currency, total and tax in minor units, lines.
fn facts(document: &Value) -> Facts {
    let text = |name: &str| X::Text(document[name].as_str().unwrap_or_default().to_string());
    let total = document["total_minor"].as_i64().unwrap_or(0);
    let tax = document["tax_minor"].as_i64().unwrap_or(0);
    let lines = document["lines"].as_array().map_or(0, Vec::len);
    let mut facts = Facts::new();
    facts.insert("number".into(), text("number"));
    facts.insert("doc_type".into(), text("doc_type"));
    facts.insert("currency".into(), text("currency"));
    if let Ok(day) = Date::parse(document["day"].as_str().unwrap_or_default()) {
        facts.insert("date".into(), X::Date(day));
    }
    facts.insert("total_with_tax".into(), X::Number(minor(&json!(total))));
    facts.insert("tax".into(), X::Number(minor(&json!(tax))));
    facts.insert("before_tax".into(), X::Number(minor(&json!(total - tax))));
    facts.insert(
        "line_count".into(),
        X::Number(Decimal::new(lines as i128, 0).unwrap_or_else(|_| Decimal::zero(0))),
    );
    for name in ["registered", "has_customer"] {
        facts.insert(name.into(), X::Bool(document[name] == true));
    }
    // the paper this one corrects: its type and its total with tax; "" and 0 for one that corrects none
    let corrected = document["corrects_total_minor"].as_i64().unwrap_or(0);
    facts.insert("corrects_type".into(), text("corrects_type"));
    facts.insert("corrects_total".into(), X::Number(minor(&json!(corrected))));
    // the customer named has an address or a UEN; true too for who may not see them, who is told that and not which it is
    let given = |name: &str| document[name].as_str().is_some_and(|text| !text.is_empty());
    let known =
        document["customer_hidden"] == true || given("customer_address") || given("customer_uen");
    facts.insert("customer_known".into(), X::Bool(known));
    facts
}

/// What a paper drawn by this template can't be without and this document hasn't got.
#[derive(Debug, Clone, PartialEq)]
pub struct Lacking {
    /// "the customer's address".
    pub words: &'static str,
    /// The reader may not see it: whether it is there isn't said.
    pub hidden: bool,
    /// The command that gives it, where there is one.
    pub way: Option<String>,
}

/// The fields of `requires` without a value. The customer's are asked for only where the document names a customer.
pub fn lacking(template: &Value, document: &Value) -> Vec<Lacking> {
    let names = template["requires"].as_array().into_iter().flatten();
    names
        .filter_map(Value::as_str)
        .filter(|name| !name.starts_with("customer") || document["has_customer"] == true)
        .filter_map(|name| {
            let hidden = name.starts_with("customer") && document["customer_hidden"] == true;
            if !hidden && header_field(name, document).is_some() {
                return None;
            }
            let day = document["day"].as_str().unwrap_or_default();
            let setting = |code: &str, what: &str| {
                Some(format!(
                    "tql setting set --code {code} --value <{what}> --valid-from {day}"
                ))
            };
            let (words, way) = match name {
                "business_name" => ("the seller's name", None),
                "business_address" => (
                    "the seller's address",
                    setting("tax.business_address", "address"),
                ),
                "business_gst_no" => (
                    "the seller's registration number",
                    setting("tax.registration_no", "number"),
                ),
                "customer" => ("the customer's name", None),
                "customer_address" => (
                    "the customer's address",
                    // from the paper's moment: given again the same way, a slip is put right on this paper too
                    document["customer_code"].as_str().map(|code| {
                        let from = document["customer_from"].as_str();
                        let from = from
                            .map(|at| format!(" --effective-at {at}"))
                            .unwrap_or_default();
                        format!("tql party update --code {code} --address <address>{from}")
                    }),
                ),
                "credit_of" => ("the document it corrects", None),
                _ => ("one of its fields", None),
            };
            Some(Lacking {
                words,
                hidden,
                way: way.filter(|_| !hidden),
            })
        })
        .collect()
}

/// The first of `templates` (in their order) whose condition holds for the document; `None` when none does. A
/// template whose condition can't be evaluated is an error naming it, never passed over.
pub fn choose<'a>(templates: &'a [Value], document: &Value) -> Result<Option<&'a Value>, String> {
    let facts = facts(document);
    for template in templates {
        let code = template["code"].as_str().unwrap_or("template");
        let text = template["condition"].as_str().unwrap_or("true");
        let checked = check(text, &schema(), &Limits::default())
            .map_err(|error| format!("template {code}: its condition does not check: {error}"))?;
        match checked.evaluate(&facts, &Rows::new(), &Limits::default()) {
            Ok(X::Bool(true)) => return Ok(Some(template)),
            Ok(_) => {}
            Err(error) => {
                return Err(format!(
                    "template {code}: its condition can't be evaluated: {}",
                    error.message
                ));
            }
        }
    }
    Ok(None)
}

/// An amount of minor units, at two places: 1090 is 10.90.
pub fn money(minor_units: i64) -> String {
    let sign = if minor_units < 0 { "-" } else { "" };
    let whole = minor_units.unsigned_abs();
    format!("{sign}{}.{:02}", whole / 100, whole % 100)
}

/// A quantity as written, without trailing zeros: 1.0000 is 1.
fn quantity(value: &Value) -> String {
    let written = value.as_str().unwrap_or_default();
    if written.contains('.') {
        written
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    } else {
        written.to_string()
    }
}

/// What whoever prints a paper is told beside it, and the paper itself doesn't say. A business registered on the paper's day whose
/// paper has tax on it and no registration number, whatever the reason: no pack of its country's papers, a template of its own, a
/// currency that pack has no paper for. And an address its header names and nobody has set, where the paper prints all the same.
pub fn warnings(template: &Value, document: &Value) -> Vec<Value> {
    let named = |name: &str| {
        let header = template["header"].as_array();
        header.is_some_and(|header| header.iter().any(|field| field == name))
    };
    let shown = |name: &str| named(name) && header_field(name, document).is_some();
    let day = document["day"].as_str().unwrap_or_default();
    let mut found = Vec::new();
    let taxed = document["tax_minor"].as_i64().unwrap_or(0) != 0;
    if document["registered"] == true && taxed && !shown("business_gst_no") {
        found.push(json!({
            "warning": "paper.no-registration-number",
            "message": format!(
                "the business is registered for tax on {day}, there is tax on this paper, and it doesn't show the registration number: \
                 its template is {}. Your country's pack of papers brings those that show it; without one, make this paper elsewhere",
                template["code"].as_str().unwrap_or("template")
            ),
        }));
    }
    if named("business_address") {
        let address = json!({"requires": ["business_address"]});
        for lacks in lacking(&address, document) {
            found.push(json!({
                "warning": "paper.no-address",
                "message": format!(
                    "{} isn't on this paper: there is none on {day}. Give it with {}",
                    lacks.words,
                    lacks.way.unwrap_or_default()
                ),
            }));
        }
    }
    found
}

fn label(name: &str) -> &'static str {
    match name {
        "number" => "Number",
        "date" => "Date",
        "business_name" => "Seller",
        "business_address" => "Seller's address",
        "business_gst_no" => "GST reg. no.",
        "customer" => "Customer",
        "customer_address" => "Customer's address",
        "customer_uen" => "Customer UEN",
        "credit_of" => "Refund of",
        "description" => "Description",
        "sku" => "SKU",
        "quantity" => "Qty",
        "unit_price" => "Unit price",
        "tax_code" => "Tax code",
        "tax_rate" => "Tax rate",
        "tax" => "Tax",
        "line_total" => "Total",
        "before_tax" => "Before tax",
        "discount" => "Discount",
        "tax_included" => "Tax included",
        "total" => "Total",
        "cash_rounding" => "Rounding",
        _ => "",
    }
}

/// One header field's label and value, or `None` when the document has none. A module's own field brings its label.
fn header_field(name: &str, document: &Value) -> Option<Field> {
    let (label, value) = match name {
        "date" => (label(name), &document["day"]),
        of_module if of_module.contains('.') => {
            let given = &document["printed"][of_module];
            (given["label"].as_str().unwrap_or_default(), &given["value"])
        }
        other => (label(other), &document[other]),
    };
    let value = value.as_str().filter(|text| !text.is_empty())?;
    Some(Field {
        name: name.to_string(),
        label: label.to_string(),
        value: value.to_string(),
    })
}

/// How a paper's figures lead to its total, so that whoever holds it can add it up: quantity x unit price, less what
/// stands at the line, is the line's total; the lines together the subtotal; less the order's discount, and with the
/// tax where the prices are before tax, the total. The books keep each line with its share of the order's discount and
/// its tax in it. Only where the template prints what lies between: else a line stands as it is booked.
#[derive(Debug, Clone, Copy, Default)]
struct Adding {
    /// The order's discount is said under the lines, not taken off them.
    discount_below: bool,
    /// The prices are before tax: the tax is added under the lines, not in them.
    tax_below: bool,
    /// What a line's total lacks of its price is said at the line.
    said_at_line: bool,
    /// The tax is in the lines: the sum without it, and the tax, are said under the total, as they don't make it.
    tax_under: bool,
}

/// Quantity x unit price, in minor units, rounded as the books round it.
fn value_of(line: &Value) -> Option<i64> {
    let price = i128::from(line["unit_price_minor"].as_i64()?);
    let (whole, places) = line["quantity"]
        .as_str()
        .map(|q| q.split_once('.').unwrap_or((q, "")))?;
    let units: i128 = format!("{whole}{places:0<4.4}").parse().ok()?;
    i64::try_from((units * price + 5_000) / 10_000).ok()
}

fn off_order(line: &Value) -> i64 {
    line["order_discount_minor"].as_i64().unwrap_or(0)
}

impl Adding {
    fn of(template: &Value, document: &Value) -> Adding {
        let names = |part: &str, name: &str| {
            let listed = template[part].as_array();
            listed.is_some_and(|names| names.iter().any(|named| named == name))
        };
        if !names("totals", "discount") || !names("columns", "line_total") {
            return Adding::default();
        }
        // before tax: the lines' values are nearer to the total without its tax than to the one with it
        let (mut worth, mut total, mut tax) = (0, 0, 0);
        for line in document["lines"].as_array().into_iter().flatten() {
            let Some(value) = value_of(line) else {
                continue;
            };
            worth += value - line["discount_minor"].as_i64().unwrap_or(0) - off_order(line);
            total += line["total_minor"].as_i64().unwrap_or(0);
            tax += line["tax_minor"].as_i64().unwrap_or(0);
        }
        let tax_below = (names("totals", "tax_included") || names("totals", "tax_by_rate"))
            && (worth - (total - tax)).abs() < (worth - total).abs();
        Adding {
            // a refund's line is what was given back: its share of the discount stands at the line
            discount_below: !document["credit_of"].is_string(),
            tax_below,
            tax_under: !tax_below,
            said_at_line: names("columns", "unit_price") && names("columns", "quantity"),
        }
    }

    /// A line's total as the paper shows it.
    fn line_total(self, line: &Value) -> Option<i64> {
        let mut shown = line["total_minor"].as_i64()?;
        if self.discount_below {
            shown += off_order(line);
        }
        if self.tax_below {
            shown -= line["tax_minor"].as_i64().unwrap_or(0);
        }
        Some(shown)
    }

    /// What stands at the line: its discount, or a cent that rounding a part of a line left.
    fn at_line(self, line: &Value) -> Option<Field> {
        if !self.said_at_line {
            return None;
        }
        let off = value_of(line)? - self.line_total(line)?;
        let discounted = line["discount_minor"].as_i64().unwrap_or(0) + off_order(line) > 0;
        let (name, label, value) = match off {
            0 => return None,
            off if off > 0 && discounted => ("discount", "Discount", off),
            off => ("rounding", "Rounding", -off),
        };
        Some(Field {
            name: name.to_string(),
            label: label.to_string(),
            value: money(value),
        })
    }
}

fn column_value(name: &str, line: &Value, adding: Adding) -> String {
    let text = |field: &str| line[field].as_str().unwrap_or_default().to_string();
    let amount = |field: &str| line[field].as_i64().map(money).unwrap_or_default();
    match name {
        "description" => text("description"),
        "sku" => text("sku"),
        "quantity" => quantity(&line["quantity"]),
        "unit_price" => amount("unit_price_minor"),
        "tax_code" => text("tax_code"),
        // without a rate, what it is by its code's name: the same words as its sum has among the other supplies
        "tax_rate" => match line["tax_rate"].as_str() {
            Some(rate) => format!("{}%", quantity(&json!(rate))),
            None => text("tax_code_name"),
        },
        "tax" => amount("tax_minor"),
        "line_total" => adding.line_total(line).map(money).unwrap_or_default(),
        _ => String::new(),
    }
}

/// What was sold without a rate, by its tax code's name, in the order first met: (name, what is to pay for it).
fn other_supplies(document: &Value) -> Vec<(String, i64)> {
    let mut found: Vec<(String, i64)> = Vec::new();
    let lines = document["lines"].as_array().into_iter().flatten();
    for line in lines.filter(|line| line["tax_rate"].is_null()) {
        let Some(name) = line["tax_code_name"].as_str() else {
            continue;
        };
        let sum = line["total_minor"].as_i64().unwrap_or(0);
        match found.iter_mut().find(|(seen, _)| seen == name) {
            Some((_, so_far)) => *so_far += sum,
            None => found.push((name.to_string(), sum)),
        }
    }
    found
}

/// The tax of the document's lines by rate, in the order rates are first met: (label, minor units). Where the tax has a name of its
/// own, only the lines that have a rate: the others are other supplies.
fn tax_by_rate(document: &Value, tax_name: Option<&str>) -> Vec<(String, i64)> {
    let word = tax_name.unwrap_or("Tax");
    let mut found: Vec<(String, i64)> = Vec::new();
    for line in document["lines"].as_array().into_iter().flatten() {
        let rate = line["tax_rate"].as_str().map(|rate| quantity(&json!(rate)));
        let name = match rate {
            Some(rate) => format!("{word} {rate}%"),
            None if tax_name.is_some() => continue,
            None => word.to_string(),
        };
        let tax = line["tax_minor"].as_i64().unwrap_or(0);
        match found.iter_mut().find(|(seen, _)| *seen == name) {
            Some((_, sum)) => *sum += tax,
            None => found.push((name, tax)),
        }
    }
    found
}

/// A field of a drawn document: its name, its label and what it says.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub label: String,
    pub value: String,
}

/// A column of a drawn document's lines; numbers stand under each other at its right edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub label: String,
    pub number: bool,
    /// Money: the page sets its thousands apart.
    pub amount: bool,
}

/// A document drawn by its template: what the text and the page both show.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub title: String,
    /// "VOID 2027-01-14": the document no longer stands (M8).
    pub mark: Option<String>,
    pub header: Vec<Field>,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<String>>,
    /// What stands under a row's words, for each row: "Discount 5.00", where its total isn't its quantity x its price.
    pub notes: Vec<Option<Field>>,
    pub totals: Vec<Field>,
    pub text: Vec<String>,
}

/// What a document that no longer stands says, with the day it stopped.
fn mark(document: &Value) -> Option<String> {
    let word = match document["status"].as_str()? {
        "voided" => "VOID",
        "reversed" => "REVERSED",
        _ => return None,
    };
    let day = document["status_day"].as_str().unwrap_or_default();
    Some(format!("{word} {day}").trim_end().to_string())
}

/// The totals in the order they are printed: as the template has them, but what only explains the total under it.
fn in_order(names: &[String], adding: Adding) -> Vec<&String> {
    let explains = |name: &str| matches!(name, "before_tax" | "tax_by_rate");
    if !adding.tax_under {
        return names.iter().collect();
    }
    let (under, rest): (Vec<&String>, Vec<&String>) =
        names.iter().partition(|name| explains(name.as_str()));
    let after = rest
        .iter()
        .position(|name| name.as_str() == "total")
        .map_or(rest.len(), |at| at + 1);
    let (before, last) = rest.split_at(after);
    [before, under.as_slice(), last].concat()
}

/// `tax_name`: what the template calls the tax, such as GST; "Tax" where it doesn't say.
fn totals(
    names: &[String],
    document: &Value,
    adding: Adding,
    tax_name: Option<&str>,
) -> Vec<Field> {
    let named = |name: &str| names.iter().any(|one| one == name);
    let word = tax_name.unwrap_or("Tax");
    let total = document["total_minor"].as_i64().unwrap_or(0);
    let tax = document["tax_minor"].as_i64().unwrap_or(0);
    let mut out = Vec::new();
    let mut say = |name: &str, label: String, minor_units: i64| {
        out.push(Field {
            name: name.to_string(),
            label,
            value: money(minor_units),
        });
    };
    for name in in_order(names, adding) {
        let words = match (name.as_str(), tax_name) {
            ("before_tax", Some(tax)) => format!("Total excluding {tax}"),
            ("total", Some(tax)) => format!("Total including {tax}"),
            ("tax_included", Some(tax)) => format!("{tax} included"),
            (name, _) => label(name).to_string(),
        };
        match name.as_str() {
            "before_tax" => say(name, words, total - tax),
            // the one to pay says which money: the paper may go to another country, or to a bank
            "total" => {
                // a tax added on is part of the sum, so it stands above the total; one in the prices is not
                if adding.tax_below && !named("tax_by_rate") {
                    say("tax", word.to_string(), tax);
                }
                match document["currency"].as_str() {
                    Some(currency) => say(name, format!("{words}, {currency}"), total),
                    None => say(name, words, total),
                }
            }
            // only where there is any: a business that charges no tax says nothing of it
            "tax_included" if tax != 0 && !adding.tax_below => say(name, words, tax),
            "tax_by_rate" => {
                for (rate, sum) in tax_by_rate(document, tax_name) {
                    say(name, rate, sum);
                }
            }
            "other_supplies" => {
                for (supply, sum) in other_supplies(document) {
                    say(name, supply, sum);
                }
            }
            "discount" => {
                let lines = || document["lines"].as_array().into_iter().flatten();
                let discount: i64 = match adding.discount_below {
                    true => lines().map(off_order).sum(),
                    false => 0,
                };
                if discount != 0 || (adding.tax_below && !named("before_tax")) {
                    let shown = lines().filter_map(|line| adding.line_total(line));
                    say("subtotal", "Subtotal".to_string(), shown.sum());
                }
                if discount != 0 {
                    say(name, words, -discount);
                }
            }
            // a module's own amounts, one line for each: "Paid, cash"
            of_module if of_module.contains('.') => {
                let given = &document["printed"][of_module];
                for one in given["value"].as_array().into_iter().flatten() {
                    let what =
                        [&given["label"], &one["label"]].map(|l| l.as_str().unwrap_or_default());
                    if let Some(amount) = one["amount_minor"].as_i64() {
                        say(name, what.join(", "), amount);
                    }
                }
            }
            // cash rounding is the sales module's (task 5a): nothing to show until a document carries it
            _ => {}
        }
    }
    out
}

/// The document drawn by its template.
pub fn drawn(template: &Value, document: &Value) -> Drawn {
    let names = |part: &str| -> Vec<String> {
        template[part]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    };
    let columns = names("columns");
    let adding = Adding::of(template, document);
    // where each line says its tax, its total says whether that is in it: who compares line by line mustn't have to look below
    let in_line = if adding.tax_below { "excl." } else { "incl." };
    let says_tax = columns.iter().any(|name| name == "tax_rate");
    let lines = || document["lines"].as_array().into_iter().flatten();
    let rows = if columns.is_empty() {
        Vec::new()
    } else {
        lines()
            .map(|line| {
                columns
                    .iter()
                    .map(|name| column_value(name, line, adding))
                    .collect()
            })
            .collect()
    };
    Drawn {
        title: template["title"].as_str().unwrap_or_default().to_string(),
        mark: mark(document),
        header: names("header")
            .iter()
            .filter_map(|name| header_field(name, document))
            .collect(),
        columns: columns
            .iter()
            .map(|name| Column {
                name: name.clone(),
                label: match (name.as_str(), template["tax_name"].as_str()) {
                    ("tax_rate", Some(tax)) => tax.to_string(),
                    ("line_total", Some(tax)) if says_tax => format!("Total {in_line} {tax}"),
                    (name, _) => label(name).to_string(),
                },
                number: !matches!(
                    name.as_str(),
                    "description" | "sku" | "tax_code" | "tax_rate"
                ),
                amount: matches!(name.as_str(), "unit_price" | "tax" | "line_total"),
            })
            .collect(),
        notes: rows
            .iter()
            .zip(lines())
            .map(|(_, line)| adding.at_line(line))
            .collect(),
        rows,
        totals: totals(
            &names("totals"),
            document,
            adding,
            template["tax_name"].as_str(),
        ),
        text: names("text"),
    }
}

/// The document drawn by its template, as text: the title, and that it no longer stands; the header, one field a line;
/// the columns' labels and one row a line, separated by ` | `, a line's own discount under it; the totals; the template's
/// fixed lines.
pub fn text(template: &Value, document: &Value) -> String {
    let drawn = drawn(template, document);
    let field = |field: &Field| format!("{}: {}", field.label, field.value);
    let mut out = vec![drawn.title];
    out.extend(drawn.mark);
    out.extend(drawn.header.iter().map(field));
    if !drawn.columns.is_empty() {
        out.push(String::new());
        let heads: Vec<&str> = drawn.columns.iter().map(|c| c.label.as_str()).collect();
        out.push(heads.join(" | "));
        for (row, note) in drawn.rows.iter().zip(&drawn.notes) {
            out.push(row.join(" | "));
            out.extend(note.iter().map(|note| format!("  {}", field(note))));
        }
    }
    if !drawn.totals.is_empty() {
        out.push(String::new());
        out.extend(drawn.totals.iter().map(field));
    }
    if !drawn.text.is_empty() {
        out.push(String::new());
        out.extend(drawn.text);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_is_at_two_places() {
        assert_eq!(money(1090), "10.90");
        assert_eq!(money(5), "0.05");
        assert_eq!(money(-1200), "-12.00");
    }

    #[test]
    fn a_condition_is_true_or_false_over_a_document() {
        assert!(check_condition("total_with_tax <= 1000.00").is_ok());
        assert!(check_condition("total_with_tax").is_err());
        assert!(check_condition("cost > 1").is_err());
    }

    #[test]
    fn a_module_s_field_is_known_in_its_own_part_only() {
        let named = |part: &str| json!({part: ["sales.due_on"]});
        let due = [("header", "sales.due_on")];
        assert!(unknown_names(&named("header"), &due).is_empty());
        assert_eq!(unknown_names(&named("header"), &[]).len(), 1);
        assert_eq!(unknown_names(&named("totals"), &due).len(), 1);
    }

    fn plain() -> Value {
        json!({"title": "Invoice", "columns": ["quantity", "unit_price", "line_total"],
               "totals": ["discount", "total", "tax_included"]})
    }

    /// One of 100.00 with 5.00 off it and 10.00 off the order, before tax at 9 %: each figure follows from those above it.
    #[test]
    fn a_paper_adds_up_before_tax() {
        let document = json!({"currency": "SGD", "total_minor": 9265, "tax_minor": 765, "lines": [
            {"quantity": "1.0000", "unit_price_minor": 10000, "total_minor": 9265, "tax_minor": 765,
             "discount_minor": 500, "order_discount_minor": 1000}]});
        assert_eq!(
            text(&plain(), &document),
            "Invoice\n\nQty | Unit price | Total\n1 | 100.00 | 95.00\n  Discount: 5.00\n\n\
             Subtotal: 95.00\nDiscount: -10.00\nTax: 7.65\nTotal, SGD: 92.65"
        );
    }

    /// The same with the tax in the price; and with nothing off and no tax, neither subtotal nor discount nor tax.
    #[test]
    fn a_paper_adds_up_with_the_tax_in_the_price() {
        let mut document = json!({"currency": "SGD", "total_minor": 8500, "tax_minor": 702, "lines": [
            {"quantity": "1.0000", "unit_price_minor": 10000, "total_minor": 8500, "tax_minor": 702,
             "discount_minor": 500, "order_discount_minor": 1000}]});
        let said = text(&plain(), &document);
        assert!(
            said.ends_with(
                "1 | 100.00 | 95.00\n  Discount: 5.00\n\nSubtotal: 95.00\nDiscount: -10.00\nTotal, SGD: 85.00\n\
                 Tax included: 7.02"
            ),
            "{said}"
        );
        document["lines"] =
            json!([{"quantity": "1.0000", "unit_price_minor": 8500, "total_minor": 8500}]);
        document["tax_minor"] = json!(0);
        assert_eq!(
            text(&plain(), &document),
            "Invoice\n\nQty | Unit price | Total\n1 | 85.00 | 85.00\n\nTotal, SGD: 85.00"
        );
    }

    /// A refund's line is what was given back: its share of the order's discount stands at the line, and a cent that a part
    /// of a line left is said to be rounding.
    #[test]
    fn a_refund_says_its_share_at_the_line() {
        let mut document = json!({"currency": "SGD", "total_minor": 3944, "tax_minor": 0,
            "credit_of": "I-000001 of 2027-01-05", "lines": [
            {"quantity": "1.0000", "unit_price_minor": 3990, "total_minor": 3944, "order_discount_minor": 46}]});
        let said = text(&plain(), &document);
        assert!(
            said.ends_with("1 | 39.90 | 39.44\n  Discount: 0.46\n\nTotal, SGD: 39.44"),
            "{said}"
        );
        document["lines"] =
            json!([{"quantity": "0.3333", "unit_price_minor": 1000, "total_minor": 334}]);
        let said = text(&plain(), &document);
        assert!(
            said.contains("0.3333 | 10.00 | 3.34\n  Rounding: 0.01\n"),
            "{said}"
        );
    }

    /// A template that prints no discount keeps the lines as they are booked: they make its total.
    #[test]
    fn a_template_without_the_discount_keeps_its_lines() {
        let template = json!({"title": "Tax invoice", "columns": ["unit_price", "line_total"], "totals": ["total"]});
        let document = json!({"total_minor": 9000, "lines": [
            {"quantity": "1.0000", "unit_price_minor": 10000, "total_minor": 9000, "order_discount_minor": 1000}]});
        assert!(text(&template, &document).contains("100.00 | 90.00\n\nTotal: 90.00"));
    }

    /// A module's own amounts stand in the totals, one line for each.
    #[test]
    fn a_module_s_amounts_stand_in_the_totals() {
        let template = json!({"title": "Receipt", "totals": ["total", "sales.paid"]});
        let document = json!({"currency": "SGD", "total_minor": 5000, "printed": {"sales.paid": {"label": "Paid", "value": [
            {"label": "cash", "amount_minor": 2000}, {"label": "card", "amount_minor": 3000}]}}});
        assert_eq!(
            text(&template, &document),
            "Receipt\n\nTotal, SGD: 50.00\nPaid, cash: 20.00\nPaid, card: 30.00"
        );
    }

    fn tax_invoice() -> Value {
        json!({"title": "Tax Invoice", "header": ["business_address", "customer_address"],
               "requires": ["business_address", "customer_address"], "tax_name": "GST",
               "columns": ["quantity", "unit_price", "tax_rate", "line_total"],
               "totals": ["discount", "before_tax", "tax_by_rate", "total", "other_supplies"]})
    }

    /// The tax by its own name. In the price, it and the sum without it explain the total from under it; on top of the price they make it.
    /// What has no rate is stated apart, by its code's name.
    #[test]
    fn a_tax_by_its_name_and_other_supplies_apart() {
        let zero = json!({"quantity": "1.0000", "unit_price_minor": 5000, "total_minor": 5000, "tax_minor": 0,
                          "tax_code_name": "Zero-rated supply, GST 0%"});
        let line = |price: i64| {
            json!({"quantity": "1.0000", "unit_price_minor": price, "total_minor": 10900, "tax_minor": 900,
                   "tax_rate": "9.0000", "tax_code_name": "Standard-rated supply"})
        };
        let said = |price: i64| {
            let document = json!({"currency": "SGD", "total_minor": 15900, "tax_minor": 900, "lines": [line(price), zero]});
            text(&tax_invoice(), &document)
        };
        assert!(
            said(10900).contains(
                "Qty | Unit price | GST | Total incl. GST\n1 | 109.00 | 9% | 109.00\n1 | 50.00 | Zero-rated supply, GST 0% | 50.00\n"
            ),
            "{}",
            said(10900)
        );
        assert!(
            said(10900).ends_with(
                "GST 0% | 50.00\n\nTotal including GST, SGD: 159.00\nTotal excluding GST: 150.00\nGST 9%: 9.00\n\
                 Zero-rated supply, GST 0%: 50.00"
            ),
            "{}",
            said(10900)
        );
        assert!(
            said(10000)
                .contains("Qty | Unit price | GST | Total excl. GST\n1 | 100.00 | 9% | 100.00\n"),
            "{}",
            said(10000)
        );
        assert!(
            said(10000).ends_with(
                "GST 0% | 50.00\n\nTotal excluding GST: 150.00\nGST 9%: 9.00\nTotal including GST, SGD: 159.00\n\
                 Zero-rated supply, GST 0%: 50.00"
            ),
            "{}",
            said(10000)
        );
    }

    /// What is required and not there is named, with its command; the customer's only of who is named; what is hidden never says whether
    /// it is there.
    #[test]
    fn what_a_paper_lacks() {
        let lacks = |document: Value| -> Vec<(String, bool, bool)> {
            lacking(&tax_invoice(), &document)
                .into_iter()
                .map(|one| (one.words.to_string(), one.hidden, one.way.is_some()))
                .collect()
        };
        let seller = ("the seller's address".to_string(), false, true);
        let customer = |hidden: bool| ("the customer's address".to_string(), hidden, !hidden);
        let amy = |more: Value| {
            let mut document =
                json!({"day": "2027-01-14", "has_customer": true, "customer_code": "P-AMY"});
            for (name, value) in more.as_object().unwrap() {
                document[name] = value.clone();
            }
            document
        };
        assert_eq!(
            lacks(json!({"day": "2027-01-14"})),
            std::slice::from_ref(&seller)
        );
        assert_eq!(lacks(amy(json!({}))), [seller, customer(false)]);
        assert!(
            lacks(amy(
                json!({"business_address": "1 Bugis Street", "customer_address": "8 Queen Street"})
            ))
            .is_empty()
        );
        for there in [json!(null), json!("8 Queen Street")] {
            let hidden = json!({"business_address": "1 Bugis Street", "customer_hidden": true, "customer_address": there});
            assert_eq!(lacks(amy(hidden)), [customer(true)]);
        }
    }

    /// A customer is known by an address or a UEN; to who may not see either it says so whatever is there, and never of nobody. The way to
    /// an address holds from the paper's moment.
    #[test]
    fn a_customer_who_is_known() {
        let templates = [json!({"code": "known", "condition": "customer_known"})];
        let known = |document: Value| choose(&templates, &document).unwrap().is_some();
        assert!(!known(json!({"has_customer": true, "customer": "Amy Tan"})));
        assert!(!known(
            json!({"has_customer": true, "customer_address": ""})
        ));
        assert!(known(json!({"customer_address": "8 Queen Street"})));
        assert!(known(json!({"customer_uen": "53312345A"})));
        assert!(known(json!({"customer_hidden": true})));
        let paper = json!({"has_customer": true, "customer_code": "P-AMY", "customer_from": "2027-01-14T02:00:00Z"});
        let template = json!({"requires": ["customer_address"]});
        assert_eq!(
            lacking(&template, &paper)[0].way.as_deref(),
            Some(
                "tql party update --code P-AMY --address <address> --effective-at 2027-01-14T02:00:00Z"
            )
        );
    }

    /// A condition may ask what the paper corrects; one that corrects nothing answers it too.
    #[test]
    fn what_a_paper_corrects() {
        let text = "corrects_type == \"invoice\" && corrects_total > 1000.00";
        let templates = [json!({"code": "of-a-full-one", "condition": text})];
        let holds = |document: Value| choose(&templates, &document).unwrap().is_some();
        assert!(holds(
            json!({"corrects_type": "invoice", "corrects_total_minor": 100001, "total_minor": 500})
        ));
        assert!(!holds(
            json!({"corrects_type": "invoice", "corrects_total_minor": 100000})
        ));
        assert!(!holds(json!({"total_minor": 200000})));
    }

    /// Registered, with tax on the paper and no number on it: told, whichever template it is. Not without tax, nor when not registered.
    #[test]
    fn a_paper_without_the_number_is_told() {
        let codes = |template: &Value, document: Value| -> Vec<String> {
            warnings(template, &document)
                .iter()
                .map(|one| one["warning"].as_str().unwrap().to_string())
                .collect()
        };
        let paper = |registered: bool, tax: i64| json!({"day": "2027-01-14", "registered": registered, "tax_minor": tax, "business_gst_no": "M21234567K"});
        let own = json!({"code": "own", "header": ["number"]});
        assert_eq!(
            codes(&own, paper(true, 900)),
            ["paper.no-registration-number"]
        );
        assert!(codes(&own, paper(true, 0)).is_empty());
        assert!(codes(&own, paper(false, 900)).is_empty());
        let shows = json!({"code": "shows", "header": ["business_gst_no", "business_address"]});
        assert_eq!(codes(&shows, paper(true, 900)), ["paper.no-address"]);
        let mut unset = paper(true, 900);
        unset["business_gst_no"] = Value::Null;
        unset["business_address"] = json!("1 Bugis Street");
        assert_eq!(codes(&shows, unset), ["paper.no-registration-number"]);
    }

    #[test]
    fn what_is_required_stands_in_the_header() {
        assert!(unknown_names(&tax_invoice(), &[]).is_empty());
        let mut without = tax_invoice();
        without["header"] = json!(["customer_address"]);
        let said = unknown_names(&without, &[]);
        assert!(
            said.len() == 1 && said[0].contains("business_address"),
            "{said:?}"
        );
    }

    #[test]
    fn a_document_that_no_longer_stands_says_so() {
        let template = json!({"title": "Invoice"});
        let said = |status: &str| {
            text(
                &template,
                &json!({"status": status, "status_day": "2027-01-14"}),
            )
        };
        assert_eq!(said("voided"), "Invoice\nVOID 2027-01-14");
        assert_eq!(said("reversed"), "Invoice\nREVERSED 2027-01-14");
        for stands in ["issued", "posted", "paid", "credited"] {
            assert_eq!(said(stands), "Invoice", "{stands}");
        }
    }
}
