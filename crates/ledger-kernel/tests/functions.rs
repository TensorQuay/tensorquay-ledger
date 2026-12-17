//! Tests of the kernel functions (milestone M1, task 4): cases KER-001, 002, 003, 005, 006, 007, 008, 029 and
//! EVT-001, at the level of the database function. Written before the code.
//!
//! The functions, as the service will call them, each inside one transaction with the business of the session set:
//!   kernel.add_record(kind text, record jsonb) returns jsonb
//!   kernel.post_entry(entry jsonb) returns jsonb
//!   kernel.append_event(event jsonb) returns jsonb   (last, once per transaction)
//! A refusal raises SQLSTATE LG002 with the rule and its facts as JSON in the detail; input that is not well formed
//! raises LG004. The tests call them as the service role, which may execute them and write nothing itself.

use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};

const REFUSED: &str = "LG002";
const INVALID: &str = "LG004";

/// A business with its owner, made by the owner role. Returns the business id.
async fn business(db: &TestDb) -> String {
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
    id
}

/// A transaction as the service role, with the business of the session set.
async fn tx<'a>(app: &'a PgPool, business: &str) -> Transaction<'a, Postgres> {
    let mut tx = app.begin().await.unwrap();
    // the session of the service itself, which sees every unit (since M3, task 5, row-level security reads it)
    sqlx::query("select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

/// What a call gave: its value, or the SQLSTATE and the detail of its error.
#[derive(Debug)]
enum Outcome {
    Value(Value),
    Error {
        code: String,
        detail: Value,
        message: String,
    },
}

async fn call(tx: &mut Transaction<'_, Postgres>, sql: &'static str, args: &[Value]) -> Outcome {
    let mut query = sqlx::query(sql);
    for arg in args {
        query = match arg {
            Value::String(text) => query.bind(text.clone()),
            other => query.bind(other.clone()),
        };
    }
    match query.fetch_one(&mut **tx).await {
        Ok(row) => Outcome::Value(row.get::<Value, _>(0)),
        Err(sqlx::Error::Database(error)) => {
            let pg = error.try_downcast_ref::<sqlx::postgres::PgDatabaseError>();
            let detail = pg
                .and_then(|e| e.detail())
                .and_then(|d| serde_json::from_str(d).ok())
                .unwrap_or(Value::Null);
            Outcome::Error {
                code: error.code().map(|c| c.to_string()).unwrap_or_default(),
                detail,
                message: error.message().to_string(),
            }
        }
        Err(other) => panic!("not a database error: {other}"),
    }
}

async fn add(tx: &mut Transaction<'_, Postgres>, kind: &str, record: Value) -> Outcome {
    call(
        tx,
        "select kernel.add_record($1, $2)",
        &[json!(kind), record],
    )
    .await
}

async fn post(tx: &mut Transaction<'_, Postgres>, entry: Value) -> Outcome {
    call(tx, "select kernel.post_entry($1)", &[entry]).await
}

async fn event(tx: &mut Transaction<'_, Postgres>, key: &str) -> Outcome {
    call(
        tx,
        "select kernel.append_event($1)",
        &[json!({
            "command": "journal.post", "inputs": {}, "result": {"ok": true}, "actor": "owner",
            "idempotency_key": key, "correlation_id": format!("c-{key}")
        })],
    )
    .await
}

fn ok(outcome: Outcome) -> Value {
    match outcome {
        Outcome::Value(value) => value,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn refused(outcome: Outcome) -> Value {
    match outcome {
        Outcome::Error { code, detail, .. } if code == REFUSED => detail,
        other => panic!("expected a refusal ({REFUSED}), got {other:?}"),
    }
}

/// The shop of `shop-tiny` as far as these cases need it: a shop floor, the customers and the suppliers, cash and
/// sales in SGD, a USD account, and two shoes. Committed with its event.
async fn shop(db: &TestDb) -> String {
    let b = business(db).await;
    let mut t = tx(&db.app, &b).await;
    for (code, kind, currency, negative) in [
        ("LOC-BUGIS", "quantity", None, false),
        ("BND-CUSTOMERS", "boundary", None, true),
        ("BND-SUPPLIERS", "boundary", None, true),
        ("CASH", "money", Some("SGD"), false),
        ("SALES", "money", Some("SGD"), true),
        ("CASH-USD", "money", Some("USD"), false),
        ("SALES-USD", "money", Some("USD"), true),
    ] {
        ok(add(
            &mut t,
            "account",
            json!({"code": code, "name": code, "kind": kind, "currency": currency, "allow_negative": negative}),
        )
        .await);
    }
    ok(add(
        &mut t,
        "item",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38-BLK"}, {"sku": "SHOE-39-BLK"}]}),
    )
    .await);
    ok(event(&mut t, "setup").await);
    t.commit().await.unwrap();
    b
}

fn qty(account: &str, sku: &str, quantity: &str) -> Value {
    json!({"account": account, "sku": sku, "quantity": quantity})
}

fn money(account: &str, amount_minor: i64, currency: &str) -> Value {
    json!({"account": account, "amount_minor": amount_minor, "currency": currency})
}

fn entry(kind: &str, lines: Vec<Value>) -> Value {
    json!({"kind": kind, "effective_at": "2026-12-01T10:00:00+08:00", "lines": lines})
}

/// Post one entry and its event in one transaction, and commit.
async fn post_and_commit(db: &TestDb, b: &str, key: &str, e: Value) -> Value {
    let mut t = tx(&db.app, b).await;
    let value = ok(post(&mut t, e).await);
    ok(event(&mut t, key).await);
    t.commit().await.unwrap();
    value
}

async fn quantity_of(db: &TestDb, b: &str, account: &str, sku: &str) -> String {
    sqlx::query(
        "select coalesce((select bal.quantity_posted from kernel.balance bal \
           join kernel.account a on a.business_id = bal.business_id and a.id = bal.account_id \
           join kernel.item_variant v on v.business_id = bal.business_id and v.id = bal.variant_id \
           where bal.business_id = $1::uuid and a.code = $2 and v.sku = $3), 0)::text",
    )
    .bind(b)
    .bind(account)
    .bind(sku)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0)
}

async fn amount_of(db: &TestDb, b: &str, account: &str) -> i64 {
    sqlx::query(
        "select coalesce((select bal.amount_posted_minor from kernel.balance bal \
           join kernel.account a on a.business_id = bal.business_id and a.id = bal.account_id \
           where bal.business_id = $1::uuid and a.code = $2 and bal.variant_id is null), 0)",
    )
    .bind(b)
    .bind(account)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0)
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query(sql).fetch_one(&db.owner).await.unwrap().get(0)
}

/// KER-029: no difference between the balances and the sum of the entry lines.
async fn reconciles(db: &TestDb) -> bool {
    count(
        db,
        // a balance key has empty parts (no variant on money, no currency on quantities), and empty parts never
        // match with `=`: they are compared with `is not distinct from`
        "select count(*) from ( \
           select business_id, account_id, variant_id, currency, sum(quantity) q, sum(amount_minor) m \
             from kernel.entry_line group by 1, 2, 3, 4) l \
         full join kernel.balance b \
           on b.business_id = l.business_id and b.account_id = l.account_id \
          and b.variant_id is not distinct from l.variant_id and b.currency is not distinct from l.currency \
         where coalesce(l.q, 0) <> coalesce(b.quantity_posted, 0) \
            or coalesce(l.m, 0) <> coalesce(b.amount_posted_minor, 0)",
    )
    .await
        == 0
}

/// Five on the shop floor, bought from a supplier.
async fn stock_five(db: &TestDb, b: &str) {
    post_and_commit(
        db,
        b,
        "receive-5",
        entry(
            "quantity",
            vec![
                qty("LOC-BUGIS", "SHOE-38-BLK", "5"),
                qty("BND-SUPPLIERS", "SHOE-38-BLK", "-5"),
            ],
        ),
    )
    .await;
}

#[tokio::test]
async fn ker_001_a_balanced_quantity_entry_moves_exactly_its_lines() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    stock_five(&db, &b).await;
    post_and_commit(
        &db,
        &b,
        "sell-2",
        entry(
            "quantity",
            vec![
                qty("LOC-BUGIS", "SHOE-38-BLK", "-2"),
                qty("BND-CUSTOMERS", "SHOE-38-BLK", "2"),
            ],
        ),
    )
    .await;
    assert_eq!(
        quantity_of(&db, &b, "LOC-BUGIS", "SHOE-38-BLK").await,
        "3.0000"
    );
    assert_eq!(
        quantity_of(&db, &b, "BND-CUSTOMERS", "SHOE-38-BLK").await,
        "2.0000"
    );
    assert_eq!(
        quantity_of(&db, &b, "LOC-BUGIS", "SHOE-39-BLK").await,
        "0",
        "no other balance moves"
    );
    assert!(reconciles(&db).await);
}

