//! The commands of privacy (group `privacy`): a person erased (milestone M2, task 8).

use super::*;

/// The group a permission may name instead of each command.
const GROUP: &str = "privacy";

/// `party.redact`: what the person was known by is blanked wherever it stands (M8). What can't be changed is said: the
/// result, which the event keeps, says where and how often; which events, only the reply, to who holds the class `personal`.
pub(super) struct RedactParty;

impl Handler for RedactParty {
    fn info(&self) -> CommandInfo {
        info_party_redact()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn needs_reason(&self) -> bool {
        true
    }

    fn check(&self, request: &CommandRequest) -> Result<(), String> {
        reason_given(request)
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            // asked before the erasure: afterwards nothing is left to compare
            let same = kernel_call(
                step.tx,
                "select kernel.same_contact($1::jsonb ->> 'code')",
                inputs.clone(),
            )
            .await?;
            let same = same.as_array().map(Vec::as_slice).unwrap_or_default();
            let mut done = kernel_call(
                step.tx,
                "select kernel.redact_party($1::jsonb ->> 'code')",
                inputs.clone(),
            )
            .await
            .map(Done::of)?;
            // the reason and the key are for ever: asked in a dry run too, so that it says what the erasure will
            let said: Vec<&str> = step.reason.into_iter().chain([step.key]).collect();
            sqlx::query("select kernel.erasure_says($1)")
                .bind(&said)
                .execute(&mut **step.tx)
                .await
                .map_err(database)?;
            let personal: bool = sqlx::query_scalar("select foundation.holds_class('personal')")
                .fetch_one(&mut **step.tx)
                .await
                .map_err(database)?;
            for one in done.result["stays"].as_array_mut().into_iter().flatten() {
                let events = one
                    .as_object_mut()
                    .and_then(|one| one.remove("events"))
                    .unwrap_or_default();
                let place = one["place"].as_str().unwrap_or_default();
                let mut message = format!(
                    "{place} still names them, {} time(s): the history can't be changed. Say so if they ask",
                    one["count"]
                );
                if personal && events.as_array().is_some_and(|events| !events.is_empty()) {
                    message.push_str(&format!(" (events {})", numbers(&events)));
                }
                done.warnings
                    .push(json!({"rule": "party.redact", "layer": "kernel", "message": message}));
            }
            // the event keeps only how many: it would tie them to each other for ever
            done.result["same_contact"] = json!(same.len());
            done.warnings
                .extend(same_contact(same, personal).into_iter().map(
                |message| json!({"rule": "party.redact", "layer": "kernel", "message": message}),
            ));
            done.warnings.push(json!({"rule": "party.redact", "layer": "kernel", "message":
                "backups made before now still hold them: after bringing one back, erase them again"}));
            Ok(done)
        })
    }
}

/// Who else has a phone or an e-mail of theirs, in words: shops have the same person twice, from a file and from the counter,
/// and what another party has too stays in the notes. By code to who holds the class `personal`, the first twenty; how many,
/// to anybody else.
fn same_contact(same: &[Value], personal: bool) -> Vec<String> {
    let what_to_do = "erase that one too, or merge them before this erasure (`party merge`). What both have stays where it \
                      stands: it is the other's too";
    if !personal {
        return match same.len() {
            0 => Vec::new(),
            1 => vec![format!(
                "1 other party has the same phone or e-mail: if it is the same person, {what_to_do}. Who may see personal \
                 data sees which"
            )],
            n => vec![format!(
                "{n} other parties have the same phone or e-mail: if one is the same person, {what_to_do}. Who may see \
                 personal data sees which"
            )],
        };
    }
    let mut said: Vec<String> = same
        .iter()
        .take(20)
        .map(|one| {
            let what = match (one["phone"] == true, one["email"] == true) {
                (true, true) => "phone and e-mail",
                (true, false) => "phone",
                _ => "e-mail",
            };
            let code = one["code"].as_str().unwrap_or_default();
            format!("{code} has the same {what}: if it is the same person, {what_to_do}")
        })
        .collect();
    if same.len() > 20 {
        said.push(format!(
            "{} more parties have the same phone or e-mail",
            same.len() - 20
        ));
    }
    said
}

/// Event numbers in words, the first twenty.
fn numbers(events: &Value) -> String {
    let all: Vec<String> = events
        .as_array()
        .into_iter()
        .flatten()
        .map(Value::to_string)
        .collect();
    match all.len() {
        0..=20 => all.join(", "),
        more => format!("{} and {} more", all[..20].join(", "), more - 20),
    }
}

