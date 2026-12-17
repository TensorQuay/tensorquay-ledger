//! Tests of the feed (milestone M2, task 7: cases EVT-012, EVT-015), through the gate. Written before the code.
//!
//! As these tests use it:
//!   event.list {after?, limit?, wait?}   the events numbered after `after`, in order, at most `limit` (100 when not
//!                                        given); with `wait` (seconds, at most 30) and nothing yet, it waits for the
//!                                        next event or the end of the time, whichever comes first. It writes nothing.

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn gate(db: &TestDb) -> Gate {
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
    Gate::open(db.app.clone()).await.unwrap()
}

async fn add_account(g: &Gate, code: &str) {
    let reply = g
        .run(
            "account.add",
            &request(json!({"code": code, "name": code, "kind": "quantity"})),
            Some(code),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
}

async fn list(g: &Gate, inputs: Value) -> ledger_api::Reply {
    let inputs: Map<String, Value> = inputs.as_object().cloned().unwrap_or_default();
    g.read("event.list", &inputs).await
}

fn seqs(reply: &ledger_api::Reply) -> Vec<i64> {
    reply.result_value().unwrap()["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["seq"].as_i64().unwrap())
        .collect()
}

#[tokio::test]
async fn evt_015_the_events_after_a_number_in_order() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for n in 1..=5 {
        add_account(&g, &format!("A{n}")).await;
    }
    let after_two = list(&g, json!({"after": 2})).await;
    assert!(after_two.is_ok(), "{after_two:?}");
    assert_eq!(seqs(&after_two), [3, 4, 5]);
    let third = &after_two.result_value().unwrap()["events"][0];
    assert_eq!(third["command"], "account.add");
    assert_eq!(third["key"], "A3");
    assert_eq!(third["actor"], "owner");
    assert!(
        third["hash"].as_str().is_some_and(|h| h.len() == 128),
        "a SHA-512 since migration 0023: {third}"
    );
    assert_eq!(
        third["hash_alg"], "sha512",
        "the feed names each hash's algorithm"
    );
    assert!(third["recorded_at"].is_string());
    assert_eq!(
        seqs(&list(&g, json!({})).await),
        [1, 2, 3, 4, 5],
        "from the start when no number is given"
    );
    assert_eq!(
        seqs(&list(&g, json!({"after": 1, "limit": 2})).await),
        [2, 3],
        "at most the limit"
    );
    assert!(
        seqs(&list(&g, json!({"after": 5})).await).is_empty(),
        "nothing after the last"
    );
    let events: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(events, 5, "reading wrote nothing");
}

#[tokio::test]
async fn evt_015_the_wait_returns_with_the_new_event() {
    let db = TestDb::fresh().await;
    let g = Arc::new(gate(&db).await);
    add_account(&g, "A1").await;
    let waiter = {
        let g = Arc::clone(&g);
        tokio::spawn(async move {
            let started = Instant::now();
            let reply = list(&g, json!({"after": 1, "wait": 10})).await;
            (reply, started.elapsed())
        })
    };
    tokio::time::sleep(Duration::from_millis(800)).await;
    add_account(&g, "A2").await;
    let (reply, took) = waiter.await.unwrap();
    assert_eq!(seqs(&reply), [2], "{reply:?}");
    assert!(
        took >= Duration::from_millis(700),
        "it waited for the event: {took:?}"
    );
    assert!(
        took < Duration::from_secs(5),
        "and returned soon after it came: {took:?}"
    );
}

#[tokio::test]
async fn a_wait_with_nothing_new_ends_at_its_time() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    add_account(&g, "A1").await;
    let started = Instant::now();
    let reply = list(&g, json!({"after": 1, "wait": 1})).await;
    let took = started.elapsed();
    assert!(reply.is_ok(), "{reply:?}");
    assert!(seqs(&reply).is_empty());
    assert!(
        took >= Duration::from_millis(900) && took < Duration::from_secs(3),
        "{took:?}"
    );
    // refused at once: were it taken, it would wait an hour, so the test gives it five seconds
    let too_long = tokio::time::timeout(
        Duration::from_secs(5),
        list(&g, json!({"after": 1, "wait": 3600})),
    )
    .await
    .expect("a wait of an hour is refused at once, not waited");
    assert_eq!(
        too_long.error_body().unwrap().code,
        ErrorCode::Invalid,
        "a wait is at most 30 seconds: {too_long:?}"
    );
    let too_many = list(&g, json!({"limit": 100000})).await;
    assert_eq!(
        too_many.error_body().unwrap().code,
        ErrorCode::Invalid,
        "a page is at most 1000: {too_many:?}"
    );
}

#[tokio::test]
async fn evt_012_a_hundred_commits_at_once_are_numbered_1_to_100() {
    let db = TestDb::fresh().await;
    let g = Arc::new(gate(&db).await);
    let mut callers = tokio::task::JoinSet::new();
    for n in 0..100 {
        let g = Arc::clone(&g);
        callers.spawn(async move { add_account(&g, &format!("B{n:03}")).await });
    }
    callers.join_all().await;
    let seqs: Vec<i64> = sqlx::query_scalar("select seq from kernel.event order by seq")
        .fetch_all(&db.owner)
        .await
        .unwrap();
    assert_eq!(
        seqs,
        (1..=100).collect::<Vec<i64>>(),
        "no gap and no repeat"
    );
    let listed = list(&g, json!({"limit": 1000})).await;
    assert_eq!(
        listed.result_value().unwrap()["events"]
            .as_array()
            .unwrap()
            .len(),
        100
    );
}