#[tokio::test]
async fn ker_002_a_balanced_money_entry_moves_both_accounts_exactly() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    post_and_commit(
        &db,
        &b,
        "cash-sale",
        entry(
            "money",
            vec![money("CASH", 12000, "SGD"), money("SALES", -12000, "SGD")],
        ),
    )
    .await;
    assert_eq!(amount_of(&db, &b, "CASH").await, 12000);
    assert_eq!(amount_of(&db, &b, "SALES").await, -12000);
    assert!(reconciles(&db).await);
}

#[tokio::test]
async fn ker_003_an_unbalanced_entry_is_refused_and_changes_nothing() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    stock_five(&db, &b).await;
    let lines_before = count(&db, "select count(*) from kernel.entry_line").await;
    let mut t = tx(&db.app, &b).await;
    let detail = refused(
        post(
            &mut t,
            entry(
                "quantity",
                vec![
                    qty("LOC-BUGIS", "SHOE-38-BLK", "-2"),
                    qty("BND-CUSTOMERS", "SHOE-38-BLK", "1"),
                ],
            ),
        )
        .await,
    );
    assert_eq!(detail["rule"], "entry.balances");
    t.rollback().await.unwrap();
    assert_eq!(
        quantity_of(&db, &b, "LOC-BUGIS", "SHOE-38-BLK").await,
        "5.0000"
    );
    assert_eq!(
        count(&db, "select count(*) from kernel.entry_line").await,
        lines_before
    );
}

