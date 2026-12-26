//! Rules of the expression kind (milestone M5, task 6; design section 6.4, 6.5 and "Task 6 in detail").
//!
//! A rule's condition is checked when it is saved against the facts of what it applies to, and judged on the facts of
//! each command it applies to. The gate gives what it knows of a command as plain data; this module makes the facts,
//! checks and evaluates with `ledger-expr`, and answers in JSON, so the gate never touches the evaluator itself.

use ledger_api::{InputKind, InputSpec};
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

/// A command a rule may apply to, as the gate knows it: its name, its group, and for a module's command its inputs,
/// which are facts of its rules too (M8, task 5a: a module's rules read its inputs without the core naming the
/// module). A core command's are none: its facts are the core's.
#[derive(Debug, Clone)]
pub struct RuleCommand {
    pub name: String,
    pub group: String,
    pub inputs: Vec<InputSpec>,
}

impl RuleCommand {
    /// A core command: its facts are the core's alone.
    pub fn core(name: &str, group: &str) -> Self {
        Self {
            name: name.to_string(),
            group: group.to_string(),
            inputs: Vec::new(),
        }
    }
}

/// The type of an input as a fact: numbers for decimals and whole numbers, text for codes, words and times, true or
/// false for a flag, a list of texts, records of their fields. Named texts are no fact.
fn input_type(spec: &InputSpec) -> Option<Type> {
    Some(match spec.kind {
        InputKind::Decimal | InputKind::Integer => Type::Number,
        InputKind::Text
        | InputKind::Code
        | InputKind::Choice
        | InputKind::Time
        | InputKind::Date => Type::Text,
        InputKind::Flag => Type::Bool,
        InputKind::Codes | InputKind::Texts => Type::List(Box::new(Type::Text)),
        InputKind::Records => Type::Records(
            spec.fields
                .iter()
                .filter_map(|field| match field.kind {
                    InputKind::Records => None,
                    _ => input_type(field).map(|ty| (field.name.clone(), ty)),
                })
                .collect(),
        ),
        InputKind::Pairs => return None,
    })
}

/// An input's value as a fact of its type; one not given is zero, empty or false, so a rule reads an optional input
/// without a case of its own.
fn input_value(spec: &InputSpec, value: &Value) -> Option<X> {
    Some(match spec.kind {
        InputKind::Decimal | InputKind::Integer => X::Number(decimal(value)),
        InputKind::Text
        | InputKind::Code
        | InputKind::Choice
        | InputKind::Time
        | InputKind::Date => text(value),
        InputKind::Flag => X::Bool(value.as_bool().unwrap_or(false)),
        InputKind::Codes | InputKind::Texts => {
            X::List(value.as_array().into_iter().flatten().map(text).collect())
        }
        InputKind::Records => X::Records(
            value
                .as_array()
                .into_iter()
                .flatten()
                .map(|record| {
                    spec.fields
                        .iter()
                        .filter(|field| field.kind != InputKind::Records)
                        .filter_map(|field| {
                            input_value(field, &record[&field.name])
                                .map(|v| (field.name.clone(), v))
                        })
                        .collect()
                })
                .collect(),
        ),
        InputKind::Pairs => return None,
    })
}

/// The names the core gives facts of its own, of any command: a module's fact takes none of them.
pub const CORE_FACTS: [&str; 9] = [
    "command", "date", "today", "unit", "actor", "quantity", "lines", "amount", "changed",
];

