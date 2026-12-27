//! A role's permission as the command that sets it, or takes it away (milestone M8): what an upgrade prints beside a permission somebody
//! decided on, and what a refusal prints where a role has a command by its group. It is run as it stands, so a shell takes nothing out of it.

use serde_json::{Map, Value};

/// `tql permission set ...`, as `right` says: its scope, limits, inputs and whether it only proposes. None takes the permission away.
pub fn line(role: &str, resource: &str, right: Option<&Map<String, Value>>) -> String {
    let start = format!(
        "tql permission set --role {role} --resource {}",
        quoted(resource)
    );
    let Some(right) = right else {
        return format!("{start} --remove true");
    };
    let scope = right.get("scope").and_then(Value::as_str).unwrap_or("all");
    let mut line = format!("{start} --scope {scope}");
    for (option, name) in [("limits", "limits"), ("allowed-inputs", "allowed_inputs")] {
        let given: Vec<String> = right
            .get(name)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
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

/// The words an input may be, however they were given: a list, or separated by commas.
pub fn list(value: &Value) -> Vec<String> {
    words(value)
        .split(',')
        .map(|word| word.trim().to_string())
        .filter(|word| !word.is_empty())
        .collect()
}

/// A value in words: a list with commas between.
pub fn words(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(all) => all.iter().map(words).collect::<Vec<_>>().join(","),
        other => other.to_string(),
    }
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