#[tokio::test]
async fn ker_005_selling_what_is_not_there_names_what_is_available_and_what_was_asked() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    stock_five(&db, &b).await;
    let mut t = tx(&db.app, &b).await;
    let detail = refused(
        post(
            &mut t,
            entry(
                "quantity",
                vec![
                    qty("LOC-BUGIS", "SHOE-38-BLK", "-6"),
                    qty("BND-CUSTOMERS", "SHOE-38-BLK", "6"),
                ],
            ),
        )
        .await,
    );
    assert_eq!(detail["rule"], "account.no-negative");
    assert_eq!(detail["facts"]["account"], "LOC-BUGIS");
    assert_eq!(detail["facts"]["available"], "5.0000");
    assert_eq!(detail["facts"]["asked"], "6.0000");
}

#[tokio::test]
async fn ker_006_an_entry_must_balance_in_each_currency_and_the_refusal_names_it() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.app, &b).await;
    let detail = refused(
        post(
            &mut t,
            entry(
                "money",
                vec![
                    money("CASH", 1000, "SGD"),
                    money("SALES", -1000, "SGD"),
                    money("CASH-USD", 500, "USD"),
                    money("SALES-USD", -400, "USD"),
                ],
            ),
        )
        .await,
    );
    assert_eq!(detail["rule"], "entry.balances");
    assert_eq!(detail["facts"]["currency"], "USD");
}

#[tokio::test]
async fn ker_007_an_entry_must_balance_for_each_item() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    stock_five(&db, &b).await;
    let mut t = tx(&db.app, &b).await;
    let detail = refused(
        post(
            &mut t,
            entry(
                "quantity",
                vec![
                    qty("LOC-BUGIS", "SHOE-38-BLK", "-2"),
                    qty("BND-CUSTOMERS", "SHOE-39-BLK", "2"),
                ],
            ),
        )
        .await,
    );
    assert_eq!(detail["rule"], "entry.balances");
}

