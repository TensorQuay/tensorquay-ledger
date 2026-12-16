//! Tests of documents in the kernel (milestone M8, task 2a): cases SAL-005 and SAL-008 and the rest of the design's
//! section 14.3, at the level of the database function. Written before the code.
//!
//! The functions, for the kernel's own `record_*` functions (tasks 4 and 5), none of them granted to the service:
//!   kernel.next_number(doc_type text) returns text
//!   kernel.make_document(doc jsonb) returns table (id uuid, number text)
//!   kernel.write_document_lines(document_id uuid, lines jsonb) returns jsonb
//!   kernel.link_documents(from_id uuid, to_id uuid, kind text) returns jsonb
//! and kernel.write_entry, which now takes a `document_id` from the kernel. The tests call them as the kernel's owner,
//! inside an event, as a `record_*` function will.

use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};
use std::time::{Duration, Instant};

const REFUSED: &str = "LG002";
const INVALID: &str = "LG004";
const DENIED: &str = "42501";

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

/// A transaction on `pool` with the business of the session set, as the service's own session.
async fn tx<'a>(pool: &'a PgPool, business: &str) -> Transaction<'a, Postgres> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

/// A pool of the kernel's owner with `most` connections, for the cases that need more than the test database's two.
async fn owners(db: &TestDb, most: u32) -> PgPool {
    let env = db.env(Role::Owner);
    let settings = Settings::from_lookup(Role::Owner, |name| {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    })
    .unwrap();
    ledger_kernel::connect(&settings, most).await.unwrap()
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

fn outcome_of(result: Result<sqlx::postgres::PgRow, sqlx::Error>) -> Outcome {
    match result {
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

async fn call(tx: &mut Transaction<'_, Postgres>, sql: &'static str, args: &[Value]) -> Outcome {
    let mut query = sqlx::query(sql);
    for arg in args {
        query = match arg {
            Value::String(text) => query.bind(text.clone()),
            other => query.bind(other.clone()),
        };
    }
    outcome_of(query.fetch_one(&mut **tx).await)
}

fn ok(outcome: Outcome) -> Value {
    match outcome {
        Outcome::Value(value) => value,
        other => panic!("expected a value, got {other:?}"),
    }
}

/// The detail of a refusal of `rule`.
fn refused(outcome: Outcome, rule: &str) -> Value {
    match outcome {
        Outcome::Error { code, detail, .. } if code == REFUSED && detail["rule"] == rule => detail,
        other => panic!("expected a refusal ({REFUSED}, {rule}), got {other:?}"),
    }
}

/// The message of an invalid input.
fn invalid(outcome: Outcome) -> String {
    match outcome {
        Outcome::Error { code, message, .. } if code == INVALID => message,
        other => panic!("expected invalid input ({INVALID}), got {other:?}"),
    }
}

fn denied(outcome: Outcome) {
    match outcome {
        Outcome::Error { code, .. } if code == DENIED => {}
        other => panic!("expected permission denied ({DENIED}), got {other:?}"),
    }
}

async fn make(tx: &mut Transaction<'_, Postgres>, doc: Value) -> Outcome {
    call(
        tx,
        "select pg_catalog.to_jsonb(d) from kernel.make_document($1) d",
        &[doc],
    )
    .await
}

async fn next(tx: &mut Transaction<'_, Postgres>, doc_type: &str) -> Outcome {
    call(
        tx,
        "select pg_catalog.to_jsonb(kernel.next_number($1))",
        &[json!(doc_type)],
    )
    .await
}

async fn lines(tx: &mut Transaction<'_, Postgres>, document: &Value, lines: Value) -> Outcome {
    call(
        tx,
        "select kernel.write_document_lines($1::uuid, $2)",
        &[document["id"].clone(), lines],
    )
    .await
}

async fn link(tx: &mut Transaction<'_, Postgres>, from: &Value, to: &Value, kind: &str) -> Outcome {
    call(
        tx,
        "select kernel.link_documents($1::uuid, $2::uuid, $3)",
        &[from["id"].clone(), to["id"].clone(), json!(kind)],
    )
    .await
}

async fn write_entry(tx: &mut Transaction<'_, Postgres>, entry: Value) -> Outcome {
    call(tx, "select kernel.write_entry($1, null)", &[entry]).await
}

async fn post_entry(tx: &mut Transaction<'_, Postgres>, entry: Value) -> Outcome {
    call(tx, "select kernel.post_entry($1)", &[entry]).await
}

async fn event(tx: &mut Transaction<'_, Postgres>, key: &str) -> Outcome {
    call(
        tx,
        "select kernel.append_event($1)",
        &[json!({
            "command": "sale.record", "inputs": {}, "result": {"ok": true}, "actor": "owner",
            "idempotency_key": key, "correlation_id": format!("c-{key}")
        })],
    )
    .await
}

/// A shop: cash and sales in SGD, a shoe in two sizes, sales and refunds numbered, and the links a shop's pack names.
/// Returns the business and its root unit.
async fn shop(db: &TestDb) -> (String, String) {
    let b = business(db).await;
    let mut t = tx(&db.app, &b).await;
    for (code, negative) in [("CASH", false), ("SALES", true)] {
        ok(call(
            &mut t,
            "select kernel.add_record($1, $2)",
            &[
                json!("account"),
                json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": negative}),
            ],
        )
        .await);
    }
    ok(call(
        &mut t,
        "select kernel.add_record($1, $2)",
        &[
            json!("item"),
            json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-43"}, {"sku": "SHOE-44"}]}),
        ],
    )
    .await);
    ok(event(&mut t, "setup").await);
    t.commit().await.unwrap();
    // what the installer's numbering and link-kinds sections will write (task 3)
    sqlx::query(
        "insert into kernel.numbering (business_id, doc_type, prefix, next_no) \
         values ($1::uuid, 'sale', 'S-', 1), ($1::uuid, 'refund', 'R-', 1)",
    )
    .bind(&b)
    .execute(&db.owner)
    .await
    .unwrap();
    sqlx::query(
        "insert into kernel.link_kind (business_id, kind, from_doc_type, to_doc_type) \
         values ($1::uuid, 'refund_of', 'refund', 'sale'), ($1::uuid, 'exchange_of', 'sale', 'sale')",
    )
    .bind(&b)
    .execute(&db.owner)
    .await
    .unwrap();
    let root: String = sqlx::query(
        "select id::text from foundation.org_unit where business_id = $1::uuid and code = 'ROOT'",
    )
    .bind(&b)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    (b, root)
}

/// A document to make: of `doc_type`, in the root unit, with a total and its tax when given.
fn doc(doc_type: &str, root: &str, totals: Option<(i64, i64)>) -> Value {
    let mut doc = json!({
        "doc_type": doc_type, "status": "posted", "effective_at": "2026-12-01T10:00:00+08:00", "unit": root,
    });
    if let Some((total, tax)) = totals {
        doc["currency"] = json!("SGD");
        doc["total_minor"] = json!(total);
        doc["tax_minor"] = json!(tax);
    }
    doc
}

fn from_outside(mut doc: Value, source: &str, outside_ref: &str) -> Value {
    doc["source"] = json!(source);
    doc["outside_ref"] = json!(outside_ref);
    doc
}

/// One line of a shoe, at a price that includes 9% GST.
fn line(sku: &str, total: i64, tax: i64) -> Value {
    json!({
        "sku": sku, "quantity": "1", "unit_price_minor": total, "total_minor": total,
        "tax_code": "SR", "tax_rate": "9", "tax_minor": tax,
    })
}

/// The money entry of a sale of `total`, cash against sales.
fn sale_entry(total: i64) -> Value {
    json!({
        "kind": "money", "effective_at": "2026-12-01T10:00:00+08:00",
        "lines": [
            {"account": "CASH", "amount_minor": total, "currency": "SGD"},
            {"account": "SALES", "amount_minor": -total, "currency": "SGD"},
        ],
    })
}

/// A sale of S$109.00 with its line, recorded in its own event. Returns the document.
async fn recorded_sale(db: &TestDb, b: &str, root: &str, key: &str) -> Value {
    let mut t = tx(&db.owner, b).await;
    let sale = ok(make(&mut t, doc("sale", root, Some((10900, 900)))).await);
    ok(lines(&mut t, &sale, json!([line("SHOE-43", 10900, 900)])).await);
    ok(event(&mut t, key).await);
    t.commit().await.unwrap();
    sale
}

async fn journal_next(db: &TestDb, b: &str) -> i64 {
    sqlx::query("select next_no from kernel.numbering where business_id = $1::uuid and doc_type = 'journal'")
        .bind(b)
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0)
}

async fn numbers(db: &TestDb, b: &str, doc_type: &str) -> Vec<String> {
    sqlx::query("select number from kernel.document where business_id = $1::uuid and doc_type = $2 order by number")
        .bind(b)
        .bind(doc_type)
        .fetch_all(&db.owner)
        .await
        .unwrap()
        .iter()
        .map(|row| row.get(0))
        .collect()
}

/// An entry the kernel puts under a document of its own event: no journal document, no `J-` number.
#[tokio::test]
async fn an_entry_goes_under_a_document_of_its_own_event() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    let sale = ok(make(&mut t, doc("sale", &root, Some((10900, 900)))).await);
    assert_eq!(sale["number"], "S-000001");
    assert_eq!(
        ok(lines(&mut t, &sale, json!([line("SHOE-43", 10900, 900)])).await)["lines"],
        1
    );
    let mut entry = sale_entry(10900);
    entry["document_id"] = sale["id"].clone();
    let written = ok(write_entry(&mut t, entry).await);
    assert_eq!(written["document"], "S-000001");
    ok(event(&mut t, "sale-1").await);
    t.commit().await.unwrap();
    assert_eq!(
        journal_next(&db, &b).await,
        1,
        "no journal number was taken"
    );
    let row = sqlx::query(
        "select count(*) filter (where e.document_id = d.id), \
                (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('line_no', l.line_no, 'sku', v.sku, \
                   'total_minor', l.total_minor, 'tax_code', l.tax_code, 'tax_rate', l.tax_rate::text, \
                   'tax_minor', l.tax_minor, 'discount_minor', l.discount_minor, \
                   'order_discount_minor', l.order_discount_minor)) \
                   from kernel.document_line l join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id \
                  where l.business_id = d.business_id and l.document_id = d.id) \
           from kernel.document d join kernel.entry e on e.business_id = d.business_id \
          where d.business_id = $1::uuid and d.number = 'S-000001' group by d.business_id, d.id",
    )
    .bind(&b)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(row.get::<i64, _>(0), 1, "the entry is under the sale");
    assert_eq!(
        row.get::<Value, _>(1),
        json!([{"line_no": 1, "sku": "SHOE-43", "total_minor": 10900, "tax_code": "SR", "tax_rate": "9.0000",
                "tax_minor": 900, "discount_minor": 0, "order_discount_minor": 0}])
    );
    db.drop().await;
}

/// SAL-005: an entry pointed at a document of an earlier event is refused, naming its number.
#[tokio::test]
async fn sal_005_an_entry_pointed_at_an_earlier_events_document_is_refused() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let sale = recorded_sale(&db, &b, &root, "sale-1").await;
    let mut t = tx(&db.owner, &b).await;
    let mut entry = sale_entry(10900);
    entry["document_id"] = sale["id"].clone();
    let detail = refused(write_entry(&mut t, entry).await, "entry.own-document");
    assert!(
        detail.to_string().contains("S-000001"),
        "it names the document: {detail}"
    );
    t.rollback().await.unwrap();
    db.drop().await;
}

