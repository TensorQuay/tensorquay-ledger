//! The types and the check (M5 design, section 4.2 and "Task 3 in detail"). An expression is parsed and checked once,
//! when it is saved, against a schema: its facts and their types, and the rate tables it may read. The checked tree
//! is what runs: it cannot be made except by `check`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::decimal::MAX_SCALE;
use crate::eval::Value;
use crate::{Date, Decimal, Kind, Limits, Node, Op, Position, Span, parse, position};

/// A currency: its code and its places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Currency {
    pub code: String,
    pub places: u8,
}

/// The type of an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Bool,
    /// A decimal; a whole number is a number at scale 0.
    Number,
    /// A decimal with a currency. Two currencies never meet.
    Money(Currency),
    Text,
    Date,
    /// A list of one type.
    List(Box<Type>),
    /// Named fields of their types: an actor, a record, a rate row.
    Record(BTreeMap<String, Type>),
    /// A list of records, each with the same fields: the lines of a command, the changed fields.
    Records(BTreeMap<String, Type>),
}

impl Type {
    /// Money of a currency with its places: `Type::money("SGD", 2)`.
    pub fn money(code: &str, places: u8) -> Type {
        Type::Money(Currency {
            code: code.to_string(),
            places,
        })
    }

    /// The type in words, for a refusal: "a number", "SGD money".
    pub fn said(&self) -> String {
        match self {
            Type::Bool => String::from("true or false"),
            Type::Number => String::from("a number"),
            Type::Money(currency) => format!("{} money", currency.code),
            Type::Text => String::from("text"),
            Type::Date => String::from("a date"),
            Type::List(_) => String::from("a list"),
            Type::Record(_) => String::from("a record"),
            Type::Records(_) => String::from("a list of records"),
        }
    }

    fn is_plain(&self) -> bool {
        matches!(
            self,
            Type::Bool | Type::Number | Type::Money(_) | Type::Text | Type::Date
        )
    }

    fn is_ordered(&self) -> bool {
        matches!(self, Type::Number | Type::Money(_) | Type::Date)
    }

    fn is_amount(&self) -> bool {
        matches!(self, Type::Number | Type::Money(_))
    }
}

/// A rate table: its keys in order and its values by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    pub keys: Vec<(String, Type)>,
    pub values: BTreeMap<String, Type>,
}

impl Table {
    pub fn new() -> Table {
        Table::default()
    }

    pub fn key(mut self, name: &str, ty: Type) -> Table {
        self.keys.push((name.to_string(), ty));
        self
    }

    pub fn value(mut self, name: &str, ty: Type) -> Table {
        self.values.insert(name.to_string(), ty);
        self
    }
}

/// What an expression may read: its facts and rate tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Schema {
    pub facts: BTreeMap<String, Type>,
    pub tables: BTreeMap<String, Table>,
}

impl Schema {
    pub fn new() -> Schema {
        Schema::default()
    }

    pub fn fact(mut self, name: &str, ty: Type) -> Schema {
        self.facts.insert(name.to_string(), ty);
        self
    }

    pub fn table(mut self, name: &str, table: Table) -> Schema {
        self.tables.insert(name.to_string(), table);
        self
    }
}

/// Why an expression is refused when saved: its place and the clash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckError {
    pub at: Position,
    pub message: String,
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.at.line, self.at.column, self.message
        )
    }
}

// ---------------------------------------------------------------- the typed tree

/// A function over a list of records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fold {
    Sum,
    Count,
    Min,
    Max,
    All,
    Any,
}

/// A node of the checked tree: what it does, its type and the span of its text.
#[derive(Debug, Clone)]
pub(crate) struct Typed {
    pub(crate) op: TOp,
    pub(crate) ty: Type,
    pub(crate) span: Span,
}