/// Whether a text holds what looks like an e-mail or a phone number (M8): `+` and at least eight digits, or eight digits that
/// begin as a number of Singapore does, together or four and four. For a warning: an order's number may look the same.
pub(crate) fn looks_like_contact(text: &str) -> bool {
    let email = text.split_whitespace().any(|word| {
        word.split_once('@').is_some_and(|(who, at)| {
            who.chars().last().is_some_and(char::is_alphanumeric)
                && at.split_once('.').is_some_and(|(host, rest)| {
                    !host.is_empty() && rest.starts_with(char::is_alphanumeric)
                })
        })
    });
    if email {
        return true;
    }
    let local = |digits: &str| digits.len() == 8 && digits.starts_with(['3', '6', '8', '9']);
    // the groups of digits, and what stands before each
    let mut groups: Vec<(String, String)> = Vec::new();
    let mut before = String::new();
    let mut within = false;
    for c in text.chars() {
        if c.is_ascii_digit() {
            if !within {
                groups.push((std::mem::take(&mut before), String::new()));
            }
            if let Some((_, digits)) = groups.last_mut() {
                digits.push(c);
            }
            within = true;
        } else {
            before.push(c);
            within = false;
        }
    }
    let joins = |between: &str| !between.is_empty() && between.chars().all(|c| " .()-".contains(c));
    groups.iter().enumerate().any(|(n, (before, digits))| {
        let next = groups.get(n + 1).filter(|(between, _)| joins(between));
        if before.ends_with('+') {
            let mut whole = digits.len();
            for (between, more) in &groups[n + 1..] {
                if !joins(between) {
                    break;
                }
                whole += more.len();
            }
            return whole >= 8;
        }
        // a letter right before it: a code, not a phone
        if before.ends_with(char::is_alphabetic) {
            return false;
        }
        local(digits)
            || digits.strip_prefix("65").is_some_and(local)
            || (digits.len() == 4
                && next.is_some_and(|(between, more)| {
                    between.chars().count() == 1 && local(&format!("{digits}{more}"))
                }))
    })
}

/// A text without the identifiers a program makes, whose digits are chance (M8).
fn without_ids(text: &str) -> String {
    text.split(|c: char| !(c.is_ascii_hexdigit() || c == '-'))
        .filter(|word| !(word.len() == 36 && word.matches('-').count() == 4))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a command's reason and key are warned of (M8): they are part of the history, and an erasure can't reach a key.
pub(crate) fn contact_warnings(reason: Option<&str>, inputs: &Value, key: &str) -> Vec<Value> {
    let warned = |what: &str| {
        json!({"rule": "history.no-contacts", "layer": "kernel", "message": format!(
            "the {what} holds what looks like a phone number or an e-mail: the history is kept for ever, so say who by \
             their party's code")})
    };
    let mut warnings = Vec::new();
    let said = ["reason", "why"]
        .iter()
        .filter_map(|name| inputs[*name].as_str())
        .chain(reason);
    if said.into_iter().any(looks_like_contact) {
        warnings.push(warned("reason"));
    }
    if looks_like_contact(&without_ids(key)) || key.contains('@') && looks_like_contact(key) {
        warnings.push(warned("key"));
    }
    warnings
}

/// Erasing a person needs a reason: who asked, and why.
fn reason_given(request: &CommandRequest) -> Result<(), String> {
    if request
        .reason
        .as_deref()
        .is_none_or(|reason| reason.trim().is_empty())
    {
        return Err(
            "party.redact needs a reason: who asked to erase the person, and why".to_string(),
        );
    }
    Ok(())
}

fn info_party_redact() -> CommandInfo {
    CommandInfo {
        name: "party.redact".into(),
        summary:
            "Erase a person: blank the name, phone and email in every version. Give the reason"
                .into(),
        inputs: vec![code("code", true, "The party's code")],
    }
}

#[cfg(test)]
mod tests {
    use super::{contact_warnings, looks_like_contact};
    use serde_json::json;

    #[test]
    fn a_contact_is_seen_and_a_number_of_something_else_is_not() {
        for yes in [
            "for Zoe, 8111 2233",
            "call 81112233",
            "+65 8111-2233",
            "+44 20 7946 0000",
            "6581112233",
            "asked by zoe.koh@example.com",
            "(zoe@shop.sg)",
        ] {
            assert!(looks_like_contact(yes), "{yes}");
        }
        for no in [
            "wrong size",
            "order 1800001029",
            "INV81112233",
            "20261223",
            "59.00",
            "2026-12-23",
            "PO-0031, 12 pairs @ 26.00",
            "SHOE-38",
        ] {
            assert!(!looks_like_contact(no), "{no}");
        }
    }

    #[test]
    fn a_reason_and_a_key_are_warned_of_apart() {
        let none = json!({});
        let id = "01a2a20d-7c45-793f-bff4-811122330000";
        assert!(contact_warnings(Some("wrong size"), &none, id).is_empty());
        assert!(contact_warnings(None, &none, "81112233-7c45-793f-bff4-d333cdf63b31").is_empty());
        assert_eq!(contact_warnings(Some("81112233"), &none, "k1").len(), 1);
        assert_eq!(
            contact_warnings(None, &json!({"why": "a@b.sg"}), "refund-81112233").len(),
            2
        );
    }
}
