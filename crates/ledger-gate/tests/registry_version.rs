//! The registry's version changes whenever a command or an input does (milestone M6, task 4). Found in task 4: task 2
//! added two commands and left the version at m5.9. This test pairs the version with a digest of every command and
//! read as they are defined. Change one, and it fails until the version and the digest are both written anew.

use ledger_gate::{REGISTRY_VERSION, registry};
use sha2::{Digest, Sha256};

/// The version, and the SHA-256 of the registry's commands and reads (its JSON, the version left out), as of that version.
const PAIRED: (&str, &str) = (
    "m8.14",
    "6b0022b801faf98bc151ea9b22b04f1f0e1e6f7e2d8d76d009386431f2e5d4fc",
);

#[test]
fn the_registry_s_version_changes_with_its_commands() {
    let mut registry = registry();
    registry.version = String::new();
    let digest = Sha256::digest(serde_json::to_vec(&registry).unwrap());
    let digest: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        (REGISTRY_VERSION, digest.as_str()),
        PAIRED,
        "a command or an input changed: give REGISTRY_VERSION a new value and write both here"
    );
}
