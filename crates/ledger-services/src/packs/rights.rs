//! What a business decided itself on a permission, beside a pack's or a profile's word on the same one (milestone M8): which of the
//! two gives more, and both in a person's words. What a person set or took away last stays, whatever an upgrade brings.

use super::plan::Step;
use serde_json::{Map, Value};

/// A permission that stays wider than the pack's: a question for the owner until somebody answers it.
#[derive(Debug, Clone, PartialEq)]
pub struct Wider {
    pub role: String,
    pub resource: String,
    pub stands: String,
    pub gives: String,
    pub sentence: String,
}

/// What a decided permission comes to beside a step.
pub(super) enum Stays {
    /// Both say the same, or neither gives it: nothing to tell.
    Same,
    /// It stays as decided: what is said of it.
    Kept(String),
    /// It stays, and gives more than the step would.
    Wider(String, Wider),
}

/// A permission's word: what it is of, and no row, or the row's or the inputs' scope, limits, inputs and whether it only proposes.
#[derive(Clone, Copy)]
struct Right<'a> {
    resource: &'a str,
    word: Option<&'a Map<String, Value>>,
}

impl<'a> Right<'a> {
    fn of(resource: &'a str, word: Option<&'a Map<String, Value>>) -> Self {
        Self { resource, word }
    }

    /// "30 a day, at their units", or "nothing".
    fn said(self) -> String {
        self.word
            .map_or_else(|| "nothing".to_string(), |word| said(self.resource, word))
    }
}

/// `found` is what the gate says of the permission: `own` as it stands (none: taken away) and `decided`, by whom and when. `whose` is
/// "pack" or "profile". `group` is the step of the same plan that gives the role the command's whole group, where one does.
pub(super) fn beside(step: &Step, found: &Value, whose: &str, group: Option<&Step>) -> Stays {
    let (role, resource) = parted(step);
    let own = Right::of(resource, found["own"].as_object());
    let gone = step.inputs.get("remove") == Some(&Value::Bool(true));
    let theirs = Right::of(resource, (!gone).then_some(&step.inputs));
    let who = who(&found["decided"], "decided");
    // the command goes from the pack, and its group comes: what that gives is the pack's word. Where it gives more, `brings_back` says so,
    // with one question; two would contradict each other
    let whole = group.filter(|_| gone).map(|group| {
        let (_, named) = parted(group);
        Right::of(named, Some(&group.inputs))
    });
    if whole.is_some_and(|whole| !wider(own, whole)) {
        return Stays::Same;
    }
    // decided on the whole group its command is in: the command doesn't come beside it
    if let (Some(group), Some(_)) = (found["group"].as_str(), theirs.word) {
        let whole = Right::of(group, found["whole"].as_object());
        if !wider(theirs, whole) {
            return Stays::Same;
        }
        return Stays::Kept(format!(
            "{}, as {who}: kept. The {whose} would let {role} {} {}. To take the {whose}'s: {}",
            stands(role, whole),
            verb(resource),
            theirs.said(),
            command(role, theirs)
        ));
    }
    let more = wider(own, theirs);
    if !more && !wider(theirs, own) {
        return Stays::Same;
    }
    let has = format!("{}, as {who}", stands(role, own));
    let other = if let Some(whole) = whole {
        format!(
            "The {whose} gives it by the whole {}, {}",
            whole.resource.replacen(':', " ", 1),
            whole.said()
        )
    } else if gone {
        format!("The {whose} has it no longer")
    } else {
        format!("The {whose} gives it {}", theirs.said())
    };
    let take = command(role, theirs);
    let line = format!("{has}: kept. {other}. To take the {whose}'s: {take}");
    if !more {
        return Stays::Kept(line);
    }
    let sentence = format!(
        "{has}. {other}, which is less. To take the {whose}'s: {take}. To keep what stands, close this task and say why"
    );
    Stays::Wider(
        format!("still wider than the {whose}'s: {line}"),
        Wider {
            role: role.to_string(),
            resource: resource.to_string(),
            stands: own.said(),
            gives: theirs.said(),
            sentence,
        },
    )
}

