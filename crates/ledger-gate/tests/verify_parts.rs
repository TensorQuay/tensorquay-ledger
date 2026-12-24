//! The chain verified in parts (milestone M6, task 8a). Written before the code, from
//! `docs/design/m6-foundation-exit.md`, "Task 8a in detail". Task 8 found the nightly verification of a busy shop's
//! chain refused by the commands' 10 s statement limit at 8,161 events: a year (about 200,000) cannot be checked in
//! one statement under any limit a command should have.
//!
//! As these tests use it:
//!   `kernel.verify_chain_part(business, after_seq, prev_hash, form_reached, max_events)` checks up to `max_events` events
//!   after `after_seq`. The nightly job calls it part by part, each part its own statement, up to the last event at
//!   the job's start (`Gate::with_verify_part`, 2,000 by default). The answer is the same as one statement's, with
//!   the number of parts.

use ledger_api::{CommandRequest, Reply};
use ledger_gate::Gate;
use ledger_gate::jobs::JobRun;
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
    match g.run_job("verify", "test").await.unwrap() {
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

/// Connections of a role, at most this many.
async fn connections(db: &TestDb, role: Role, most: u32) -> sqlx::PgPool {
    let values = db.env(role);
    let settings = Settings::from_lookup(role, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    connect(&settings, most).await.unwrap()
}

/// As the database's administrator, with every check off: change history.
async fn tamper(db: &TestDb, sql: &'static str) {
    let admin = connections(db, Role::Admin, 1).await;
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
    // whoever asks gets it in parts too, and learns how long it took
    assert_eq!(one["parts"], 5, "{one}");
    assert!(one["took_ms"].is_u64(), "{one}");
    // the kernel's own function, part by part from the start, reaches the same hash
    let first: Value = sqlx::query_scalar(
        "select kernel.verify_chain_part(id, 0, null, 0, 7) from foundation.business",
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

/// As the owner of the functions: every event takes 30 ms longer to check, as in a shop far bigger than this one.
async fn slowly(db: &TestDb) {
    let slow: String = sqlx::query_scalar(
        "select replace(pg_get_functiondef('kernel.event_fault(kernel.event)'::regprocedure), 'begin', 'begin perform pg_catalog.pg_sleep(0.03);')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(slow))
        .execute(&db.owner)
        .await
        .unwrap();
}

/// A person's `audit.verify` doesn't end at the time limit of a statement: no part of it takes long, however big the shop. Here
/// the whole takes far longer than the limit, and each part far less.
#[tokio::test]
async fn a_verification_somebody_asks_for_outlasts_the_statement_limit() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_verify_part(1);
    events(&g).await;
    slowly(&db).await;
    let g = g.with_statement_timeout(std::time::Duration::from_millis(500));
    let said = whole(&g).await;
    assert_eq!(said["ok"], true, "{said}");
    assert!(said["took_ms"].as_u64().unwrap() > 800, "{said}");
    db.drop().await;
}

/// One verification at a time: it takes minutes in a big shop, and a client that gave up asks again. Whoever comes second waits,
/// without a connection of the service's few, and gets an answer of their own; a sale in between goes through.
#[tokio::test]
async fn two_verifications_asked_for_at_once_go_one_after_the_other() {
    let db = TestDb::fresh().await;
    business(&db).await;
    // eight connections, as the service has: the tests' own few would make them wait for each other
    let app = connections(&db, Role::App, 8).await;
    let g = Gate::open(app.clone()).await.unwrap().with_verify_part(1);
    events(&g).await;
    slowly(&db).await;
    let done = std::sync::atomic::AtomicBool::new(false);
    let both = async {
        let answers = tokio::join!(whole(&g), whole(&g), verify(&g));
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        answers
    };
    // how many are at work at any moment, in the database's own words: only its administrator sees what others run
    let admin = connections(&db, Role::Admin, 1).await;
    let watched = async {
        let mut most = 0_i64;
        while !done.load(std::sync::atomic::Ordering::Relaxed) {
            let now: i64 = sqlx::query_scalar(
                "select count(*) from pg_stat_activity where datname = current_database() and state <> 'idle' \
                    and query like 'select kernel.verify_%'",
            )
            .fetch_one(&admin)
            .await
            .unwrap();
            most = most.max(now);
        }
        most
    };
    let sale = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let entry = json!({"kind": "money", "lines": [{"account": "CASH", "amount_minor": 1, "currency": "SGD"},
                                                      {"account": "SALES", "amount_minor": -1, "currency": "SGD"}]});
        ok(&g, "journal.post", entry, "in-between").await;
        assert!(
            !done.load(std::sync::atomic::Ordering::Relaxed),
            "the sale did not wait"
        );
    };
    let ((one, two, night), most, ()) = tokio::join!(both, watched, sale);
    for said in [&one, &two, &night] {
        assert_eq!(said["ok"], true, "{said}");
    }
    assert_eq!(most, 1, "verifications at work at one moment");
    app.close().await;
    admin.close().await;
    db.drop().await;
}
