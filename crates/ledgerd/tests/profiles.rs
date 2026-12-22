//! A company profile through `tql` and the running service (milestone M7, task 7a: P1-08, "a second branch is set up
//! from an exported profile"). Written before the code, from `docs/design/m7-shared-services.md`, "Task 7 in detail".

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

fn reference(name: &str) -> String {
    format!(
        "{}/../../packs/reference/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn tql(service: &Service, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
    )
}

fn tql_ok(service: &Service, arguments: &[&str]) -> Value {
    let (code, said) = tql(service, arguments);
    assert_eq!(code, 0, "{arguments:?}: {said}");
    said["result"].clone()
}

/// A business of the name given, with the reference domain pack installed when `with_pack`; its service, signed in as
/// the owner.
async fn business(db: &TestDb, name: &str, with_pack: bool) -> Service {
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["init", "--business", name, "--time-zone", "Asia/Singapore"])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    if with_pack {
        let pack = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(["pack", "install", &reference("ref-domain-1.0.toml")])
            .env_clear()
            .envs(db.env(Role::Owner))
            .output()
            .unwrap();
        assert!(
            pack.status.success(),
            "{}",
            String::from_utf8_lossy(&pack.stderr)
        );
    }
    let mut service = Service::start(db);
    service.credential = db.credential("owner").await;
    service
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

/// A folder of the test's own.
fn folder(name: &str) -> PathBuf {
    let folder =
        std::env::temp_dir().join(format!("ledgerd-profile-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// The first business's set-up, by hand through `tql`.
fn set_up(service: &Service) {
    for words in [
        "unit add --code RETAIL --name Retail",
        "unit add --code SHOP-1 --name Bugis --under RETAIL",
        "role add --code cashier --name Cashier",
        "permission set --role cashier --resource group:journal --scope unit",
        "permission set --role people-clerk --resource group:master-data --scope all",
        "field add --record-type party --name tier --data-type choice --allowed-values gold,silver",
        "account add --code TILL --name Till --kind money --currency SGD",
        "measure define --code avg_line --expression amount_total/line_count",
    ] {
        let arguments: Vec<&str> = words.split(' ').collect();
        tql_ok(service, &arguments);
    }
    tql_ok(
        service,
        &[
            "rule",
            "set",
            "--code",
            "big.post",
            "--applies-to",
            "group:journal",
            "--effect",
            "approval",
            "--condition",
            "amount > 500.00",
            "--currency",
            "SGD",
            "--roles",
            "manager",
        ],
    );
}

/// The set-up a business's export holds, without its header.
fn set_up_of(service: &Service) -> Value {
    let mut profile = tql_ok(service, &["profile", "export"])["profile"].clone();
    profile.as_object_mut().unwrap().remove("profile");
    profile
}

/// P1-08: a second business is set up from the first's exported profile, and the two set-ups are the same. Applied
/// again, every step is a replay.
#[tokio::test]
async fn set_005_a_second_business_is_set_up_from_the_first_s_profile() {
    let first_db = support::fresh().await;
    let first = business(&first_db, "Bugis Shoes", true).await;
    set_up(&first);
    let file = folder("first").join("bugis.toml");
    let file = file.to_str().unwrap();
    let written = tql_ok(&first, &["profile", "export", "--file", file]);
    assert_eq!(written["file"], file);
    let text = std::fs::read_to_string(file).unwrap();
    assert!(
        text.contains("[profile]") && text.contains("[[units]]") && text.contains("ref-domain"),
        "{text}"
    );
    assert!(!text.contains("owner"), "no person: {text}");

    let second_db = support::fresh().await;
    let second = business(&second_db, "Bugis Shoes Orchard", true).await;
    let applied = tql_ok(&second, &["profile", "apply", file, "--key", "apply-1"]);
    assert_eq!(applied["name"], "Bugis Shoes");
    let steps = applied["steps"].as_i64().unwrap();
    assert_eq!(
        json!([applied["made"], applied["replayed"]]),
        json!([steps, 0])
    );
    assert_eq!(
        set_up_of(&second),
        set_up_of(&first),
        "the two set-ups are the same"
    );
    // each step is the person's own command, with the profile's key
    let keyed = count(
        &second_db,
        "select count(*) from kernel.event where idempotency_key like 'profile:%'",
    )
    .await;
    assert_eq!(keyed, steps);
    // applied again: every step a replay
    let again = tql_ok(&second, &["profile", "apply", file, "--key", "apply-2"]);
    assert_eq!(json!([again["made"], again["replayed"]]), json!([0, steps]));
    assert_eq!(
        count(
            &second_db,
            "select count(*) from kernel.event where idempotency_key like 'profile:%'"
        )
        .await,
        steps
    );
    first_db.drop().await;
    second_db.drop().await;
}

/// A dry run makes nothing; a profile whose pack is not installed is refused before any step; so is one with an object that
/// the business has and that is another thing (M8: it stopped at that step, the ones before it made).
#[tokio::test]
async fn set_006_a_profile_applied_as_a_dry_run_without_its_pack_or_refused_before_it_begins() {
    let first_db = support::fresh().await;
    let first = business(&first_db, "Bugis Shoes", true).await;
    set_up(&first);
    let file = folder("refusals").join("bugis.toml");
    let file = file.to_str().unwrap();
    tql_ok(&first, &["profile", "export", "--file", file]);
    let units = "select count(*) from foundation.org_unit";

    // a dry run
    let dry_db = support::fresh().await;
    let dry = business(&dry_db, "Dry", true).await;
    let before = count(&dry_db, units).await;
    let (code, said) = tql(&dry, &["profile", "apply", file, "--dry-run"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(said["type"], "preview", "{said}");
    assert_eq!(
        count(&dry_db, units).await,
        before,
        "a dry run makes nothing"
    );

    // without its pack
    let bare_db = support::fresh().await;
    let bare = business(&bare_db, "Bare", false).await;
    let (code, said) = tql(&bare, &["profile", "apply", file]);
    assert_eq!(code, 4, "{said}");
    let message = said["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("ref-domain") && message.contains("not installed"),
        "{said}"
    );
    assert_eq!(count(&bare_db, units).await, 1, "only the root");

    // a role of the same code that is for agents: nothing is made
    let taken_db = support::fresh().await;
    let taken = business(&taken_db, "Taken", true).await;
    tql_ok(
        &taken,
        &[
            "role",
            "add",
            "--code",
            "cashier",
            "--name",
            "Till robot",
            "--for-kind",
            "agent",
        ],
    );
    let (code, said) = tql(&taken, &["profile", "apply", file]);
    assert_ne!(code, 0, "{said}");
    let message = said["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("nothing was made: role [cashier]"),
        "{said}"
    );
    assert_eq!(
        count(&taken_db, units).await,
        1,
        "only the root: it was looked at before the first step"
    );
    for db in [first_db, dry_db, bare_db, taken_db] {
        db.drop().await;
    }
}