/// `post_entry` strips a `document_id`: the entry gets a journal document of its own, as before. (Pointed at a sale
/// of an earlier event, which `write_entry` itself refuses: a journal number can't follow a sale's in one event.)
#[tokio::test]
async fn post_entry_strips_a_document_id() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let sale = recorded_sale(&db, &b, &root, "sale-1").await;
    let mut t = tx(&db.owner, &b).await;
    let mut entry = sale_entry(500);
    entry["document_id"] = sale["id"].clone();
    let posted = ok(post_entry(&mut t, entry).await);
    assert_eq!(posted["document"], "J-000001");
    t.rollback().await.unwrap();
    db.drop().await;
}

/// Numbers are taken in type order within an event: a refund's before a sale's, never the other way.
#[tokio::test]
async fn a_sale_number_then_a_refund_number_is_refused() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    assert_eq!(ok(next(&mut t, "refund").await), "R-000001");
    assert_eq!(ok(next(&mut t, "sale").await), "S-000001");
    assert_eq!(
        ok(next(&mut t, "sale").await),
        "S-000002",
        "the same type again is in order"
    );
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    ok(make(&mut t, doc("sale", &root, None)).await);
    let message = invalid(make(&mut t, doc("refund", &root, None)).await);
    assert!(
        message.contains("sale") && message.contains("refund"),
        "it names both types: {message}"
    );
    t.rollback().await.unwrap();
    // create_document (a journal) takes its number through the same step
    let mut t = tx(&db.owner, &b).await;
    ok(next(&mut t, "sale").await);
    let message = invalid(post_entry(&mut t, sale_entry(500)).await);
    assert!(
        message.contains("sale") && message.contains("journal"),
        "it names both types: {message}"
    );
    t.rollback().await.unwrap();
    db.drop().await;
}

