//! Tests of the gate's handlers (milestone M4, task 1). Written before the code, from `docs/design/m4-gate-tql.md`,
//! section 4.2.
//!
//! As these tests use them:
//!   ledger_gate::handlers::catalogue() -> the one catalogue of handlers: a handler for each command and each read.
//!     .command(name), .read(name): the handler, if there is one; its info() is the definition the contract shows.
//!     .command_names(), .read_names(): every name, in the contract's order.
//!     .group(name): the group the handler declares (a permission may name it); "unlisted" for a name it does not know.
//!   ledger_gate::registry() is made from the catalogue, and must be the contract as it was before the move:
//!   `tests/data/contract-before-m4-t1.json` was written from the code of M3, before task 1 changed anything.

use ledger_gate::handlers::catalogue;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

fn contract_now() -> Value {
    let registry = ledger_gate::registry();
    let mut groups = Map::new();
    for name in registry
        .commands
        .iter()
        .map(|c| c.name.clone())
        .chain(registry.reads.iter().map(|r| r.name.clone()))
    {
        groups.insert(name.clone(), json!(ledger_gate::group_of(&name)));
    }
    json!({"registry": registry, "groups": groups})
}

#[test]
fn the_contract_of_m3_is_kept() {
    // Task 1 moved the code and changed nothing: the contract was compared whole with this snapshot of M3. From task 4
    // on, commands are added: every definition of M3 is still there, the same, in its order and its group, and what
    // is added comes after. From task 6 on, a command of M3 may also gain inputs that are not required, after its own
    // (permission.set's `propose`): every call of M3 still means what it meant.
    let before: Value =
        serde_json::from_str(include_str!("data/contract-before-m4-t1.json")).unwrap();
    let now = contract_now();
    for part in ["commands", "reads"] {
        let (now, before) = (
            now["registry"][part].as_array().unwrap(),
            before["registry"][part].as_array().unwrap(),
        );
        assert!(
            now.len() >= before.len(),
            "nothing of M3 is gone from the {part}"
        );
        for (n, b) in now.iter().zip(before) {
            let (mut n_rest, mut b_rest) = (n.clone(), b.clone());
            let (n_inputs, b_inputs) = (
                n_rest
                    .as_object_mut()
                    .unwrap()
                    .remove("inputs")
                    .unwrap_or(json!([])),
                b_rest
                    .as_object_mut()
                    .unwrap()
                    .remove("inputs")
                    .unwrap_or(json!([])),
            );
            assert_eq!(
                n_rest, b_rest,
                "the definition of {}, in its place",
                b["name"]
            );
            let (n_inputs, mut b_inputs) = (
                n_inputs.as_array().unwrap(),
                b_inputs.as_array().unwrap().clone(),
            );
            // an input that takes more than it did, and all that it took: its words say so, and nothing else of it changes
            for input in &mut b_inputs {
                if (&b["name"], &input["name"]) == (&json!("event.reverse"), &json!("event")) {
                    input["summary"] = json!(
                        "What to undo: the number of its paper, such as S-000003, or the key of the command that posted it"
                    );
                }
                // each variant may say its ids outside (M8, section 32)
                if (&b["name"], &input["name"]) == (&json!("item.add"), &json!("variants")) {
                    input["fields"].as_array_mut().unwrap().push(json!({
                        "kind": "pairs", "name": "known_as", "required": false,
                        "summary": "Its ids outside the business, by their source, as externalid.map maps them"
                    }));
                }
                // one variant by its sku as before, or a list in place of it: the kernel refuses neither and both
                if (&b["name"], &input["name"]) == (&json!("variant.add"), &json!("sku")) {
                    input["required"] = json!(false);
                }
            }
            assert!(
                n_inputs.len() >= b_inputs.len(),
                "no input of {} is gone",
                b["name"]
            );
            assert_eq!(
                &n_inputs[..b_inputs.len()],
                b_inputs,
                "the inputs of {}, the same and in their order",
                b["name"]
            );
            for added in &n_inputs[b_inputs.len()..] {
                assert_eq!(
                    added["required"],
                    json!(false),
                    "an input added to {} is not required: {added}",
                    b["name"]
                );
            }
        }
    }
    for (name, group) in before["groups"].as_object().unwrap() {
        assert_eq!(&now["groups"][name], group, "the group of {name}");
    }
}

#[test]
fn every_name_in_the_registry_has_one_handler_and_every_handler_is_in_the_registry() {
    let catalogue = catalogue();
    let registry = ledger_gate::registry();
    let listed: Vec<String> = registry.commands.iter().map(|c| c.name.clone()).collect();
    assert_eq!(catalogue.command_names(), listed);
    assert_eq!(
        listed.iter().collect::<BTreeSet<_>>().len(),
        listed.len(),
        "no command twice"
    );
    for name in &listed {
        let handler = catalogue
            .command(name)
            .unwrap_or_else(|| panic!("no handler for {name}"));
        assert_eq!(
            &handler.info().name,
            name,
            "the handler for {name} answers for itself"
        );
    }
    let reads: Vec<String> = registry.reads.iter().map(|r| r.name.clone()).collect();
    assert_eq!(catalogue.read_names(), reads);
    assert_eq!(
        reads.iter().collect::<BTreeSet<_>>().len(),
        reads.len(),
        "no read twice"
    );
    for name in &reads {
        let handler = catalogue
            .read(name)
            .unwrap_or_else(|| panic!("no handler for the read {name}"));
        assert_eq!(&handler.info().name, name);
    }
    assert!(catalogue.command("nonsense.do").is_none());
    assert!(
        catalogue.read("journal.post").is_none(),
        "a command is not a read"
    );
}

#[test]
fn a_name_has_the_group_its_handler_declares() {
    let catalogue = catalogue();
    for name in catalogue
        .command_names()
        .iter()
        .chain(catalogue.read_names().iter())
    {
        assert_eq!(ledger_gate::group_of(name), catalogue.group(name), "{name}");
        assert_ne!(
            catalogue.group(name),
            "unlisted",
            "{name} declares its group"
        );
    }
    assert_eq!(ledger_gate::group_of("nonsense.do"), "unlisted");
}