#[derive(Debug, Clone)]
pub(crate) enum TOp {
    Lit(Value),
    Fact(String),
    Var(String),
    Field(Box<Typed>, String),
    List(Vec<Typed>),
    Not(Box<Typed>),
    Neg(Box<Typed>),
    Binary(Op, Box<Typed>, Box<Typed>),
    Choice(Box<Typed>, Box<Typed>, Box<Typed>),
    /// `date(text)` of text known only when it runs.
    Date(Box<Typed>),
    YearsBetween(Box<Typed>, Box<Typed>),
    DaysBetween(Box<Typed>, Box<Typed>),
    Lookup(String, Vec<Typed>),
    Round(Box<Typed>, u8),
    Min(Box<Typed>, Box<Typed>),
    Max(Box<Typed>, Box<Typed>),
    Over {
        list: Box<Typed>,
        fold: Fold,
        variable: String,
        body: Option<Box<Typed>>,
    },
}

/// A checked expression: what runs.
#[derive(Debug, Clone)]
pub struct Checked {
    pub(crate) text: String,
    pub(crate) tree: Typed,
    node: Node,
    facts: BTreeSet<String>,
    tables: BTreeSet<String>,
    /// What its words take from the types: money's currency, and which comparisons are of days.
    known: crate::Known,
}

impl Checked {
    /// Its type.
    pub fn ty(&self) -> &Type {
        &self.tree.ty
    }

    /// The facts it reads, as paths: `amount`, `actor.kind`, `lines.amount` for `l.amount` over `lines`.
    pub fn facts_read(&self) -> &BTreeSet<String> {
        &self.facts
    }

    /// The rate tables it reads.
    pub fn tables_read(&self) -> &BTreeSet<String> {
        &self.tables
    }

    /// Its text, as saved.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Its words, with what only types know: "the amount is over SGD 500.00".
    pub fn words(&self) -> String {
        crate::say_with(&self.node, &self.known)
    }

    /// What would make the condition false, in words: for one comparison, or several joined by `&&`, any one of
    /// which would do (M5, task 6: RUL-006). Nothing for a condition it cannot say plainly.
    pub fn to_satisfy(&self) -> Option<String> {
        let mut parts = Vec::new();
        opposite(&self.node, &self.known, &mut parts)?;
        Some(parts.join(", or "))
    }

    pub(crate) fn position(&self, span: Span) -> Position {
        position(&self.text, span.start)
    }
}

// ---------------------------------------------------------------- the check

/// A refusal before its place is known as a line and column.
struct Fault {
    span: Span,
    message: String,
}

fn fault<T>(node: &Node, message: impl Into<String>) -> Result<T, Fault> {
    Err(Fault {
        span: node.span,
        message: message.into(),
    })
}

const FUNCTIONS: &str = "date, days_between, lookup, max, min, round, years_between, and over a list of records \
                         sum, count, min, max, all, any";

/// Check an expression against a schema: parse it, then give every node its type. A refusal names the line and
/// column of the node at fault.
pub fn check(text: &str, schema: &Schema, limits: &Limits) -> Result<Checked, CheckError> {
    let node = parse(text, limits).map_err(|error| CheckError {
        at: error.at,
        message: error.message,
    })?;
    let mut checker = Checker {
        schema,
        scope: Vec::new(),
        tables: BTreeSet::new(),
        known: crate::Known::default(),
    };
    let tree = checker.check(&node).map_err(|refusal| CheckError {
        at: position(text, refusal.span.start),
        message: refusal.message,
    })?;
    let mut facts = BTreeSet::new();
    reads(&tree, &mut Vec::new(), &mut facts);
    Ok(Checked {
        text: text.to_string(),
        tree,
        node,
        facts,
        tables: checker.tables,
        known: checker.known,
    })
}

/// A variable in scope: its name, the fields of each record, and the path of the list it walks.
struct Bound {
    name: String,
    fields: BTreeMap<String, Type>,
    source: Option<String>,
}

struct Checker<'a> {
    schema: &'a Schema,
    scope: Vec<Bound>,
    tables: BTreeSet<String>,
    known: crate::Known,
}

fn typed(op: TOp, ty: Type, node: &Node) -> Typed {
    Typed {
        op,
        ty,
        span: node.span,
    }
}

/// A number written in the expression, or its negative.
fn written(node: &Node) -> bool {
    match &node.kind {
        Kind::Number { .. } => true,
        Kind::Neg(inner) => matches!(inner.kind, Kind::Number { .. }),
        _ => false,
    }
}