/// SAL-008: two exchanges and a sale at once, 200 rounds, on three connections. No deadlock, and every number once.
#[tokio::test]
async fn sal_008_numbers_have_no_gap_and_no_twin_under_load() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let pool = owners(&db, 3).await;
    for round in 0..200 {
        let mut tasks = Vec::new();
        for (who, types) in [
            ("x1", vec!["refund", "sale"]),
            ("x2", vec!["refund", "sale"]),
            ("s", vec!["sale"]),
        ] {
            let (pool, b, root) = (pool.clone(), b.clone(), root.clone());
            tasks.push(tokio::spawn(async move {
                let mut t = tx(&pool, &b).await;
                for doc_type in types {
                    if let Outcome::Error { code, message, .. } =
                        make(&mut t, doc(doc_type, &root, None)).await
                    {
                        return Err(format!(
                            "round {round}, {who}, {doc_type}: {code} {message}"
                        ));
                    }
                }
                if let Outcome::Error { code, message, .. } =
                    event(&mut t, &format!("{who}-{round}")).await
                {
                    return Err(format!("round {round}, {who}, event: {code} {message}"));
                }
                t.commit()
                    .await
                    .map_err(|e| format!("round {round}, {who}, commit: {e}"))
            }));
        }
        for task in tasks {
            task.await.unwrap().unwrap();
        }
    }
    let expected = |prefix: &str, n: usize| {
        (1..=n)
            .map(|i| format!("{prefix}{i:06}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(numbers(&db, &b, "refund").await, expected("R-", 400));
    assert_eq!(numbers(&db, &b, "sale").await, expected("S-", 600));
    pool.close().await;
    db.drop().await;
}

/// A second document with the same source and outside reference is refused, naming the first; under another source
/// the same reference is free.
#[tokio::test]
async fn an_outside_reference_is_taken_once_per_source() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    let first = ok(make(
        &mut t,
        from_outside(doc("sale", &root, None), "shopify", "#1001"),
    )
    .await);
    ok(event(&mut t, "order-1001").await);
    t.commit().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let detail = refused(
        make(
            &mut t,
            from_outside(doc("sale", &root, None), "shopify", "#1001"),
        )
        .await,
        "document.outside-ref-taken",
    );
    assert!(
        detail
            .to_string()
            .contains(first["number"].as_str().unwrap()),
        "it names the first: {detail}"
    );
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    ok(make(
        &mut t,
        from_outside(doc("sale", &root, None), "lazada", "#1001"),
    )
    .await);
    // the two come together or not at all
    let mut half = doc("sale", &root, None);
    half["source"] = json!("shopify");
    invalid(make(&mut t, half).await);
    t.rollback().await.unwrap();
    db.drop().await;
}

/// Two documents with the same outside reference at once: the unique index makes the second wait, then refuses it.
/// (A refund and a sale, so the two don't wait on the same counter first.)
#[tokio::test]
async fn an_outside_reference_taken_twice_at_once_is_refused() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let pool = owners(&db, 3).await;
    let mut first = tx(&pool, &b).await;
    let made = ok(make(
        &mut first,
        from_outside(doc("sale", &root, None), "shopify", "#2002"),
    )
    .await);
    let second = {
        let (pool, b, root) = (pool.clone(), b.clone(), root.clone());
        tokio::spawn(async move {
            let mut t = tx(&pool, &b).await;
            let outcome = make(
                &mut t,
                from_outside(doc("refund", &root, None), "shopify", "#2002"),
            )
            .await;
            let _ = t.rollback().await;
            outcome
        })
    };
    // let the second reach the index; without a unique index it never waits, and the loop ends after five seconds
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(5) {
        let waiting: i64 = sqlx::query(
            "select count(*) from pg_stat_activity where datname = current_database() and wait_event_type = 'Lock'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
        .get(0);
        if waiting > 0 || second.is_finished() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    ok(event(&mut first, "order-2002").await);
    first.commit().await.unwrap();
    let detail = refused(second.await.unwrap(), "document.outside-ref-taken");
    assert!(
        detail
            .to_string()
            .contains(made["number"].as_str().unwrap()),
        "it names the first: {detail}"
    );
    pool.close().await;
    db.drop().await;
}

/// A document's lines must add up to its total and its tax.
#[tokio::test]
async fn lines_that_do_not_add_up_are_refused() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    let sale = ok(make(&mut t, doc("sale", &root, Some((10900, 900)))).await);
    let detail = refused(
        lines(
            &mut t,
            &sale,
            json!([line("SHOE-43", 5450, 450), line("SHOE-44", 5000, 450)]),
        )
        .await,
        "document.lines-add-up",
    );
    let text = detail.to_string();
    assert!(
        text.contains("10900") && text.contains("10450"),
        "it names both sums: {detail}"
    );
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let sale = ok(make(&mut t, doc("sale", &root, Some((10900, 900)))).await);
    let detail = refused(
        lines(
            &mut t,
            &sale,
            json!([line("SHOE-43", 5450, 450), line("SHOE-44", 5450, 449)]),
        )
        .await,
        "document.lines-add-up",
    );
    let text = detail.to_string();
    assert!(
        text.contains("900") && text.contains("899"),
        "it names both sums: {detail}"
    );
    t.rollback().await.unwrap();
    db.drop().await;
}

/// Lines only for a document of this event, and only once.
#[tokio::test]
async fn lines_belong_to_their_documents_own_event_and_come_once() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let old = recorded_sale(&db, &b, &root, "sale-1").await;
    let mut t = tx(&db.owner, &b).await;
    refused(
        lines(&mut t, &old, json!([line("SHOE-43", 10900, 900)])).await,
        "document.lines-in-own-event",
    );
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let sale = ok(make(&mut t, doc("sale", &root, Some((10900, 900)))).await);
    ok(lines(&mut t, &sale, json!([line("SHOE-43", 10900, 900)])).await);
    invalid(lines(&mut t, &sale, json!([line("SHOE-43", 10900, 900)])).await);
    t.rollback().await.unwrap();
    db.drop().await;
}

