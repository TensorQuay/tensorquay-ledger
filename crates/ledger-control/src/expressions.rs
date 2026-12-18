//! Rules of the expression kind (milestone M5, task 6; design section 6.4, 6.5 and "Task 6 in detail").
//!
//! A rule's condition is checked when it is saved against the facts of what it applies to, and judged on the facts of
//! each command it applies to. The gate gives what it knows of a command as plain data; this module makes the facts,
//! checks and evaluates with `ledger-expr`, and answers in JSON, so the gate never touches the evaluator itself.

use ledger_expr::{Checked, Date, Decimal, Facts, Limits, Rows, Schema, Type, Value as X, check};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The group whose commands have money or quantities, and lines: a command of it without lines (a hold voided, a
/// document moved) has none, and an amount of zero, as M4's thresholds count it.
const JOURNALS: &str = "journal";
/// The commands that change a record: their facts name what they change.
const CHANGES: [&str; 2] = ["party.update", "item.update"];

fn fields(pairs: &[(&str, Type)]) -> BTreeMap<String, Type> {
    pairs
        .iter()
        .map(|(name, ty)| ((*name).to_string(), ty.clone()))
        .collect()
}

/// The facts one command gives, with their types. `amount` only when the rule names its currency.
fn facts_of(command: &str, group: &str, currency: Option<&str>) -> BTreeMap<String, Type> {
    let mut facts = fields(&[
        ("command", Type::Text),
        ("date", Type::Date),
        ("unit", Type::Text),
        (
            "actor",
            Type::Record(fields(&[
                ("kind", Type::Text),
                ("roles", Type::List(Box::new(Type::Text))),
            ])),
        ),
    ]);
    if group == JOURNALS {
        facts.insert("quantity".into(), Type::Number);
        facts.insert(
            "lines".into(),
            Type::Records(fields(&[
                ("account", Type::Text),
                ("currency", Type::Text),
                ("amount", Type::Number),
                ("quantity", Type::Number),
                ("party", Type::Text),
                ("unit", Type::Text),
            ])),
        );
        if let Some(currency) = currency {
            facts.insert("amount".into(), Type::money(currency, 2));
        }
    }
    if CHANGES.contains(&command) {
        facts.insert(
            "changed".into(),
            Type::Records(fields(&[
                ("name", Type::Text),
                ("class", Type::Text),
                ("new", Type::Text),
            ])),
        );
    }
    facts
}

/// The facts every command a rule applies to gives: `command:<name>`, `group:<name>` or `*`. `commands` are the
/// gate's commands, each with its group.
pub fn schema(
    applies_to: &str,
    currency: Option<&str>,
    commands: &[(String, String)],
) -> Result<Schema, String> {
    let reached: Vec<(&str, &str)> = commands
        .iter()
        .filter(|(name, group)| match applies_to {
            "*" => true,
            other => {
                other.strip_prefix("command:") == Some(name.as_str())
                    || other.strip_prefix("group:") == Some(group.as_str())
            }
        })
        .map(|(name, group)| (name.as_str(), group.as_str()))
        .collect();
    let Some(((first, first_group), rest)) = reached.split_first() else {
        return Err(format!("applies_to: {applies_to} reaches no command"));
    };
    let mut common = facts_of(first, first_group, currency);
    for (other, group) in rest {
        let theirs = facts_of(other, group, currency);
        common.retain(|name, ty| theirs.get(name) == Some(ty));
    }
    Ok(common
        .into_iter()
        .fold(Schema::new(), |schema, (name, ty)| schema.fact(&name, ty)))
}

/// Whether a text is an expression of the language at all: its syntax, within the limits, and nothing of what it
/// means. For what must be read before the facts are known: a pack's manifest (M7, task 1). The error names its line
/// and column.
pub fn parses(text: &str) -> Result<(), String> {
    ledger_expr::parse(text, &Limits::default())
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The names an expression reads, as written, each once in the order first met: for what must be read before the facts
/// are known, such as the measures a pack's business measure reads (M8, task 8b-1). A name before a dot (`item` in
/// `item.season`) is a name; a function's is not. An expression that does not parse reads nothing here: its fault is
/// `parses`'s.
pub fn names(text: &str) -> Vec<String> {
    fn walk(node: &ledger_expr::Node, found: &mut Vec<String>) {
        use ledger_expr::Kind;
        match &node.kind {
            Kind::Name(name) => {
                if !found.contains(name) {
                    found.push(name.clone());
                }
            }
            Kind::Number { .. } | Kind::Text(_) | Kind::Bool(_) => {}
            Kind::List(items) | Kind::Call { args: items, .. } => {
                items.iter().for_each(|item| walk(item, found))
            }
            Kind::Member { of, .. } => walk(of, found),
            Kind::MethodCall { of, args, .. } => {
                walk(of, found);
                args.iter().for_each(|arg| walk(arg, found));
            }
            Kind::Not(inner) | Kind::Neg(inner) => walk(inner, found),
            Kind::Binary { left, right, .. } => {
                walk(left, found);
                walk(right, found);
            }
            Kind::Choice {
                cond,
                then,
                otherwise,
            } => {
                walk(cond, found);
                walk(then, found);
                walk(otherwise, found);
            }
        }
    }
    let mut found = Vec::new();
    if let Ok(node) = ledger_expr::parse(text, &Limits::default()) {
        walk(&node, &mut found);
    }
    found
}

/// A condition checked for what it applies to: it must be true or false. The error names its line and column.
pub fn check_condition(
    text: &str,
    applies_to: &str,
    currency: Option<&str>,
    commands: &[(String, String)],
) -> Result<Checked, String> {
    let schema = schema(applies_to, currency, commands)?;
    let checked = check(text, &schema, &Limits::default()).map_err(|error| error.to_string())?;
    if checked.ty() != &Type::Bool {
        return Err(format!(
            "line 1, column 1: a condition is true or false, not {}",
            checked.ty().said()
        ));
    }
    Ok(checked)
}

/// `rule.check`: a condition's type, words and the facts it reads, or why it does not check.
pub fn described(
    text: &str,
    applies_to: &str,
    currency: Option<&str>,
    commands: &[(String, String)],
) -> Result<Value, String> {
    let checked = check_condition(text, applies_to, currency, commands)?;
    Ok(json!({
        "type": checked.ty().said(), "words": checked.words(), "facts": checked.facts_read(),
        "satisfy": checked.to_satisfy(),
    }))
}

/// A rule's condition in words, for `rule.list`, or its text when it no longer checks.
pub fn words_of(
    text: &str,
    applies_to: &str,
    currency: Option<&str>,
    commands: &[(String, String)],
) -> String {
    check_condition(text, applies_to, currency, commands)
        .map(|checked| checked.words())
        .unwrap_or_else(|_| text.to_string())
}

/// What the gate knows of a command, for its facts.
pub struct Plan<'a> {
    pub command: &'a str,
    /// Its group: a journal command's plan has lines.
    pub group: &'a str,
    /// Its inputs, defaults applied.
    pub inputs: &'a Value,
    /// The business's today, `YYYY-MM-DD`: the command's date when it gives no `effective_at`.
    pub today: &'a str,
    /// The code of the unit it landed in, or nothing.
    pub unit: &'a str,
    pub actor_kind: &'a str,
    pub roles: &'a [String],
    /// The class of each field a change may give, by name: core and the business's own.
    pub classes: &'a BTreeMap<String, String>,
}

impl Plan<'_> {
    /// The command's own day: the date of `effective_at` as written, or the business's today.
    pub fn date(&self) -> String {
        self.inputs["effective_at"]
            .as_str()
            .and_then(|at| at.get(..10))
            .filter(|day| Date::parse(day).is_ok())
            .unwrap_or(self.today)
            .to_string()
    }
}