fn names(items: impl Iterator<Item = impl AsRef<str>>) -> String {
    items
        .map(|item| item.as_ref().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

impl Checker<'_> {
    fn variable(&self, name: &str) -> Option<&Bound> {
        self.scope.iter().rev().find(|bound| bound.name == name)
    }

    fn check(&mut self, node: &Node) -> Result<Typed, Fault> {
        match &node.kind {
            Kind::Number { units, scale } => match Decimal::written(*units, *scale) {
                Ok(value) => Ok(typed(TOp::Lit(Value::Number(value)), Type::Number, node)),
                Err(error) => fault(node, format!("{node} is {error}")),
            },
            Kind::Text(text) => Ok(typed(TOp::Lit(Value::Text(text.clone())), Type::Text, node)),
            Kind::Bool(value) => Ok(typed(TOp::Lit(Value::Bool(*value)), Type::Bool, node)),
            Kind::List(items) => self.list(node, items),
            Kind::Name(name) => self.name(node, name),
            Kind::Member { of, name } => self.member(node, of, name),
            Kind::Call { name, args } => self.call(node, name, args),
            Kind::MethodCall { of, name, args } => self.over(node, of, name, args),
            Kind::Not(inner) => {
                let inner = self.check(inner)?;
                if inner.ty != Type::Bool {
                    return fault(
                        node,
                        format!("`!` takes true or false, not {}", inner.ty.said()),
                    );
                }
                Ok(typed(TOp::Not(Box::new(inner)), Type::Bool, node))
            }
            Kind::Neg(inner) => {
                let inner = self.check(inner)?;
                if !inner.ty.is_amount() {
                    return fault(
                        node,
                        format!("`-` takes a number or money, not {}", inner.ty.said()),
                    );
                }
                let ty = inner.ty.clone();
                Ok(typed(TOp::Neg(Box::new(inner)), ty, node))
            }
            Kind::Binary { op, left, right } => self.binary(node, *op, left, right),
            Kind::Choice {
                cond,
                then,
                otherwise,
            } => {
                let cond = self.check(cond)?;
                if cond.ty != Type::Bool {
                    return fault(
                        node,
                        format!(
                            "a choice needs true or false before `?`, not {}",
                            cond.ty.said()
                        ),
                    );
                }
                let (a, b) = self.pair(then, otherwise)?;
                if a.ty != b.ty {
                    return fault(
                        node,
                        format!(
                            "the two sides of a choice must be one type, not {} and {}",
                            a.ty.said(),
                            b.ty.said()
                        ),
                    );
                }
                let ty = a.ty.clone();
                Ok(typed(
                    TOp::Choice(Box::new(cond), Box::new(a), Box::new(b)),
                    ty,
                    node,
                ))
            }
        }
    }

    /// A number written in the expression, beside money: it takes the currency and its places, and must fit them.
    fn adopt(&mut self, node: &Node, value: Typed, currency: &Currency) -> Result<Typed, Fault> {
        let (number, negative) = match &node.kind {
            Kind::Neg(inner) => (inner.as_ref(), true),
            _ => (node, false),
        };
        let Kind::Number { units, scale } = number.kind else {
            return Ok(value);
        };
        if scale > currency.places {
            return fault(
                number,
                format!(
                    "{} has {} places; {number} has {scale}",
                    currency.code, currency.places
                ),
            );
        }
        let amount = Decimal::written(units, scale)
            .and_then(|d| d.at_scale(currency.places))
            .or_else(|error| fault(number, format!("{number} is {error}")))?;
        self.known.money.insert(
            (number.span.start, number.span.end),
            format!("{} {amount}", currency.code),
        );
        let ty = Type::Money(currency.clone());
        let literal = typed(
            TOp::Lit(Value::Money {
                amount,
                currency: currency.code.clone(),
            }),
            ty.clone(),
            number,
        );
        Ok(if negative {
            typed(TOp::Neg(Box::new(literal)), ty, node)
        } else {
            literal
        })
    }

    /// Two operands that must meet: a number written beside money takes its currency.
    fn pair(&mut self, left: &Node, right: &Node) -> Result<(Typed, Typed), Fault> {
        let (a, b) = (self.check(left)?, self.check(right)?);
        match (&a.ty, &b.ty) {
            (Type::Money(currency), Type::Number) if written(right) => {
                let currency = currency.clone();
                let b = self.adopt(right, b, &currency)?;
                Ok((a, b))
            }
            (Type::Number, Type::Money(currency)) if written(left) => {
                let currency = currency.clone();
                let a = self.adopt(left, a, &currency)?;
                Ok((a, b))
            }
            _ => Ok((a, b)),
        }
    }

    fn list(&mut self, node: &Node, items: &[Node]) -> Result<Typed, Fault> {
        if items.is_empty() {
            return fault(
                node,
                "an empty list has no type here; it may stand only to the right of `in`",
            );
        }
        let mut checked = items
            .iter()
            .map(|item| self.check(item))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(currency) = checked.iter().find_map(|item| match &item.ty {
            Type::Money(currency) => Some(currency.clone()),
            _ => None,
        }) {
            for (item, value) in items.iter().zip(checked.iter_mut()) {
                if value.ty == Type::Number && written(item) {
                    *value = self.adopt(item, value.clone(), &currency)?;
                }
            }
        }
        let first = checked[0].ty.clone();
        if let Some((item, value)) = items
            .iter()
            .zip(&checked)
            .find(|(_, value)| value.ty != first)
        {
            return fault(
                item,
                format!(
                    "a list holds one type: {}, then {}",
                    first.said(),
                    value.ty.said()
                ),
            );
        }
        if !first.is_plain() {
            return fault(
                node,
                format!(
                    "a list holds numbers, money, text, dates or true or false, not {}",
                    first.said()
                ),
            );
        }
        Ok(typed(TOp::List(checked), Type::List(Box::new(first)), node))
    }

    fn name(&mut self, node: &Node, name: &str) -> Result<Typed, Fault> {
        if let Some(bound) = self.variable(name) {
            let ty = Type::Record(bound.fields.clone());
            return Ok(typed(TOp::Var(name.to_string()), ty, node));
        }
        if let Some(ty) = self.schema.facts.get(name) {
            return Ok(typed(TOp::Fact(name.to_string()), ty.clone(), node));
        }
        if self.schema.tables.contains_key(name) {
            return fault(
                node,
                format!("`{name}` is a rate table; read it with lookup({name}, ...)"),
            );
        }
        let facts = if self.schema.facts.is_empty() {
            String::from("there are no facts")
        } else {
            format!("the facts are {}", names(self.schema.facts.keys()))
        };
        fault(node, format!("`{name}` is not a fact here; {facts}"))
    }

    fn member(&mut self, node: &Node, of: &Node, name: &str) -> Result<Typed, Fault> {
        let record = self.check(of)?;
        let Type::Record(fields) = &record.ty else {
            return fault(
                node,
                format!(
                    "`.{name}` reads a field of a record, not of {}",
                    record.ty.said()
                ),
            );
        };
        let Some(ty) = fields.get(name) else {
            let whose = match &of.kind {
                Kind::Name(variable) => format!("`{variable}`"),
                _ => String::from("this record"),
            };
            return fault(
                node,
                format!(
                    "`{name}` is not a field of {whose}; its fields are {}",
                    names(fields.keys())
                ),
            );
        };
        let ty = ty.clone();
        Ok(typed(
            TOp::Field(Box::new(record), name.to_string()),
            ty,
            node,
        ))
    }

    fn binary(&mut self, node: &Node, op: Op, left: &Node, right: &Node) -> Result<Typed, Fault> {
        if op == Op::In {
            return self.membership(node, left, right);
        }
        let symbol = op.symbol();
        let (a, b) = match op {
            Op::Mul | Op::Div | Op::And | Op::Or => (self.check(left)?, self.check(right)?),
            _ => self.pair(left, right)?,
        };
        let (sa, sb) = (a.ty.said(), b.ty.said());
        let ty = match op {
            Op::And | Op::Or => {
                if a.ty != Type::Bool || b.ty != Type::Bool {
                    return fault(
                        node,
                        format!("`{symbol}` joins true or false, not {sa} and {sb}"),
                    );
                }
                Type::Bool
            }
            Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                if a.ty != b.ty {
                    return fault(node, format!("`{symbol}` compares {sa} with {sb}"));
                }
                let ordered = !matches!(op, Op::Eq | Op::Ne);
                if !a.ty.is_plain() {
                    return fault(node, format!("`{symbol}` does not compare {sa}"));
                }
                if ordered && !a.ty.is_ordered() {
                    return fault(node, format!("`{symbol}` does not put {sa} in order"));
                }
                if a.ty == Type::Date {
                    self.known.days.insert((node.span.start, node.span.end));
                }
                Type::Bool
            }
            Op::Add | Op::Sub => {
                let verb = if op == Op::Add { "adds" } else { "takes" };
                match (&a.ty, &b.ty) {
                    (Type::Number, Type::Number) => Type::Number,
                    (Type::Money(x), Type::Money(y)) if x == y => a.ty.clone(),
                    (Type::Money(_), Type::Money(_)) => {
                        return fault(node, format!("`{symbol}` {verb} {sa} and {sb}"));
                    }
                    (Type::Money(_), Type::Number) | (Type::Number, Type::Money(_)) => {
                        return fault(
                            node,
                            format!(
                                "`{symbol}` {verb} {sa} and {sb}; a number beside money must be written in the expression"
                            ),
                        );
                    }
                    _ => {
                        let other = if a.ty.is_amount() { sb } else { sa };
                        return fault(
                            node,
                            format!("`{symbol}` {verb} numbers or money, not {other}"),
                        );
                    }
                }
            }
            Op::Mul => match (&a.ty, &b.ty) {
                (Type::Number, Type::Number) => Type::Number,
                (Type::Money(_), Type::Number) => a.ty.clone(),
                (Type::Number, Type::Money(_)) => b.ty.clone(),
                (Type::Money(_), Type::Money(_)) => {
                    return fault(node, format!("`*` cannot multiply {sa} by {sb}"));
                }
                _ => {
                    let other = if a.ty.is_amount() { sb } else { sa };
                    return fault(
                        node,
                        format!("`*` multiplies numbers or money, not {other}"),
                    );
                }
            },
            Op::Div => match (&a.ty, &b.ty) {
                (Type::Number, Type::Number) => Type::Number,
                (Type::Money(_), Type::Number) => a.ty.clone(),
                (Type::Money(x), Type::Money(y)) if x == y => Type::Number,
                (Type::Money(_), Type::Money(_)) | (Type::Number, Type::Money(_)) => {
                    return fault(node, format!("`/` cannot divide {sa} by {sb}"));
                }
                _ => {
                    let other = if a.ty.is_amount() { sb } else { sa };
                    return fault(node, format!("`/` divides numbers or money, not {other}"));
                }
            },
            Op::In => unreachable!("taken above"),
        };
        Ok(typed(TOp::Binary(op, Box::new(a), Box::new(b)), ty, node))
    }

    fn membership(&mut self, node: &Node, left: &Node, right: &Node) -> Result<Typed, Fault> {
        let mut a = self.check(left)?;
        if !a.ty.is_plain() {
            return fault(
                node,
                format!(
                    "`in` looks for a number, money, text, a date or true or false, not {}",
                    a.ty.said()
                ),
            );
        }
        let b = match &right.kind {
            Kind::List(items) if items.is_empty() => typed(
                TOp::List(Vec::new()),
                Type::List(Box::new(a.ty.clone())),
                right,
            ),
            Kind::List(items) => {
                let mut checked = items
                    .iter()
                    .map(|item| self.check(item))
                    .collect::<Result<Vec<_>, _>>()?;
                let currency = match &a.ty {
                    Type::Money(currency) => Some(currency.clone()),
                    _ => checked.iter().find_map(|item| match &item.ty {
                        Type::Money(currency) => Some(currency.clone()),
                        _ => None,
                    }),
                };
                if let Some(currency) = currency {
                    if a.ty == Type::Number && written(left) {
                        a = self.adopt(left, a, &currency)?;
                    }
                    for (item, value) in items.iter().zip(checked.iter_mut()) {
                        if value.ty == Type::Number && written(item) {
                            *value = self.adopt(item, value.clone(), &currency)?;
                        }
                    }
                }
                if let Some(other) = checked.iter().find(|value| value.ty != a.ty) {
                    return fault(
                        node,
                        format!(
                            "`in` looks for {} in a list of {}",
                            a.ty.said(),
                            other.ty.said()
                        ),
                    );
                }
                typed(
                    TOp::List(checked),
                    Type::List(Box::new(a.ty.clone())),
                    right,
                )
            }
            _ => {
                let b = self.check(right)?;
                let Type::List(item) = &b.ty else {
                    return fault(
                        node,
                        format!("`in` needs a list on its right, not {}", b.ty.said()),
                    );
                };
                if let (Type::Number, Type::Money(currency)) = (&a.ty, item.as_ref())
                    && written(left)
                {
                    let currency = currency.clone();
                    a = self.adopt(left, a, &currency)?;
                }
                if **item != a.ty {
                    return fault(
                        node,
                        format!(
                            "`in` looks for {} in a list of {}",
                            a.ty.said(),
                            item.said()
                        ),
                    );
                }
                b
            }
        };
        Ok(typed(
            TOp::Binary(Op::In, Box::new(a), Box::new(b)),
            Type::Bool,
            node,
        ))
    }

    fn call(&mut self, node: &Node, name: &str, args: &[Node]) -> Result<Typed, Fault> {
        match (name, args) {
            ("date", [arg]) => {
                if let Kind::Text(text) = &arg.kind {
                    return match Date::parse(text) {
                        Ok(date) => Ok(typed(TOp::Lit(Value::Date(date)), Type::Date, node)),
                        Err(_) => fault(
                            node,
                            format!("\"{text}\" is not a date; write it as YYYY-MM-DD"),
                        ),
                    };
                }
                let arg = self.check(arg)?;
                if arg.ty != Type::Text {
                    return fault(node, format!("`date` reads text, not {}", arg.ty.said()));
                }
                Ok(typed(TOp::Date(Box::new(arg)), Type::Date, node))
            }
            ("date", _) => fault(node, "`date` takes one text, like date(\"2027-01-01\")"),
            ("years_between" | "days_between", [from, to]) => {
                let (from, to) = (self.check(from)?, self.check(to)?);
                if from.ty != Type::Date || to.ty != Type::Date {
                    return fault(
                        node,
                        format!(
                            "`{name}` takes two dates, not {} and {}",
                            from.ty.said(),
                            to.ty.said()
                        ),
                    );
                }
                let op = if name == "years_between" {
                    TOp::YearsBetween(Box::new(from), Box::new(to))
                } else {
                    TOp::DaysBetween(Box::new(from), Box::new(to))
                };
                Ok(typed(op, Type::Number, node))
            }
            ("years_between" | "days_between", _) => {
                fault(node, format!("`{name}` takes two dates, from and to"))
            }
            ("lookup", [table, keys @ ..]) if !keys.is_empty() => self.lookup(node, table, keys),
            ("lookup", _) => fault(
                node,
                "`lookup` takes a rate table and its keys, like lookup(leave_days, grade)",
            ),
            ("round", [value, places]) => {
                let value = self.check(value)?;
                if !value.ty.is_amount() {
                    return fault(
                        node,
                        format!("`round` takes a number or money, not {}", value.ty.said()),
                    );
                }
                let places = match places.kind {
                    Kind::Number { units, scale: 0 } if units <= u128::from(MAX_SCALE) => {
                        units as u8
                    }
                    _ => {
                        return fault(
                            places,
                            "the places of `round` are a whole number from 0 to 18, written in the expression",
                        );
                    }
                };
                let ty = value.ty.clone();
                Ok(typed(TOp::Round(Box::new(value), places), ty, node))
            }
            ("round", _) => fault(
                node,
                "`round` takes a value and its places, like round(x, 2)",
            ),
            ("min" | "max", [a, b]) => {
                let (a, b) = self.pair(a, b)?;
                if a.ty != b.ty {
                    return fault(
                        node,
                        format!(
                            "`{name}` takes two of one type, not {} and {}",
                            a.ty.said(),
                            b.ty.said()
                        ),
                    );
                }
                if !a.ty.is_ordered() {
                    return fault(
                        node,
                        format!(
                            "`{name}` takes numbers, money or dates, not {}",
                            a.ty.said()
                        ),
                    );
                }
                let ty = a.ty.clone();
                let op = if name == "min" {
                    TOp::Min(Box::new(a), Box::new(b))
                } else {
                    TOp::Max(Box::new(a), Box::new(b))
                };
                Ok(typed(op, ty, node))
            }
            ("min" | "max", _) => fault(node, format!("`{name}` takes two values")),
            _ => fault(
                node,
                format!("`{name}` is not a function; the functions are {FUNCTIONS}"),
            ),
        }
    }

    fn lookup(&mut self, node: &Node, table: &Node, keys: &[Node]) -> Result<Typed, Fault> {
        let tables = names(self.schema.tables.keys());
        let Kind::Name(name) = &table.kind else {
            return fault(
                table,
                format!("`lookup` reads a rate table by its name; the tables are {tables}"),
            );
        };
        let Some(definition) = self.schema.tables.get(name) else {
            return fault(
                table,
                format!("`{name}` is not a rate table; the tables are {tables}"),
            );
        };
        if keys.len() != definition.keys.len() {
            return fault(
                node,
                format!(
                    "`{name}` has {} key(s): {}",
                    definition.keys.len(),
                    names(definition.keys.iter().map(|(key, _)| key))
                ),
            );
        }
        let mut checked = Vec::new();
        for (key, (key_name, key_type)) in keys.iter().zip(definition.keys.clone()) {
            let mut value = self.check(key)?;
            if let (Type::Number, Type::Money(currency)) = (&value.ty, &key_type)
                && written(key)
            {
                value = self.adopt(key, value, currency)?;
            }
            if value.ty != key_type {
                return fault(
                    key,
                    format!(
                        "the key `{key_name}` of `{name}` is {}, not {}",
                        key_type.said(),
                        value.ty.said()
                    ),
                );
            }
            checked.push(value);
        }
        self.tables.insert(name.clone());
        Ok(typed(
            TOp::Lookup(name.clone(), checked),
            Type::Record(definition.values.clone()),
            node,
        ))
    }

    fn over(&mut self, node: &Node, of: &Node, name: &str, args: &[Node]) -> Result<Typed, Fault> {
        let fold = match name {
            "sum" => Fold::Sum,
            "count" => Fold::Count,
            "min" => Fold::Min,
            "max" => Fold::Max,
            "all" => Fold::All,
            "any" => Fold::Any,
            _ => {
                return fault(
                    node,
                    format!(
                        "`{name}` is not a function over a list of records; they are sum, count, min, max, all, any"
                    ),
                );
            }
        };
        let list = self.check(of)?;
        let Type::Records(fields) = &list.ty else {
            return fault(
                node,
                format!(
                    "`.{name}` works over a list of records, not {}",
                    list.ty.said()
                ),
            );
        };
        let fields = fields.clone();
        if fold == Fold::Count && args.is_empty() {
            return Ok(typed(
                TOp::Over {
                    list: Box::new(list),
                    fold,
                    variable: String::new(),
                    body: None,
                },
                Type::Number,
                node,
            ));
        }
        let [variable, body] = args else {
            return fault(
                node,
                format!(
                    "`{name}` takes a variable and what to read of each record, like lines.{name}(l, ...)"
                ),
            );
        };
        let Kind::Name(variable) = &variable.kind else {
            return fault(
                variable,
                format!(
                    "the first argument of `{name}` names the variable, like lines.{name}(l, ...)"
                ),
            );
        };
        if self.schema.facts.contains_key(variable) {
            return fault(
                node,
                format!("`{variable}` is a fact; name the variable something else, like `l`"),
            );
        }
        self.scope.push(Bound {
            name: variable.clone(),
            fields,
            source: path(&list, &self.scope),
        });
        let body_typed = self.check(body);
        self.scope.pop();
        let body_typed = body_typed?;
        let ty = match fold {
            Fold::Sum if body_typed.ty.is_amount() => body_typed.ty.clone(),
            Fold::Min | Fold::Max if body_typed.ty.is_ordered() => body_typed.ty.clone(),
            Fold::Count if body_typed.ty == Type::Bool => Type::Number,
            Fold::All | Fold::Any if body_typed.ty == Type::Bool => Type::Bool,
            Fold::Sum => {
                return fault(
                    body,
                    format!("`sum` adds numbers or money, not {}", body_typed.ty.said()),
                );
            }
            Fold::Min | Fold::Max => {
                return fault(
                    body,
                    format!(
                        "`{name}` takes numbers, money or dates, not {}",
                        body_typed.ty.said()
                    ),
                );
            }
            Fold::Count | Fold::All | Fold::Any => {
                return fault(
                    body,
                    format!("`{name}` needs true or false, not {}", body_typed.ty.said()),
                );
            }
        };
        Ok(typed(
            TOp::Over {
                list: Box::new(list),
                fold,
                variable: variable.clone(),
                body: Some(Box::new(body_typed)),
            },
            ty,
            node,
        ))
    }
}