/// A document with a total and no lines is a fault of the function that made it: its event is not recorded.
#[tokio::test]
async fn a_document_with_totals_and_no_lines_does_not_commit() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    ok(make(&mut t, doc("sale", &root, Some((10900, 900)))).await);
    ok(event(&mut t, "no-lines").await);
    match t.commit().await {
        Err(sqlx::Error::Database(error)) => {
            assert_eq!(error.code().as_deref(), Some(INVALID), "{error}")
        }
        other => panic!("expected the commit to fail, got {other:?}"),
    }
    let recorded: i64 = sqlx::query(
        "select count(*) from kernel.event where business_id = $1::uuid and idempotency_key = 'no-lines'",
    )
    .bind(&b)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(recorded, 0);
    assert!(numbers(&db, &b, "sale").await.is_empty());
    db.drop().await;
}

/// Links: of a kind that allows the two types, from a document of this event, never to itself.
#[tokio::test]
async fn links_follow_their_kinds_and_start_in_their_own_event() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let old = recorded_sale(&db, &b, &root, "sale-1").await;
    // a refusal ends its transaction: each case has its own
    let mut t = tx(&db.owner, &b).await;
    let refund = ok(make(&mut t, doc("refund", &root, None)).await);
    let detail = refused(
        link(&mut t, &refund, &old, "invoice_of").await,
        "document.link-kind",
    );
    assert!(
        detail.to_string().contains("invoice_of"),
        "it names the kind: {detail}"
    );
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let sale = ok(make(&mut t, doc("sale", &root, None)).await);
    let detail = refused(
        link(&mut t, &sale, &old, "refund_of").await,
        "document.link-kind",
    );
    let text = detail.to_string();
    assert!(
        text.contains("refund_of") && text.contains("sale"),
        "it names the kind and the types: {detail}"
    );
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let sale = ok(make(&mut t, doc("sale", &root, None)).await);
    invalid(link(&mut t, &sale, &sale, "exchange_of").await);
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let sale = ok(make(&mut t, doc("sale", &root, None)).await);
    refused(
        link(&mut t, &old, &sale, "exchange_of").await,
        "document.link-in-own-event",
    );
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let refund = ok(make(&mut t, doc("refund", &root, None)).await);
    let linked = ok(link(&mut t, &refund, &old, "refund_of").await);
    assert_eq!(
        linked,
        json!({"from": "R-000001", "to": "S-000001", "kind": "refund_of"})
    );
    ok(event(&mut t, "refund-1").await);
    t.commit().await.unwrap();
    db.drop().await;
}