fn text(value: &Value) -> X {
    X::Text(match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    })
}

/// A whole number of minor units at two places.
fn minor(value: &Value) -> Decimal {
    value
        .as_i64()
        .and_then(|units| Decimal::new(i128::from(units), 2).ok())
        .unwrap_or_else(|| Decimal::zero(2))
}

fn decimal(value: &Value) -> Decimal {
    value
        .as_str()
        .and_then(|written| Decimal::parse(written).ok())
        .or_else(|| {
            value
                .as_i64()
                .and_then(|n| Decimal::new(i128::from(n), 0).ok())
        })
        .unwrap_or_else(|| Decimal::zero(0))
}

/// The facts of a plan for a rule of this currency.
fn facts(plan: &Plan<'_>, currency: Option<&str>) -> Facts {
    let mut facts = Facts::new();
    facts.insert("command".into(), X::Text(plan.command.to_string()));
    if let Ok(day) = Date::parse(&plan.date()) {
        facts.insert("date".into(), X::Date(day));
    }
    facts.insert("unit".into(), X::Text(plan.unit.to_string()));
    facts.insert(
        "actor".into(),
        X::Record(BTreeMap::from([
            ("kind".to_string(), X::Text(plan.actor_kind.to_string())),
            (
                "roles".to_string(),
                X::List(
                    plan.roles
                        .iter()
                        .map(|role| X::Text(role.clone()))
                        .collect(),
                ),
            ),
        ])),
    );
    if plan.group == JOURNALS {
        let lines: Vec<&Value> = plan.inputs["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let mut quantity = Decimal::zero(0);
        let mut amount = Decimal::zero(2);
        let mut records = Vec::new();
        for line in &lines {
            let (q, m) = (decimal(&line["quantity"]), minor(&line["amount_minor"]));
            if !q.is_negative() && !q.is_zero() {
                quantity = quantity.plus(q).unwrap_or(quantity);
            }
            if let Some(currency) = currency
                && line["currency"].as_str().map(str::to_uppercase).as_deref() == Some(currency)
                && !m.is_negative()
            {
                amount = amount.plus(m).unwrap_or(amount);
            }
            records.push(BTreeMap::from([
                ("account".to_string(), text(&line["account"])),
                ("currency".to_string(), text(&line["currency"])),
                ("amount".to_string(), X::Number(m)),
                ("quantity".to_string(), X::Number(q)),
                ("party".to_string(), text(&line["party"])),
                ("unit".to_string(), text(&line["unit"])),
            ]));
        }
        facts.insert("quantity".into(), X::Number(quantity));
        facts.insert("lines".into(), X::Records(records));
        if let Some(currency) = currency {
            facts.insert(
                "amount".into(),
                X::Money {
                    amount,
                    currency: currency.to_string(),
                },
            );
        }
    }
    if CHANGES.contains(&plan.command) {
        let changed = plan
            .inputs
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(name, _)| !["code", "effective_at"].contains(&name.as_str()))
            .map(|(name, value)| {
                BTreeMap::from([
                    ("name".to_string(), X::Text(name.clone())),
                    (
                        "class".to_string(),
                        X::Text(
                            plan.classes
                                .get(name)
                                .cloned()
                                .unwrap_or_else(|| "public".to_string()),
                        ),
                    ),
                    ("new".to_string(), text(value)),
                ])
            })
            .collect();
        facts.insert("changed".into(), X::Records(changed));
    }
    facts
}