/// A role's rights add up: a group that a pack or a profile gives lets through each command of it, also one somebody here took away or
/// made narrower. No command can be taken out of a group, so the group is given, and what it brings back is said, with a question. None
/// where the group gives no such command more than is decided, or, unless it was `given` in this same round, no more than it did before.
pub(super) fn brings_back(
    step: &Step,
    found: &Value,
    whose: &str,
    given: bool,
) -> Option<(String, Wider)> {
    let (role, resource) = parted(step);
    let theirs = Right::of(resource, Some(&step.inputs));
    if step.inputs.get("remove") == Some(&Value::Bool(true))
        || (!given && !wider(theirs, Right::of(resource, found["own"].as_object())))
    {
        return None;
    }
    let back: Vec<(String, String)> = found["parts"]
        .as_array()?
        .iter()
        .filter_map(|part| {
            let name = part["resource"].as_str()?;
            let own = Right::of(name, part["own"].as_object());
            wider(theirs, own).then(|| {
                let (_, named) = name.split_once(':').unwrap_or(("", name));
                let told = match own.word {
                    None => format!("{named}, which {}", who(&part["decided"], "took away")),
                    Some(_) => {
                        let set = format!("set to {}", own.said());
                        format!("{named}, which {}", who(&part["decided"], &set))
                    }
                };
                (told, format!("{named}: {}", own.said()))
            })
        })
        .collect();
    if back.is_empty() {
        return None;
    }
    let (told, stood): (Vec<String>, Vec<String>) = back.into_iter().unzip();
    let away = command(role, Right::of(resource, None));
    let line = format!(
        "the {whose} gives {role} the whole {} {}, and with it {}. No command can be taken out of a group. To have it as decided, take \
         the group away, {away}, and give {role} its commands one by one",
        resource.replacen(':', " ", 1),
        theirs.said(),
        told.join("; and ")
    );
    let sentence = format!("{line}. To leave it as it is now, close this task and say why");
    Some((
        line,
        Wider {
            role: role.to_string(),
            resource: resource.to_string(),
            stands: stood.join("; "),
            gives: theirs.said(),
            sentence,
        },
    ))
}

fn parted(step: &Step) -> (&str, &str) {
    step.code.split_once('/').unwrap_or((&step.code, ""))
}

/// "mei took away on 3 March 2026".
fn who(decided: &Value, did: &str) -> String {
    format!(
        "{} {did} on {}",
        decided["by"].as_str().unwrap_or("somebody"),
        decided["on"].as_str().unwrap_or("a day not known")
    )
}

/// "staff may run hold.void 50 a day, at their units", or that they may not.
fn stands(role: &str, right: Right<'_>) -> String {
    let may = verb(right.resource);
    match right.word {
        Some(_) => format!("{role} may {may} {}", right.said()),
        None => format!("{role} may not {may}"),
    }
}

/// Whether `one` gives anything that `other` doesn't. What can't be compared counts as wider: better asked once too often.
fn wider(one: Right<'_>, other: Right<'_>) -> bool {
    let width = |right: Right<'_>, word| match (scope(word), right.resource.split_once(':')) {
        ("all", _) => 2,
        // one's own limits what is read; a command runs everywhere with it, and a group has both
        ("own", Some(("read", _))) => 0,
        ("own", _) => 2,
        // a unit and a location are as wide
        _ => 1,
    };
    let (wide, width_of_other) = match (one.word, other.word) {
        (Some(mine), Some(its)) => (width(one, mine), width(other, its)),
        (mine, _) => return mine.is_some(),
    };
    let (Some(one), Some(other)) = (one.word, other.word) else {
        return false;
    };
    let proposes = |right: &Map<String, Value>| right.get("propose") == Some(&Value::Bool(true));
    if wide > width_of_other || (proposes(other) && !proposes(one)) {
        return true;
    }
    let (mine, its) = (pairs(one, "limits"), pairs(other, "limits"));
    let over = its.iter().any(|(name, most)| match mine.get(name) {
        None => true,
        Some(own) if name == "currency" => own != most,
        Some(own) => above(&words(own), &words(most)),
    });
    let (mine, its) = (pairs(one, "allowed_inputs"), pairs(other, "allowed_inputs"));
    over || its.iter().any(|(name, allowed)| {
        let allowed = list(allowed);
        mine.get(name)
            .is_none_or(|own| list(own).iter().any(|word| !allowed.contains(word)))
    })
}

