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
    /// Held for approval by these rules, every one of them (task 5 keeps the request), with the warnings that also apply.
    Hold {
        rules: Vec<Value>,
        warnings: Vec<Value>,
    },
    /// Refused by these rules, the first named in the error.
    Refuse(Vec<Value>),
}

/// Whether a rule of this effect holds a command. One of an effect this gate does not know holds it too (M8): a rule
/// newer than the program must never be read as no rule.
pub fn holds(effect: &str) -> bool {
    !matches!(effect, "refuse" | "warn" | "follow-up")
}

/// What a rule of this effect does to a command, in words.
pub fn effect_words(effect: &str) -> &'static str {
    match effect {
        "refuse" => "is refused",
        "warn" | "follow-up" => "is warned of",
        _ => "needs approval",
    }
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
    let (mut refusing, warning) = (of("refuse"), of("warn"));
    let holding: Vec<Value> = rules
        .iter()
        .filter(|rule| holds(rule["effect"].as_str().unwrap_or_default()))
        .map(|rule| (*rule).clone())
        .collect();
    // the stricter layer first (RUL-009): module, country, trade, then the business's own
    refusing.sort_by_key(|rule| layer_rank(rule["layer"].as_str().unwrap_or("business")));
    let warnings: Vec<Value> = warning.iter().map(warning_of).collect();
    if !refusing.is_empty() {
        Verdict::Refuse(refusing)
    } else if !holding.is_empty() {
        Verdict::Hold {
            rules: holding,
            warnings,
        }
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

/// The error of a command held for approval (task 4; task 5 keeps the request and answers with its number): every rule
/// that holds it in its words, the first one's code, layer and facts, and each by name.
pub fn held(rules: &[Value]) -> ErrorBody {
    let first = rules.first().cloned().unwrap_or(Value::Null);
    let said: Vec<String> = rules.iter().map(words).collect();
    ErrorBody::new(ErrorCode::NeedsApproval, said.join("; "))
        .with_rule(
            first["code"].as_str().unwrap_or("rule"),
            first["layer"].as_str().unwrap_or("business"),
        )
        .with_fact("fact", first["fact"].clone())
        .with_fact("value", first["value"].clone())
        .with_fact("over", first["over"].clone())
        .with_fact("rules", json!(rules.iter().map(named).collect::<Vec<_>>()))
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
        (Some("amount_minor"), Some(currency)) => format!("{currency} {}", major(over, currency)),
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
    let effect = effect_words(rule["effect"].as_str().unwrap_or_default());
    format!(
        "{}: {applies} over {bound}{by} {effect}",
        rule["code"].as_str().unwrap_or("rule")
    )
}

/// A bound in minor units, written with its currency's places (M8: it was two for every currency).
fn major(minor: &str, currency: &str) -> String {
    minor.parse::<i64>().map_or_else(
        |_| minor.to_string(),
        |units| crate::currencies::written(units, currency),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every rule that asks for approval holds the command, not the first only; and a rule whose effect this gate does
    /// not know holds it too: it is never passed over (M8).
    #[test]
    fn every_rule_that_holds_is_named_and_an_unknown_effect_holds() {
        let rule = |code: &str, effect: &str| json!({"code": code, "layer": "business", "effect": effect, "message": code});
        let judged = json!([
            rule("a", "approval"),
            rule("b", "warn"),
            rule("c", "approval")
        ]);
        let Verdict::Hold { rules, warnings } = verdict(&judged) else {
            panic!("held");
        };
        assert_eq!(rules.len(), 2);
        assert_eq!(warnings.len(), 1);
        let said = held(&rules);
        assert_eq!(said.message, "a; c");
        assert_eq!(said.rule.as_ref().unwrap().id, "a");
        assert_eq!(said.facts["rules"][1]["code"], "c");
        let newer = verdict(&json!([rule("d", "an-effect-of-a-later-version")]));
        assert!(matches!(newer, Verdict::Hold { .. }), "{newer:?}");
        // each known effect has its words, and the unknown is not called a warning
        for (effect, said) in [
            ("refuse", "is refused"),
            ("approval", "needs approval"),
            ("warn", "is warned of"),
            ("an-effect-of-a-later-version", "needs approval"),
        ] {
            assert_eq!(effect_words(effect), said);
        }
    }

    #[test]
    fn a_bound_has_its_currency_s_places() {
        let rule = |currency: &str| {
            words(
                &json!({"code": "r", "applies_to": "group:journal", "effect": "approval", "fact": "amount_minor",
                          "currency": currency, "over": "50000"}),
            )
        };
        assert!(rule("SGD").contains("over SGD 500.00"), "{}", rule("SGD"));
        assert!(rule("JPY").contains("over JPY 50000 "), "{}", rule("JPY"));
        assert!(rule("KWD").contains("over KWD 50.000 "), "{}", rule("KWD"));
    }
}
