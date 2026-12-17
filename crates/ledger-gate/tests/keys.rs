//! A refusal is kept under its key (milestone M6, task 6; F-CM-3, EVT-003, GAT-021). Written before the code, from
//! `docs/design/m6-foundation-exit.md`, "Task 6 in detail" (the decision found by W1-012).
//!
//! As these tests use it:
//!   A command refused by a rule or an invariant (exit 2) is kept under its key. The same request again, by the same
//!   actor with the same inputs, gets the same refusal, replayed, whatever the state is now; other inputs or another
//!   actor get a conflict (exit 6). A refusal of permission (exit 5) is not kept.

use ledger_api::CommandRequest;
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn gate(db: &TestDb) -> Gate {
    sqlx::query("insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore')")
        .execute(&db.owner)
        .await
        .unwrap();
    sqlx::query("insert into foundation.actor (business_id, code, kind) select id, 'owner', 'person' from foundation.business")
        .execute(&db.owner)
        .await
        .unwrap();
    Gate::open(db.app.clone()).await.unwrap()
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

/// A shop floor with no stock yet, the boundaries, and a shoe.
async fn shop(g: &Gate) {
    for (code, kind) in [
        ("LOC-BUGIS", "quantity"),
        ("BND-SUPPLIERS", "boundary"),
        ("BND-CUSTOMERS", "boundary"),
    ] {
        ok(
            g,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(g, "item.add", json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38-BLK"}]}), "i1").await;
}

fn moved(from: &str, to: &str, n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": to, "sku": "SHOE-38-BLK", "quantity": n.to_string()},
        {"account": from, "sku": "SHOE-38-BLK", "quantity": (-n).to_string()}]})
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_refused_command_sent_again_is_refused_again_even_when_it_would_pass_now() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let sale = request(moved("LOC-BUGIS", "BND-CUSTOMERS", 1));
    let refused = g.run("journal.post", &sale, Some("sale-1"), false).await;
    assert_eq!(refused.exit_code(), 2, "no stock yet: {refused:?}");
    let rule = refused.error_body().unwrap().rule.clone();
    // the stock arrives
    ok(
        &g,
        "journal.post",
        moved("BND-SUPPLIERS", "LOC-BUGIS", 5),
        "receipt-1",
    )
    .await;
    let before = events(&db).await;
    let again = g.run("journal.post", &sale, Some("sale-1"), false).await;
    assert_eq!(
        again.exit_code(),
        2,
        "the first answer, not a new judgement: {again:?}"
    );
    assert!(again.is_replayed(), "{again:?}");
    assert_eq!(again.error_body().unwrap().rule, rule);
    assert_eq!(events(&db).await, before, "nothing written");
    // a corrected command, or the same one now, takes a new key
    assert!(
        g.run("journal.post", &sale, Some("sale-2"), false)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn other_inputs_or_another_actor_under_a_refused_key_conflict() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let refused = g
        .run(
            "journal.post",
            &request(moved("LOC-BUGIS", "BND-CUSTOMERS", 1)),
            Some("sale-1"),
            false,
        )
        .await;
    assert_eq!(refused.exit_code(), 2);
    let other = g
        .run(
            "journal.post",
            &request(moved("LOC-BUGIS", "BND-CUSTOMERS", 2)),
            Some("sale-1"),
            false,
        )
        .await;
    assert_eq!(other.exit_code(), 6, "other inputs: {other:?}");
    ok(
        &g,
        "actor.add",
        json!({"code": "mgr", "kind": "person"}),
        "a1",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["ROOT"]}),
        "g1",
    )
    .await;
    let by_another = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &request(moved("LOC-BUGIS", "BND-CUSTOMERS", 1)),
            Some("sale-1"),
            false,
        )
        .await;
    assert_eq!(by_another.exit_code(), 6, "another actor: {by_another:?}");
}

#[tokio::test]
async fn a_refusal_of_permission_is_not_kept() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "journal.post",
        moved("BND-SUPPLIERS", "LOC-BUGIS", 5),
        "receipt-1",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "a1",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "staff", "units": ["ROOT"]}),
        "g1",
    )
    .await;
    let sale = request(moved("LOC-BUGIS", "BND-CUSTOMERS", 1));
    let forbidden = g
        .run_as(
            &person("staff"),
            "journal.post",
            &sale,
            Some("sale-1"),
            false,
        )
        .await;
    assert_eq!(forbidden.exit_code(), 5, "{forbidden:?}");
    ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "manager", "units": ["ROOT"]}),
        "g2",
    )
    .await;
    let allowed = g
        .run_as(
            &person("staff"),
            "journal.post",
            &sale,
            Some("sale-1"),
            false,
        )
        .await;
    assert!(
        allowed.is_ok(),
        "granted, the same request runs: {allowed:?}"
    );
}

/// A refusal of permission found inside the command (it lands outside the units of the actor's grants) is not kept
/// either: granted the unit, the same request runs.
#[tokio::test]
async fn a_command_that_lands_outside_its_grants_is_not_kept() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "unit.add",
        json!({"code": "SHOP-BUGIS", "name": "Bugis"}),
        "u1",
    )
    .await;
    ok(
        &g,
        "unit.add",
        json!({"code": "WHOLESALE", "name": "Wholesale"}),
        "u2",
    )
    .await;
    ok(&g, "account.add", json!({"code": "LOC-BUGIS", "name": "Bugis floor", "kind": "quantity", "unit": "SHOP-BUGIS"}), "a1").await;
    ok(
        &g,
        "account.add",
        json!({"code": "LOC-WH", "name": "Warehouse", "kind": "quantity", "unit": "WHOLESALE"}),
        "a2",
    )
    .await;
    ok(
        &g,
        "account.add",
        json!({"code": "BND-SUPPLIERS", "name": "Suppliers", "kind": "boundary"}),
        "a3",
    )
    .await;
    ok(&g, "item.add", json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38-BLK"}]}), "i1").await;
    ok(
        &g,
        "journal.post",
        moved("BND-SUPPLIERS", "LOC-WH", 5),
        "r1",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "mgr", "kind": "person"}),
        "a4",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["SHOP-BUGIS"]}),
        "g1",
    )
    .await;
    let transfer = request(moved("LOC-WH", "LOC-BUGIS", 2));
    let outside = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &transfer,
            Some("t-1"),
            false,
        )
        .await;
    assert_eq!(
        outside.exit_code(),
        5,
        "the warehouse is outside its grant: {outside:?}"
    );
    ok(
        &g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["ROOT"]}),
        "g2",
    )
    .await;
    let inside = g
        .run_as(
            &person("mgr"),
            "journal.post",
            &transfer,
            Some("t-1"),
            false,
        )
        .await;
    assert!(
        inside.is_ok(),
        "granted the warehouse, the same request runs: {inside:?}"
    );
}
