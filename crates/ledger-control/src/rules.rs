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
    let mut said = json!({
        "code": rule["code"], "layer": rule["layer"], "words": words(rule),
        "facts": rule.get("facts").cloned().unwrap_or_else(|| json!({
            "fact": rule["fact"], "value": rule["value"], "over": rule["over"],
        })),
        "satisfy": rule.get("satisfy").cloned().unwrap_or(Value::Null),
    });
    if let Some(sentence) = sentence(rule) {
        said["sentence"] = json!(sentence);
    }
    said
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
    let said: Vec<String> = rules.iter().map(why).collect();
    let mut message = said.join("; ");
    if rules.iter().any(|rule| sentence(rule).is_some()) {
        message = format!("waits, because of: {message}");
    }
    ErrorBody::new(ErrorCode::NeedsApproval, message)
        .with_rule(
            first["code"].as_str().unwrap_or("rule"),
            first["layer"].as_str().unwrap_or("business"),
        )
        .with_fact("fact", first["fact"].clone())
        .with_fact("value", first["value"].clone())
        .with_fact("over", first["over"].clone())
        .with_fact("rules", json!(rules.iter().map(named).collect::<Vec<_>>()))
}

/// The same error with what the command knew that these rules read (M8): each fact's amount, its class and its words. The gate
/// says to each reader what they may read (`known`, in its `classed`).
pub fn with_known(error: ErrorBody, rules: &[Value], known: &[Value]) -> ErrorBody {
    let read: Vec<&Value> = known
        .iter()
        .filter(|fact| {
            let name = fact["fact"].as_str().unwrap_or_default();
            rules.iter().any(|rule| rule["facts"].get(name).is_some())
        })
        .collect();
    if read.is_empty() {
        error
    } else {
        error.with_fact("known", json!(read))
    }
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

/// Whether all that holds a command is an approval that rules ask for: none of them of an effect this gate doesn't know, which
/// holds whoever asks.
pub fn asks_for_approval(rules: &[Value]) -> bool {
    rules.iter().all(|rule| rule["effect"] == "approval")
}

/// What a person is told whose own command these rules would hold where nobody else could approve it (M8): each rule in its words,
/// before the warnings there are.
pub fn nobody_else(rules: &[Value], warnings: &[Value]) -> Vec<Value> {
    let told = rules.iter().map(|rule| {
        json!({"rule": rule["code"], "layer": rule["layer"],
               "message": format!("{}. Nobody else may approve it here, so your own word counts", words(rule))})
    });
    told.chain(warnings.iter().cloned()).collect()
}

/// The code of the hold that a permission which only proposes makes (M4, task 6).
pub const PROPOSE_ONLY: &str = "propose-only";

/// The code of the hold of an agent's command that names another day than the business's today (M8).
pub const OTHER_DAY: &str = "agent-other-day";

/// The warning beside whatever is recorded for another day than today.
pub const RECORDED_FOR_ANOTHER_DAY: &str = "recorded-for-another-day";

/// The gate's own holds: an agent's own person decides them. No rule of a business or of a pack may take their codes.
pub const GATES_OWN: [&str; 2] = [PROPOSE_ONLY, OTHER_DAY];

/// Whether the person an agent acts for may decide what these hold: every one of them is the gate's own. Beside a rule
/// that asks for another person's approval, that rule stands.
pub fn own_person_decides<'a>(codes: impl IntoIterator<Item = &'a Value>) -> bool {
    let mut codes = codes.into_iter().peekable();
    codes.peek().is_some()
        && codes.all(|code| code.as_str().is_some_and(|code| GATES_OWN.contains(&code)))
}

/// The gate's own holds in words, for who decides; a business's rule has its own.
pub fn own_words(code: &str) -> Option<&'static str> {
    match code {
        PROPOSE_ONLY => {
            Some("an agent may only propose this: its person decides, or another who may run it")
        }
        OTHER_DAY => Some(
            "an agent's entry for another day than today waits for its person, or another who may run it",
        ),
        _ => None,
    }
}

/// Why the gate's own hold holds, as a person says it: to stand after "It waits, because of".
pub fn own_reason(code: &str) -> Option<&'static str> {
    match code {
        PROPOSE_ONLY => Some("an agent that may only propose this"),
        OTHER_DAY => Some("an agent's entry for another day than today"),
        _ => None,
    }
}

/// The inputs that say on which day a command is recorded. Any other date a command takes is of something else (the
/// first day of a rule, the end of a key); a test over the registry asks of each new one which it is.
pub const DAYS: [&str; 3] = ["effective_at", "as_of", "paid_on"];

/// The day a command names: the business's own day, whatever offset the time was written with.
#[derive(Debug, Clone, PartialEq)]
pub struct Dated {
    /// Which of `DAYS` named it.
    pub input: &'static str,
    /// `2026-07-09`.
    pub day: String,
    /// `9 July 2026`.
    pub words: String,
    /// How many days ago it is: below zero for a day to come.
    pub ago: i64,
}

impl Dated {
    /// "9 July 2026, 166 days ago".
    pub fn said(&self) -> String {
        let when = match self.ago {
            0 => "today".to_string(),
            1 => "yesterday".to_string(),
            -1 => "tomorrow".to_string(),
            ago if ago > 0 => format!("{ago} days ago"),
            ahead => format!("in {} days", -ahead),
        };
        format!("{}, {when}", self.words)
    }

