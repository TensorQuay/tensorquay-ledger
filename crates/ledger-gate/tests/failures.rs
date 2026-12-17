//! Tests of failures (milestone M4, task 7: GAT-024 the statement time limit, GAT-025 the database away). Written before
//! the code, from `docs/design/m4-gate-tql.md`, section 6.4 ("Task 7 in detail").
//!
//! As these tests use them:
//!   Every transaction the gate opens has a statement time limit: 10 seconds, or what `Gate::with_statement_timeout`
//!   gives. Past it the reply is `error`, retry true, exit 1, and nothing is written; the same key later commits.
//!   A request whose database cannot be reached is answered `error`, retry true, exit 1; nothing is kept to send later.

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;
use std::time::{Duration, Instant};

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
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text",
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
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn accounts(g: &Gate) {
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
}

fn cash(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

async fn events_with_key(db: &TestDb, key: &str) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event where idempotency_key = $1")
        .bind(key)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn cash_balance(db: &TestDb) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id where a.code = 'CASH'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

fn owner() -> Principal {
    Principal {
        actor: "owner".into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

fn retryable_error(reply: &Reply) {
    assert_eq!(reply.exit_code(), 1, "{reply:?}");
    let error = reply.error_body().unwrap();
    assert_eq!(error.code, ErrorCode::Error, "{reply:?}");
    assert!(error.retry, "it may be retried: {reply:?}");
}

#[tokio::test]
async fn the_statement_time_limit_is_ten_seconds_unless_the_gate_is_given_another() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let mut tx = g.session(&owner()).await.unwrap();
    let limit: String = sqlx::query_scalar("show statement_timeout")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(limit, "10s");
    drop(tx);
    let quick = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_statement_timeout(Duration::from_millis(250));
    let mut tx = quick.session(&owner()).await.unwrap();
    let limit: String = sqlx::query_scalar("show statement_timeout")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(limit, "250ms");
}

#[tokio::test]
async fn gat_024_a_command_past_the_time_limit_is_an_error_that_may_be_retried_and_writes_nothing()
{
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_statement_timeout(Duration::from_millis(300));
    accounts(&g).await;
    let before = cash_balance(&db).await;
    // another writer holds the event table: reads go on, but the command's event must wait
    let mut other = db.owner.begin().await.unwrap();
    sqlx::query("lock table kernel.event in exclusive mode")
        .execute(&mut *other)
        .await
        .unwrap();
    let started = Instant::now();
    let reply = tokio::time::timeout(
        Duration::from_secs(5),
        g.run("journal.post", &request(cash(1_000)), Some("t1"), false),
    )
    .await
    .expect("the limit ends the wait, not the test");
    let took = started.elapsed();
    other.rollback().await.unwrap();
    retryable_error(&reply);
    assert!(
        took >= Duration::from_millis(250),
        "it waited for its limit: {took:?}"
    );
    assert_eq!(events_with_key(&db, "t1").await, 0, "nothing written");
    assert_eq!(cash_balance(&db).await, before);
    // the same key, now that the table is free, commits once
    let again = g
        .run("journal.post", &request(cash(1_000)), Some("t1"), false)
        .await;
    assert!(again.is_ok(), "{again:?}");
    assert_eq!(events_with_key(&db, "t1").await, 1);
    assert_eq!(cash_balance(&db).await - before, 1_000);
}

#[tokio::test]
async fn gat_025_the_database_away_is_an_error_that_may_be_retried_and_nothing_is_queued() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    accounts(&g).await;
    let before = cash_balance(&db).await;
    // the service's connections are gone
    db.app.close().await;
    let reply = g
        .run("journal.post", &request(cash(1_000)), Some("a1"), false)
        .await;
    retryable_error(&reply);
    let read = g.read("balance.list", &Map::new()).await;
    retryable_error(&read);
    // nothing was kept to send later
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(events_with_key(&db, "a1").await, 0);
    assert_eq!(cash_balance(&db).await, before);
}
