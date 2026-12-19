//! M6's exit test, the parts not yet shown through `tql` and the real service (milestone M6, task 10;
//! `m6-foundation-exit.md`, section 1): the nightly jobs as an operator sees them. A tampered balance is found and raised
//! as a task, and clean data writes nothing (JOB-001, JOB-005). A hold past its time expires as an event of the job
//! (JOB-002, JOB-006). The nightly verification records the latest hash (JOB-003). The rest of the exit test is shown
//! where each task proved it (`verification/M6/SUMMARY.md`). Written before the run it checks.

use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect};
use serde_json::Value;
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

fn tql(service: &Service, arguments: &[&str]) -> Value {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    assert!(out.status.success(), "tql {arguments:?}: {reply}");
    reply["result"].clone()
}

/// `ledgerd job run <kind>`, as the operator runs it, signed in as the service's role.
fn job(db: &TestDb, kind: &str) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["job", "run", kind])
        .env_clear()
        .envs(db.env(Role::App))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "job run {kind}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stdout)))
}

fn last_event(service: &Service) -> i64 {
    tql(service, &["status", "get"])["last_event"]["seq"]
        .as_i64()
        .unwrap_or_default()
}

/// As the database's administrator, with every check off: what someone with every key could do anyway.
async fn tamper(db: &TestDb, sql: &'static str) {
    let values = db.env(Role::Admin);
    let settings = Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    let admin = connect(&settings, 1).await.unwrap();
    let mut tx = admin.begin().await.unwrap();
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(sql).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    admin.close().await;
}

#[tokio::test]
async fn m6_exit_the_nightly_jobs_through_tql() {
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
    for (code, kind) in [
        ("LOC-SHOP", "quantity"),
        ("BND-SUPPLIERS", "boundary"),
        ("BND-CUSTOMERS", "boundary"),
    ] {
        tql(
            &service,
            &[
                "account", "add", "--code", code, "--name", code, "--kind", kind, "--key", code,
            ],
        );
    }
    tql(
        &service,
        &[
            "item",
            "add",
            "--code",
            "SHOE",
            "--name",
            "Shoe",
            "--variant",
            "sku=SHOE-38",
            "--key",
            "shoe",
        ],
    );
    tql(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--line",
            "account=LOC-SHOP,sku=SHOE-38,quantity=10",
            "--line",
            "account=BND-SUPPLIERS,sku=SHOE-38,quantity=-10",
            "--key",
            "receipt",
        ],
    );

    // JOB-005: clean data, a reconciliation writes nothing
    let before = last_event(&service);
    let clean = job(&db, "reconcile");
    assert_eq!(clean["status"], "done", "{clean}");
    assert_eq!(
        last_event(&service),
        before,
        "a clean reconciliation writes no event"
    );
    assert_eq!(
        tql(&service, &["task", "list"])["tasks"],
        serde_json::json!([])
    );

    // JOB-001: a balance changed outside the ledger is found and raised as a task, once
    tamper(
        &db,
        "update kernel.balance set quantity_posted = quantity_posted + 1 \
                  where account_id = (select id from kernel.account where code = 'LOC-SHOP')",
    )
    .await;
    let found = job(&db, "reconcile");
    assert_eq!(found["status"], "done", "{found}");
    let tasks = tql(&service, &["task", "list"])["tasks"].clone();
    let tasks = tasks.as_array().unwrap();
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    assert_eq!(tasks[0]["kind"], "reconcile", "{tasks:?}");
    assert!(
        tasks[0]["sentence"].as_str().unwrap().contains("LOC-SHOP"),
        "{tasks:?}"
    );
    let events =
        tql(&service, &["event", "list", "--after", &before.to_string()])["events"].clone();
    let report = events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["command"] == "reconcile.report")
        .cloned();
    assert_eq!(
        report.as_ref().map(|e| e["actor"].clone()),
        Some("job".into()),
        "{events}"
    );
    job(&db, "reconcile");
    assert_eq!(
        tql(&service, &["task", "list"])["tasks"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "raised once, not again"
    );

    // JOB-003: the nightly verification records the latest hash
    let verified = job(&db, "verify");
    assert_eq!(verified["status"], "done", "{verified}");
    let whole = tql(&service, &["audit", "verify"]);
    let status = tql(&service, &["status", "get"]);
    assert_eq!(status["last_verification"]["ok"], true, "{status}");
    assert_eq!(
        status["last_verification"]["latest_hash"], verified["outcome"]["latest_hash"],
        "{status}"
    );
    assert_eq!(whole["ok"], true, "{whole}");
    assert!(
        whole["events"].as_i64().unwrap() > verified["outcome"]["events"].as_i64().unwrap(),
        "the checkpoint itself is an event after what it verified: {whole} {verified}"
    );

    // an event changed behind the ledger's back: the verification names it, and the status says where and why
    tamper(
        &db,
        "update kernel.event set inputs = inputs || '{\"note\": \"changed\"}' where seq = 3",
    )
    .await;
    let broken = job(&db, "verify");
    assert_eq!(broken["outcome"]["ok"], false, "{broken}");
    let status = tql(&service, &["status", "get"]);
    assert_eq!(status["last_verification"]["ok"], false, "{status}");
    assert_eq!(status["last_verification"]["at_event"], 3, "{status}");
    assert!(
        status["last_verification"]["problem"]
            .as_str()
            .unwrap_or_default()
            .contains("event 3"),
        "{status}"
    );

    // JOB-002, JOB-006: a hold past its time expires as an event of the job, and what it reserved is free again
    tql(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--pending",
            "true",
            "--expires-at",
            "2020-01-01T00:00:00Z",
            "--line",
            "account=BND-CUSTOMERS,sku=SHOE-38,quantity=4",
            "--line",
            "account=LOC-SHOP,sku=SHOE-38,quantity=-4",
            "--key",
            "hold-1",
        ],
    );
    let reserved = tql(&service, &["balance", "list", "--account", "LOC-SHOP"]);
    assert_eq!(
        reserved["balances"][0]["pending_out"], "4.0000",
        "{reserved}"
    );
    let seq = last_event(&service);
    let expired = job(&db, "expire");
    assert_eq!(expired["status"], "done", "{expired}");
    let events = tql(&service, &["event", "list", "--after", &seq.to_string()])["events"].clone();
    let void = events
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["command"] == "hold.void")
        .cloned()
        .unwrap_or_else(|| panic!("no hold.void after {seq}: {events}"));
    assert_eq!(void["actor"], "job", "{void}");
    let free = tql(&service, &["balance", "list", "--account", "LOC-SHOP"]);
    assert_eq!(free["balances"][0]["pending_out"], "0.0000", "{free}");
    db.drop().await;
}
