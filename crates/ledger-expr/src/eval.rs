//! Values and evaluation (M5 design, section 4.2 and "Task 3 in detail"). Evaluation reads nothing it is not given:
//! the facts, and the rows of each rate table already chosen by date by the caller. The same checked tree, facts and
//! rows give the same value on every run and every machine (RUL-010, CAL-002). Every evaluation ends: each node is a
//! step, and so is each record a function over a list visits and each item `in` compares.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

use crate::check::{Checked, Fold, TOp, Type, Typed};
use crate::{Date, Decimal, Limits, NumberError, Op, Position};

/// A value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Number(Decimal),
    Money { amount: Decimal, currency: String },
    Text(String),
    Date(Date),
    List(Vec<Value>),
    Record(BTreeMap<String, Value>),
    Records(Vec<BTreeMap<String, Value>>),
}

fn record_text(record: &BTreeMap<String, Value>) -> String {
    let fields: Vec<String> = record
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect();
    format!("{{{}}}", fields.join(", "))
}

/// A value as printed: `SGD 1234.50`, `0.3`, `"Bugis"`, `2027-01-01`.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(value) => write!(f, "{value}"),
            Value::Number(value) => write!(f, "{value}"),
            Value::Money { amount, currency } => write!(f, "{currency} {amount}"),
            Value::Text(text) => {
                write!(f, "\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
            }
            Value::Date(date) => write!(f, "{date}"),
            Value::List(items) => {
                let items: Vec<String> = items.iter().map(Value::to_string).collect();
                write!(f, "[{}]", items.join(", "))
            }
            Value::Record(record) => f.write_str(&record_text(record)),
            Value::Records(records) => {
                let items: Vec<String> = records.iter().map(record_text).collect();
                write!(f, "[{}]", items.join(", "))
            }
        }
    }
}

/// The facts of a command, by name.
pub type Facts = BTreeMap<String, Value>;

/// A row of a rate table: its keys in the table's order, and its values by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub keys: Vec<Value>,
    pub values: BTreeMap<String, Value>,
}

/// For each rate table, the rows the caller chose by date.
pub type Rows = BTreeMap<String, Vec<Row>>;

/// The rows an evaluation read: each a table and the keys of its row, in the order found (M5, task 8).
pub type RowsRead = Vec<(String, Vec<Value>)>;

/// What went wrong in an evaluation. Each is an error, never a value: a rule that cannot be evaluated never allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvalErrorKind {
    /// No row of a rate table for the keys (EXP-012).
    NoRow,
    /// Two rows for one key: the caller's rows overlap.
    TwoRows,
    /// Division by zero (EXP-013).
    DivisionByZero,
    /// A number out of range (EXP-015).
    OutOfRange,
    /// Over the step limit (EXP-004).
    Steps,
    /// The smallest or largest over no records (EXP-010).
    NoRecords,
    /// Text that is not a date.
    NotADate,
    /// A fact the caller did not give.
    MissingFact,
    /// A fact not of its schema's type.
    WrongFact,
}

/// An evaluation that gave no value: the place of its node, what went wrong, and in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalError {
    pub at: Position,
    pub kind: EvalErrorKind,
    pub message: String,
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.at.line, self.at.column, self.message
        )
    }
}

/// Whether a value is of a type: the caller's facts are checked against the schema before anything runs.
fn conforms(value: &Value, ty: &Type) -> bool {
    let record = |record: &BTreeMap<String, Value>, fields: &BTreeMap<String, Type>| {
        fields
            .iter()
            .all(|(name, ty)| record.get(name).is_some_and(|value| conforms(value, ty)))
    };
    match (value, ty) {
        (Value::Bool(_), Type::Bool)
        | (Value::Number(_), Type::Number)
        | (Value::Text(_), Type::Text)
        | (Value::Date(_), Type::Date) => true,
        (Value::Money { currency, .. }, Type::Money(of)) => *currency == of.code,
        (Value::List(items), Type::List(item)) => items.iter().all(|value| conforms(value, item)),
        (Value::Record(value), Type::Record(fields)) => record(value, fields),
        (Value::Records(values), Type::Records(fields)) => {
            values.iter().all(|value| record(value, fields))
        }
        _ => false,
    }
}

