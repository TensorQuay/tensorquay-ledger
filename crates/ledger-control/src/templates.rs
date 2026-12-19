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
    "business_gst_no",
    "customer",
    "customer_uen",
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
    "total",
    "cash_rounding",
];

/// Each name of a template's `header`, `columns` and `totals` that the core doesn't know, in words, naming it and what
/// the list takes. Empty when every name is known.
pub fn unknown_names(template: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for (part, known) in [("header", HEADER), ("columns", COLUMNS), ("totals", TOTALS)] {
        for name in template[part].as_array().into_iter().flatten() {
            let name = name.as_str().unwrap_or_default();
            if !known.contains(&name) {
                found.push(format!(
                    "{part}: {name} is not a field a template may name; it names {}",
                    known.join(", ")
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
        "business_gst_no" => "GST reg. no.",
        "customer" => "Customer",
        "customer_uen" => "Customer UEN",
        "description" => "Description",
        "sku" => "SKU",
        "quantity" => "Qty",
        "unit_price" => "Unit price",
        "tax_code" => "Tax code",
        "tax" => "Tax",
        "line_total" => "Total",
        "before_tax" => "Before tax",
        "discount" => "Discount",
        "total" => "Total",
        "cash_rounding" => "Rounding",
        _ => "",
    }
}

/// One header field's value, or `None` when the document has none.
fn header_value(name: &str, document: &Value) -> Option<String> {
    let value = match name {
        "number" => &document["number"],
        "date" => &document["day"],
        other => &document[other],
    };
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn column_value(name: &str, line: &Value) -> String {
    let text = |field: &str| line[field].as_str().unwrap_or_default().to_string();
    let amount = |field: &str| line[field].as_i64().map(money).unwrap_or_default();
    match name {
        "description" => text("description"),
        "sku" => text("sku"),
        "quantity" => quantity(&line["quantity"]),
        "unit_price" => amount("unit_price_minor"),
        "tax_code" => text("tax_code"),
        "tax" => amount("tax_minor"),
        "line_total" => amount("total_minor"),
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

/// The document drawn by its template, as text: the title; the header, one field a line; the columns' labels and one
/// row a line, separated by ` | `; the totals; the template's fixed lines.
pub fn text(template: &Value, document: &Value) -> String {
    let names = |part: &str| -> Vec<String> {
        template[part]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    };
    let mut out = vec![template["title"].as_str().unwrap_or_default().to_string()];
    for name in names("header") {
        if let Some(value) = header_value(&name, document) {
            out.push(format!("{}: {value}", label(&name)));
        }
    }
    let columns = names("columns");
    if !columns.is_empty() {
        out.push(String::new());
        out.push(
            columns
                .iter()
                .map(|name| label(name))
                .collect::<Vec<_>>()
                .join(" | "),
        );
        for line in document["lines"].as_array().into_iter().flatten() {
            out.push(
                columns
                    .iter()
                    .map(|name| column_value(name, line))
                    .collect::<Vec<_>>()
                    .join(" | "),
            );
        }
    }
    let totals = names("totals");
    if !totals.is_empty() {
        out.push(String::new());
        let total = document["total_minor"].as_i64().unwrap_or(0);
        let tax = document["tax_minor"].as_i64().unwrap_or(0);
        for name in totals {
            match name.as_str() {
                "before_tax" => out.push(format!("{}: {}", label(&name), money(total - tax))),
                "total" => out.push(format!("{}: {}", label(&name), money(total))),
                "tax_by_rate" => {
                    for (rate, sum) in tax_by_rate(document) {
                        out.push(format!("{rate}: {}", money(sum)));
                    }
                }
                "discount" => {
                    let discount: i64 = document["lines"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|line| line["discount_minor"].as_i64().unwrap_or(0))
                        .sum();
                    if discount != 0 {
                        out.push(format!("{}: {}", label(&name), money(discount)));
                    }
                }
                // cash rounding is the sales module's (task 5a): nothing to show until a document carries it
                _ => {}
            }
        }
    }
    let fixed = names("text");
    if !fixed.is_empty() {
        out.push(String::new());
        out.extend(fixed);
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
}