/// The facts one command gives, with their types. `amount` only when the rule names its currency.
fn facts_of(command: &RuleCommand, currency: Option<&str>) -> BTreeMap<String, Type> {
    let (group, command_name) = (command.group.as_str(), command.name.as_str());
    let mut facts = fields(&[
        ("command", Type::Text),
        ("date", Type::Date),
        // the business's day, beside the command's own (M8, task 5c: a back-dated sale is `date < today`)
        ("today", Type::Date),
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
    if CHANGES.contains(&command_name) {
        facts.insert(
            "changed".into(),
            Type::Records(fields(&[
                ("name", Type::Text),
                ("class", Type::Text),
                ("new", Type::Text),
            ])),
        );
    }
    // a module's command: its own inputs, under their names; a name the core gives a fact keeps the core's meaning
    for spec in &command.inputs {
        if let Some(ty) = input_type(spec) {
            facts.entry(spec.name.clone()).or_insert(ty);
        }
    }
    facts
}

/// The facts every command a rule applies to gives: `command:<name>`, `group:<name>` or `*`. `commands` are the
/// gate's commands, each with its group and, for a module's, its inputs.
pub fn schema(
    applies_to: &str,
    currency: Option<&str>,
    commands: &[RuleCommand],
) -> Result<Schema, String> {
    let reached: Vec<&RuleCommand> = commands
        .iter()
        .filter(|command| match applies_to {
            "*" => true,
            other => {
                other.strip_prefix("command:") == Some(command.name.as_str())
                    || other.strip_prefix("group:") == Some(command.group.as_str())
            }
        })
        .collect();
    let Some((first, rest)) = reached.split_first() else {
        return Err(format!("applies_to: {applies_to} reaches no command"));
    };
    let mut common = facts_of(first, currency);
    for other in rest {
        let theirs = facts_of(other, currency);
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
    commands: &[RuleCommand],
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
    commands: &[RuleCommand],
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
    commands: &[RuleCommand],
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
    /// The business's day of its `effective_at`, where it gives one: what offset it was written with changes nothing.
    pub day: Option<&'a str>,
    /// The code of the unit it landed in, or nothing.
    pub unit: &'a str,
    pub actor_kind: &'a str,
    pub roles: &'a [String],
    /// The class of each field a change may give, by name: core and the business's own.
    pub classes: &'a BTreeMap<String, String>,
}

impl Plan<'_> {
    /// The command's own day: the business's day of `effective_at`, or its today.
    pub fn date(&self) -> String {
        self.day.unwrap_or(self.today).to_string()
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
fn facts(plan: &Plan<'_>, currency: Option<&str>, inputs: &[InputSpec]) -> Facts {
    let mut facts = Facts::new();
    facts.insert("command".into(), X::Text(plan.command.to_string()));
    if let Ok(day) = Date::parse(&plan.date()) {
        facts.insert("date".into(), X::Date(day));
    }
    if let Ok(day) = Date::parse(plan.today) {
        facts.insert("today".into(), X::Date(day));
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
    for spec in inputs {
        if facts.contains_key(&spec.name) {
            continue;
        }
        if let Some(value) = input_value(spec, &plan.inputs[&spec.name]) {
            facts.insert(spec.name.clone(), value);
        }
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

fn effect_words(effect: &str) -> String {
    format!("so it {}", crate::rules::effect_words(effect))
}

/// Judge the expression rules that apply to a command (as `control.expression_rules` lists them) on its plan. Each
/// rule whose condition holds comes back with its effect, its words, the facts it read and what would satisfy it. A
/// rule that cannot be evaluated, or no longer checks, comes back as a refusal naming it and why: it never allows
/// (RUL-011).
pub fn judge(rules: &Value, plan: &Plan<'_>, commands: &[RuleCommand]) -> Vec<Value> {
    let mut judged = Vec::new();
    for rule in rules.as_array().into_iter().flatten() {
        let code = rule["code"].as_str().unwrap_or("rule");
        let currency = rule["currency"].as_str();
        let refusal = |why: String| {
            json!({
                "code": code, "layer": rule["layer"], "effect": "refuse", "applies_to": rule["applies_to"],
                "roles": rule["roles"], "message": format!("{code} cannot be evaluated, so it is refused: {why}"),
                "facts": {}, "satisfy": null, "unjudged": true,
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
        let inputs = commands
            .iter()
            .find(|command| command.name == plan.command)
            .map_or(&[][..], |command| command.inputs.as_slice());
        let facts = facts(plan, currency, inputs);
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

#[cfg(test)]
mod tests {
    //! A module command's inputs are facts of its rules (M8, task 5a; design `m8-shop-track.md`, section 21.2.4).

    use super::*;

    /// The sales pack's discount limit, as 21.2.4 writes it.
    const LIMIT: &str = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20) \
                         || order_discount * 100 > lines.sum(l, l.quantity * l.unit_price - l.discount) * 20";

    fn spec(name: &str, kind: InputKind, required: bool) -> InputSpec {
        InputSpec::new(name, kind, required, name)
    }

    /// A module's sale command, with its inputs, and a core command beside it.
    fn commands() -> Vec<RuleCommand> {
        vec![
            RuleCommand {
                name: "sale.record".into(),
                group: "sales".into(),
                inputs: vec![
                    spec("location", InputKind::Code, true),
                    spec("unit", InputKind::Code, false),
                    spec("lines", InputKind::Records, true).fields(vec![
                        spec("sku", InputKind::Code, true),
                        spec("quantity", InputKind::Decimal, true),
                        spec("unit_price", InputKind::Decimal, true),
                        spec("discount", InputKind::Decimal, false),
                        spec("note", InputKind::Text, false),
                    ]),
                    spec("order_discount", InputKind::Decimal, false),
                ],
            },
            RuleCommand::core("party.add", "master-data"),
        ]
    }

    fn rule(condition: &str, applies_to: &str) -> Value {
        json!([{"code": "r", "layer": "business", "effect": "approval", "applies_to": applies_to,
                "roles": ["staff"], "text": condition}])
    }

    /// The rules that hold on these inputs of `sale.record`, landed in SHOP-BUGIS, by their effect.
    fn judged(condition: &str, inputs: Value) -> Vec<String> {
        let classes = BTreeMap::new();
        let roles = vec!["staff".to_string()];
        let plan = Plan {
            command: "sale.record",
            group: "sales",
            inputs: &inputs,
            today: "2026-12-20",
            // as the gate gives it: this shop's clock is eight hours ahead, and so are the times written here
            day: inputs["effective_at"].as_str().and_then(|at| at.get(..10)),
            unit: "SHOP-BUGIS",
            actor_kind: "person",
            roles: &roles,
            classes: &classes,
        };
        judge(&rule(condition, "command:sale.record"), &plan, &commands())
            .into_iter()
            .map(|r| format!("{}: {}", r["effect"].as_str().unwrap_or("?"), r["message"]))
            .collect()
    }

    fn sale(discount: Option<&str>, order_discount: Option<&str>) -> Value {
        let mut line = json!({"sku": "SHOE-43", "quantity": "1", "unit_price": "100.00"});
        if let Some(discount) = discount {
            line["discount"] = json!(discount);
        }
        let mut inputs = json!({"location": "LOC-BUGIS", "lines": [line]});
        if let Some(order_discount) = order_discount {
            inputs["order_discount"] = json!(order_discount);
        }
        inputs
    }

    #[test]
    fn a_module_command_s_inputs_are_facts() {
        let checked = check_condition(LIMIT, "command:sale.record", None, &commands());
        assert!(checked.is_ok(), "{checked:?}");
        let held = judged(LIMIT, sale(Some("25.00"), None));
        assert!(
            held.len() == 1 && held[0].starts_with("approval"),
            "{held:?}"
        );
        assert_eq!(
            judged(LIMIT, sale(Some("20.00"), None)),
            Vec::<String>::new()
        );
        let held = judged(LIMIT, sale(None, Some("25.00")));
        assert!(
            held.len() == 1 && held[0].starts_with("approval"),
            "{held:?}"
        );
    }

    #[test]
    fn a_missing_optional_input_is_zero_or_empty() {
        // no discount on the line, no order discount: 0; no note: ""
        assert_eq!(judged(LIMIT, sale(None, None)), Vec::<String>::new());
        let held = judged(
            "order_discount == 0 && lines.all(l, l.discount == 0 && l.note == \"\")",
            sale(None, None),
        );
        assert!(
            held.len() == 1 && held[0].starts_with("approval"),
            "{held:?}"
        );
    }

    /// `today` is a fact of every rule, the business's day (M8, task 5c, 23.2.4): a back-dated command's `date` is
    /// before it; a command without `effective_at` is dated today.
    #[test]
    fn today_is_a_fact_beside_date() {
        let back_dated = "date < today";
        let checked = check_condition(back_dated, "command:sale.record", None, &commands());
        assert!(checked.is_ok(), "{checked:?}");
        let checked = check_condition(back_dated, "command:party.add", None, &commands());
        assert!(checked.is_ok(), "a core command's too: {checked:?}");
        let mut yesterday = sale(None, None);
        yesterday["effective_at"] = json!("2026-12-19T15:00:00+08:00");
        let held = judged(back_dated, yesterday);
        assert!(
            held.len() == 1 && held[0].starts_with("approval"),
            "{held:?}"
        );
        assert_eq!(judged(back_dated, sale(None, None)), Vec::<String>::new());
        let mut today = sale(None, None);
        today["effective_at"] = json!("2026-12-20T00:30:00+08:00");
        assert_eq!(judged(back_dated, today), Vec::<String>::new());
    }

    #[test]
    fn a_name_clash_keeps_the_core_s_fact() {
        // the input `unit` is the core's fact: the unit the command landed in, not the input's word
        let mut inputs = sale(None, None);
        inputs["unit"] = json!("ELSEWHERE");
        let held = judged("unit == \"SHOP-BUGIS\"", inputs);
        assert!(
            held.len() == 1 && held[0].starts_with("approval"),
            "{held:?}"
        );
    }

    #[test]
    fn a_core_command_s_facts_are_unchanged() {
        // the core's command has inputs of its own, but its rules see the core's facts only
        let refused = check_condition("name == \"x\"", "command:party.add", None, &commands());
        assert!(refused.is_err(), "{refused:?}");
        assert!(
            check_condition("unit == \"ROOT\"", "command:party.add", None, &commands()).is_ok()
        );
    }
}
