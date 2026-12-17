//! Calculations (milestone M5, task 8; design sections 5.4, 6.6 and "Task 8 in detail").
//!
//! A calculation's formula is checked when it is defined against only what it declares: `record`, a record of its
//! declared fields with their types; `period`, the start and end of the period it computes for; `as_of`, the day; and
//! its declared rate tables. When it is posted, the gate gives what the database read as of the day, as plain data;
//! this module makes the facts and the rows, evaluates with `ledger-expr`, rounds, and says which rows it read. The
//! gate never touches the evaluator itself.

use ledger_expr::{
    Checked, Currency, Date, Decimal, Facts, Limits, Row, Rows, Schema, Table, Type, Value as X,
    check,
};
use serde_json::Value;
use std::collections::BTreeMap;

/// The type an expression sees for a field of the dictionary, by its data type.
fn field_type(field: &Value) -> Option<Type> {
    Some(match field["data_type"].as_str()? {
        "text" | "choice" => Type::Text,
        "whole" | "decimal" => Type::Number,
        "date" => Type::Date,
        "yes_no" => Type::Bool,
        "money" => Type::Money(Currency {
            code: field["currency"].as_str()?.to_string(),
            places: u8::try_from(field["scale"].as_u64().unwrap_or(2)).ok()?,
        }),
        _ => return None,
    })
}

/// The type of a rate table's column: text, number or date.
fn column_type(column: &Value) -> Option<Type> {
    Some(match column["type"].as_str()? {
        "text" => Type::Text,
        "number" => Type::Number,
        "date" => Type::Date,
        _ => return None,
    })
}

