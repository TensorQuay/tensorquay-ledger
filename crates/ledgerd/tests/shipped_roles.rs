//! No role we ship sees more documents than its permissions on documents say (milestone M8): a session sees as far as
//! the widest of its read permissions, so a read of items and parties with the scope `all`, beside journals at one
//! location, shows every shop's documents. The guided set-up's cashier was such a role. Every role is looked at here
//! as a business holds it: the core's as the database ships them, the set-up's, and what each pack of the repository
//! adds to them; so the next one is caught when it is written.

mod support;

use ledger_control::{Scoped, widened_sight};
use ledger_kernel::Role;
use ledger_services::packs::Manifest;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

type Roles = BTreeMap<String, Vec<Scoped>>;

/// The core's roles, as a new business holds them.
async fn core() -> Roles {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success());
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "select role_code, resource, scope_kind from control.permission order by 1, 2",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    let mut roles = Roles::new();
    for (role, resource, scope) in rows {
        roles.entry(role).or_default().push((resource, scope));
    }
    for code in [
        "owner",
        "manager",
        "staff",
        "accountant",
        "assistant-agent",
        "back-office-agent",
    ] {
        assert!(roles.contains_key(code), "the core ships {code}");
    }
    roles
}

/// The permissions of a pack file: (role, resource, scope); a permission without a scope holds everywhere.
fn of_pack(path: &Path) -> Vec<(String, Scoped)> {
    let manifest = Manifest::parse(&std::fs::read_to_string(path).unwrap())
        .unwrap_or_else(|faults| panic!("{}: {faults:?}", path.display()));
    manifest
        .sections
        .iter()
        .filter(|section| section.name == "permissions")
        .flat_map(|section| &section.entries)
        .map(|entry| {
            let word = |name: &str| entry.get(name).and_then(|value| value.as_str());
            (
                word("role").unwrap().to_string(),
                (
                    word("resource").unwrap().to_string(),
                    word("scope").unwrap_or("all").to_string(),
                ),
            )
        })
        .collect()
}

/// The group of a core command; a module's counts as on documents.
fn group_of(command: &str) -> &'static str {
    ledger_gate::module::core_command(command).map_or("unlisted", |handler| handler.group())
}

fn none_widened(roles: &Roles, what: &str) {
    for (role, permissions) in roles {
        assert_eq!(
            widened_sight(permissions, &group_of),
            None,
            "{what}: the role {role}"
        );
    }
}

#[tokio::test]
async fn no_role_we_ship_sees_past_its_permissions_on_documents() {
    let core = core().await;
    none_widened(&core, "the core");
    let mut set_up = core.clone();
    for role in ledger_control::setup::STARTING_ROLES {
        let made = set_up.entry(role.code.to_string()).or_default();
        for (resource, scope) in role.permissions {
            made.push((resource.to_string(), scope.to_string()));
        }
    }
    none_widened(&set_up, "the guided set-up");
    // each pack alone beside the core and the set-up, then all of a kind together: a role is what its packs add up to
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let mut files: Vec<_> = std::fs::read_dir(&packs)
        .unwrap()
        .flat_map(|kind| std::fs::read_dir(kind.unwrap().path()).unwrap())
        .map(|file| file.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    files.sort();
    assert!(files.len() >= 15, "the packs are there: {}", files.len());
    let mut together = set_up.clone();
    let mut seen = 0;
    for file in &files {
        let mut with = set_up.clone();
        for (role, permission) in of_pack(file) {
            with.entry(role.clone())
                .or_default()
                .push(permission.clone());
            together.entry(role).or_default().push(permission);
            seen += 1;
        }
        let name = file.file_name().unwrap().to_string_lossy().to_string();
        none_widened(&with, &name);
    }
    assert!(seen > 0, "the packs' permissions are read");
    none_widened(&together, "every pack together");
}