    /// What the reply says of a command recorded for another day than today; nothing for today.
    pub fn warning(&self) -> Option<Value> {
        (self.ago != 0).then(|| {
            json!({"rule": RECORDED_FOR_ANOTHER_DAY, "layer": "gate", "day": self.day,
                   "message": format!("recorded for {}", self.said())})
        })
    }
}

/// What the reply and the page say of a request asked on an earlier day whose command takes no day of its own (M8).
pub fn asked_earlier(asked: &Dated) -> String {
    format!(
        "asked on {}; recorded on the day it is approved, as this command takes no other day",
        asked.said()
    )
}

/// The hold of an agent's command for another day (M8): an agent mistakes the date where a person looks at a calendar,
/// and what stands in a month already closed is found by nobody. Its own person decides, as of what it only proposes.
pub fn other_day(command: &str, agent: &str, dated: &Dated) -> Value {
    json!({
        "code": OTHER_DAY, "layer": "gate", "effect": "approval", "applies_to": format!("command:{command}"),
        "facts": {"day": dated.day, "days_ago": dated.ago},
        "satisfy": "leave the date out for an entry of today",
        "message": format!("{OTHER_DAY}: {agent} names another day than today, {}: a person decides", dated.said()),
    })
}

/// The hold of a command its asker may only propose: held for a person who may run it, as long as the default wait.
pub fn propose_only(command: &str, asker: &str) -> Value {
    json!({
        "code": PROPOSE_ONLY, "layer": "access", "effect": "approval", "applies_to": format!("command:{command}"),
        "message": format!("{PROPOSE_ONLY}: {asker} may only propose {command}; a person who may run it decides"),
    })
}

/// The most characters a rule's sentence has: a line or two on a phone.
pub const MOST_WORDS: usize = 160;

/// Whether a text may be a rule's sentence, or why not. An empty one is refused before, as any input's text is.
pub fn check_sentence(words: &str) -> Result<(), String> {
    // a line or paragraph separator, and the marks that turn the direction of writing, are no control characters by name
    let hidden = |c: char| matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    if words.chars().any(|c| c.is_control() || hidden(c)) {
        return Err("words: one sentence on one line".into());
    }
    let long = words.chars().count();
    if long > MOST_WORDS {
        return Err(format!(
            "words: at most {MOST_WORDS} characters, and this has {long}"
        ));
    }
    Ok(())
}

/// The sentence whoever set the rule gave it (M8): "a discount of more than 20 %".
pub fn sentence(rule: &Value) -> Option<&str> {
    rule["sentence"].as_str()
}

/// The sentence inside a message: in quotation marks, with none within it. Somebody wrote it, and an agent reads the message:
/// what stands between them is data.
fn quoted(sentence: &str) -> String {
    format!("\"{}\"", sentence.replace('"', "'"))
}

/// Why a command waits, by one rule: its sentence and its code, or what is worked out.
fn why(rule: &Value) -> String {
    match sentence(rule) {
        Some(sentence) => format!(
            "{} ({})",
            quoted(sentence),
            rule["code"].as_str().unwrap_or("rule")
        ),
        None => worked_out(rule),
    }
}

/// A rule in words: its sentence first, where it has one, in quotation marks: `"a discount of more than 20 %", so it needs
/// approval (sale-discount-limit)`.
pub fn words(rule: &Value) -> String {
    match sentence(rule) {
        Some(sentence) => format!(
            "{}, so it {} ({})",
            quoted(sentence),
            effect_words(rule["effect"].as_str().unwrap_or_default()),
            rule["code"].as_str().unwrap_or("rule")
        ),
        None => worked_out(rule),
    }
}

/// What a rule does, worked out from its condition or its bound: "journal.limit: a journal command over SGD 500.00 by a
/// manager needs approval".
pub fn worked_out(rule: &Value) -> String {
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

    #[test]
    fn a_day_in_words() {
        let dated = |ago: i64| Dated {
            input: "effective_at",
            day: "2026-07-09".into(),
            words: "9 July 2026".into(),
            ago,
        };
        assert_eq!(dated(166).said(), "9 July 2026, 166 days ago");
        assert_eq!(dated(1).said(), "9 July 2026, yesterday");
        assert_eq!(dated(-1).said(), "9 July 2026, tomorrow");
        assert_eq!(dated(-30).said(), "9 July 2026, in 30 days");
        assert_eq!(dated(0).warning(), None);
        assert_eq!(
            dated(166).warning().unwrap()["message"],
            "recorded for 9 July 2026, 166 days ago"
        );
    }

    #[test]
    fn an_agent_s_person_decides_only_the_gate_s_own_holds() {
        let decides = |codes: &[&str]| {
            let codes: Vec<Value> = codes.iter().map(|code| json!(code)).collect();
            own_person_decides(&codes)
        };
        assert!(decides(&[OTHER_DAY]) && decides(&[PROPOSE_ONLY]));
        assert!(!decides(&["refund-limit", OTHER_DAY]) && !decides(&[OTHER_DAY, "refund-limit"]));
        assert!(!decides(&[]));
    }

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
        // and it holds a person who is alone too: only an approval that a rule asks for gives way (M8, T11)
        assert!(!asks_for_approval(&[
            json!({"effect": "approval"}),
            json!({"effect": "newer"})
        ]));
        assert!(asks_for_approval(&[json!({"effect": "approval"})]));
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
