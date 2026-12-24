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
    "business_gst_no",
    "customer",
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
    "cash_rounding",
];

/// Each name of a template's `header`, `columns` and `totals` that nobody knows, in words, naming it and what the list
/// takes. A header and the totals may also name what a module prints of its own documents (`printed`, each with its part:
/// `header`, `sales.due_on`). Empty when every name is known.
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
    facts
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

fn label(name: &str) -> &'static str {
    match name {
        "number" => "Number",
        "date" => "Date",
        "business_name" => "Seller",
        "business_gst_no" => "GST reg. no.",
        "customer" => "Customer",
        "customer_uen" => "Customer UEN",
        "credit_of" => "Refund of",
        "description" => "Description",
        "sku" => "SKU",
        "quantity" => "Qty",
        "unit_price" => "Unit price",
        "tax_code" => "Tax code",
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
        Adding {
            // a refund's line is what was given back: its share of the discount stands at the line
            discount_below: !document["credit_of"].is_string(),
            tax_below: names("totals", "tax_included")
                && (worth - (total - tax)).abs() < (worth - total).abs(),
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
        "tax" => amount("tax_minor"),
        "line_total" => adding.line_total(line).map(money).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The tax of the document's lines by rate, in the order rates are first met: (label, minor units).
fn tax_by_rate(document: &Value) -> Vec<(String, i64)> {
    let mut found: Vec<(String, i64)> = Vec::new();
    for line in document["lines"].as_array().into_iter().flatten() {
        let rate = line["tax_rate"].as_str().map(|rate| quantity(&json!(rate)));
        let name = match rate {
            Some(rate) => format!("Tax {rate}%"),
            None => "Tax".to_string(),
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

fn totals(names: &[String], document: &Value, adding: Adding) -> Vec<Field> {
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
    for name in names {
        let words = label(name).to_string();
        match name.as_str() {
            "before_tax" => say(name, words, total - tax),
            // the one to pay says which money: the paper may go to another country, or to a bank
            "total" => {
                // a tax added on is part of the sum, so it stands above the total; one in the prices is not
                if adding.tax_below {
                    say("tax", "Tax".to_string(), tax);
                }
                match document["currency"].as_str() {
                    Some(currency) => say(name, format!("{words}, {currency}"), total),
                    None => say(name, words, total),
                }
            }
            // only where there is any: a business that charges no tax says nothing of it
            "tax_included" if tax != 0 && !adding.tax_below => say(name, words, tax),
            "tax_by_rate" => {
                for (rate, sum) in tax_by_rate(document) {
                    say(name, rate, sum);
                }
            }
            "discount" => {
                let lines = || document["lines"].as_array().into_iter().flatten();
                let discount: i64 = match adding.discount_below {
                    true => lines().map(off_order).sum(),
                    false => 0,
                };
                if discount != 0 || adding.tax_below {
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
                label: label(name).to_string(),
                number: !matches!(name.as_str(), "description" | "sku" | "tax_code"),
                amount: matches!(name.as_str(), "unit_price" | "tax" | "line_total"),
            })
            .collect(),
        notes: rows
            .iter()
            .zip(lines())
            .map(|(_, line)| adding.at_line(line))
            .collect(),
        rows,
        totals: totals(&names("totals"), document, adding),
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