/// The value of a fact by its path, as printed: `amount`, `actor.kind`. Nothing for a list of records.
fn read(facts: &Facts, path: &str) -> Option<String> {
    let mut parts = path.split('.');
    let mut value = facts.get(parts.next()?)?;
    for part in parts {
        match value {
            X::Record(record) => value = record.get(part)?,
            _ => return None,
        }
    }
    match value {
        X::Records(_) => None,
        other => Some(other.to_string()),
    }
}

fn effect_words(effect: &str) -> &'static str {
    match effect {
        "refuse" => "so it is refused",
        "approval" => "so it needs approval",
        _ => "so it is warned of",
    }
}

/// Judge the expression rules that apply to a command (as `control.expression_rules` lists them) on its plan. Each
/// rule whose condition holds comes back with its effect, its words, the facts it read and what would satisfy it. A
/// rule that cannot be evaluated, or no longer checks, comes back as a refusal naming it and why: it never allows
/// (RUL-011).
pub fn judge(rules: &Value, plan: &Plan<'_>, commands: &[(String, String)]) -> Vec<Value> {
    let mut judged = Vec::new();
    for rule in rules.as_array().into_iter().flatten() {
        let code = rule["code"].as_str().unwrap_or("rule");
        let currency = rule["currency"].as_str();
        let refusal = |why: String| {
            json!({
                "code": code, "layer": rule["layer"], "effect": "refuse", "applies_to": rule["applies_to"],
                "roles": rule["roles"], "message": format!("{code} cannot be evaluated, so it is refused: {why}"),
                "facts": {}, "satisfy": null,
            })
        };
        let checked = match check_condition(
            rule["text"].as_str().unwrap_or_default(),
            rule["applies_to"].as_str().unwrap_or("*"),
            currency,
            commands,
        ) {
            Ok(checked) => checked,
            Err(why) => {
                judged.push(refusal(format!("its condition no longer checks: {why}")));
                continue;
            }
        };
        let facts = facts(plan, currency);
        match checked.evaluate(&facts, &Rows::new(), &Limits::default()) {
            Ok(X::Bool(true)) => {
                let read: BTreeMap<String, String> = checked
                    .facts_read()
                    .iter()
                    .filter_map(|path| read(&facts, path).map(|value| (path.clone(), value)))
                    .collect();
                let effect = rule["effect"].as_str().unwrap_or("warn");
                judged.push(json!({
                    "code": code, "layer": rule["layer"], "effect": effect, "applies_to": rule["applies_to"],
                    "roles": rule["roles"], "expires_after": rule["expires_after"],
                    "message": format!("{code}: {}, {}", checked.words(), effect_words(effect)),
                    "facts": read, "satisfy": checked.to_satisfy(),
                }));
            }
            Ok(_) => {}
            Err(error) => judged.push(refusal(error.message)),
        }
    }
    judged
}
