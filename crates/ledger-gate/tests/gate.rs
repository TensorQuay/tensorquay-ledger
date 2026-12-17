//! Tests of the gate (milestone M1, task 5): cases GAT-001 to GAT-005, EVT-002, EVT-003 and KER-009, through the gate
//! as the service will use it. Written before the code.
//!
//! The gate, as these tests use it:
//!   Gate::open(pool) finds the one business of the database.
//!   gate.registry() describes the commands and the reads.
//!   gate.run(command, &request, key, dry_run) -> Reply   (a command; `key` is the Idempotency-Key)
//!   gate.read(name, &inputs) -> Reply                    (a read: it writes nothing)

use ledger_api::{CommandRequest, ErrorCode, ReplyKind};
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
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

/// A database with the business and its owner, and a gate on it as the service role.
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

/// The accounts and the shoes of `shop-tiny`, through the gate, with five on the shop floor.
async fn shop(g: &Gate) {
    for (code, kind, currency) in [
        ("LOC-BUGIS", "quantity", None),
        ("BND-CUSTOMERS", "boundary", None),
        ("BND-SUPPLIERS", "boundary", None),
        ("CASH", "money", Some("SGD")),
        ("SALES", "money", Some("SGD")),
    ] {
        let mut inputs = json!({"code": code, "name": code, "kind": kind});
        if let Some(currency) = currency {
            inputs["currency"] = json!(currency);
        }
        let reply = g
            .run(
                "account.add",
                &request(inputs),
                Some(&format!("add-{code}")),
                false,
            )
            .await;
        assert!(reply.is_ok(), "{reply:?}");
    }
    let reply = g
        .run(
            "item.add",
            &request(json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}, {"sku": "SHOE-39-BLK"}]})),
            Some("add-SHOE"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    let reply = g
        .run(
            "journal.post",
            &request(receive(5)),
            Some("receive-5"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
}

fn receive(n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": n.to_string()},
        {"account": "BND-SUPPLIERS", "sku": "SHOE-38-BLK", "quantity": (-n).to_string()}
    ]})
}

fn sell(n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
        {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": n.to_string()}
    ]})
}

async fn on_hand(g: &Gate) -> String {
    let mut inputs = Map::new();
    inputs.insert("account".into(), json!("LOC-BUGIS"));
    let reply = g.read("balance.list", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    let rows = reply.result_value().unwrap()["balances"]
        .as_array()
        .unwrap()
        .clone();
    rows.iter()
        .find(|row| row["sku"] == "SHOE-38-BLK")
        .map(|row| row["quantity"].as_str().unwrap().to_string())
        .unwrap_or_else(|| "0".into())
}

async fn state(g: &Gate) -> String {
    let reply = g.read("state.hash", &Map::new()).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap()["hash"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0)
}

#[tokio::test]
async fn the_registry_names_the_three_commands_and_the_two_reads() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let registry = g.registry();
    for name in ["account.add", "item.add", "journal.post"] {
        assert!(registry.command(name).is_some(), "{name}");
    }
    for name in ["balance.list", "state.hash"] {
        assert!(registry.read(name).is_some(), "{name}");
    }
    let lines = registry
        .command("journal.post")
        .unwrap()
        .inputs
        .iter()
        .find(|i| i.name == "lines")
        .unwrap();
    assert!(lines.required);
    assert!(lines.fields.iter().any(|f| f.name == "quantity"));
}

#[tokio::test]
async fn gat_001_a_dry_run_writes_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let before = state(&g).await;
    let (events_before, hand_before) = (events(&db).await, on_hand(&g).await);
    let reply = g
        .run("journal.post", &request(sell(2)), Some("sell-2"), true)
        .await;
    assert_eq!(reply.kind(), ReplyKind::Preview, "{reply:?}");
    assert_eq!(state(&g).await, before, "the record is unchanged");
    assert_eq!(events(&db).await, events_before);
    assert_eq!(on_hand(&g).await, hand_before);
}

#[tokio::test]
async fn gat_002_the_commit_equals_the_preview() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let preview = g
        .run("journal.post", &request(sell(2)), Some("sell-2"), true)
        .await;
    let commit = g
        .run("journal.post", &request(sell(2)), Some("sell-2"), false)
        .await;
    assert_eq!(commit.kind(), ReplyKind::Result, "{commit:?}");
    assert_eq!(
        preview.result_value().unwrap()["balances"],
        commit.result_value().unwrap()["balances"],
        "the balances after the preview are those after the commit"
    );
    assert_eq!(on_hand(&g).await, "3.0000");
}

#[tokio::test]
async fn gat_003_malformed_input_is_refused_naming_the_field() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let bad = json!({"kind": "quantity", "lines": [
        {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "two"},
        {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": "2"}
    ]});
    let reply = g
        .run("journal.post", &request(bad), Some("bad"), false)
        .await;
    let error = reply.error_body().expect("an error");
    assert_eq!(error.code, ErrorCode::Invalid);
    assert_eq!(reply.exit_code(), 4);
    assert!(error.message.contains("quantity"), "{}", error.message);

    let missing = g
        .run(
            "journal.post",
            &request(json!({"kind": "quantity"})),
            Some("missing"),
            false,
        )
        .await;
    assert_eq!(missing.error_body().unwrap().code, ErrorCode::Invalid);
    assert!(
        missing.error_body().unwrap().message.contains("lines"),
        "{missing:?}"
    );
}