fn scope(right: &Map<String, Value>) -> &str {
    right.get("scope").and_then(Value::as_str).unwrap_or("all")
}

fn pairs(right: &Map<String, Value>, name: &str) -> Map<String, Value> {
    right
        .get(name)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// The words an input may be, however they were given: a list, or separated by commas.
fn list(value: &Value) -> Vec<String> {
    words(value)
        .split(',')
        .map(|word| word.trim().to_string())
        .filter(|word| !word.is_empty())
        .collect()
}

fn words(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(all) => all.iter().map(words).collect::<Vec<_>>().join(","),
        other => other.to_string(),
    }
}

/// Whether one number, as it is written, is above another; the gate takes digits with at most four places.
fn above(one: &str, other: &str) -> bool {
    let read = |text: &str| -> Option<i128> {
        let (whole, part) = text.split_once('.').unwrap_or((text, ""));
        format!("{whole}{part:0<4}").parse().ok()
    };
    match (read(one), read(other)) {
        (Some(one), Some(other)) => one > other,
        _ => one != other,
    }
}

fn verb(resource: &str) -> String {
    match resource.split_once(':') {
        Some(("command", name)) => format!("run {name}"),
        Some(("read", name)) => format!("read {name}"),
        Some(("group", "*")) => "use everything".into(),
        Some(("group", name)) => format!("use the group {name}"),
        _ => format!("use {resource}"),
    }
}

/// "30 a day, at most 100.00 SGD each, at their units".
fn said(resource: &str, right: &Map<String, Value>) -> String {
    let limits = pairs(right, "limits");
    let mut parts = Vec::new();
    if let Some(most) = limits.get("per_day") {
        parts.push(format!("{} a day", words(most)));
    }
    if let Some(most) = limits.get("amount_minor") {
        let currency = limits.get("currency").map(words).unwrap_or_default();
        let amount = words(most).parse().map_or_else(
            |_| words(most),
            |minor| ledger_control::currencies::written(minor, &currency),
        );
        parts.push(format!("at most {amount} {currency} each"));
    }
    if let Some(most) = limits.get("quantity") {
        parts.push(format!("at most {} pieces each", words(most)));
    }
    for (name, allowed) in &pairs(right, "allowed_inputs") {
        parts.push(format!("only with {name} {}", list(allowed).join(" or ")));
    }
    parts.push(
        match (scope(right), resource.split_once(':')) {
            ("all", _) | ("own", Some(("command", _))) => "everywhere",
            ("own", Some(("read", _))) => "on their own only",
            ("own", _) => "everywhere, and to read only their own",
            ("location", _) => "at their locations",
            _ => "at their units",
        }
        .to_string(),
    );
    if right.get("propose") == Some(&Value::Bool(true)) {
        parts.push("as a proposal only".into());
    }
    parts.join(", ")
}

/// The command that sets the permission so, or takes it away.
fn command(role: &str, right: Right<'_>) -> String {
    let start = format!(
        "tql permission set --role {role} --resource {}",
        quoted(right.resource)
    );
    let Some(right) = right.word else {
        return format!("{start} --remove true");
    };
    let mut line = format!("{start} --scope {}", scope(right));
    for (option, name) in [("limits", "limits"), ("allowed-inputs", "allowed_inputs")] {
        let given: Vec<String> = pairs(right, name)
            .iter()
            .map(|(name, value)| format!("{name}:{}", list(value).join(",")))
            .collect();
        if !given.is_empty() {
            line = format!("{line} --{option} {}", quoted(&given.join(";")));
        }
    }
    if right.get("propose") == Some(&Value::Bool(true)) {
        line.push_str(" --propose true");
    }
    line
}

