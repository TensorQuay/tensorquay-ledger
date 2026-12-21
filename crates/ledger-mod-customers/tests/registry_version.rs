//! The customers module's registry version changes whenever one of its commands or inputs does (M8, task 2c, as the core's own
//! test does since M6). Change one, and this fails until the version and the digest are both written anew.

use ledger_gate::module::Module;
use ledger_mod_customers::{Customers, VERSION};
use sha2::{Digest, Sha256};

/// The version, and the SHA-256 of the module's commands and reads (their JSON), as of that version.
const PAIRED: (&str, &str) = (
    "3",
    "8ff2c6f31ccbec64519858f9e4de61a007dc6c744f4ae0e969ca772de1f85fe3",
);

#[test]
fn the_module_s_version_changes_with_its_commands() {
    let commands: Vec<_> = Customers
        .commands()
        .iter()
        .map(|handler| handler.info())
        .collect();
    let reads: Vec<_> = Customers
        .reads()
        .iter()
        .map(|handler| handler.info())
        .collect();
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

#[test]
fn version_three_registers_the_customer_commands_and_read() {
    assert_eq!(Customers.version(), "3");
    let commands = Customers.commands();
    for name in [
        "customer.add",
        "consent.record",
        "note.add",
        "contact.plan",
        "contact.done",
        "contact.cancel",
    ] {
        let handler = commands
            .iter()
            .find(|h| h.info().name == name)
            .unwrap_or_else(|| panic!("missing command {name}"));
        assert_eq!(handler.group(), "customers", "{name}");
    }
    let reads = Customers.reads();
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0].info().name, "customer.get");
    assert_eq!(reads[0].group(), "customers");
}

#[test]
fn the_pack_sections_and_import_kind_belong_to_customers() {
    let sections = Customers.sections();
    let mut names: Vec<_> = sections.iter().map(|s| s.name).collect();
    names.sort_unstable();
    assert_eq!(names, ["channels", "contact_reasons"]);
    for section in sections {
        assert!(
            Customers
                .commands()
                .iter()
                .any(|h| h.info().name == section.command),
            "missing installer command for {}",
            section.name
        );
    }
    assert_eq!(Customers.task_kinds(), ["contact"]);
    let imports = Customers.import_kinds();
    assert_eq!(imports.len(), 1);
    assert_eq!(imports[0].kind, "customers");
    assert_eq!(imports[0].command, "customer.add");
    assert_eq!(imports[0].key_target, Some("code"));
}
