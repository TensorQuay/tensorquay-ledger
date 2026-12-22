//! Rules (milestone M4, task 4; `docs/design/m4-gate-tql.md`, section 5.3; decision 0007).
//!
//! The database judges: `control.judge` gives every live rule that applies to a command and whose condition holds
//! (M4 has the kind `threshold`; M5 adds `expression` there, and nothing here changes). This turns what it gives into
//! the gate's verdict, the strictest effect winning (refuse, then approval, then warn), and every rule into words.

use ledger_api::{ErrorBody, ErrorCode};
use serde_json::{Value, json};

/// What the rules say of a command.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// No rule applies, or none whose condition holds.
    Allow,
    /// Done, with these warnings.
    Warn(Vec<Value>),
    /// Held for approval by this rule (task 5 keeps the request), with the warnings that also apply.
    Hold { rule: Value, warnings: Vec<Value> },
    /// Refused by these rules, the first named in the error.
    Refuse(Vec<Value>),
}

/// The verdict of the rules `control.judge` gave.
pub fn verdict(judged: &Value) -> Verdict {
    let rules: Vec<&Value> = judged.as_array().into_iter().flatten().collect();
    let of = |effect: &str| -> Vec<Value> {
        rules
            .iter()
            .filter(|rule| rule["effect"] == json!(effect))
            .map(|rule| (*rule).clone())
            .collect()
    };
    let (mut refusing, holding, warning) = (of("refuse"), of("approval"), of("warn"));
    // the stricter layer first (RUL-009): module, country, trade, then the business's own
    refusing.sort_by_key(|rule| layer_rank(rule["layer"].as_str().unwrap_or("business")));
    let warnings: Vec<Value> = warning.iter().map(warning_of).collect();
    if !refusing.is_empty() {
        Verdict::Refuse(refusing)
    } else if let Some(rule) = holding.into_iter().next() {
        Verdict::Hold { rule, warnings }
    } else if !warnings.is_empty() {
        Verdict::Warn(warnings)
    } else {
        Verdict::Allow
    }
}

/// The order of the layers, the strictest first (M5, task 6).
fn layer_rank(layer: &str) -> u8 {
    match layer {
        "module" => 0,
        "country" => 1,
        "trade" => 2,
        "business" => 3,
        _ => 4,
    }
}

/// A rule as a refusal or a hold names it: its code, layer and words, the facts it read, what would satisfy it.
fn named(rule: &Value) -> Value {
    json!({
        "code": rule["code"], "layer": rule["layer"], "words": words(rule),
        "facts": rule.get("facts").cloned().unwrap_or_else(|| json!({
            "fact": rule["fact"], "value": rule["value"], "over": rule["over"],
        })),
        "satisfy": rule.get("satisfy").cloned().unwrap_or(Value::Null),
    })
}

/// The error of a refusal: every rule that refused, the stricter layer first, in its words; the first rule's code
/// and layer; and the facts of each (M4, task 4; M5, task 6: RUL-006, RUL-009).
pub fn refusal(rules: &[Value]) -> ErrorBody {
    let first = &rules[0];
    let message = rules.iter().map(words).collect::<Vec<_>>().join("; ");
    let error = ErrorBody::new(ErrorCode::Refused, message)
        .with_rule(
            first["code"].as_str().unwrap_or("rule"),
            first["layer"].as_str().unwrap_or("business"),
        )
        .with_fact("fact", first["fact"].clone())
        .with_fact("value", first["value"].clone())
        .with_fact("over", first["over"].clone());
    error.with_fact("rules", json!(rules.iter().map(named).collect::<Vec<_>>()))
}

/// The error of a command held for approval (task 4; task 5 keeps the request and answers with its number).
pub fn held(rule: &Value) -> ErrorBody {
    ErrorBody::new(ErrorCode::NeedsApproval, words(rule))
        .with_rule(
            rule["code"].as_str().unwrap_or("rule"),
            rule["layer"].as_str().unwrap_or("business"),
        )
        .with_fact("fact", rule["fact"].clone())
        .with_fact("value", rule["value"].clone())
        .with_fact("over", rule["over"].clone())
        .with_fact("rules", json!([named(rule)]))
}

/// Whether what a rule applies to (`*`, `command:<name>`, `group:<name>`) takes in this command of this group.
pub fn applies_to(applies: &str, command: &str, group: &str) -> bool {
    applies == "*"
        || applies.strip_prefix("command:") == Some(command)
        || applies.strip_prefix("group:") == Some(group)
}

fn warning_of(rule: &Value) -> Value {
    json!({"rule": rule["code"], "layer": rule["layer"], "message": words(rule)})
}

/// The code of the hold that a permission which only proposes makes (M4, task 6).
pub const PROPOSE_ONLY: &str = "propose-only";

/// The hold of a command its asker may only propose: held for a person who may run it, as long as the default wait.
pub fn propose_only(command: &str, asker: &str) -> Value {
    json!({
        "code": PROPOSE_ONLY, "layer": "access", "effect": "approval", "applies_to": format!("command:{command}"),
        "message": format!("{PROPOSE_ONLY}: {asker} may only propose {command}; a person who may run it decides"),
    })
}

/// A rule in words: "journal.limit: a journal command over SGD 500.00 by a manager needs approval".
pub fn words(rule: &Value) -> String {
    if let Some(message) = rule["message"].as_str() {
        return message.to_string();
    }
    let applies = match rule["applies_to"].as_str().unwrap_or("*") {
        "*" => "any command".to_string(),
        named => match named.strip_prefix("group:") {
            Some(group) => format!("a {group} command"),
            None => named.strip_prefix("command:").unwrap_or(named).to_string(),
        },
    };
    let over = rule["over"].as_str().unwrap_or("0");
    let bound = match (rule["fact"].as_str(), rule["currency"].as_str()) {
        (Some("amount_minor"), Some(currency)) => format!("{currency} {}", major(over)),
        _ => format!("a quantity of {over}"),
    };
    let roles: Vec<&str> = rule["roles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let by = if roles.is_empty() {
        String::new()
    } else {
        format!(" by a {}", roles.join(" or a "))
    };
    let effect = match rule["effect"].as_str() {
        Some("refuse") => "is refused",
        Some("approval") => "needs approval",
        _ => "is warned of",
    };
    format!(
        "{}: {applies} over {bound}{by} {effect}",
        rule["code"].as_str().unwrap_or("rule")
    )
}

/// Whole minor units as the major amount, two places: "50000" is "500.00". Text only: no arithmetic.
fn major(minor: &str) -> String {
    if minor.is_empty() || !minor.chars().all(|c| c.is_ascii_digit()) {
        return minor.to_string();
    }
    let padded = format!("{minor:0>3}");
    let (units, cents) = padded.split_at(padded.len() - 2);
    format!("{units}.{cents}")
}
