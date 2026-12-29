//! The stock module's registry version changes whenever one of its commands or inputs does (M8, task 2c, as the core's own
//! test does since M6). Change one, and this fails until the version and the digest are both written anew.

use ledger_gate::module::Module;
use ledger_mod_stock::{Stock, VERSION};
use sha2::{Digest, Sha256};

/// The version, and the SHA-256 of the module's commands and reads (their JSON), as of that version.
const PAIRED: (&str, &str) = (
    "10",
    "6457a7c804cb029e7091c34d05f304bf244abfc074d9b06bdeb18433196a9e1b",
);

#[test]
fn the_module_s_version_changes_with_its_commands() {
    let commands: Vec<_> = Stock
        .commands()
        .iter()
        .map(|handler| handler.info())
        .collect();
    let reads: Vec<_> = Stock.reads().iter().map(|handler| handler.info()).collect();
    let digest = Sha256::digest(
        serde_json::to_vec(&serde_json::json!({"commands": commands, "reads": reads})).unwrap(),
    );
    let digest: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        (VERSION, digest.as_str()),
        PAIRED,
        "a command or an input changed: give VERSION a new value and write both here"
    );
}