/// The facts a tree reads by name, with their types.
fn fact_types<'a>(node: &'a Typed, found: &mut BTreeMap<&'a str, &'a Type>) {
    let mut each = |child: &'a Typed| fact_types(child, found);
    match &node.op {
        TOp::Fact(name) => {
            found.insert(name, &node.ty);
        }
        TOp::Lit(_) | TOp::Var(_) => {}
        TOp::Field(inner, _)
        | TOp::Not(inner)
        | TOp::Neg(inner)
        | TOp::Date(inner)
        | TOp::Round(inner, _) => each(inner),
        TOp::List(items) | TOp::Lookup(_, items) => items.iter().for_each(each),
        TOp::Binary(_, a, b)
        | TOp::YearsBetween(a, b)
        | TOp::DaysBetween(a, b)
        | TOp::Min(a, b)
        | TOp::Max(a, b) => {
            each(a);
            each(b);
        }
        TOp::Choice(a, b, c) => {
            each(a);
            each(b);
            each(c);
        }
        TOp::Over { list, body, .. } => {
            each(list);
            if let Some(body) = body {
                each(body);
            }
        }
    }
}

/// Two values that are the same: numbers and money by value, text exactly.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y,
        (
            Value::Money {
                amount: x,
                currency: cx,
            },
            Value::Money {
                amount: y,
                currency: cy,
            },
        ) => x == y && cx == cy,
        (Value::Text(x), Value::Text(y)) => x == y,
        (Value::Date(x), Value::Date(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        _ => false,
    }
}

/// The order of two values of one ordered type.
fn order(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => Some(x.cmp(y)),
        (Value::Money { amount: x, .. }, Value::Money { amount: y, .. }) => Some(x.cmp(y)),
        (Value::Date(x), Value::Date(y)) => Some(x.cmp(y)),
        _ => None,
    }
}

/// A variable bound by a function over a list, and the scopes around it.
struct Scope<'s> {
    name: &'s str,
    record: &'s BTreeMap<String, Value>,
    outer: Option<&'s Scope<'s>>,
}

impl<'s> Scope<'s> {
    fn find(scope: Option<&'s Scope<'s>>, name: &str) -> Option<&'s BTreeMap<String, Value>> {
        let mut at = scope;
        while let Some(here) = at {
            if here.name == name {
                return Some(here.record);
            }
            at = here.outer;
        }
        None
    }
}

struct Run<'a> {
    checked: &'a Checked,
    facts: &'a Facts,
    rows: &'a Rows,
    max_steps: usize,
    steps: usize,
    /// The rows each lookup found, in the order it found them: what a value read (M5, task 8).
    read: RowsRead,
}

type Out<'a> = Result<Cow<'a, Value>, EvalError>;

impl Checked {
    /// Evaluate on the facts and the rows the caller chose by date, within the step limit. The caller's facts are
    /// checked against the types they were saved with before anything runs.
    pub fn evaluate(
        &self,
        facts: &Facts,
        rows: &Rows,
        limits: &Limits,
    ) -> Result<Value, EvalError> {
        self.evaluate_reading(facts, rows, limits)
            .map(|(value, _)| value)
    }

    /// Evaluate, and say which rows it read: each lookup's table and the keys of the row it found, once each, in the
    /// order found (M5, task 8: a derivation names the rows a value read).
    pub fn evaluate_reading(
        &self,
        facts: &Facts,
        rows: &Rows,
        limits: &Limits,
    ) -> Result<(Value, RowsRead), EvalError> {
        let mut run = Run {
            checked: self,
            facts,
            rows,
            max_steps: limits.max_steps,
            steps: 0,
            read: Vec::new(),
        };
        let mut types = BTreeMap::new();
        fact_types(&self.tree, &mut types);
        for (name, ty) in types {
            match facts.get(name) {
                None => {
                    return Err(run.fail(
                        &self.tree,
                        EvalErrorKind::MissingFact,
                        format!("the fact `{name}` was not given"),
                    ));
                }
                Some(value) if !conforms(value, ty) => {
                    return Err(run.fail(
                        &self.tree,
                        EvalErrorKind::WrongFact,
                        format!("the fact `{name}` is not {}", ty.said()),
                    ));
                }
                Some(_) => {}
            }
        }
        let value = run.eval(&self.tree, None).map(Cow::into_owned)?;
        Ok((value, run.read))
    }
}

impl<'a> Run<'a> {
    fn fail(&self, node: &Typed, kind: EvalErrorKind, message: String) -> EvalError {
        EvalError {
            at: self.checked.position(node.span),
            kind,
            message,
        }
    }

