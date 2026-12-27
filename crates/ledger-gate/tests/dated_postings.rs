//! Tests of a posting that says when it takes effect (milestone M7, task 5d: cases KER-033, KER-034). Written before
//! the code, from `docs/design/m7-shared-services.md`, "Task 5d in detail".
//!
//! As these tests use it:
//!   hold.post     {hold, quantity? | amount_minor?, effective_at?}   the posted entry takes effect then; the service's
//!                                                                    clock when it is not given
//!   event.reverse {event, effective_at?}                             the same for the reversal
//!   report.query  reads an entry's day on the business's calendar

use ledger_api::{CommandRequest, Reply};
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
    let g = Gate::open(db.app.clone()).await.unwrap();
    for (code, kind) in [("LOC", "quantity"), ("BND", "boundary")] {
        ok(
            &g,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    for code in ["CASH", "SALES"] {
        ok(&g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38"}]}),
        "SHOE",
    )
    .await;
    ok(
        &g,
        "journal.post",
        shoes("BND", "LOC", 20, Some("2083-01-04T09:00:00+08:00")),
        "receipt",
    )
    .await;
    g
}

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn shoes(from: &str, to: &str, n: i64, at: Option<&str>) -> Value {
    let mut entry = json!({"kind": "quantity", "lines": [
        {"account": from, "sku": "SHOE-38", "quantity": (-n).to_string()},
        {"account": to, "sku": "SHOE-38", "quantity": n.to_string()}
    ]});
    if let Some(at) = at {
        entry["effective_at"] = json!(at);
    }
    entry
}

/// A hold of `n` pairs off the shelf, asked for on 1 March 2027.
fn held(n: i64) -> Value {
    let mut entry = shoes("LOC", "BND", n, Some("2083-03-01T09:00:00+08:00"));
    entry["pending"] = json!(true);
    entry
}

/// The business's day of the entry a command wrote, by the command's key.
async fn day_of(db: &TestDb, key: &str) -> String {
    sqlx::query_scalar(
        "select (e.effective_at at time zone 'Asia/Singapore')::date::text \
           from kernel.entry e join kernel.event v on v.business_id = e.business_id and v.id = e.event_id \
          where v.idempotency_key = $1",
    )
    .bind(key)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

async fn today(db: &TestDb) -> String {
    sqlx::query_scalar("select (now() at time zone 'Asia/Singapore')::date::text")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// What left the shelf, by day, as a report tells it.
async fn left_the_shelf_by_day(g: &Gate) -> Value {
    let inputs: Map<String, Value> =
        json!({"measures": ["quantity_out"], "group_by": ["day"], "where": "account = LOC"})
            .as_object()
            .unwrap()
            .clone();
    let reply = g.read("report.query", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap()["rows"].clone()
}

#[tokio::test]
async fn ker_033_a_posted_hold_says_when_it_takes_effect() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let today = today(&db).await;
    // posted with a day: the entry takes effect on that day, whatever the service's clock says
    ok(&g, "journal.post", held(3), "h1").await;
    ok(
        &g,
        "hold.post",
        json!({"hold": "h1", "effective_at": "2083-03-15T10:00:00+08:00"}),
        "p1",
    )
    .await;
    assert_eq!(day_of(&db, "p1").await, "2083-03-15");
    // a part of a hold, with a day: the same; the day is the business's own (half past midnight in Singapore)
    ok(&g, "journal.post", held(4), "h2").await;
    ok(
        &g,
        "hold.post",
        json!({"hold": "h2", "quantity": "1", "effective_at": "2083-04-01T00:30:00+08:00"}),
        "p2",
    )
    .await;
    assert_eq!(day_of(&db, "p2").await, "2083-04-01");
    // posted with no day: the service's clock, as before
    ok(&g, "journal.post", held(2), "h3").await;
    ok(&g, "hold.post", json!({"hold": "h3"}), "p3").await;
    assert_eq!(day_of(&db, "p3").await, today);
    // a report by day tells it so. On 4 January goods only came in: nothing that was asked moved, so that day has no line (M8)
    assert_eq!(
        left_the_shelf_by_day(&g).await,
        json!([
            {"day": today, "quantity_out": "2.0000"},
            {"day": "2083-03-15", "quantity_out": "3.0000"},
            {"day": "2083-04-01", "quantity_out": "1.0000"}
        ])
    );
    // a time that does not read is refused, and the hold is still a hold
    ok(&g, "journal.post", held(1), "h4").await;
    let refused = run(
        &g,
        "hold.post",
        json!({"hold": "h4", "effective_at": "the day after"}),
        "p4",
    )
    .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    ok(
        &g,
        "hold.post",
        json!({"hold": "h4", "effective_at": "2083-05-02T10:00:00+08:00"}),
        "p5",
    )
    .await;
    assert_eq!(day_of(&db, "p5").await, "2083-05-02");
    // a hold is still resolved once, with a day or without
    let twice = run(
        &g,
        "hold.post",
        json!({"hold": "h1", "effective_at": "2083-06-01T10:00:00+08:00"}),
        "p6",
    )
    .await;
    assert_eq!(twice.exit_code(), 2, "{twice:?}");
    // the balance is what was posted, whatever the days: 20 less 3, 1, 2 and 1
    let balances = g
        .read(
            "balance.list",
            json!({"account": "LOC"}).as_object().unwrap(),
        )
        .await;
    assert_eq!(
        balances.result_value().unwrap()["balances"][0]["quantity"],
        "13.0000"
    );
    db.drop().await;
}

#[tokio::test]
async fn ker_034_a_reversal_says_when_it_takes_effect() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let today = today(&db).await;
    let sale = |amount: i64, at: &str| {
        json!({"kind": "money", "effective_at": at, "lines": [
            {"account": "CASH", "amount_minor": amount, "currency": "SGD"},
            {"account": "SALES", "amount_minor": -amount, "currency": "SGD"}
        ]})
    };
    ok(
        &g,
        "journal.post",
        sale(6000, "2083-03-10T10:00:00+08:00"),
        "s1",
    )
    .await;
    ok(
        &g,
        "journal.post",
        sale(4000, "2083-03-11T10:00:00+08:00"),
        "s2",
    )
    .await;
    // reversed with a day: the reversal takes effect on that day
    ok(
        &g,
        "event.reverse",
        json!({"event": "s1", "effective_at": "2083-04-02T10:00:00+08:00"}),
        "r1",
    )
    .await;
    assert_eq!(day_of(&db, "r1").await, "2083-04-02");
    // reversed with no day: the service's clock, as before
    ok(&g, "event.reverse", json!({"event": "s2"}), "r2").await;
    assert_eq!(day_of(&db, "r2").await, today);
    // a report by month: March has both sales, April takes the first back
    let inputs: Map<String, Value> =
        json!({"measures": ["amount_total"], "group_by": ["month"], "where": "account = CASH", "period": "2083"})
            .as_object()
            .unwrap()
            .clone();
    let by_month = g.read("report.query", &inputs).await;
    assert_eq!(
        by_month.result_value().unwrap()["rows"],
        json!([{"month": "2083-03", "currency": "SGD", "amount_total": 10000},
               {"month": "2083-04", "currency": "SGD", "amount_total": -6000}])
    );
    // an event is still reversed once; a time that does not read is refused
    let twice = run(
        &g,
        "event.reverse",
        json!({"event": "s1", "effective_at": "2083-05-01T10:00:00+08:00"}),
        "r3",
    )
    .await;
    assert_eq!(twice.exit_code(), 2, "{twice:?}");
    ok(
        &g,
        "journal.post",
        sale(100, "2083-03-12T10:00:00+08:00"),
        "s3",
    )
    .await;
    let refused = run(
        &g,
        "event.reverse",
        json!({"event": "s3", "effective_at": "soon"}),
        "r4",
    )
    .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    // the reversal still points to what it reverses
    let points: i64 = sqlx::query_scalar(
        "select count(*) from kernel.entry r join kernel.event v on v.business_id = r.business_id and v.id = r.event_id \
          where v.idempotency_key = 'r1' and r.reverses_entry_id is not null",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(points, 1);
    db.drop().await;
}

/// A line of a report is left out where nothing of what is asked moved, never because the sum is 0 (M8): a day on which two pairs
/// went out and came back has its line.
#[tokio::test]
async fn a_day_that_comes_to_nothing_is_not_a_day_of_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let there = shoes("LOC", "BND", 2, Some("2083-05-02T09:00:00+08:00"));
    ok(&g, "journal.post", there, "out").await;
    let back = shoes("BND", "LOC", 2, Some("2083-05-02T15:00:00+08:00"));
    ok(&g, "journal.post", back, "back").await;
    let net = json!({"code": "net", "expression": "quantity_in - quantity_out", "places": 0});
    ok(&g, "measure.define", net, "net").await;
    let asked = |measure: &str| {
        let inputs = json!({"measures": [measure], "group_by": ["day"], "where": "account = LOC", "period": "2083-01-01..2083-12-31"});
        inputs.as_object().unwrap().clone()
    };
    let days = async |measure: &str| {
        let reply = g.read("report.query", &asked(measure)).await;
        assert!(reply.is_ok(), "{reply:?}");
        reply.result_value().unwrap()["rows"].clone()
    };
    assert_eq!(
        days("net").await,
        json!([{"day": "2083-01-04", "net": "20"}, {"day": "2083-05-02", "net": "0"}])
    );
    assert_eq!(
        days("quantity_out").await,
        json!([{"day": "2083-05-02", "quantity_out": "2.0000"}]),
        "on 4 January nothing went out"
    );
}
