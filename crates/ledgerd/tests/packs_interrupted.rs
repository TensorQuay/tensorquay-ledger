//! An install interrupted, then finished by running it again (milestone M7, task 3; case PCK-015). Written before the
//! code, from `docs/design/m7-shared-services.md`, "Task 3 in detail". The stop is a fault point of `ledgerd pack`,
//! in a build with the feature `fault-points` only: `LEDGER_FAULT_POINT=pack.after-step:<n>` aborts the process right
//! after the nth step is recorded.
#![cfg(feature = "fault-points")]

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::Manifest;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn reference(name: &str) -> String {
    format!(
        "{}/../../packs/reference/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// `ledgerd pack ...` as the schema's owner, stopping at a fault point when one is given.
fn ledgerd_pack(db: &TestDb, arguments: &[&str], fault: Option<&str>) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ledgerd"));
    command
        .arg("pack")
        .args(arguments)
        .env_clear()
        .envs(db.env(Role::Owner));
    if let Some(point) = fault {
        command.env("LEDGER_FAULT_POINT", point);
    }
    let out = command.output().unwrap();
    (
        out.status.code(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn tql(service: &Service, arguments: &[&str]) -> Value {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
    let out = Command::new(path)
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or(Value::Null)
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

#[tokio::test]
async fn pck_015_an_install_interrupted_is_finished_by_running_it_again() {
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
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    let file = reference("ref-domain-1.0.toml");

    // stopped right after its third object
    let (code, said) = ledgerd_pack(&db, &["install", &file], Some("pack.after-step:3"));
    assert_ne!(code, Some(0), "the installer is stopped mid-run: {said}");
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack_object where pack_code = 'ref-domain'"
        )
        .await,
        3
    );
    let (code, listed) = ledgerd_pack(&db, &["list"], None);
    assert_eq!(code, Some(0), "{listed}");
    let listed: Value = serde_json::from_str(listed.lines().next().unwrap()).unwrap();
    assert_eq!(listed["packs"][0]["state"], "installing", "{listed}");
    let status = tql(&service, &["status", "get"]);
    assert_eq!(
        status["result"]["packs"],
        json!([{"code": "ref-domain", "version": "1.0", "state": "installing"}]),
        "{status}"
    );

    // another file with the same code and version, meanwhile: refused, naming the digest that is installing
    let text = std::fs::read_to_string(&file).unwrap();
    let digest = Manifest::parse(&text).unwrap().digest;
    let dir = std::env::temp_dir().join(format!("ledger-pack-other-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let other = dir.join("other.toml");
    std::fs::write(&other, format!("{text}\n# another file\n")).unwrap();
    let (code, said) = ledgerd_pack(&db, &["install", other.to_str().unwrap()], None);
    assert_eq!(code, Some(4), "{said}");
    assert!(
        said.contains("installing from another file") && said.contains(&digest[..12]),
        "{said}"
    );
    std::fs::remove_dir_all(&dir).ok();

    // the same install again finishes it: what was made is a replay, the rest is made, nothing twice
    let (code, said) = ledgerd_pack(&db, &["install", &file], None);
    assert_eq!(code, Some(0), "{said}");
    let done: Value = serde_json::from_str(said.lines().next().unwrap()).unwrap();
    assert_eq!(
        done,
        json!({"pack": "ref-domain", "version": "1.0", "state": "installed", "made": 8, "already": 3})
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.pack_object where pack_code = 'ref-domain'"
        )
        .await,
        11
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where source ->> 'kind' = 'pack'"
        )
        .await,
        13,
        "the beginning, each object once, the end"
    );
    assert_eq!(tql(&service, &["audit", "verify"])["result"]["ok"], true);
    assert_eq!(
        tql(&service, &["status", "get"])["result"]["packs"][0]["state"],
        "installed"
    );
    db.drop().await;
}

#[tokio::test]
async fn pck_022_an_upgrade_interrupted_is_finished_by_running_it_again() {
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
    let (code, said) = ledgerd_pack(&db, &["install", &reference("ref-domain-1.0.toml")], None);
    assert_eq!(code, Some(0), "{said}");
    let next = reference("ref-domain-1.1.toml");
    // stopped right after its first step
    let (code, said) = ledgerd_pack(&db, &["upgrade", &next], Some("pack.after-step:1"));
    assert_ne!(code, Some(0), "the installer is stopped mid-run: {said}");
    let (_, listed) = ledgerd_pack(&db, &["list"], None);
    let listed: Value = serde_json::from_str(listed.lines().next().unwrap()).unwrap();
    assert_eq!(
        (
            listed["packs"][0]["state"].as_str(),
            listed["packs"][0]["version"].as_str()
        ),
        (Some("upgrading"), Some("1.1")),
        "{listed}"
    );
    assert_eq!(count(&db, "select count(*) from control.pack_object where pack_code = 'ref-domain' and made_by_version = '1.1'").await, 1);
    // another file of the same version, meanwhile: refused, naming the digest that is upgrading
    let text = std::fs::read_to_string(&next).unwrap();
    let dir =
        std::env::temp_dir().join(format!("ledger-pack-upgrade-other-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let other = dir.join("other.toml");
    std::fs::write(&other, format!("{text}\n# another file\n")).unwrap();
    let (code, said) = ledgerd_pack(&db, &["upgrade", other.to_str().unwrap()], None);
    assert_eq!(code, Some(4), "{said}");
    assert!(
        said.contains("upgrading")
            && said.contains("another file")
            && said.contains(&Manifest::parse(&text).unwrap().digest[..12]),
        "{said}"
    );
    std::fs::remove_dir_all(&dir).ok();
    // the same upgrade again finishes it: what was made is left alone, the rest is made
    let (code, said) = ledgerd_pack(&db, &["upgrade", &next], None);
    assert_eq!(code, Some(0), "{said}");
    let done: Value = serde_json::from_str(said.lines().next().unwrap()).unwrap();
    assert_eq!(
        (
            done["state"].as_str(),
            done["version"].as_str(),
            done["made"].as_i64()
        ),
        (Some("installed"), Some("1.1"), Some(2)),
        "{done}"
    );
    assert_eq!(count(&db, "select count(*) from control.pack_object where pack_code = 'ref-domain' and retired_event_id is null").await, 14);
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where source ->> 'ref' = 'ref-domain@1.1'"
        )
        .await,
        5,
        "the beginning, each new object once, the end"
    );
    db.drop().await;
}