/// In quotes a shell takes nothing out of, where it would.
fn quoted(text: &str) -> String {
    if text
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_.,:".contains(c))
    {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(resource: &str, one: &Value, other: &Value) -> bool {
        wider(
            Right::of(resource, one.as_object()),
            Right::of(resource, other.as_object()),
        )
    }

    fn is_wider(one: Value, other: Value) -> bool {
        of("command:hold.void", &one, &other)
    }

    /// `own` narrows what is read. A command it is set on runs everywhere, and is said so.
    #[test]
    fn own_is_narrow_for_a_read_alone() {
        let (own, unit) = (json!({"scope": "own"}), json!({"scope": "unit"}));
        assert!(of("read:document.list", &unit, &own) && !of("read:document.list", &own, &unit));
        for wide in ["command:hold.void", "group:journal"] {
            assert!(of(wide, &own, &unit) && !of(wide, &unit, &own), "{wide}");
            assert!(!of(wide, &own, &json!({"scope": "all"})), "{wide}: as wide");
        }
        let said = |resource| Right::of(resource, own.as_object()).said();
        assert_eq!(said("command:hold.void"), "everywhere");
        assert_eq!(said("read:document.list"), "on their own only");
        assert_eq!(
            said("group:journal"),
            "everywhere, and to read only their own"
        );
    }

    #[test]
    fn what_is_wider() {
        let none = Value::Null;
        let day = |n: &str| json!({"scope": "unit", "limits": {"per_day": n}});
        for (more, less, why) in [
            (day("5"), none.clone(), "a right, and none"),
            (day("30"), day("9"), "a higher limit, as a number"),
            (json!({"scope": "unit"}), day("9"), "no limit"),
            (
                json!({"limits": {"per_day": "9"}}),
                day("9"),
                "everywhere, which is what no scope means",
            ),
            (
                json!({}),
                json!({"propose": true}),
                "runs, where the other proposes",
            ),
            (
                json!({"limits": {"quantity": "2.5"}}),
                json!({"limits": {"quantity": "2.4999"}}),
                "places",
            ),
            (
                json!({}),
                json!({"allowed_inputs": {"as": "sale"}}),
                "any input",
            ),
            (
                json!({"allowed_inputs": {"as": "sale,quote"}}),
                json!({"allowed_inputs": {"as": ["sale"]}}),
                "one word more",
            ),
        ] {
            assert!(is_wider(more.clone(), less.clone()), "{why}");
            assert!(!is_wider(less, more), "{why}, the other way");
        }
        assert!(!is_wider(day("9"), day("9")));
        assert!(
            !is_wider(json!({"scope": "unit"}), json!({"scope": "location"})),
            "as wide"
        );
        // in two currencies nobody can say: each counts as wider
        let money = |c: &str| json!({"limits": {"amount_minor": "100", "currency": c}});
        assert!(is_wider(money("SGD"), money("USD")) && is_wider(money("USD"), money("SGD")));
    }

    #[test]
    fn a_right_in_words_and_as_a_command() {
        let right = json!({"scope": "unit", "propose": true, "allowed_inputs": {"as": "sale,quote"},
                           "limits": {"per_day": "30", "amount_minor": "10000", "currency": "SGD"}});
        let right = right.as_object();
        assert_eq!(
            said("command:sale.record", right.unwrap()),
            "30 a day, at most 100.00 SGD each, only with as sale or quote, at their units, as a proposal only"
        );
        assert_eq!(
            command("till", Right::of("command:sale.record", right)),
            "tql permission set --role till --resource command:sale.record --scope unit \
             --limits 'amount_minor:10000;currency:SGD;per_day:30' --allowed-inputs as:sale,quote --propose true"
        );
        assert_eq!(
            command("till", Right::of("group:*", None)),
            "tql permission set --role till --resource 'group:*' --remove true"
        );
    }
}