/// A link is history: it is never changed or deleted.
#[tokio::test]
async fn a_link_is_unchangeable() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let old = recorded_sale(&db, &b, &root, "sale-1").await;
    let mut t = tx(&db.owner, &b).await;
    let refund = ok(make(&mut t, doc("refund", &root, None)).await);
    ok(link(&mut t, &refund, &old, "refund_of").await);
    ok(event(&mut t, "refund-1").await);
    t.commit().await.unwrap();
    for sql in [
        "update kernel.document_link set kind = 'exchange_of' returning pg_catalog.to_jsonb(kind)",
        "delete from kernel.document_link returning pg_catalog.to_jsonb(kind)",
    ] {
        let mut t = tx(&db.owner, &b).await;
        refused(call(&mut t, sql, &[]).await, "history.unchangeable");
    }
    db.drop().await;
}

/// None of the document functions is the service's: only the kernel's own `record_*` functions call them.
#[tokio::test]
async fn the_service_cannot_make_bare_documents() {
    let db = TestDb::fresh().await;
    let (b, root) = shop(&db).await;
    let old = recorded_sale(&db, &b, &root, "sale-1").await;
    for (sql, args) in [
        (
            "select pg_catalog.to_jsonb(d) from kernel.make_document($1) d",
            vec![doc("sale", &root, None)],
        ),
        (
            "select pg_catalog.to_jsonb(kernel.next_number($1))",
            vec![json!("sale")],
        ),
        (
            "select kernel.write_document_lines($1::uuid, $2)",
            vec![old["id"].clone(), json!([line("SHOE-43", 10900, 900)])],
        ),
        (
            "select kernel.link_documents($1::uuid, $2::uuid, $3)",
            vec![old["id"].clone(), old["id"].clone(), json!("refund_of")],
        ),
    ] {
        let mut t = tx(&db.app, &b).await;
        denied(call(&mut t, sql, &args).await);
    }
    db.drop().await;
}
