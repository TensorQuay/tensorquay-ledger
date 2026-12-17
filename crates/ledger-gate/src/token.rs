//! The state token (milestone M4, task 3; `docs/design/m4-gate-tql.md`, section 6.1; decision 0007).
//!
//! A preview answers with a token: the command, a digest of its inputs, and the versions of what its outcome depends
//! on (its handler's read set), read under the kernel's locks. A commit that carries the token is compared with the
//! versions read again, under the same locks, before anything is written: a difference is a conflict that names
//! what changed. The token is text, neither secret nor signed: a forged one can do no more than a commit without a
//! token, which is judged on the state as it is.

use ledger_api::{ErrorBody, ErrorCode};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha512};

/// The prefix of a token, and its version.
const PREFIX: &str = "tqs1.";

/// What a command's outcome depends on, named from its inputs: the balances, records and documents to compare.
#[derive(Debug, Default, Clone)]
pub struct ReadSet {
    balances: Vec<Value>,
    records: Vec<Value>,
    documents: Vec<Value>,
}

impl ReadSet {
    /// A balance: of an account, in a variant (by its SKU) or a currency, and of a party if it is kept by party.
    pub fn balance(
        &mut self,
        account: &str,
        sku: Option<&str>,
        currency: Option<&str>,
        party: Option<&str>,
    ) {
        let key = format!(
            "balance {}{}{}",
            account.to_uppercase(),
            sku.map(|s| format!(" {s}"))
                .or(currency.map(|c| format!(" {}", c.to_uppercase())))
                .unwrap_or_default(),
            party
                .map(|p| format!(" of {}", p.to_uppercase()))
                .unwrap_or_default()
        );
        if self.balances.iter().all(|b| b["key"] != json!(key)) {
            self.balances.push(json!({"key": key, "account": account, "sku": sku, "currency": currency, "party": party}));
        }
    }

    /// A record of a kind (party, item), by its code.
    pub fn record(&mut self, kind: &str, code: &str) {
        let key = format!("{kind} {}", code.to_uppercase());
        self.records
            .push(json!({"key": key, "kind": kind, "code": code}));
    }

    /// A document, by its number.
    pub fn document(&mut self, number: &str) {
        self.documents
            .push(json!({"key": format!("document {number}"), "number": number}));
    }

    /// As `kernel.lock_versions` takes it.
    pub(crate) fn as_json(&self) -> Value {
        json!({"balances": self.balances, "records": self.records, "documents": self.documents})
    }
}

/// The algorithm a token's digest is made with. A token names it, and one that does not is a preview from before the
/// switch to SHA-512 (decision 0009): it is refused as stale, and the caller previews again.
const ALGORITHM: &str = "sha512";

/// A digest of a command's inputs, as sent: SHA-512 of their JSON, whose keys are in order (16 bytes of it, in the
/// token only; it is never stored).
pub(crate) fn digest(inputs: &Map<String, Value>) -> String {
    let text = serde_json::to_vec(&Value::Object(inputs.clone())).unwrap_or_default();
    Sha512::digest(&text)
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The token of a preview.
pub(crate) fn issue(command: &str, digest: &str, versions: &Value) -> String {
    let body = json!({"a": ALGORITHM, "c": command, "d": digest, "v": versions});
    format!(
        "{PREFIX}{}",
        hex(&serde_json::to_vec(&body).unwrap_or_default())
    )
}

/// Whether a commit may go on, with the token it carries and the versions as they are now.
pub(crate) fn check(
    token: &str,
    command: &str,
    digest: &str,
    now: &Value,
) -> Result<(), ErrorBody> {
    let body: Value = token
        .strip_prefix(PREFIX)
        .and_then(unhex)
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(|| {
            ErrorBody::new(
                ErrorCode::Invalid,
                "state_token: not a state token of this ledger",
            )
        })?;
    if body["a"] != json!(ALGORITHM) {
        return Err(ErrorBody::new(
            ErrorCode::Conflict,
            "the state token is from before the switch to SHA-512: preview again",
        )
        .with_rule("gate.token-algorithm", "gate"));
    }
    if body["c"] != json!(command) || body["d"] != json!(digest) {
        return Err(ErrorBody::new(
            ErrorCode::Conflict,
            format!("the state token is of another command or other inputs than this {command}"),
        )
        .with_rule("gate.token-mismatch", "gate"));
    }
    let then = body["v"].as_object().cloned().unwrap_or_default();
    let mut changed = Vec::new();
    for (what, now) in now.as_object().into_iter().flatten() {
        let was = then.get(what).cloned().unwrap_or(json!(0));
        if was != *now {
            changed.push(json!({"what": what, "was": was, "now": now}));
        }
    }
    if changed.is_empty() {
        return Ok(());
    }
    let names: Vec<&str> = changed.iter().filter_map(|c| c["what"].as_str()).collect();
    Err(ErrorBody::new(
        ErrorCode::Conflict,
        format!(
            "what the preview read has changed since: {}",
            names.join(", ")
        ),
    )
    .with_rule("gate.state-changed", "gate")
    .with_fact("changed", Value::Array(changed)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}