#[tokio::test]
async fn ker_008_a_boundary_may_go_below_zero() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    post_and_commit(
        &db,
        &b,
        "receive-4",
        entry(
            "quantity",
            vec![
                qty("LOC-BUGIS", "SHOE-38-BLK", "4"),
                qty("BND-SUPPLIERS", "SHOE-38-BLK", "-4"),
            ],
        ),
    )
    .await;
    assert_eq!(
        quantity_of(&db, &b, "BND-SUPPLIERS", "SHOE-38-BLK").await,
        "-4.0000"
    );
    assert!(reconciles(&db).await);
}

#[tokio::test]
async fn an_account_or_a_sku_that_does_not_exist_is_invalid_input_and_named() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.app, &b).await;
    match post(
        &mut t,
        entry(
            "quantity",
            vec![
                qty("LOC-NOWHERE", "SHOE-38-BLK", "-1"),
                qty("BND-CUSTOMERS", "SHOE-38-BLK", "1"),
            ],
        ),
    )
    .await
    {
        Outcome::Error { code, message, .. } => {
            assert_eq!(code, INVALID);
            assert!(message.contains("LOC-NOWHERE"), "{message}");
        }
        other => panic!("expected invalid input, got {other:?}"),
    }
}

#[tokio::test]
async fn add_record_refuses_a_used_code_a_money_account_without_currency_and_an_item_without_variant()
 {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.app, &b).await;
    let detail = refused(
        add(
            &mut t,
            "account",
            json!({"code": "cash", "name": "Cash again", "kind": "money", "currency": "SGD"}),
        )
        .await,
    );
    assert_eq!(detail["rule"], "record.code-unique");
    t.rollback().await.unwrap();

    let mut t = tx(&db.app, &b).await;
    match add(
        &mut t,
        "account",
        json!({"code": "PETTY", "name": "Petty cash", "kind": "money"}),
    )
    .await
    {
        Outcome::Error { code, .. } => assert_eq!(code, INVALID),
        other => panic!("a money account needs a currency: {other:?}"),
    }
    t.rollback().await.unwrap();

    let mut t = tx(&db.app, &b).await;
    match add(
        &mut t,
        "item",
        json!({"code": "SOCK", "name": "Sock", "kind": "good", "variants": []}),
    )
    .await
    {
        Outcome::Error { code, .. } => assert_eq!(code, INVALID),
        other => panic!("an item needs a variant: {other:?}"),
    }
    t.rollback().await.unwrap();

    // a code the table's own rule refuses (a space in it) comes back as invalid input, naming the record, not as
    // a raw database error
    let mut t = tx(&db.app, &b).await;
    match add(
        &mut t,
        "account",
        json!({"code": "BAD CODE", "name": "Bad", "kind": "quantity"}),
    )
    .await
    {
        Outcome::Error { code, message, .. } => {
            assert_eq!(code, INVALID);
            assert!(message.contains("BAD CODE"), "{message}");
        }
        other => panic!("a code with a space is not well formed: {other:?}"),
    }
}

#[tokio::test]
async fn evt_001_one_event_written_last_numbered_and_linked() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    stock_five(&db, &b).await;
    let rows = sqlx::query("select seq, prev_hash is null, hash from kernel.event where business_id = $1::uuid order by seq")
        .bind(&b)
        .fetch_all(&db.owner)
        .await
        .unwrap();
    assert_eq!(rows.len(), 2, "one event per committed transaction");
    assert_eq!(rows[0].get::<i64, _>(0), 1);
    assert!(
        rows[0].get::<bool, _>(1),
        "the first event has no previous hash"
    );
    assert_eq!(rows[1].get::<i64, _>(0), 2);
    assert!(!rows[1].get::<bool, _>(1));
    let linked: bool = sqlx::query(
        "select e2.prev_hash = e1.hash from kernel.event e1 join kernel.event e2 \
           on e2.business_id = e1.business_id and e2.seq = e1.seq + 1 where e1.business_id = $1::uuid and e1.seq = 1",
    )
    .bind(&b)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert!(linked, "each event carries the hash of the one before");

    // the records and the entry of a transaction point to its event
    let orphans = count(
        &db,
        "select count(*) from kernel.entry e where not exists \
           (select 1 from kernel.event v where v.business_id = e.business_id and v.id = e.event_id)",
    )
    .await;
    assert_eq!(orphans, 0);

    // a second event in one transaction is refused
    let mut t = tx(&db.app, &b).await;
    ok(event(&mut t, "first").await);
    refused(event(&mut t, "second").await);
}

