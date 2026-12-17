//! Tests that need the fault points (milestone M4, task 7: GAT-022, all or nothing). Built only with the feature
//! `fault-points`: `cargo test -p ledger-gate --features fault-points --test fault_points`. Written before the code,
//! from `docs/design/m4-gate-tql.md`, section 6.4 ("Task 7 in detail").
//!
//! As these tests use them:
//!   `Gate::with_fault_point("second-entry")`: after a journal's entry, the same transaction posts a second entry whose
//!   lines do not balance. The kernel refuses it (exit 2), and nothing of the first entry is written.
#![cfg(feature = "fault-points")]

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use sqlx::Row;

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn shop(db: &TestDb) -> Gate {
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
    let g = Gate::open(db.app.clone()).await.unwrap();
    for code in ["CASH", "SALES"] {
        let reply = g
            .run(
                "account.add",
                &request(json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true})),
                Some(code),
                false,
            )
            .await;
        assert!(reply.is_ok(), "{reply:?}");
    }
    g
}

fn cash(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

async fn counts(db: &TestDb) -> (i64, i64, i64) {
    let row = sqlx::query(
        "select (select count(*) from kernel.event where command = 'journal.post'), \
                (select count(*) from kernel.entry), \
                (select coalesce(sum(abs(amount_posted_minor)), 0)::bigint from kernel.balance)",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1), row.get(2))
}

#[tokio::test]
async fn gat_022_a_plan_of_two_entries_the_second_unbalanced_writes_nothing_of_the_first() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await.with_fault_point("second-entry");
    let before = counts(&db).await;
    let reply = g
        .run("journal.post", &request(cash(1_000)), Some("j1"), false)
        .await;
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    assert_eq!(
        reply.error_body().unwrap().code,
        ErrorCode::Refused,
        "{reply:?}"
    );
    assert_eq!(counts(&db).await, before, "nothing of the first entry");
}

#[tokio::test]
async fn without_its_point_the_same_gate_commits() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let reply = g
        .run("journal.post", &request(cash(1_000)), Some("j1"), false)
        .await;
    assert!(reply.is_ok(), "{reply:?}");
}
