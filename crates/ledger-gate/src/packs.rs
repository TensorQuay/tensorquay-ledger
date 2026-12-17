//! Packs at the gate (milestone M7, tasks 2 and 4; design `m7-shared-services.md`; decision 0012). A pack is installed,
//! upgraded and removed by `ledgerd pack`, through a gate opened as the installer's, as the built-in actor `installer`.
//! Here: the commands only the installer may run, and which object a step made or took from its pack.

use ledger_api::{ErrorBody, ErrorCode};
use serde_json::{Value, json};

/// The commands only the installer may run: the gate refuses them to anyone else, rule `installer.only`, and the
/// database refuses their functions to the service's role.
pub const INSTALLER_ONLY: [&str; 8] = [
    "pack.begin",
    "pack.finish",
    "rule.install",
    "pack.retire",
    "pack.release",
    "rule.uninstall",
    "measure.install",
    "measure.uninstall",
];

/// What a pack's step made, or what it took from the pack, from the step's key, where `reference`
/// (`<code>@<version>`) is the request's source:
/// - `pack:<code>@<version>:<kind>:<object code>` made the object;
/// - `pack:<code>@<version>:remove:<kind>:<object code>` retired or released it (task 4): the answer says `removed`.
///
/// `None` for the pack's own beginning and end, which make no object. A key that is not the step's is refused, not
/// guessed.
pub(crate) fn made(reference: &str, key: &str, command: &str) -> Result<Option<Value>, ErrorBody> {
    let not_a_step = || {
        ErrorBody::new(
            ErrorCode::Invalid,
            format!(
                "a step of the pack {reference} has the key pack:{reference}:<kind>:<object>, not {key}"
            ),
        )
    };
    let (pack, version) = reference.split_once('@').ok_or_else(not_a_step)?;
    let step = key
        .strip_prefix("pack:")
        .and_then(|rest| rest.strip_prefix(reference))
        .and_then(|rest| rest.strip_prefix(':'))
        .ok_or_else(not_a_step)?;
    if matches!(command, "pack.begin" | "pack.finish" | "pack.retire") {
        return Ok(None);
    }
    let (removed, step) = match step.strip_prefix("remove:") {
        Some(rest) => (true, rest),
        None => (false, step),
    };
    let (kind, code) = step.split_once(':').ok_or_else(not_a_step)?;
    if kind.is_empty() || code.is_empty() {
        return Err(not_a_step());
    }
    Ok(Some(
        json!({"pack": pack, "version": version, "kind": kind, "code": code, "removed": removed}),
    ))
}
