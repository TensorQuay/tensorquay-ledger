//! Exact numbers and two times (milestone M2, task 9: cases KER-023, KER-024), through the gate. Written after the code
//! they check: both hold since M1; they are proved here by their deliberate breaks.

use ledger_api::CommandRequest;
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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
}

async fn shop(g: &Gate) {
    for (code, kind) in [("LOC-BUGIS", "quantity"), ("BND-SUPPLIERS", "boundary")] {
        ok(
            g,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(g, "account.add", json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD", "allow_negative": true}), "CASH").await;
    ok(g, "account.add", json!({"code": "SALES", "name": "Sales", "kind": "money", "currency": "SGD", "allow_negative": true}), "SALES").await;
    ok(g, "item.add", json!({"code": "FABRIC", "name": "Fabric by the metre", "variants": [{"sku": "FABRIC-RED"}]}), "FABRIC").await;
}

fn fabric(metres: &str, effective_at: Option<&str>) -> Value {
    let mut entry = json!({"kind": "quantity", "lines": [
        {"account": "BND-SUPPLIERS", "sku": "FABRIC-RED", "quantity": format!("-{metres}")},
        {"account": "LOC-BUGIS", "sku": "FABRIC-RED", "quantity": metres}
    ]});
    if let Some(at) = effective_at {
        entry["effective_at"] = json!(at);
    }
    entry
}

async fn balance(g: &Gate, account: &str) -> Value {
    let mut inputs = Map::new();
    inputs.insert("account".into(), json!(account));
    g.read("balance.list", &inputs)
        .await
        .result_value()
        .unwrap()["balances"][0]
        .clone()
}

#[tokio::test]
async fn ker_023_numbers_are_exact() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(&g, "journal.post", fabric("0.1", None), "a").await;
    ok(&g, "journal.post", fabric("0.2", None), "b").await;
    assert_eq!(
        balance(&g, "LOC-BUGIS").await["quantity"],
        "0.3000",
        "0.1 + 0.2 is exactly 0.3"
    );
    for (minor, key) in [(10, "c"), (20, "d")] {
        ok(
            &g,
            "journal.post",
            json!({"kind": "money", "lines": [
                {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
                {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
            ]}),
            key,
        )
        .await;
    }
    assert_eq!(
        balance(&g, "CASH").await["amount_minor"],
        30,
        "0.10 + 0.20 is 0.30, held in whole minor units"
    );
    let too_fine = g
        .run(
            "journal.post",
            &request(fabric("0.00001", None)),
            Some("e"),
            false,
        )
        .await;
    assert!(
        !too_fine.is_ok(),
        "a fifth place is refused, not rounded: {too_fine:?}"
    );
}

#[tokio::test]
async fn ker_024_an_entry_has_the_time_it_takes_effect_and_the_time_it_was_recorded() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let yesterday: String = sqlx::query_scalar(
        "select to_char(now() - interval '1 day', 'YYYY-MM-DD\"T\"10:00:00+08:00')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    ok(&g, "journal.post", fabric("1", Some(&yesterday)), "late").await;
    let row = sqlx::query(
        "select e.effective_at = $1::timestamptz, v.recorded_at > now() - interval '1 minute' \
           from kernel.entry e join kernel.event v on v.business_id = e.business_id and v.id = e.event_id \
          where v.idempotency_key = 'late'",
    )
    .bind(&yesterday)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(row.get::<bool, _>(0), "the entry takes effect yesterday");
    assert!(
        row.get::<bool, _>(1),
        "and was recorded now, by the database's clock"
    );
}