// ---------------------------------------------------------------- what a tree reads

/// The path of a fact a node reads, if it is one: `amount`, `actor.kind`, `lines.amount` for `l.amount`.
fn path(node: &Typed, scope: &[Bound]) -> Option<String> {
    match &node.op {
        TOp::Fact(name) => Some(name.clone()),
        TOp::Var(name) => scope
            .iter()
            .rev()
            .find(|bound| &bound.name == name)
            .and_then(|bound| bound.source.clone()),
        TOp::Field(of, field) => path(of, scope).map(|of| format!("{of}.{field}")),
        _ => None,
    }
}

/// The facts a tree reads, each by its longest path.
fn reads(node: &Typed, scope: &mut Vec<Bound>, facts: &mut BTreeSet<String>) {
    match &node.op {
        TOp::Lit(_) => {}
        TOp::Fact(_) | TOp::Var(_) => {
            if let Some(path) = path(node, scope) {
                facts.insert(path);
            }
        }
        TOp::Field(of, _) => match path(node, scope) {
            Some(path) => {
                facts.insert(path);
            }
            None => reads(of, scope, facts),
        },
        TOp::List(items) | TOp::Lookup(_, items) => {
            for item in items {
                reads(item, scope, facts);
            }
        }
        TOp::Not(inner) | TOp::Neg(inner) | TOp::Date(inner) | TOp::Round(inner, _) => {
            reads(inner, scope, facts);
        }
        TOp::Binary(_, a, b)
        | TOp::YearsBetween(a, b)
        | TOp::DaysBetween(a, b)
        | TOp::Min(a, b)
        | TOp::Max(a, b) => {
            reads(a, scope, facts);
            reads(b, scope, facts);
        }
        TOp::Choice(a, b, c) => {
            reads(a, scope, facts);
            reads(b, scope, facts);
            reads(c, scope, facts);
        }
        TOp::Over {
            list,
            variable,
            body,
            ..
        } => {
            reads(list, scope, facts);
            if let Some(body) = body {
                let source = path(list, scope);
                scope.push(Bound {
                    name: variable.clone(),
                    fields: BTreeMap::new(),
                    source,
                });
                reads(body, scope, facts);
                scope.pop();
            }
        }
    }
}

/// The opposite of each comparison of a condition joined by `&&`, in words; nothing for any other condition.
fn opposite(node: &Node, known: &crate::Known, parts: &mut Vec<String>) -> Option<()> {
    let Kind::Binary { op, left, right } = &node.kind else {
        return None;
    };
    let days = known.days.contains(&(node.span.start, node.span.end));
    let would = match op {
        Op::And => {
            opposite(left, known, parts)?;
            return opposite(right, known, parts);
        }
        Op::Gt if days => "on or before ",
        Op::Ge if days => "before ",
        Op::Lt if days => "on or after ",
        Op::Le if days => "after ",
        Op::Gt => "at most ",
        Op::Ge => "under ",
        Op::Lt => "at least ",
        Op::Le => "over ",
        Op::Eq => "other than ",
        Op::Ne => "",
        _ => return None,
    };
    parts.push(format!(
        "{} would have to be {would}{}",
        crate::say(left, None, known),
        crate::say(right, None, known)
    ));
    Some(())
}