    fn number_error(&self, node: &Typed, error: NumberError) -> EvalError {
        let kind = match error {
            NumberError::DivisionByZero => EvalErrorKind::DivisionByZero,
            _ => EvalErrorKind::OutOfRange,
        };
        self.fail(node, kind, error.to_string())
    }

    fn step(&mut self, node: &Typed) -> Result<(), EvalError> {
        self.steps += 1;
        if self.steps > self.max_steps {
            return Err(self.fail(
                node,
                EvalErrorKind::Steps,
                format!("over the limit of {} steps", self.max_steps),
            ));
        }
        Ok(())
    }

    /// A decimal as a value of the node's type: money takes the currency of its type.
    fn amount(&self, node: &Typed, value: Decimal) -> Value {
        match &node.ty {
            Type::Money(currency) => Value::Money {
                amount: value,
                currency: currency.code.clone(),
            },
            _ => Value::Number(value),
        }
    }

    fn decimal(&self, node: &Typed, value: &Value) -> Result<Decimal, EvalError> {
        match value {
            Value::Number(value) | Value::Money { amount: value, .. } => Ok(*value),
            other => Err(self.fail(
                node,
                EvalErrorKind::WrongFact,
                format!("{other} is not a number"),
            )),
        }
    }

    fn boolean(&mut self, node: &'a Typed, scope: Option<&Scope<'_>>) -> Result<bool, EvalError> {
        match self.eval(node, scope)?.as_ref() {
            Value::Bool(value) => Ok(*value),
            other => Err(self.fail(
                node,
                EvalErrorKind::WrongFact,
                format!("{other} is not true or false"),
            )),
        }
    }

    fn date(&mut self, node: &'a Typed, scope: Option<&Scope<'_>>) -> Result<Date, EvalError> {
        match self.eval(node, scope)?.as_ref() {
            Value::Date(value) => Ok(*value),
            other => Err(self.fail(
                node,
                EvalErrorKind::WrongFact,
                format!("{other} is not a date"),
            )),
        }
    }

    fn whole(&self, node: &Typed, value: i64) -> Result<Value, EvalError> {
        Decimal::new(i128::from(value), 0)
            .map(Value::Number)
            .map_err(|error| self.number_error(node, error))
    }