/// What a calculation may read: the declared fields that exist, by name, with their types, and the declared tables.
/// `found` is what the database found of them (`control.calculation_schema`). A declared field or table that does not
/// exist is an error naming it.
pub fn schema(fields: &[String], tables: &[String], found: &Value) -> Result<Schema, String> {
    let mut record = BTreeMap::new();
    for name in fields {
        let field = found["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|field| field["name"].as_str() == Some(name.as_str()))
            .ok_or_else(|| format!("fields: there is no live field {name} of a party"))?;
        let ty = field_type(field)
            .ok_or_else(|| format!("fields: {name} is not a value a formula can read"))?;
        record.insert(name.clone(), ty);
    }
    let period = BTreeMap::from([
        ("start".to_string(), Type::Date),
        ("end".to_string(), Type::Date),
    ]);
    let mut schema = Schema::new()
        .fact("record", Type::Record(record))
        .fact("period", Type::Record(period))
        .fact("as_of", Type::Date);
    for code in tables {
        let table = &found["tables"][code];
        if table.is_null() {
            return Err(format!("tables: there is no rate table {code}"));
        }
        let mut definition = Table::new();
        for (column, add_key) in table["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| (c, true))
            .chain(
                table["values"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|c| (c, false)),
            )
        {
            let name = column["name"].as_str().unwrap_or_default();
            let ty = column_type(column).ok_or_else(|| {
                format!("the rate table {code} has a column {name} of no known type")
            })?;
            definition = if add_key {
                definition.key(name, ty)
            } else {
                definition.value(name, ty)
            };
        }
        schema = schema.table(code, definition);
    }
    Ok(schema)
}

/// A formula checked against what its calculation declares: it must give a number. The error names its line and
/// column, and the field or table it read without declaring.
pub fn check_formula(formula: &str, schema: &Schema) -> Result<Checked, String> {
    let checked =
        check(formula, schema, &Limits::default()).map_err(|error| format!("formula: {error}"))?;
    if checked.ty() != &Type::Number {
        return Err(format!(
            "formula: a calculation gives a number, not {}",
            checked.ty().said()
        ));
    }
    Ok(checked)
}

/// A value of the database as an expression sees it, of its type.
fn value_of(value: &Value, ty: &Type) -> Option<X> {
    Some(match ty {
        Type::Text => X::Text(value.as_str()?.to_string()),
        Type::Number => X::Number(match value {
            Value::String(written) => Decimal::parse(written).ok()?,
            Value::Number(n) => Decimal::parse(&n.to_string()).ok()?,
            _ => return None,
        }),
        Type::Money(currency) => X::Money {
            amount: Decimal::parse(value.as_str()?).ok()?,
            currency: currency.code.clone(),
        },
        Type::Date => X::Date(Date::parse(value.as_str()?).ok()?),
        Type::Bool => X::Bool(value.as_bool()?),
        _ => return None,
    })
}

/// A value computed, rounded to its scale; the rows it read, as the database gave them (each with its id, table,
/// keys, values and first day), once each, in the order it read them; the party's versions it used; and the values it
/// read, part by part, for a derivation to keep.
#[derive(Debug, Clone, PartialEq)]
pub struct Computed {
    pub value: Decimal,
    pub rows: Vec<Value>,
    pub versions: Vec<i64>,
    pub inputs: Value,
}

/// The record's values in one part, of the types their fields have.
fn record_of(part: &Value, schema: &Value, party: &str) -> Result<BTreeMap<String, X>, String> {
    let mut record = BTreeMap::new();
    for field in schema["fields"].as_array().into_iter().flatten() {
        let name = field["name"].as_str().unwrap_or_default();
        let ty =
            field_type(field).ok_or_else(|| format!("{name} is not a value a formula can read"))?;
        let given = &part["record"][name];
        if given.is_null() {
            return Err(format!("{party} has no value for {name}"));
        }
        let value =
            value_of(given, &ty).ok_or_else(|| format!("{party}'s {name} is not {}", ty.said()))?;
        record.insert(name.to_string(), value);
    }
    Ok(record)
}

/// Each row typed, beside the database's own row: its table, its keys, the row as given.
type Given<'a> = Vec<(String, Vec<X>, &'a Value)>;

/// The rows in force in one part, typed as their tables say, and each beside the database's own row.
fn rows_of<'a>(part: &'a Value, schema: &Value) -> Result<(Rows, Given<'a>), String> {
    let mut rows: Rows = BTreeMap::new();
    let mut given = Vec::new();
    for row in part["rows"].as_array().into_iter().flatten() {
        let table = row["table"].as_str().unwrap_or_default();
        let definition = &schema["tables"][table];
        let keys: Vec<X> = definition["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .zip(row["keys"].as_array().into_iter().flatten())
            .map(|(column, key)| column_type(column).and_then(|ty| value_of(key, &ty)))
            .collect::<Option<_>>()
            .ok_or_else(|| format!("a row of {table} has keys of the wrong type"))?;
        let values: BTreeMap<String, X> = definition["values"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|column| {
                let name = column["name"].as_str().unwrap_or_default().to_string();
                column_type(column)
                    .and_then(|ty| value_of(&row["values"][&name], &ty))
                    .map(|value| (name, value))
            })
            .collect::<Option<_>>()
            .ok_or_else(|| format!("a row of {table} has values of the wrong type"))?;
        given.push((table.to_string(), keys.clone(), row));
        rows.entry(table.to_string())
            .or_default()
            .push(Row { keys, values });
    }
    Ok((rows, given))
}

fn number_error(error: ledger_expr::NumberError) -> String {
    format!("the value cannot be kept: {error}")
}

/// Compute a calculation from what the database read as of a day (`control.calculation_context`): its formula,
/// fields, tables and scale, the period, and the period's parts, each with the record's values and the rows in force.
/// The value is the sum over the parts of the part's value times its days, divided by the period's days (task 9). An
/// error is in words, never zero.
pub fn compute(context: &Value) -> Result<Computed, String> {
    let calculation = &context["calculation"];
    let names = |list: &Value| -> Vec<String> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    };
    let fields = names(&calculation["fields"]);
    let tables = names(&calculation["tables"]);
    let schema = schema(&fields, &tables, &context["schema"])?;
    let formula = calculation["formula"].as_str().unwrap_or_default();
    let checked = check_formula(formula, &schema)?;

    let party = context["party"]["code"].as_str().unwrap_or_default();
    let day = |value: &Value, what: &str| {
        Date::parse(value.as_str().unwrap_or_default()).map_err(|e| format!("{what}: {e}"))
    };
    let as_of = day(&context["as_of"], "as_of")?;
    let (start, end) = (
        day(&context["period"]["start"], "the period")?,
        day(&context["period"]["end"], "the period")?,
    );
    let period_days = context["period"]["days"]
        .as_i64()
        .filter(|days| *days > 0)
        .ok_or("the period has no days")?;
    let period = X::Record(BTreeMap::from([
        ("start".to_string(), X::Date(start)),
        ("end".to_string(), X::Date(end)),
    ]));

    let mut sum = Decimal::zero(0);
    let mut rows_read: Vec<Value> = Vec::new();
    let mut versions: Vec<i64> = Vec::new();
    let mut parts: Vec<Value> = Vec::new();
    for part in context["parts"].as_array().into_iter().flatten() {
        let record = record_of(part, &context["schema"], party)?;
        let facts: Facts = BTreeMap::from([
            ("record".to_string(), X::Record(record)),
            ("period".to_string(), period.clone()),
            ("as_of".to_string(), X::Date(as_of)),
        ]);
        let (rows, given) = rows_of(part, &context["schema"])?;
        let (value, read) = checked
            .evaluate_reading(&facts, &rows, &Limits::default())
            .map_err(|error| error.to_string())?;
        let X::Number(number) = value else {
            return Err(format!("the formula gave {value}, not a number"));
        };
        let days = part["days"]
            .as_i64()
            .filter(|days| *days > 0)
            .ok_or("a part has no days")?;
        sum = sum
            .plus(
                number
                    .times(Decimal::new(i128::from(days), 0).map_err(number_error)?)
                    .map_err(number_error)?,
            )
            .map_err(number_error)?;
        let part_rows: Vec<Value> = read
            .iter()
            .filter_map(|(table, keys)| {
                given
                    .iter()
                    .find(|(t, k, _)| t == table && k == keys)
                    .map(|(_, _, row)| (*row).clone())
            })
            .collect();
        for row in &part_rows {
            if !rows_read.iter().any(|kept| kept["id"] == row["id"]) {
                rows_read.push(row.clone());
            }
        }
        if let Some(version) = part["version"].as_i64()
            && !versions.contains(&version)
        {
            versions.push(version);
        }
        parts.push(serde_json::json!({
            "from": part["from"], "to": part["to"], "days": days, "version": part["version"],
            "record": part["record"], "value": number.to_string(),
            "rows": part_rows.iter().map(|row| serde_json::json!({
                "table": row["table"], "keys": row["keys"], "values": row["values"],
            })).collect::<Vec<_>>(),
        }));
    }
    if parts.is_empty() {
        return Err(format!("{party} has no version in the period"));
    }
    let number = sum
        .divided_by(Decimal::new(i128::from(period_days), 0).map_err(number_error)?)
        .map_err(number_error)?;
    let scale = u8::try_from(calculation["output_scale"].as_u64().unwrap_or(0)).unwrap_or(0);
    let value = number
        .rounded(scale)
        .map_err(|e| format!("the value {number} cannot be kept: {e}"))?;
    let inputs = serde_json::json!({
        "period": context["period"],
        "as_of": as_of.to_string(),
        "parts": parts,
    });
    Ok(Computed {
        value,
        rows: rows_read,
        versions,
        inputs,
    })
}

/// A value computed again, against what was posted for it so far (task 9's recheck): the total posted, the
/// difference, and the difference negated, each written as text; and whether nothing changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    pub posted: String,
    pub difference: String,
    pub negated: String,
    pub zero: bool,
}

/// The difference between a value now and the values posted for it, each written as text.
pub fn difference(now: Decimal, posted: &[Value]) -> Result<Difference, String> {
    let mut total = Decimal::zero(0);
    for written in posted {
        let written = Decimal::parse(written.as_str().unwrap_or_default())
            .map_err(|e| format!("a value kept is not a number: {e}"))?;
        total = total.plus(written).map_err(number_error)?;
    }
    let difference = now.minus(total).map_err(number_error)?;
    Ok(Difference {
        posted: total.to_string(),
        difference: difference.to_string(),
        negated: difference.negated().to_string(),
        zero: difference.is_zero(),
    })
}
