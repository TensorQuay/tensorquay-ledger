//! The chain verified in parts (milestone M6, task 8a). Written before the code, from
//! `docs/design/m6-foundation-exit.md`, "Task 8a in detail". Task 8 found the nightly verification of a busy shop's
//! chain refused by the commands' 10 s statement limit at 8,161 events: a year (about 200,000) cannot be checked in
//! one statement under any limit a command should have.
//!
//! As these tests use it:
//!   `kernel.verify_chain_part(business, after_seq, prev_hash, switched, max_events)` checks up to `max_events` events
//!   after `after_seq`. The nightly job calls it part by part, each part its own statement, up to the last event at
//!   the job's start (`Gate::with_verify_part`, 20,000 by default). The answer is the same as one statement's, with
//!   the number of parts.

use ledger_api::{CommandRequest, Reply};
use ledger_gate::Gate;
use ledger_gate::jobs::{JobKind, JobRun};
use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect};
use serde_json::{Map, Value, json};
use sqlx::Row;

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn business(db: &TestDb) {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Busy Shoes', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
        .bind(&id)
        .execute(&db.owner)
        .await
        .unwrap();
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply: Reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// Thirty events: two accounts, then sales.
async fn events(g: &Gate) {
    ok(
        g,
        "account.add",
        json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"}),
        "cash",
    )
    .await;
    ok(g, "account.add", json!({"code": "SALES", "name": "Sales", "kind": "money", "currency": "SGD", "allow_negative": true}), "sales").await;
    for n in 0..28 {
        ok(
            g,
            "journal.post",
            json!({"kind": "money", "lines": [
            {"account": "CASH", "amount_minor": 100 + n, "currency": "SGD"},
            {"account": "SALES", "amount_minor": -(100 + n), "currency": "SGD"}]}),
            &format!("sale-{n}"),
        )
        .await;
    }
}

async fn verify(g: &Gate) -> Value {
    match g.run_job(JobKind::Verify, "test").await.unwrap() {
        JobRun::Ran {
            status, outcome, ..
        } => {
            assert_eq!(status, "done", "{outcome}");
            outcome
        }
        JobRun::Busy => panic!("busy"),
    }
}

async fn whole(g: &Gate) -> Value {
    g.read("audit.verify", &Map::new())
        .await
        .result_value()
        .unwrap()
        .clone()
}

/// As the database's administrator, with every check off: change history.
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
async fn a_chain_verified_in_parts_gives_the_answer_of_one() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_verify_part(7);
    events(&g).await;
    let one = whole(&g).await;
    let parts = verify(&g).await;
    assert_eq!(parts["ok"], true, "{parts}");
    assert_eq!(parts["events"], 30, "{parts}");
    assert_eq!(parts["events"], one["events"], "{parts} vs {one}");
    assert_eq!(parts["latest_hash"], one["latest_hash"], "{parts} vs {one}");
    assert_eq!(parts["parts"], 5, "30 events in parts of 7: {parts}");
    // the kernel's own function, part by part from the start, reaches the same hash
    let first: Value = sqlx::query_scalar(
        "select kernel.verify_chain_part(id, 0, null, false, 7) from foundation.business",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["last_seq"], 7, "{first}");
    assert_eq!(first["done"], false, "{first}");
    db.drop().await;
}

#[tokio::test]
async fn a_changed_event_in_a_later_part_is_found_and_named() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_verify_part(7);
    events(&g).await;
    tamper(
        &db,
        "update kernel.event set inputs = '{\"kind\": \"money\", \"lines\": []}' where seq = 23",
    )
    .await;
    let parts = verify(&g).await;
    assert_eq!(parts["ok"], false, "{parts}");
    assert_eq!(parts["at"], 23, "{parts}");
    assert!(
        parts["problem"].as_str().unwrap().contains("event 23"),
        "{parts}"
    );
    db.drop().await;
}

#[tokio::test]
async fn the_part_after_a_missing_event_is_not_taken_as_whole() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_verify_part(7);
    events(&g).await;
    // the first event of the third part is gone: the second part ends at 14, the third begins at 16
    tamper(&db, "delete from kernel.event where seq = 15").await;
    let parts = verify(&g).await;
    assert_eq!(parts["ok"], false, "{parts}");
    assert_eq!(parts["at"], 15, "{parts}");
    db.drop().await;
}
