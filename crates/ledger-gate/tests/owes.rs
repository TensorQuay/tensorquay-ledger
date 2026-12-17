//! Tests of who owes (milestone M2, task 3: cases KER-022, KER-030, KER-029), through the gate. Written before the code.
//!
//! An entry line may name a party: the sub-ledger. A balance is then kept for each account, item or currency, and
//! party; an account that may not go below zero may not go below zero for any party. `journal.post` lines take
//! `party`; `balance.list` shows it and takes `party` as a filter.

use ledger_api::{CommandRequest, ErrorCode};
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

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> ledger_api::Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
}

async fn party(g: &Gate, code: &str, role: &str) {
    ok(
        g,
        "party.add",
        json!({"code": code, "kind": "person", "name": code, "roles": [role]}),
        &format!("p-{code}"),
    )
    .await;
}

async fn balances(g: &Gate, account: &str, party: Option<&str>) -> Vec<Value> {
    let mut inputs = Map::new();
    inputs.insert("account".into(), json!(account));
    if let Some(party) = party {
        inputs.insert("party".into(), json!(party));
    }
    let reply = g.read("balance.list", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap()["balances"]
        .as_array()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn ker_022_a_receivable_is_kept_for_the_party_who_owes_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for (code, kind) in [("RECEIVABLE", "money"), ("SALES", "money")] {
        ok(&g, "account.add", json!({"code": code, "name": code, "kind": kind, "currency": "SGD", "allow_negative": true}), code).await;
    }
    party(&g, "P-ALICE", "customer").await;
    party(&g, "P-BOB", "customer").await;
    ok(
        &g,
        "journal.post",
        json!({"kind": "money", "lines": [
            {"account": "RECEIVABLE", "amount_minor": 12000, "currency": "SGD", "party": "P-ALICE"},
            {"account": "SALES", "amount_minor": -12000, "currency": "SGD"}
        ]}),
        "sale-on-credit",
    )
    .await;

    let all = balances(&g, "RECEIVABLE", None).await;
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0]["party"], "P-ALICE");
    assert_eq!(all[0]["amount_minor"], 12000);
    let alice = balances(&g, "RECEIVABLE", Some("P-ALICE")).await;
    assert_eq!(alice.len(), 1);
    assert_eq!(alice[0]["amount_minor"], 12000);
    assert!(
        balances(&g, "RECEIVABLE", Some("P-BOB")).await.is_empty(),
        "P-BOB owes nothing"
    );
    let sales = balances(&g, "SALES", None).await;
    assert!(
        sales[0].get("party").is_none_or(Value::is_null),
        "a line without a party has none: {sales:?}"
    );
}

/// The office's leave: days of leave are an item, entitlements come from a boundary, each employee has their own.
async fn office(g: &Gate) {
    ok(
        g,
        "account.add",
        json!({"code": "BND-ENTITLEMENT", "name": "Entitlement", "kind": "boundary"}),
        "a1",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "BND-LEAVE-TAKEN", "name": "Leave taken", "kind": "boundary"}),
        "a2",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "LEAVE-ANNUAL", "name": "Annual leave", "kind": "quantity"}),
        "a3",
    )
    .await;
    ok(g, "item.add", json!({"code": "LEAVE-DAY", "name": "A day of leave", "kind": "day", "variants": [{"sku": "LEAVE-DAY"}]}), "i1").await;
    party(g, "P-MEI", "employee").await;
    party(g, "P-TOM", "employee").await;
}

fn leave(days: &str, from: &str, to: &str, who: &str) -> Value {
    let neg = format!("-{days}");
    let (from_party, to_party) = if from == "LEAVE-ANNUAL" {
        (json!(who), Value::Null)
    } else {
        (Value::Null, json!(who))
    };
    let mut out = json!({"account": from, "sku": "LEAVE-DAY", "quantity": neg});
    if !from_party.is_null() {
        out["party"] = from_party;
    }
    let mut into = json!({"account": to, "sku": "LEAVE-DAY", "quantity": days});
    if !to_party.is_null() {
        into["party"] = to_party;
    }
    json!({"kind": "quantity", "lines": [out, into]})
}

