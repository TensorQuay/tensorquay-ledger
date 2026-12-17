//! Case SIM-005 (work package P0-03, second task): the simulator stands alone. It depends on no other crate
//! of the workspace, so that it can disagree with the service. Written before the workspace has a second crate,
//! so that the day one is added this test already guards the rule.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The dependencies named in the text of a `Cargo.toml` that are crates of the workspace, or that are taken
/// from a local path at all.
fn local_dependencies(manifest: &str, members: &BTreeSet<String>) -> Vec<String> {
    let table: toml::Table = manifest.parse().expect("a manifest is TOML");
    let mut found = Vec::new();
    let mut look = |section: &str, deps: &toml::Table| {
        for (name, spec) in deps {
            let package = spec
                .get("package")
                .and_then(toml::Value::as_str)
                .unwrap_or(name);
            if members.contains(package) || spec.get("path").is_some() {
                found.push(format!("{section}: {name}"));
            }
        }
    };
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(toml::Value::Table(deps)) = table.get(section) {
            look(section, deps);
        }
    }
    // dependencies for one platform only are dependencies too
    if let Some(toml::Value::Table(targets)) = table.get("target") {
        for (target, value) in targets {
            for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
                if let Some(toml::Value::Table(deps)) = value.get(section) {
                    look(&format!("target {target} {section}"), deps);
                }
            }
        }
    }
    found
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("the crate is two levels under the workspace")
        .to_path_buf()
}

/// The names of the crates of the workspace, read from the manifests under `crates/`.
fn workspace_members() -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(workspace_root().join("crates")).expect("the crates directory") {
        let manifest = entry.unwrap().path().join("Cargo.toml");
        if let Ok(text) = fs::read_to_string(&manifest) {
            let table: toml::Table = text.parse().unwrap();
            let name = table["package"]["name"].as_str().unwrap().to_string();
            names.insert(name);
        }
    }
    names
}

#[test]
fn sim_005_the_simulator_depends_on_no_other_crate_of_the_workspace() {
    let mut members = workspace_members();
    assert!(
        members.remove("ledger-sim"),
        "the simulator is itself a crate of the workspace: {members:?}"
    );
    let manifest =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    assert_eq!(
        local_dependencies(&manifest, &members),
        Vec::<String>::new(),
        "the simulator must share no code with the service"
    );
}

#[test]
fn the_check_sees_a_dependency_on_the_workspace_when_there_is_one() {
    // the check itself is checked: a manifest that does lean on the workspace, in every way one can
    let members = BTreeSet::from([String::from("ledger-kernel"), String::from("ledger-api")]);
    let manifest = r#"
[package]
name = "example"

[dependencies]
serde = "1"
toml = { version = "1" }
ledger-kernel = { version = "0.1" }

[dev-dependencies]
contract = { package = "ledger-api", version = "0.1" }
nearby = { path = "../somewhere" }

[target.'cfg(unix)'.dependencies]
ledger-api = { workspace = true }
"#;
    assert_eq!(
        local_dependencies(manifest, &members),
        vec![
            "dependencies: ledger-kernel",
            "dev-dependencies: contract",
            "dev-dependencies: nearby",
            "target cfg(unix) dependencies: ledger-api",
        ]
    );
    // and a manifest with outside crates only is clean
    let clean = "[package]\nname = \"example\"\n[dependencies]\nserde = \"1\"\n";
    assert!(local_dependencies(clean, &members).is_empty());
}
