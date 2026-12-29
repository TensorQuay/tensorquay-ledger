//! The modules a build of `ledgerd` carries, end to end (milestone M8, task 2c; design `m8-shop-track.md`, sections
//! 17.2.4 to 17.2.6): `ledgerd migrate` applies their migrations after the core's; the service serves only a database
//! whose modules fit the build; a module's domain pack installs where the build carries it and is refused, `pack.no-module`,
//! where it does not. Written before the code.
//!
//! DEP-003: `scripts/check` builds `ledgerd` with each module alone and with none, and runs this file in each. So every
//! case here holds whatever the build carries: what it expects is read from the features.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use std::process::{Command, Output};

mod support;

/// The modules of this build, by name.
/// One push a module, each under its feature (DEP-003 builds each alone): not one `vec![]`.
#[allow(clippy::vec_init_then_push)]
fn carried() -> Vec<&'static str> {
    #[allow(unused_mut)]
    let mut names = Vec::new();
    #[cfg(feature = "mod-customers")]
    names.push("customers");
    #[cfg(feature = "mod-sales")]
    names.push("sales");
    #[cfg(feature = "mod-stock")]
    names.push("stock");
    names
}

fn ledgerd(arguments: &[&str], settings: Vec<(String, String)>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(arguments)
        .env_clear()
        .envs(settings)
        .output()
        .expect("ledgerd runs")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn domain_pack(module: &str) -> String {
    format!(
        "{}/../../packs/domain/{module}-1.0.toml",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// `ledgerd migrate` applies the core's migrations, then each module's of this build, by name, said on a line of
/// their own; run again, nothing.
#[tokio::test]
async fn migrate_applies_the_modules_after_the_core() {
    let db = TestDb::empty().await;
    let first = ledgerd(&["migrate"], db.env(Role::Owner));
    assert_eq!(first.status.code(), Some(0), "{}", said(&first));
    let text = String::from_utf8_lossy(&first.stdout).into_owned();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("applied 113 migrations"), "{text}");
    // each module's migrations, as the build carries them (stock has two since task 4, three since the reach fix)
    let carried_migrations: Vec<(String, i64)> = support::modules()
        .iter()
        .flat_map(|m| {
            m.migrator
                .iter()
                .map(|one| (m.module.to_string(), one.version))
        })
        .collect();
    let expected: Vec<String> = carried_migrations
        .iter()
        .map(|(m, version)| format!("{m} {version:04}"))
        .collect();
    if expected.is_empty() {
        assert_eq!(lines.len(), 1, "no module, no line: {text}");
    } else {
        assert_eq!(
            lines[1],
            format!(
                "applied {} module migrations ({})",
                expected.len(),
                expected.join(", ")
            ),
            "{text}"
        );
    }
    let recorded = ledger_kernel::module_migrations_applied(&db.owner)
        .await
        .unwrap();
    assert_eq!(recorded, carried_migrations);
    let again = ledgerd(&["migrate"], db.env(Role::Owner));
    assert!(
        said(&again).contains("nothing to apply"),
        "{}",
        said(&again)
    );
}

/// A database holding a module this build does not carry is not served, naming it; nor is one where a module the
/// build carries was never migrated.
#[tokio::test]
async fn the_service_serves_only_a_database_its_modules_fit() {
    let db = support::fresh().await;
    sqlx::query(
        "insert into public._ledger_module_migrations (module, version, description, checksum) \
         values ('nonesuch', 1, 'schema', '\\x00')",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let out = ledgerd(&["job", "run", "expire"], db.env(Role::App));
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(
        said(&out)
            .contains("the database holds module nonesuch, which this program does not carry"),
        "{}",
        said(&out)
    );
    if let Some(first) = carried().first() {
        let core_only = TestDb::fresh().await;
        let out = ledgerd(&["job", "run", "expire"], core_only.env(Role::App));
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        assert!(
            said(&out).contains(&format!("module {first}"))
                && said(&out).contains("run ledgerd migrate first"),
            "{}",
            said(&out)
        );
    }
}

/// A module's domain pack installs where the build carries the module, and is refused, `pack.no-module`, where it
/// does not.
#[tokio::test]
async fn a_domain_pack_installs_only_where_its_module_is_carried() {
    let db = support::fresh().await;
    let init = ledgerd(
        &[
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ],
        db.env(Role::Owner),
    );
    assert!(init.status.success(), "{}", said(&init));
    for module in ["customers", "sales", "stock"] {
        let out = ledgerd(
            &["pack", "install", &domain_pack(module)],
            db.env(Role::Owner),
        );
        if carried().contains(&module) {
            assert_eq!(out.status.code(), Some(0), "{module}: {}", said(&out));
            assert!(
                said(&out).contains("\"state\":\"installed\""),
                "{}",
                said(&out)
            );
        } else {
            assert_eq!(out.status.code(), Some(4), "{module}: {}", said(&out));
            assert!(
                said(&out).contains("pack.no-module")
                    && said(&out).contains(&format!("module {module}")),
                "{}",
                said(&out)
            );
        }
    }
}

/// The job kinds of this build: a word that is none is refused, naming the kinds there are, the core's among them.
#[test]
fn a_job_kind_is_named_among_the_build_s() {
    let out = ledgerd(&["job", "run", "nonesuch"], Vec::new());
    assert_eq!(out.status.code(), Some(2), "{}", said(&out));
    assert!(
        said(&out).contains("expire, follow-up, reconcile, clear-imports, verify"),
        "{}",
        said(&out)
    );
}