#[tokio::test]
async fn ker_030_days_of_leave_are_items_kept_for_each_employee() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    ok(
        &g,
        "journal.post",
        leave("14", "BND-ENTITLEMENT", "LEAVE-ANNUAL", "P-MEI"),
        "grant-mei",
    )
    .await;
    let mei = balances(&g, "LEAVE-ANNUAL", Some("P-MEI")).await;
    assert_eq!(mei[0]["quantity"], "14.0000");
    ok(
        &g,
        "journal.post",
        leave("3", "LEAVE-ANNUAL", "BND-LEAVE-TAKEN", "P-MEI"),
        "take-3",
    )
    .await;
    assert_eq!(
        balances(&g, "LEAVE-ANNUAL", Some("P-MEI")).await[0]["quantity"],
        "11.0000"
    );
}

#[tokio::test]
async fn no_party_may_go_below_zero_where_the_account_may_not() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    ok(
        &g,
        "journal.post",
        leave("14", "BND-ENTITLEMENT", "LEAVE-ANNUAL", "P-MEI"),
        "grant-mei",
    )
    .await;

    // P-TOM was granted nothing: P-MEI's days are not his
    let tom = run(
        &g,
        "journal.post",
        leave("1", "LEAVE-ANNUAL", "BND-LEAVE-TAKEN", "P-TOM"),
        "take-tom",
    )
    .await;
    let error = tom.error_body().expect("refused");
    assert_eq!(error.code, ErrorCode::Refused, "{tom:?}");
    assert_eq!(error.rule.as_ref().unwrap().id, "account.no-negative");
    assert_eq!(error.facts["party"], "P-TOM");
    assert_eq!(error.facts["available"], "0.0000");

    let too_much = run(
        &g,
        "journal.post",
        leave("15", "LEAVE-ANNUAL", "BND-LEAVE-TAKEN", "P-MEI"),
        "take-15",
    )
    .await;
    let error = too_much.error_body().expect("refused");
    assert_eq!(error.facts["party"], "P-MEI");
    assert_eq!(error.facts["available"], "14.0000");
    assert_eq!(error.facts["asked"], "15.0000");
}

#[tokio::test]
async fn a_party_that_does_not_exist_is_named() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    let reply = run(
        &g,
        "journal.post",
        leave("1", "BND-ENTITLEMENT", "LEAVE-ANNUAL", "P-NOBODY"),
        "nobody",
    )
    .await;
    let error = reply.error_body().expect("invalid");
    assert_eq!(error.code, ErrorCode::Invalid, "{reply:?}");
    assert!(error.message.contains("P-NOBODY"), "{}", error.message);
}

#[tokio::test]
async fn ker_029_every_balance_is_the_sum_of_its_lines() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    office(&g).await;
    ok(
        &g,
        "journal.post",
        leave("14", "BND-ENTITLEMENT", "LEAVE-ANNUAL", "P-MEI"),
        "g1",
    )
    .await;
    ok(
        &g,
        "journal.post",
        leave("10", "BND-ENTITLEMENT", "LEAVE-ANNUAL", "P-TOM"),
        "g2",
    )
    .await;
    ok(
        &g,
        "journal.post",
        leave("3", "LEAVE-ANNUAL", "BND-LEAVE-TAKEN", "P-MEI"),
        "t1",
    )
    .await;
    let off: i64 = sqlx::query(
        "select count(*) from (
           select account_id, variant_id, currency, party_id, sum(quantity) q, sum(amount_minor) m
             from kernel.entry_line group by 1, 2, 3, 4) l
         full join kernel.balance b
           on b.account_id = l.account_id and b.variant_id is not distinct from l.variant_id
          and b.currency is not distinct from l.currency and b.party_id is not distinct from l.party_id
         where coalesce(l.q, 0) <> coalesce(b.quantity_posted, 0) or coalesce(l.m, 0) <> coalesce(b.amount_posted_minor, 0)",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(
        off, 0,
        "every balance equals the sum of its lines, party by party"
    );
    let parties: i64 = sqlx::query(
        "select count(distinct party_id) from kernel.balance where party_id is not null",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(parties, 2);
}
