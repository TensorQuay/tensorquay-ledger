//! Attempts to get round the gate, at the gate (milestone M6, task 3: BYP-005). Written before the code, from
//! `docs/design/m6-foundation-exit.md`, section 9 and "Task 3 in detail". Text that looks like SQL is data: it is
//! stored and read back exactly, or refused by our own grammar, and no statement of it ever runs.

use ledger_api::CommandRequest;
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;

const SQL: &str = "x'); drop table kernel.event; --";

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

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn read(g: &Gate, name: &str, inputs: Value) -> Value {
    let inputs: Map<String, Value> = inputs.as_object().cloned().unwrap();
    let reply = g.read(name, &inputs).await;
    assert!(reply.is_ok(), "{name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

#[tokio::test]
async fn byp_005_sql_in_a_custom_field_and_a_name_is_stored_as_text() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "care_note", "data_type": "text"}),
        "f1",
    )
    .await;
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": SQL, "kind": "good", "care_note": SQL,
        "variants": [{"sku": "SHOE-38-BLK"}]}),
        "i1",
    )
    .await;
    ok(
        &g,
        "party.add",
        json!({"code": "P-BOBBY", "kind": "person", "name": SQL, "roles": ["customer"]}),
        "p1",
    )
    .await;
    assert_eq!(
        events(&db).await,
        3,
        "three commands, three events, and the table is there"
    );
    let item = read(&g, "record.get", json!({"type": "item", "code": "SHOE"}))
        .await
        .to_string();
    assert_eq!(
        item.matches(SQL).count(),
        2,
        "the name and the field, exactly: {item}"
    );
    let party = read(
        &g,
        "record.get",
        json!({"type": "party", "code": "P-BOBBY"}),
    )
    .await
    .to_string();
    assert!(party.contains(SQL), "{party}");
    let stored: String = sqlx::query("select v.name from kernel.party_version v")
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0);
    assert_eq!(stored, SQL);
}

#[tokio::test]
async fn byp_005_sql_in_a_rule_s_condition_is_refused_by_the_grammar_or_kept_as_a_string() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for (code, kind) in [("CASH", "money"), ("SALES", "money")] {
        ok(&g, "account.add", json!({"code": code, "name": code, "kind": kind, "currency": "SGD", "allow_negative": true}), code).await;
    }
    let before = events(&db).await;
    for condition in [
        "amount > 0; drop table kernel.event",
        "amount > 0) or (select 1 from kernel.event",
        "amount > 0 -- ' or 1=1",
    ] {
        let reply = g
            .run(
                "rule.set",
                &request(json!({"code": "sneaky", "applies_to": "group:journal",
                "effect": "refuse", "condition": condition, "currency": "SGD"})),
                Some(condition),
                false,
            )
            .await;
        assert_eq!(reply.exit_code(), 4, "{condition}: {reply:?}");
    }
    assert_eq!(events(&db).await, before, "nothing saved");
    // SQL inside a string is a string: compared, never run
    ok(
        &g,
        "rule.set",
        json!({"code": "odd.command", "applies_to": "group:journal", "effect": "refuse",
        "condition": format!("command == \"{SQL}\""), "currency": "SGD"}),
        "r1",
    )
    .await;
    let journal = request(json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": 100, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]}));
    let posted = g.run("journal.post", &journal, Some("j1"), false).await;
    assert!(
        posted.is_ok(),
        "the text matched nothing and ran nothing: {posted:?}"
    );
    let saved: String = sqlx::query_scalar(
        "select condition ->> 'text' from control.rule where code = 'odd.command'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(saved.contains(SQL), "{saved}");
    let tables: i64 = sqlx::query_scalar(
        "select count(*) from pg_tables where schemaname = 'kernel' and tablename = 'event'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(tables, 1);
}