#[tokio::test]
async fn a_transaction_that_writes_an_entry_but_no_event_cannot_commit() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    stock_five(&db, &b).await;
    let mut t = tx(&db.app, &b).await;
    ok(post(
        &mut t,
        entry(
            "quantity",
            vec![
                qty("LOC-BUGIS", "SHOE-38-BLK", "-1"),
                qty("BND-CUSTOMERS", "SHOE-38-BLK", "1"),
            ],
        ),
    )
    .await);
    assert!(t.commit().await.is_err(), "the commit check wants an event");
    assert_eq!(
        quantity_of(&db, &b, "LOC-BUGIS", "SHOE-38-BLK").await,
        "5.0000"
    );
}

#[tokio::test]
async fn a_used_idempotency_key_is_refused() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.app, &b).await;
    let detail = refused(event(&mut t, "setup").await);
    assert_eq!(detail["rule"], "event.key-unique");
}

#[tokio::test]
async fn byp_002_a_transaction_that_writes_two_events_is_refused() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let events_before = count(&db, "select count(*) from kernel.event").await;
    // the service's own role, in one transaction: a first event, then a second
    let mut t = tx(&db.app, &b).await;
    ok(event(&mut t, "first-of-two").await);
    let detail = refused(event(&mut t, "second-of-two").await);
    assert_eq!(detail["rule"], "event.one-per-transaction", "{detail}");
    t.rollback().await.unwrap();
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events_before,
        "nothing written"
    );
}

/// KER-011 at the kernel itself. Since the gate writes one command at a time for a business (M6, task 3), the gate's
/// tests can no longer race two documents for a number, and a re-run of M2's breaks found the kernel's own lock on the
/// counter untested (M6, task 8a). Two transactions overlap here, under the gate: the first holds its number,
/// uncommitted; the second asks for one meanwhile, and must wait and take the next, not the same.
#[tokio::test]
async fn ker_011_two_kernel_callers_at_once_take_the_next_number_not_the_same_one() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut first = tx(&db.app, &b).await;
    let one = ok(post(
        &mut first,
        entry(
            "money",
            vec![money("CASH", 100, "SGD"), money("SALES", -100, "SGD")],
        ),
    )
    .await);
    let (app, business) = (db.app.clone(), b.clone());
    let second = tokio::spawn(async move {
        let mut t = tx(&app, &business).await;
        let posted = post(
            &mut t,
            entry(
                "money",
                vec![money("CASH", 200, "SGD"), money("SALES", -200, "SGD")],
            ),
        )
        .await;
        let recorded = event(&mut t, "second").await;
        let committed = t.commit().await.is_ok();
        (posted, recorded, committed)
    });
    // the second is under way, waiting on the first's number, before the first commits
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    ok(event(&mut first, "first").await);
    first.commit().await.unwrap();
    let (posted, recorded, committed) = second.await.unwrap();
    let two = ok(posted);
    ok(recorded);
    assert!(committed);
    let number = |doc: &Value| -> u64 {
        doc["document"]
            .as_str()
            .and_then(|text| text.rsplit('-').next())
            .and_then(|digits| digits.parse().ok())
            .unwrap_or_else(|| panic!("no number in {doc}"))
    };
    assert_eq!(number(&two), number(&one) + 1, "{one} then {two}");
    db.drop().await;
}