#[tokio::test]
async fn gat_004_a_command_that_does_not_exist_is_invalid() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let reply = g
        .run("nonsense.do", &request(json!({})), Some("x"), false)
        .await;
    assert_eq!(reply.error_body().unwrap().code, ErrorCode::Invalid);
    assert_eq!(reply.exit_code(), 4);
    assert!(
        reply.error_body().unwrap().message.contains("nonsense.do"),
        "the refusal names the command: {reply:?}"
    );
}

#[tokio::test]
async fn the_gate_alone_refuses_what_the_kernel_would_let_through() {
    // inputs the kernel never sees or would read loosely: a name the command does not take, and a flag written as
    // a word (the database would read "yes" as true)
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let unknown = g
        .run(
            "account.add",
            &request(json!({"code": "X1", "name": "X", "kind": "quantity", "colour": "red"})),
            Some("u"),
            false,
        )
        .await;
    assert_eq!(
        unknown.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{unknown:?}"
    );
    assert!(
        unknown.error_body().unwrap().message.contains("colour"),
        "{unknown:?}"
    );
    let flag = g
        .run(
            "account.add",
            &request(
                json!({"code": "X2", "name": "X", "kind": "quantity", "allow_negative": "yes"}),
            ),
            Some("f"),
            false,
        )
        .await;
    assert_eq!(
        flag.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{flag:?}"
    );
    assert!(
        flag.error_body()
            .unwrap()
            .message
            .contains("allow_negative"),
        "{flag:?}"
    );
}

#[tokio::test]
async fn gat_005_a_dry_run_of_a_refusal_gives_the_same_refusal_as_the_commit() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let dry = g
        .run("journal.post", &request(sell(6)), Some("sell-6"), true)
        .await;
    let real = g
        .run("journal.post", &request(sell(6)), Some("sell-6"), false)
        .await;
    for reply in [&dry, &real] {
        let error = reply.error_body().expect("a refusal");
        assert_eq!(error.code, ErrorCode::Refused);
        assert_eq!(reply.exit_code(), 2);
        assert_eq!(error.rule.as_ref().unwrap().id, "account.no-negative");
        assert_eq!(error.facts["available"], "5.0000");
        assert_eq!(error.facts["asked"], "6.0000");
    }
    assert_eq!(
        dry.error_body(),
        real.error_body(),
        "the same rule and the same facts"
    );
    assert_eq!(on_hand(&g).await, "5.0000");
}

#[tokio::test]
async fn evt_002_a_repeated_key_returns_the_stored_result_and_writes_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let first = g
        .run("journal.post", &request(sell(2)), Some("sell-2"), false)
        .await;
    let count = events(&db).await;
    let again = g
        .run("journal.post", &request(sell(2)), Some("sell-2"), false)
        .await;
    assert!(again.is_replayed(), "{again:?}");
    assert_eq!(again.result_value(), first.result_value());
    assert_eq!(events(&db).await, count, "nothing written");
    assert_eq!(on_hand(&g).await, "3.0000");
}

#[tokio::test]
async fn evt_003_a_key_reused_with_other_inputs_is_a_conflict_and_writes_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    g.run("journal.post", &request(sell(2)), Some("sell-2"), false)
        .await;
    let count = events(&db).await;
    let reply = g
        .run("journal.post", &request(sell(1)), Some("sell-2"), false)
        .await;
    assert_eq!(reply.error_body().unwrap().code, ErrorCode::Conflict);
    assert_eq!(reply.exit_code(), 6);
    assert_eq!(events(&db).await, count);
    assert_eq!(on_hand(&g).await, "3.0000");
}

#[tokio::test]
async fn ker_009_an_account_that_does_not_exist_is_invalid_and_named() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let lines = json!({"kind": "quantity", "lines": [
        {"account": "LOC-NOWHERE", "sku": "SHOE-38-BLK", "quantity": "-1"},
        {"account": "BND-CUSTOMERS", "sku": "SHOE-38-BLK", "quantity": "1"}
    ]});
    let reply = g
        .run("journal.post", &request(lines), Some("nowhere"), false)
        .await;
    let error = reply.error_body().unwrap();
    assert_eq!(error.code, ErrorCode::Invalid);
    assert_eq!(reply.exit_code(), 4);
    assert!(error.message.contains("LOC-NOWHERE"), "{}", error.message);
}

#[tokio::test]
async fn a_command_needs_a_key_and_a_read_takes_none() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let reply = g
        .run(
            "account.add",
            &request(json!({"code": "X", "name": "X", "kind": "quantity"})),
            None,
            false,
        )
        .await;
    assert_eq!(reply.error_body().unwrap().code, ErrorCode::Invalid);
    assert!(
        reply
            .error_body()
            .unwrap()
            .message
            .contains("Idempotency-Key"),
        "{reply:?}"
    );
    assert!(g.read("state.hash", &Map::new()).await.is_ok());
}