    fn eval(&mut self, node: &'a Typed, scope: Option<&Scope<'_>>) -> Out<'a> {
        self.step(node)?;
        let owned = |value: Value| -> Out<'a> { Ok(Cow::Owned(value)) };
        match &node.op {
            TOp::Lit(value) => Ok(Cow::Borrowed(value)),
            TOp::Fact(name) => match self.facts.get(name) {
                Some(value) => Ok(Cow::Borrowed(value)),
                None => Err(self.fail(
                    node,
                    EvalErrorKind::MissingFact,
                    format!("the fact `{name}` was not given"),
                )),
            },
            TOp::Var(name) => match Scope::find(scope, name) {
                Some(record) => owned(Value::Record(record.clone())),
                None => Err(self.fail(
                    node,
                    EvalErrorKind::MissingFact,
                    format!("`{name}` is not bound"),
                )),
            },
            TOp::Field(of, field) => {
                let missing = |run: &Run<'a>| {
                    run.fail(
                        node,
                        EvalErrorKind::WrongFact,
                        format!("the record has no `{field}`"),
                    )
                };
                if let TOp::Var(name) = &of.op {
                    self.step(of)?;
                    let record = Scope::find(scope, name).ok_or_else(|| missing(self))?;
                    let value = record.get(field).ok_or_else(|| missing(self))?;
                    return owned(value.clone());
                }
                match self.eval(of, scope)? {
                    Cow::Borrowed(Value::Record(record)) => record
                        .get(field)
                        .map(Cow::Borrowed)
                        .ok_or_else(|| missing(self)),
                    Cow::Owned(Value::Record(mut record)) => record
                        .remove(field)
                        .map(Cow::Owned)
                        .ok_or_else(|| missing(self)),
                    _ => Err(missing(self)),
                }
            }
            TOp::List(items) => {
                let mut values = Vec::with_capacity(items.len());
                for item in items {
                    values.push(self.eval(item, scope)?.into_owned());
                }
                owned(Value::List(values))
            }
            TOp::Not(inner) => owned(Value::Bool(!self.boolean(inner, scope)?)),
            TOp::Neg(inner) => {
                let value = self.eval(inner, scope)?;
                let decimal = self.decimal(inner, &value)?;
                owned(self.amount(node, decimal.negated()))
            }
            TOp::Binary(op, left, right) => self.binary(node, *op, left, right, scope),
            TOp::Choice(cond, then, otherwise) => {
                if self.boolean(cond, scope)? {
                    self.eval(then, scope)
                } else {
                    self.eval(otherwise, scope)
                }
            }
            TOp::Date(inner) => match self.eval(inner, scope)?.as_ref() {
                Value::Text(text) => match Date::parse(text) {
                    Ok(date) => owned(Value::Date(date)),
                    Err(_) => Err(self.fail(
                        node,
                        EvalErrorKind::NotADate,
                        format!("\"{text}\" is not a date written as YYYY-MM-DD"),
                    )),
                },
                other => Err(self.fail(
                    node,
                    EvalErrorKind::NotADate,
                    format!("{other} is not a date"),
                )),
            },
            TOp::YearsBetween(from, to) => {
                let (from, to) = (self.date(from, scope)?, self.date(to, scope)?);
                owned(self.whole(node, from.full_years_until(&to))?)
            }
            TOp::DaysBetween(from, to) => {
                let (from, to) = (self.date(from, scope)?, self.date(to, scope)?);
                owned(self.whole(node, from.days_until(&to))?)
            }
            TOp::Lookup(table, keys) => self.lookup(node, table, keys, scope),
            TOp::Round(inner, places) => {
                let value = self.eval(inner, scope)?;
                let decimal = self.decimal(inner, &value)?;
                let rounded = decimal
                    .rounded(*places)
                    .map_err(|error| self.number_error(node, error))?;
                owned(self.amount(node, rounded))
            }
            TOp::Min(a, b) | TOp::Max(a, b) => {
                let (x, y) = (self.eval(a, scope)?, self.eval(b, scope)?);
                let ordering = order(&x, &y).ok_or_else(|| {
                    self.fail(
                        node,
                        EvalErrorKind::WrongFact,
                        format!("{x} and {y} cannot be put in order"),
                    )
                })?;
                let take_left = match node.op {
                    TOp::Min(..) => ordering != Ordering::Greater,
                    _ => ordering != Ordering::Less,
                };
                Ok(if take_left { x } else { y })
            }
            TOp::Over {
                list,
                fold,
                variable,
                body,
            } => self.over(node, list, *fold, variable, body.as_deref(), scope),
        }
    }

    fn binary(
        &mut self,
        node: &'a Typed,
        op: Op,
        left: &'a Typed,
        right: &'a Typed,
        scope: Option<&Scope<'_>>,
    ) -> Out<'a> {
        match op {
            Op::And => {
                let value = self.boolean(left, scope)? && self.boolean(right, scope)?;
                return Ok(Cow::Owned(Value::Bool(value)));
            }
            Op::Or => {
                let value = self.boolean(left, scope)? || self.boolean(right, scope)?;
                return Ok(Cow::Owned(Value::Bool(value)));
            }
            _ => {}
        }
        let a = self.eval(left, scope)?;
        let b = self.eval(right, scope)?;
        let value = match op {
            Op::Eq => Value::Bool(same(&a, &b)),
            Op::Ne => Value::Bool(!same(&a, &b)),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                let ordering = order(&a, &b).ok_or_else(|| {
                    self.fail(
                        node,
                        EvalErrorKind::WrongFact,
                        format!("{a} and {b} cannot be put in order"),
                    )
                })?;
                Value::Bool(match op {
                    Op::Lt => ordering == Ordering::Less,
                    Op::Le => ordering != Ordering::Greater,
                    Op::Gt => ordering == Ordering::Greater,
                    _ => ordering != Ordering::Less,
                })
            }
            Op::In => {
                let Value::List(items) = b.as_ref() else {
                    return Err(self.fail(
                        node,
                        EvalErrorKind::WrongFact,
                        format!("{b} is not a list"),
                    ));
                };
                let mut found = false;
                for item in items {
                    self.step(node)?;
                    if same(&a, item) {
                        found = true;
                        break;
                    }
                }
                Value::Bool(found)
            }
            Op::Add | Op::Sub | Op::Mul | Op::Div => {
                let (x, y) = (self.decimal(left, &a)?, self.decimal(right, &b)?);
                let result = match op {
                    Op::Add => x.plus(y),
                    Op::Sub => x.minus(y),
                    Op::Mul => x.times(y),
                    _ => x.divided_by(y),
                }
                .map_err(|error| self.number_error(node, error))?;
                self.amount(node, result)
            }
            Op::And | Op::Or => unreachable!("taken above"),
        };
        Ok(Cow::Owned(value))
    }

    fn lookup(
        &mut self,
        node: &'a Typed,
        table: &str,
        keys: &'a [Typed],
        scope: Option<&Scope<'_>>,
    ) -> Out<'a> {
        let mut values = Vec::with_capacity(keys.len());
        for key in keys {
            values.push(self.eval(key, scope)?.into_owned());
        }
        let said = values
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let matching: Vec<&Row> = self
            .rows
            .get(table)
            .map(|rows| {
                rows.iter()
                    .filter(|row| {
                        row.keys.len() == values.len()
                            && row.keys.iter().zip(&values).all(|(a, b)| same(a, b))
                    })
                    .collect()
            })
            .unwrap_or_default();
        match matching.as_slice() {
            [row] => {
                let found = (table.to_string(), row.keys.clone());
                if !self.read.contains(&found) {
                    self.read.push(found);
                }
                Ok(Cow::Owned(Value::Record(row.values.clone())))
            }
            [] => Err(self.fail(
                node,
                EvalErrorKind::NoRow,
                format!("no row of {table} for {said}"),
            )),
            _ => Err(self.fail(
                node,
                EvalErrorKind::TwoRows,
                format!("two rows of {table} for {said}"),
            )),
        }
    }

    fn over(
        &mut self,
        node: &'a Typed,
        list: &'a Typed,
        fold: Fold,
        variable: &'a str,
        body: Option<&'a Typed>,
        scope: Option<&Scope<'_>>,
    ) -> Out<'a> {
        let records = self.eval(list, scope)?;
        let Value::Records(records) = records.as_ref() else {
            return Err(self.fail(
                node,
                EvalErrorKind::WrongFact,
                format!("{records} is not a list of records"),
            ));
        };
        let Some(body) = body else {
            return Ok(Cow::Owned(self.whole(node, records.len() as i64)?));
        };
        let named = &self.checked.text[list.span.start..list.span.end];
        let mut total = match &node.ty {
            Type::Money(currency) => self.amount(node, Decimal::zero(currency.places)),
            _ => Value::Number(Decimal::zero(0)),
        };
        let mut count: i64 = 0;
        let mut best: Option<Value> = None;
        for record in records {
            self.step(node)?;
            let inner = Scope {
                name: variable,
                record,
                outer: scope,
            };
            let value = self.eval(body, Some(&inner))?.into_owned();
            match fold {
                Fold::Sum => {
                    let (x, y) = (self.decimal(node, &total)?, self.decimal(body, &value)?);
                    let sum = x.plus(y).map_err(|error| self.number_error(node, error))?;
                    total = self.amount(node, sum);
                }
                Fold::Count => count += i64::from(value == Value::Bool(true)),
                Fold::Min | Fold::Max => {
                    let better = match &best {
                        None => true,
                        Some(current) => {
                            let ordering = order(&value, current).unwrap_or(Ordering::Equal);
                            if fold == Fold::Min {
                                ordering == Ordering::Less
                            } else {
                                ordering == Ordering::Greater
                            }
                        }
                    };
                    if better {
                        best = Some(value);
                    }
                }
                Fold::All => {
                    if value != Value::Bool(true) {
                        return Ok(Cow::Owned(Value::Bool(false)));
                    }
                }
                Fold::Any => {
                    if value == Value::Bool(true) {
                        return Ok(Cow::Owned(Value::Bool(true)));
                    }
                }
            }
        }
        let value = match fold {
            Fold::Sum => total,
            Fold::Count => self.whole(node, count)?,
            Fold::All => Value::Bool(true),
            Fold::Any => Value::Bool(false),
            Fold::Min | Fold::Max => best.ok_or_else(|| {
                let which = if fold == Fold::Min {
                    "smallest"
                } else {
                    "largest"
                };
                self.fail(
                    node,
                    EvalErrorKind::NoRecords,
                    format!("`{named}` has no records, so it has no {which}"),
                )
            })?,
        };
        Ok(Cow::Owned(value))
    }
}
