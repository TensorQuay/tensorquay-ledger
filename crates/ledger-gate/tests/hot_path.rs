//! What grew with the shop (milestone M6, task 8a). Written before the code, from `docs/design/m6-foundation-exit.md`,
//! "Task 8a in detail". Task 8's capped run of a busy shop (20,000 variants) found that a sale's work grew with the
//! size of the shop: its answer listed every balance of its accounts, and its balances, its variants, its entries and
//! its document statuses were found by reading all of them.
//!
//! As these tests use it:
//!   A journal answers with the balances its lines touched, and only those. Every statement of a sale has an index it
//!   can use on the balances, the variants, the entries, the document statuses and the events: with sequential scans
//!   priced out, a sale reads a few rows of each, however many the shop holds.

use ledger_api::{CommandRequest, Reply};
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect};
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

async fn gate(db: &TestDb) -> (Gate, String) {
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
    (Gate::open(db.app.clone()).await.unwrap(), id)
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply: Reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn sku(n: usize) -> String {
    format!("S-{n:05}")
}

/// A shop of `variants` variants, ten to an item, each stocked on the floor; two customers on a receivable.
async fn shop(g: &Gate, variants: usize) {
    for (code, kind) in [
        ("LOC-SHOP", "quantity"),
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
    for code in ["RECEIVABLE", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    for code in ["P-ALICE", "P-BOB"] {
        ok(
            g,
            "party.add",
            json!({"code": code, "kind": "person", "name": code, "roles": ["customer"]}),
            code,
        )
        .await;
    }
    for item in 0..variants.div_ceil(10) {
        let skus: Vec<Value> = (item * 10..((item + 1) * 10).min(variants))
            .map(|n| json!({"sku": sku(n)}))
            .collect();
        ok(g, "item.add", json!({"code": format!("ITEM-{item}"), "name": format!("Shoe {item}"), "kind": "good", "variants": skus}), &format!("item-{item}")).await;
    }
    for (r, start) in (0..variants).step_by(100).enumerate() {
        let mut lines = Vec::new();
        for n in start..(start + 100).min(variants) {
            lines.push(json!({"account": "LOC-SHOP", "sku": sku(n), "quantity": "10"}));
            lines.push(json!({"account": "BND-SUPPLIERS", "sku": sku(n), "quantity": "-10"}));
        }
        ok(
            g,
            "journal.post",
            json!({"kind": "quantity", "lines": lines}),
            &format!("receipt-{r}"),
        )
        .await;
    }
}

fn keys(answer: &Value) -> Vec<String> {
    let mut keys: Vec<String> = answer["balances"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            format!(
                "{}/{}/{}",
                b["account"].as_str().unwrap(),
                b.get("sku")
                    .and_then(Value::as_str)
                    .or(b.get("currency").and_then(Value::as_str))
                    .unwrap_or("-"),
                b.get("party").and_then(Value::as_str).unwrap_or("-")
            )
        })
        .collect();
    keys.sort();
    keys
}

#[tokio::test]
async fn a_journal_answers_with_the_balances_it_touched_only() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    shop(&g, 30).await;
    let sale = ok(
        &g,
        "journal.post",
        json!({"kind": "quantity", "lines": [
        {"account": "BND-CUSTOMERS", "sku": sku(7), "quantity": "1"},
        {"account": "LOC-SHOP", "sku": sku(7), "quantity": "-1"}]}),
        "sale-1",
    )
    .await;
    assert_eq!(
        keys(&sale),
        vec![
            format!("BND-CUSTOMERS/{}/-", sku(7)),
            format!("LOC-SHOP/{}/-", sku(7))
        ],
        "{sale}"
    );
    assert_eq!(
        sale["balances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["account"] == "LOC-SHOP")
            .unwrap()["quantity"],
        "9.0000"
    );
    ok(
        &g,
        "journal.post",
        json!({"kind": "money", "lines": [
        {"account": "RECEIVABLE", "amount_minor": 5000, "currency": "SGD", "party": "P-BOB"},
        {"account": "SALES", "amount_minor": -5000, "currency": "SGD"}]}),
        "bob",
    )
    .await;
    let alice = ok(
        &g,
        "journal.post",
        json!({"kind": "money", "lines": [
        {"account": "RECEIVABLE", "amount_minor": 6000, "currency": "SGD", "party": "P-ALICE"},
        {"account": "SALES", "amount_minor": -6000, "currency": "SGD"}]}),
        "alice",
    )
    .await;
    assert_eq!(
        keys(&alice),
        vec![
            "RECEIVABLE/SGD/P-ALICE".to_string(),
            "SALES/SGD/-".to_string()
        ],
        "{alice}"
    );
    assert_eq!(
        alice["balances"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["account"] == "SALES")
            .unwrap()["amount_minor"],
        -11000
    );
    db.drop().await;
}

#[tokio::test]
async fn a_sale_reads_a_few_rows_however_big_the_shop() {
    let db = TestDb::fresh().await;
    let (g, business) = gate(&db).await;
    shop(&g, 1000).await;
    // forty sales before the one measured: entries and document statuses enough that reading them all would show
    for n in 0..40 {
        ok(
            &g,
            "journal.post",
            json!({"kind": "quantity", "lines": [
            {"account": "BND-CUSTOMERS", "sku": sku((n * 37) % 1000), "quantity": "1"},
            {"account": "LOC-SHOP", "sku": sku((n * 37) % 1000), "quantity": "-1"}]}),
            &format!("warm-{n}"),
        )
        .await;
    }
    sqlx::query("analyze").execute(&db.owner).await.unwrap();
    // one sale, as the gate makes it, in a transaction of its own on a new connection of the service role (no plan
    // cached by the set-up), with sequential scans priced out: a table of a thousand rows is still small enough for the
    // planner to read whole by choice, so what is asked is whether every statement of the sale has an index it can use
    let values = db.env(Role::App);
    let settings = Settings::from_lookup(Role::App, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    let fresh = connect(&settings, 1).await.unwrap();
    let mut tx = fresh.begin().await.unwrap();
    sqlx::query("set local enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true)")
        .bind(&business)
        .execute(&mut *tx)
        .await
        .unwrap();
    // the counts of this connection not yet reported (earlier transactions on it among them), before the sale
    let before = rows_read(&mut tx).await;
    let lines = json!([{"account": "BND-CUSTOMERS", "sku": sku(613), "quantity": "1"},
                      {"account": "LOC-SHOP", "sku": sku(613), "quantity": "-1"}]);
    let reads = json!({"balances": [{"key": "a", "account": "LOC-SHOP", "sku": sku(613)},
                                    {"key": "b", "account": "BND-CUSTOMERS", "sku": sku(613)}]});
    sqlx::query("select kernel.lock_versions($1)")
        .bind(&reads)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select kernel.post_entry($1)")
        .bind(json!({"kind": "quantity", "lines": lines}))
        .execute(&mut *tx)
        .await
        .unwrap();
    // as the gate asks it: before the event, which is the last thing the transaction writes
    sqlx::query("select kernel.units_written()")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select kernel.append_event($1)")
        .bind(json!({"command": "journal.post", "inputs": {"kind": "quantity", "lines": lines}, "result": {},
                     "actor": "owner", "idempotency_key": "measured", "correlation_id": "c-measured"}))
        .execute(&mut *tx)
        .await
        .unwrap();
    let after = rows_read(&mut tx).await;
    let read: Vec<(String, i64)> = after
        .iter()
        .map(|(table, rows)| {
            let was = before
                .iter()
                .find(|(t, _)| t == table)
                .map_or(0, |(_, n)| *n);
            (table.clone(), rows - was)
        })
        .collect();
    tx.rollback().await.unwrap();
    fresh.close().await;
    for (table, rows) in &read {
        assert!(
            *rows <= 20,
            "a sale read {rows} rows of kernel.{table} in a shop of 1,000 variants: {read:?}"
        );
    }
    db.drop().await;
}

/// What this connection has read, row by row, of the tables a sale must not read all of: by sequential scans and by
/// index fetches, as `pg_stat_xact_user_tables` counts them.
async fn rows_read(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>) -> Vec<(String, i64)> {
    sqlx::query(
        "select relname::text, coalesce(seq_tup_read, 0) + coalesce(idx_tup_fetch, 0) from pg_stat_xact_user_tables \
          where schemaname = 'kernel' and relname in ('balance', 'item_variant', 'entry', 'document_status', 'event') \
          order by relname"
    )
    .fetch_all(&mut **tx)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect()
}
