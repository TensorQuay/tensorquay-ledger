//! Tests of the reporting model at the gate (milestone M7, task 5: cases RPT-001, RPT-003, RPT-004, RPT-005, RPT-009,
//! RPT-010, RPT-011, RPT-013). Written before the code, from `docs/design/m7-shared-services.md`, "Task 5 in detail",
//! and decision 0013.
//!
//! As these tests use it:
//!   report.query (read)  {measures, group_by?, where?, period?, unit_level?, limit?}
//!     -> {subject, as_of, period {from, to}, filters, columns, rows, row_count, more, measures [{code, version,
//!        definition}]}
//!     It runs in a read-only transaction with the caller's session: the lines of the units the caller reaches.
//!     Money is in minor units with its currency; a quantity is text with four places; a count is a number.
//!   The model comes with the business: the subject journal_line, its measures and its groupings, in control.report_*.

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;
use std::time::Duration;

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn business(db: &TestDb) {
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
}

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A sale at a unit: cash in, sales out, both lines tagged with the channel when there is one.
fn sale(unit: &str, amount: i64, channel: Option<&str>, at: &str) -> Value {
    let mut cash = json!({"account": "CASH", "amount_minor": amount, "currency": "SGD"});
    let mut sales = json!({"account": "SALES", "amount_minor": -amount, "currency": "SGD"});
    if let Some(channel) = channel {
        cash["dims"] = json!({"channel": channel});
        sales["dims"] = json!({"channel": channel});
    }
    json!({"kind": "money", "unit": unit, "effective_at": at, "lines": [cash, sales]})
}

fn shoes(from: &str, to: &str, n: i64, at: &str) -> Value {
    json!({"kind": "quantity", "effective_at": at, "lines": [
        {"account": from, "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
        {"account": to, "sku": "SHOE-38-BLK", "quantity": n.to_string()}
    ]})
}

/// The shop: RETAIL over SHOP-BUGIS and SHOP-ORCHARD, and WHOLESALE; the dimension channel; four sales and two
/// receipts. January 2083 in the business's own days: Bugis 60.00 (shop), Orchard 40.00 (online), Wholesale 100.00
/// (no channel). Half past midnight on 1 February, Singapore time: Bugis 25.00 (shop), which is still 31 January in
/// UTC. People: `mgr` Manager at RETAIL, `bugis` Manager at SHOP-BUGIS, `acct` Accountant, `staff` Staff at SHOP-BUGIS.
async fn shop(g: &Gate) {
    for (code, under) in [
        ("RETAIL", None),
        ("SHOP-BUGIS", Some("RETAIL")),
        ("SHOP-ORCHARD", Some("RETAIL")),
        ("WHOLESALE", None),
    ] {
        let mut unit = json!({"code": code, "name": code});
        if let Some(under) = under {
            unit["under"] = json!(under);
        }
        ok(g, "unit.add", unit, &format!("u-{code}")).await;
    }
    ok(
        g,
        "dimension.define",
        json!({"code": "channel", "name": "Sales channel"}),
        "d1",
    )
    .await;
    for value in ["shop", "online"] {
        ok(
            g,
            "dimvalue.add",
            json!({"dimension": "channel", "code": value, "name": value}),
            &format!("dv-{value}"),
        )
        .await;
    }
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    for (code, kind, unit) in [
        ("LOC-BUGIS", "quantity", Some("SHOP-BUGIS")),
        ("LOC-WH", "quantity", Some("WHOLESALE")),
        ("BND-SUPPLIERS", "boundary", None),
        ("BND-CUSTOMERS", "boundary", None),
    ] {
        let mut inputs = json!({"code": code, "name": code, "kind": kind});
        if let Some(unit) = unit {
            inputs["unit"] = json!(unit);
        }
        ok(g, "account.add", inputs, code).await;
    }
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "SHOE",
    )
    .await;
    ok(
        g,
        "journal.post",
        shoes("BND-SUPPLIERS", "LOC-BUGIS", 5, "2083-01-04T09:00:00+08:00"),
        "r1",
    )
    .await;
    ok(
        g,
        "journal.post",
        shoes("BND-SUPPLIERS", "LOC-WH", 8, "2083-01-04T09:30:00+08:00"),
        "r2",
    )
    .await;
    ok(
        g,
        "journal.post",
        sale(
            "SHOP-BUGIS",
            6000,
            Some("shop"),
            "2083-01-05T10:00:00+08:00",
        ),
        "s1",
    )
    .await;
    ok(
        g,
        "journal.post",
        sale(
            "SHOP-ORCHARD",
            4000,
            Some("online"),
            "2083-01-20T10:00:00+08:00",
        ),
        "s2",
    )
    .await;
    ok(
        g,
        "journal.post",
        sale("WHOLESALE", 10000, None, "2083-01-25T10:00:00+08:00"),
        "s3",
    )
    .await;
    ok(
        g,
        "journal.post",
        sale(
            "SHOP-BUGIS",
            2500,
            Some("shop"),
            "2083-02-01T00:30:00+08:00",
        ),
        "s4",
    )
    .await;
    for (code, role, units) in [
        ("mgr", "manager", Some("RETAIL")),
        ("bugis", "manager", Some("SHOP-BUGIS")),
        ("acct", "accountant", None),
        ("staff", "staff", Some("SHOP-BUGIS")),
    ] {
        ok(
            g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        let mut grant = json!({"actor": code, "role": role});
        if let Some(unit) = units {
            grant["units"] = json!([unit]);
        }
        ok(g, "role.grant", grant, &format!("g-{code}")).await;
    }
}

async fn asked(g: &Gate, who: &str, inputs: Value) -> Reply {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    g.read_as(&person(who), "report.query", &inputs).await
}

async fn answer(g: &Gate, who: &str, inputs: Value) -> Value {
    let reply = asked(g, who, inputs.clone()).await;
    assert!(reply.is_ok(), "{who} asks {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The rows of an answer as (the first column's value, the named column's value).
fn by(answer: &Value, key: &str, value: &str) -> Vec<(Value, Value)> {
    answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("rows: {answer}"))
        .iter()
        .map(|row| (row[key].clone(), row[value].clone()))
        .collect()
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

#[tokio::test]
async fn rpt_001_a_measure_by_a_grouping_is_the_sum_of_what_was_posted() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;

    let january = answer(
        &g,
        "owner",
        json!({"measures": ["amount_total"], "group_by": ["account"], "period": "2083-01"}),
    )
    .await;
    assert_eq!(january["subject"], "journal_line");
    assert_eq!(
        january["columns"],
        json!(["account", "currency", "amount_total"])
    );
    assert_eq!(
        january["rows"],
        json!([
            {"account": "CASH", "currency": "SGD", "amount_total": 20000},
            {"account": "SALES", "currency": "SGD", "amount_total": -20000}
        ])
    );
    assert_eq!(
        (january["row_count"].as_i64(), january["more"].as_bool()),
        (Some(2), Some(false))
    );
    // what the answer says of itself: the period, the measure's version and definition, when it was answered
    assert_eq!(
        january["period"],
        json!({"from": "2083-01-01", "to": "2083-01-31"})
    );
    assert_eq!(january["filters"], json!([]));
    assert_eq!(
        january["measures"],
        json!([{"code": "amount_total", "version": 1, "definition": "the sum of amount_minor", "value": "money"}])
    );
    assert!(
        january["as_of"]
            .as_str()
            .is_some_and(|at| at.len() >= 20 && at.starts_with("20")),
        "{january}"
    );

    // a day is the business's own: half past midnight on 1 February in Singapore is February, not January
    let february = answer(
        &g,
        "owner",
        json!({"measures": ["amount_in"], "group_by": ["month"], "where": "account = CASH"}),
    )
    .await;
    assert_eq!(
        february["rows"],
        json!([{"month": "2083-01", "currency": "SGD", "amount_in": 20000},
               {"month": "2083-02", "currency": "SGD", "amount_in": 2500}])
    );
    assert_eq!(
        february["filters"],
        json!([{"grouping": "account", "operator": "=", "values": ["CASH"]}])
    );
    // a balance as of a day is a period without a start
    let as_of = answer(
        &g,
        "owner",
        json!({"measures": ["amount_total"], "group_by": ["account"], "period": "..2083-01-20"}),
    )
    .await;
    assert_eq!(
        by(&as_of, "account", "amount_total"),
        vec![
            (json!("CASH"), json!(10000)),
            (json!("SALES"), json!(-10000))
        ]
    );
    assert_eq!(as_of["period"], json!({"from": null, "to": "2083-01-20"}));

    // in and out; a count; a quantity is text with its four places, and money says nothing of a quantity line
    let both = answer(
        &g,
        "owner",
        json!({"measures": ["amount_in", "amount_out", "line_count"], "group_by": ["account"]}),
    )
    .await;
    assert_eq!(
        both["rows"],
        json!([
            {"account": "BND-SUPPLIERS", "currency": null, "amount_in": 0, "amount_out": 0, "line_count": 2},
            {"account": "CASH", "currency": "SGD", "amount_in": 22500, "amount_out": 0, "line_count": 4},
            {"account": "LOC-BUGIS", "currency": null, "amount_in": 0, "amount_out": 0, "line_count": 1},
            {"account": "LOC-WH", "currency": null, "amount_in": 0, "amount_out": 0, "line_count": 1},
            {"account": "SALES", "currency": "SGD", "amount_in": 0, "amount_out": 22500, "line_count": 4}
        ])
    );
    let goods = answer(
        &g,
        "owner",
        json!({"measures": ["quantity_total"], "group_by": ["account", "item"]}),
    )
    .await;
    assert_eq!(
        goods["rows"],
        json!([
            {"account": "BND-SUPPLIERS", "item": "SHOE-38-BLK", "quantity_total": "-13.0000"},
            {"account": "LOC-BUGIS", "item": "SHOE-38-BLK", "quantity_total": "5.0000"},
            {"account": "LOC-WH", "item": "SHOE-38-BLK", "quantity_total": "8.0000"}
        ])
    );
    // no grouping: one row; a limit cuts the rows and says so
    let total = answer(&g, "owner", json!({"measures": ["line_count"]})).await;
    assert_eq!(total["rows"], json!([{"line_count": 12}]));
    let cut = answer(
        &g,
        "owner",
        json!({"measures": ["line_count"], "group_by": ["account"], "limit": 2}),
    )
    .await;
    assert_eq!(
        (cut["row_count"].as_i64(), cut["more"].as_bool()),
        (Some(2), Some(true)),
        "{cut}"
    );

    // a hold is not posted: it is in no report until it is
    ok(
        &g,
        "journal.post",
        {
            let mut hold = shoes("LOC-BUGIS", "BND-CUSTOMERS", 2, "2083-01-06T10:00:00+08:00");
            hold["pending"] = json!(true);
            hold
        },
        "h1",
    )
    .await;
    let still = answer(&g, "owner", json!({"measures": ["line_count"]})).await;
    assert_eq!(still["rows"], json!([{"line_count": 12}]));
    ok(&g, "hold.post", json!({"hold": "h1"}), "post-h1").await;
    let posted = answer(
        &g,
        "owner",
        json!({"measures": ["quantity_total"], "where": "account = LOC-BUGIS"}),
    )
    .await;
    assert_eq!(posted["rows"], json!([{"quantity_total": "3.0000"}]));
    db.drop().await;
}

#[tokio::test]
async fn rpt_003_a_unit_rolls_up_what_is_under_it() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let cash_by_unit = |level: Option<i64>| {
        let mut inputs =
            json!({"measures": ["amount_in"], "group_by": ["unit"], "where": "account = CASH"});
        if let Some(level) = level {
            inputs["unit_level"] = json!(level);
        }
        inputs
    };
    // each unit alone
    let alone = answer(&g, "owner", cash_by_unit(None)).await;
    assert_eq!(
        by(&alone, "unit", "amount_in"),
        vec![
            (json!("SHOP-BUGIS"), json!(8500)),
            (json!("SHOP-ORCHARD"), json!(4000)),
            (json!("WHOLESALE"), json!(10000))
        ]
    );
    // at the level of RETAIL: its two shops add up; WHOLESALE, at the same level, is itself
    let rolled = answer(&g, "owner", cash_by_unit(Some(1))).await;
    assert_eq!(
        by(&rolled, "unit", "amount_in"),
        vec![
            (json!("RETAIL"), json!(12500)),
            (json!("WHOLESALE"), json!(10000))
        ]
    );
    // at the root: everything; a level deeper than a unit leaves it itself
    assert_eq!(
        by(
            &answer(&g, "owner", cash_by_unit(Some(0))).await,
            "unit",
            "amount_in"
        ),
        vec![(json!("ROOT"), json!(22500))]
    );
    assert_eq!(
        answer(&g, "owner", cash_by_unit(Some(2))).await["rows"],
        alone["rows"]
    );
    assert_eq!(
        answer(&g, "owner", cash_by_unit(Some(9))).await["rows"],
        alone["rows"]
    );
    // a filter on a unit takes everything under it
    let retail = answer(
        &g,
        "owner",
        json!({"measures": ["amount_in"], "where": "account = CASH; unit = RETAIL"}),
    )
    .await;
    assert_eq!(
        retail["rows"],
        json!([{"currency": "SGD", "amount_in": 12500}])
    );
    let two = answer(&g, "owner", json!({"measures": ["amount_in"], "where": "account = CASH; unit in SHOP-ORCHARD, WHOLESALE"})).await;
    assert_eq!(
        two["rows"],
        json!([{"currency": "SGD", "amount_in": 14000}])
    );
    // a unit that does not exist takes nothing: no row is not an error
    let none = answer(
        &g,
        "owner",
        json!({"measures": ["amount_in"], "group_by": ["unit"], "where": "unit = NOWHERE"}),
    )
    .await;
    assert_eq!(
        (none["rows"].clone(), none["row_count"].as_i64()),
        (json!([]), Some(0))
    );
    db.drop().await;
}

#[tokio::test]
async fn rpt_004_a_dimension_groups_and_a_line_without_it_is_a_row_of_its_own() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let grouped = answer(
        &g,
        "owner",
        json!({"measures": ["amount_in"], "group_by": ["channel"], "where": "account = CASH"}),
    )
    .await;
    assert_eq!(
        grouped["rows"],
        json!([
            {"channel": "online", "currency": "SGD", "amount_in": 4000},
            {"channel": "shop", "currency": "SGD", "amount_in": 8500},
            {"channel": null, "currency": "SGD", "amount_in": 10000}
        ])
    );
    // the rows add up to the ungrouped total
    let total = answer(
        &g,
        "owner",
        json!({"measures": ["amount_in"], "where": "account = CASH"}),
    )
    .await;
    let sum: i64 = grouped["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["amount_in"].as_i64().unwrap())
        .sum();
    assert_eq!(Some(sum), total["rows"][0]["amount_in"].as_i64());
    // a dimension filters too, with the other groupings
    let shop_only = answer(
        &g,
        "owner",
        json!({"measures": ["amount_in"], "group_by": ["unit", "channel"],
                                               "where": "account = CASH; channel in shop, online"}),
    )
    .await;
    assert_eq!(
        shop_only["rows"],
        json!([
            {"unit": "SHOP-BUGIS", "channel": "shop", "currency": "SGD", "amount_in": 8500},
            {"unit": "SHOP-ORCHARD", "channel": "online", "currency": "SGD", "amount_in": 4000}
        ])
    );
    db.drop().await;
}

#[tokio::test]
async fn rpt_005_a_scope_limits_the_rows() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let question =
        json!({"measures": ["amount_in"], "group_by": ["unit"], "where": "account = CASH"});
    // the accountant sees the whole business; the manager of RETAIL its two shops; the manager of Bugis, Bugis
    assert_eq!(
        answer(&g, "acct", question.clone()).await["rows"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        by(
            &answer(&g, "mgr", question.clone()).await,
            "unit",
            "amount_in"
        ),
        vec![
            (json!("SHOP-BUGIS"), json!(8500)),
            (json!("SHOP-ORCHARD"), json!(4000))
        ]
    );
    assert_eq!(
        by(
            &answer(&g, "bugis", question.clone()).await,
            "unit",
            "amount_in"
        ),
        vec![(json!("SHOP-BUGIS"), json!(8500))]
    );
    // a total is the total of what the caller sees, and a roll-up adds only that
    let all = json!({"measures": ["amount_in"], "group_by": ["unit"], "where": "account = CASH", "unit_level": 0});
    assert_eq!(
        by(&answer(&g, "bugis", all.clone()).await, "unit", "amount_in"),
        vec![(json!("ROOT"), json!(8500))]
    );
    assert_eq!(
        by(&answer(&g, "mgr", all).await, "unit", "amount_in"),
        vec![(json!("ROOT"), json!(12500))]
    );
    // asking for a unit out of reach gives nothing, not an error that tells it is there
    let out = answer(
        &g,
        "bugis",
        json!({"measures": ["amount_in"], "where": "account = CASH; unit = WHOLESALE"}),
    )
    .await;
    // (money is by currency, and there is no line to have one: no row)
    assert_eq!(
        (out["rows"].clone(), out["row_count"].as_i64()),
        (json!([]), Some(0))
    );
    // staff may not read the journal: refused, exit 5
    let refused = asked(&g, "staff", question).await;
    assert_eq!(refused.exit_code(), 5, "{refused:?}");
    db.drop().await;
}

/// The lines a session sees: through the subject's view, and through the entries' own row-level security. They are the same
/// but for a place's line, which goes by the place (`a_place_s_line_is_the_place_s`); no entry here touches two places.
async fn lines_seen(g: &Gate, who: &str) -> (Vec<(String, i32)>, Vec<(String, i32)>) {
    let mut tx = g.session(&person(who)).await.unwrap();
    let through_the_view: Vec<(String, i32)> =
        sqlx::query_as("select entry_id::text, line_no from reporting.journal_line order by 1, 2")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    let through_the_policies: Vec<(String, i32)> = sqlx::query_as(
        "select l.entry_id::text, l.line_no from kernel.entry_line l \
           join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
          where e.phase = 'posted' order by 1, 2",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    (through_the_view, through_the_policies)
}

#[tokio::test]
async fn rpt_005_the_subject_s_view_shows_exactly_what_row_level_security_shows() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    // a clerk who sees only what the clerk made, and makes one sale; and a second business with a sale of its own
    ok(
        &g,
        "role.add",
        json!({"code": "clerk", "name": "Clerk", "for_kind": "person"}),
        "c1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "clerk", "resource": "command:journal.post", "scope": "all"}),
        "c2",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "clerk", "resource": "read:report.query", "scope": "own"}),
        "c3",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "clerk", "kind": "person"}),
        "c4",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "clerk", "role": "clerk"}),
        "c5",
    )
    .await;
    let own = g
        .run_as(
            &person("clerk"),
            "journal.post",
            &request(sale("SHOP-ORCHARD", 700, None, "2083-01-08T10:00:00+08:00")),
            Some("c6"),
            false,
        )
        .await;
    assert!(own.is_ok(), "{own:?}");

    let mut sizes = Vec::new();
    for who in ["owner", "acct", "mgr", "bugis", "staff", "clerk"] {
        let (view, policies) = lines_seen(&g, who).await;
        assert_eq!(
            view, policies,
            "{who}: the view and the policies show the same lines"
        );
        sizes.push((who, view.len()));
    }
    // and they are not the same for everyone: all fourteen lines; RETAIL's ten (the receipt and two sales at Bugis, two
    // sales at Orchard); the six of Bugis, for its manager and for its staff; the clerk's own two
    assert_eq!(
        sizes,
        vec![
            ("owner", 14),
            ("acct", 14),
            ("mgr", 10),
            ("bugis", 6),
            ("staff", 6),
            ("clerk", 2)
        ]
    );
    // the clerk's question is answered from the clerk's own lines
    let asked = answer(
        &g,
        "clerk",
        json!({"measures": ["amount_in", "line_count"], "group_by": ["account"]}),
    )
    .await;
    assert_eq!(
        asked["rows"],
        json!([{"account": "CASH", "currency": "SGD", "amount_in": 700, "line_count": 1},
               {"account": "SALES", "currency": "SGD", "amount_in": 0, "line_count": 1}])
    );
    // a session with no business set sees nothing; nor does a session of another business
    let nothing: i64 = sqlx::query_scalar("select count(*) from reporting.journal_line")
        .fetch_one(&db.app)
        .await
        .unwrap();
    assert_eq!(nothing, 0);
    let mut other = db.app.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', '00000000-0000-7000-8000-000000000009', true), set_config('ledger.scope', 'all', true)")
        .execute(&mut *other)
        .await
        .unwrap();
    let elsewhere: i64 = sqlx::query_scalar("select count(*) from reporting.journal_line")
        .fetch_one(&mut *other)
        .await
        .unwrap();
    assert_eq!(elsewhere, 0);
    // the transaction is closed before the database is dropped: an open one would keep it
    other.rollback().await.unwrap();
    db.drop().await;
}

#[tokio::test]
async fn rpt_009_a_filter_s_value_is_a_value() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let events = count(&db, "select count(*) from kernel.event").await;
    for hostile in [
        "x'; drop table kernel.event; --",
        "CASH' or '1'='1",
        "CASH\\",
        "$1",
        "%",
    ] {
        let quoted = hostile.replace('"', "\"\"");
        let said = answer(
            &g,
            "owner",
            json!({"measures": ["line_count"], "group_by": ["account"],
                                              "where": format!("account = \"{quoted}\"")}),
        )
        .await;
        assert_eq!(
            (said["rows"].clone(), said["row_count"].as_i64()),
            (json!([]), Some(0)),
            "{hostile}"
        );
        // the same in a dimension's value and in a unit's code
        let said = answer(&g, "owner", json!({"measures": ["line_count"],
                                              "where": format!("channel = \"{quoted}\"; unit = \"{quoted}\"")})).await;
        assert_eq!(said["rows"], json!([{"line_count": 0}]), "{hostile}");
    }
    // nothing else happened: the events are there, as many as before, and the chain verifies
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events
    );
    let verified = g.read("audit.verify", &Map::new()).await;
    assert_eq!(verified.result_value().unwrap()["ok"], true, "{verified:?}");
    db.drop().await;
}

#[tokio::test]
async fn rpt_010_an_unknown_code_is_refused_and_named() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let refused = asked(
        &g,
        "owner",
        json!({"measures": ["amount_total", "profit"], "group_by": ["account", "colour"],
                                           "where": "shelf = A1"}),
    )
    .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    let error = refused.error_body().unwrap();
    assert_eq!(error.code, ErrorCode::Invalid);
    for word in ["measure profit", "grouping colour", "grouping shelf"] {
        assert!(error.message.contains(word), "{word}: {}", error.message);
    }
    // the form of a question: no measure; a period that is not one; a filter that does not read
    for (inputs, word) in [
        // the gate's own check of the form of an input, as for every read
        (json!({"group_by": ["account"]}), "measures: required"),
        (
            json!({"measures": [], "group_by": ["account"]}),
            "at least one code",
        ),
        (
            json!({"measures": ["line_count"], "period": "January"}),
            "period January",
        ),
        (
            json!({"measures": ["line_count"], "where": "account"}),
            "does not read",
        ),
        (json!({"measures": ["line_count"], "limit": 20000}), "limit"),
    ] {
        let refused = asked(&g, "owner", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
        assert!(
            refused.error_body().unwrap().message.contains(word),
            "{inputs}: {refused:?}"
        );
    }
    // a dimension that was never defined is an unknown grouping; once defined it is one
    let unknown = asked(
        &g,
        "owner",
        json!({"measures": ["line_count"], "group_by": ["project"]}),
    )
    .await;
    assert_eq!(unknown.exit_code(), 4, "{unknown:?}");
    ok(
        &g,
        "dimension.define",
        json!({"code": "project", "name": "Project"}),
        "d-project",
    )
    .await;
    let known = answer(
        &g,
        "owner",
        json!({"measures": ["line_count"], "group_by": ["project"]}),
    )
    .await;
    assert_eq!(known["rows"], json!([{"project": null, "line_count": 12}]));
    db.drop().await;
}

/// The subject's view as the migration made it, wrapped by the test: `select v.* from (<the view>) v <and more>`. It
/// stays the owner's view, as the migration's is: read as its caller it could not read a line's fields (task 5e found
/// the wrapper failing for that, not for what its test meant).
async fn wrap_view(db: &TestDb, and_more: &str) {
    let made: String =
        sqlx::query_scalar("select pg_get_viewdef('reporting.journal_line'::regclass)")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    let sql = format!(
        "create or replace view reporting.journal_line with (security_barrier) as select v.* from ({}) v {and_more}",
        made.trim().trim_end_matches(';')
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .execute(&db.owner)
        .await
        .unwrap();
}

#[tokio::test]
async fn rpt_011_a_slow_question_stops_at_its_limit_and_returns_nothing() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    // the subject made slow: half a second for a question; the gate's limit is 150 milliseconds
    wrap_view(&db, "where pg_sleep(0.05) is not null").await;
    let slow = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_statement_timeout(Duration::from_millis(150));
    let events = count(&db, "select count(*) from kernel.event").await;
    let stopped = asked(
        &slow,
        "owner",
        json!({"measures": ["line_count"], "group_by": ["account"]}),
    )
    .await;
    assert_eq!(stopped.exit_code(), 1, "{stopped:?}");
    let error = stopped.error_body().unwrap();
    assert!(error.message.contains("time limit"), "{error:?}");
    // the report's own words, not the gate's for any statement (task 8e): a question is made smaller by its period and
    // its groupings (found when task 5g ran task 5's breaks again)
    assert!(
        error.message.contains("nothing is returned") && error.message.contains("fewer groupings"),
        "{error:?}"
    );
    assert!(stopped.result_value().is_none(), "no row: {stopped:?}");
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events,
        "nothing written"
    );
    // with the usual limit the same question is answered
    let answered = answer(&g, "owner", json!({"measures": ["line_count"]})).await;
    assert_eq!(answered["rows"], json!([{"line_count": 12}]));
    db.drop().await;
}

#[tokio::test]
async fn rpt_013_nothing_a_report_does_is_kept() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    // a subject whose view writes: a function the service's role may run, and a table it may write
    for sql in [
        "create table public.t5_scratch (n integer)",
        "create sequence public.t5_numbers",
        "grant insert, select on public.t5_scratch to ledger_app",
        "grant usage on sequence public.t5_numbers to ledger_app",
        "create function public.t5_writes() returns integer language plpgsql volatile as \
         $$ begin insert into public.t5_scratch values (1); return 1; end $$",
        "grant execute on function public.t5_writes() to ledger_app",
    ] {
        sqlx::query(sql).execute(&db.owner).await.unwrap();
    }
    // outside a report the service's role can write there: only the report's transaction stops it
    sqlx::query("select public.t5_writes()")
        .execute(&db.app)
        .await
        .unwrap();
    assert_eq!(
        count(&db, "select count(*) from public.t5_scratch").await,
        1
    );
    wrap_view(&db, "where public.t5_writes() > 0").await;
    // outside a report the view does write: in a plain session of the owner's, each line it reads leaves a row, so the
    // test below cannot pass for another reason than the report's own transaction
    let mut plain = g.session(&person("owner")).await.unwrap();
    let read: i64 = sqlx::query_scalar("select count(*) from reporting.journal_line")
        .fetch_one(&mut *plain)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("select count(*) from public.t5_scratch")
        .fetch_one(&mut *plain)
        .await
        .unwrap();
    assert!(
        read > 0 && left > read,
        "the view wrote as it read: {read} lines, {left} rows"
    );
    plain.rollback().await.unwrap();
    let events = count(&db, "select count(*) from kernel.event").await;
    let refused = asked(&g, "owner", json!({"measures": ["line_count"]})).await;
    assert_eq!(refused.exit_code(), 1, "{refused:?}");
    assert!(refused.result_value().is_none(), "{refused:?}");
    assert_eq!(
        count(&db, "select count(*) from public.t5_scratch").await,
        1,
        "the write was refused"
    );
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events
    );
    // a sequence does not move either
    wrap_view(&db, "where nextval('public.t5_numbers') > 0").await;
    let refused = asked(&g, "owner", json!({"measures": ["line_count"]})).await;
    assert_eq!(refused.exit_code(), 1, "{refused:?}");
    assert_eq!(
        count(&db, "select last_value from public.t5_numbers").await,
        1
    );
    assert!(
        !sqlx::query_scalar::<_, bool>("select is_called from public.t5_numbers")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    );
    db.drop().await;
}

#[tokio::test]
async fn the_model_comes_with_the_business_and_the_service_cannot_write_it() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let _g = Gate::open(db.app.clone()).await.unwrap();
    let subjects: Vec<(String, String, String)> = sqlx::query_as(
        "select code, view_name, read_group from control.report_subject order by code",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        subjects,
        ["journal_line", "tax_line"].map(|subject| (
            subject.to_string(),
            subject.to_string(),
            "journal-read".to_string()
        ))
    );
    let measures: Vec<String> = sqlx::query_scalar(
        "select code from control.report_measure where origin = 'core' order by code",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        measures,
        [
            "amount_in",
            "amount_out",
            "amount_total",
            "line_count",
            "quantity_in",
            "quantity_out",
            "quantity_total",
            "tax_amount",
            "tax_gross",
            "tax_line_count",
            "tax_value"
        ]
    );
    let groupings: Vec<String> =
        sqlx::query_scalar("select code from control.report_grouping where subject_code = 'journal_line' order by code")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    assert_eq!(
        groupings,
        [
            "account",
            "account_kind",
            "currency",
            "day",
            "document",
            "item",
            "item_code",
            "month",
            "party",
            "unit",
            "year"
        ]
    );
    // a second business gets its own
    sqlx::query("insert into foundation.business (name, time_zone) values ('Second', 'UTC')")
        .execute(&db.owner)
        .await
        .unwrap();
    assert_eq!(
        count(&db, "select count(*) from control.report_measure").await,
        22
    );
    // the service's role reads the model and writes none of it; a name that is not a plain word is refused by its table
    for sql in [
        "update control.report_measure set column_name = 'quantity' where code = 'amount_total'",
        "insert into control.report_grouping (business_id, subject_code, code, kind, column_name, origin) \
         select business_id, 'journal_line', 'mine', 'column', 'account', 'core' from control.report_subject limit 1",
        "delete from control.report_subject",
    ] {
        let refused = sqlx::query(sql)
            .execute(&db.app)
            .await
            .unwrap_err()
            .to_string();
        assert!(refused.contains("permission denied"), "{sql}: {refused}");
    }
    for sql in [
        "update control.report_measure set column_name = 'amount_minor) from x --' where code = 'amount_total'",
        "update control.report_subject set view_name = 'Journal Line'",
        "update control.report_measure set aggregate = 'median' where code = 'amount_total'",
    ] {
        let refused = sqlx::query(sql)
            .execute(&db.owner)
            .await
            .unwrap_err()
            .to_string();
        assert!(refused.contains("check constraint"), "{sql}: {refused}");
    }
    // the schema reporting holds views and no table
    assert_eq!(
        count(
            &db,
            "select count(*) from pg_class c join pg_namespace n on n.oid = c.relnamespace \
                    where n.nspname = 'reporting' and c.relkind not in ('v')"
        )
        .await,
        0
    );
    db.drop().await;
}

/// What a reader's report says lies at each place, and what `balance.list` says of it.
async fn at_the_places(g: &Gate, who: &str) -> (Vec<(String, f64)>, Vec<(String, f64)>) {
    let sorted = |rows: &Value, value: &str| {
        let mut found: Vec<(String, f64)> = rows
            .as_array()
            .unwrap_or_else(|| panic!("rows: {rows}"))
            .iter()
            .filter(|row| {
                row["account"]
                    .as_str()
                    .is_some_and(|code| code.starts_with("LOC-"))
            })
            .map(|row| {
                let there = row[value].as_str().unwrap().parse::<f64>().unwrap();
                (row["account"].as_str().unwrap().to_string(), there)
            })
            .filter(|(_, there)| *there != 0.0)
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
    };
    let report = answer(
        g,
        who,
        json!({"measures": ["quantity_total"], "group_by": ["account"], "where": "account_kind = quantity"}),
    )
    .await;
    let balances = g.read_as(&person(who), "balance.list", &Map::new()).await;
    assert!(balances.is_ok(), "{who}: {balances:?}");
    let balances = balances.result_value().unwrap();
    (
        sorted(&report["rows"], "quantity_total"),
        sorted(&balances["balances"], "quantity"),
    )
}

/// A line of a place is the place's, whatever unit its entry lands on (M8). Goods moved between two shops, or opened for two in
/// one entry, are one entry of the unit above both: the manager of one had a report without them, and read less than nothing
/// on a shelf that wasn't empty.
#[tokio::test]
async fn a_place_s_line_is_the_place_s() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    ok(
        &g,
        "account.add",
        json!({"code": "LOC-ORCHARD", "name": "LOC-ORCHARD", "kind": "quantity", "unit": "SHOP-ORCHARD"}),
        "p1",
    )
    .await;
    // 5 at Bugis, 8 at Wholesale; then 2 from Bugis to Orchard (an entry of RETAIL) and 1 to Wholesale (one of the root)
    for (to, n, key) in [("LOC-ORCHARD", 2, "p2"), ("LOC-WH", 1, "p3")] {
        ok(
            &g,
            "journal.post",
            shoes("LOC-BUGIS", to, n, "2083-01-10T09:00:00+08:00"),
            key,
        )
        .await;
    }
    let (bugis, orchard, wholesale) = (
        ("LOC-BUGIS".to_string(), 2.0),
        ("LOC-ORCHARD".to_string(), 2.0),
        ("LOC-WH".to_string(), 9.0),
    );
    for (who, there) in [
        ("owner", vec![bugis.clone(), orchard.clone(), wholesale]),
        ("mgr", vec![bugis.clone(), orchard]),
        ("bugis", vec![bugis]),
    ] {
        let (report, balances) = at_the_places(&g, who).await;
        assert_eq!(report, there, "{who}: the report");
        assert_eq!(balances, there, "{who}: the balances");
    }
    // a report by unit has each line in its place's: nothing that was moved stands in the unit above, or in the sender's
    let by_unit = answer(
        &g,
        "owner",
        json!({"measures": ["quantity_total"], "group_by": ["unit"], "where": "account_kind = quantity"}),
    )
    .await;
    let units: Vec<(String, f64)> = by(&by_unit, "unit", "quantity_total")
        .into_iter()
        .map(|(unit, n)| {
            (
                unit.as_str().unwrap().to_string(),
                n.as_str().unwrap().parse().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        units,
        vec![
            ("SHOP-BUGIS".to_string(), 2.0),
            ("SHOP-ORCHARD".to_string(), 2.0),
            ("WHOLESALE".to_string(), 9.0)
        ],
        "{by_unit}"
    );
    // money has no place: a line of it is its entry's unit's, as before, and what is posted above stays above
    ok(
        &g,
        "journal.post",
        sale("RETAIL", 900, None, "2083-01-11T10:00:00+08:00"),
        "p4",
    )
    .await;
    let cash = json!({"measures": ["amount_in"], "where": "account = CASH"});
    for (who, cents) in [("mgr", 13400), ("bugis", 8500)] {
        let seen = answer(&g, who, cash.clone()).await;
        assert_eq!(seen["rows"][0]["amount_in"], json!(cents), "{who}: {seen}");
    }
    // who sees only what they made sees both ends of what they moved, wherever the places are
    for (command, inputs, key) in [
        (
            "role.add",
            json!({"code": "mover", "name": "Mover", "for_kind": "person"}),
            "m1",
        ),
        (
            "permission.set",
            json!({"role": "mover", "resource": "command:journal.post", "scope": "all"}),
            "m2",
        ),
        (
            "permission.set",
            json!({"role": "mover", "resource": "read:report.query", "scope": "own"}),
            "m3",
        ),
        ("actor.add", json!({"code": "mo", "kind": "person"}), "m4"),
        ("role.grant", json!({"actor": "mo", "role": "mover"}), "m5"),
    ] {
        ok(&g, command, inputs, key).await;
    }
    let moved = g
        .run_as(
            &person("mo"),
            "journal.post",
            &request(shoes("LOC-WH", "LOC-BUGIS", 3, "2083-01-12T09:00:00+08:00")),
            Some("m6"),
            false,
        )
        .await;
    assert!(moved.is_ok(), "{moved:?}");
    let own = answer(
        &g,
        "mo",
        json!({"measures": ["quantity_total"], "group_by": ["account"]}),
    )
    .await;
    assert_eq!(
        by(&own, "account", "quantity_total"),
        vec![
            (json!("LOC-BUGIS"), json!("3.0000")),
            (json!("LOC-WH"), json!("-3.0000"))
        ],
        "{own}"
    );
    db.drop().await;
}

/// RPT-023: the day decides, not the bound on the moments: a sale half an hour into the day, and one half an hour before its
/// end, are of that day in the time zones farthest from Greenwich, with a session at the other end of the world.
#[tokio::test]
async fn rpt_023_the_edges_of_a_day_far_from_greenwich() {
    let db = TestDb::fresh().await;
    business(&db).await;
    shop(&Gate::open(db.app.clone()).await.unwrap()).await;
    let ends = [
        ("Pacific/Kiritimati", "+14:00"),
        ("Pacific/Pago_Pago", "-11:00"),
    ];
    for (n, (zone, offset)) in ends.into_iter().enumerate() {
        // the service's own sessions are in UTC, as its driver asks for: here the farthest there is
        let far = ends[1 - n].0;
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .after_connect(move |connection, _| {
                Box::pin(async move {
                    sqlx::query("select set_config('TimeZone', $1, false)")
                        .bind(far)
                        .execute(connection)
                        .await
                        .map(|_| ())
                })
            })
            .connect_with((*db.app.connect_options()).clone())
            .await
            .unwrap();
        let session: String = sqlx::query_scalar("select current_setting('TimeZone')")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(session, far);
        let g = Gate::open(pool).await.unwrap();
        sqlx::query("update foundation.business set time_zone = $1")
            .bind(zone)
            .execute(&db.owner)
            .await
            .unwrap();
        let day = format!("2084-05-1{n}");
        for (m, time) in ["00:30:00", "23:30:00"].into_iter().enumerate() {
            let at = format!("{day}T{time}{offset}");
            let sold = sale("SHOP-BUGIS", 700, None, &at);
            ok(&g, "journal.post", sold, &format!("edge-{n}-{m}")).await;
        }
        let asked = answer(
            &g,
            "owner",
            json!({"measures": ["line_count"], "group_by": ["day"], "period": day}),
        )
        .await;
        assert_eq!(
            by(&asked, "day", "line_count"),
            [(json!(day), json!(4))],
            "{zone}: {asked}"
        );
    }
}

/// RPT-023: a question for one day reads that day's entries by the index, through each view and for a reader of one shop too.
/// The plan is asked for with whole tables made dear, as they are in a shop of some years: what a condition cannot reach below
/// a view's barrier shows as a table read whole all the same.
#[tokio::test]
async fn rpt_023_a_day_is_read_by_its_moments() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    for view in ["journal_line", "tax_line"] {
        for scope in ["all", "unit"] {
            let mut tx = db.app.begin().await.unwrap();
            for (name, value) in [
                ("ledger.business_id", business.as_str()),
                ("ledger.scope", scope),
                ("enable_seqscan", "off"),
            ] {
                sqlx::query("select set_config($1, $2, true)")
                    .bind(name)
                    .bind(value)
                    .execute(&mut *tx)
                    .await
                    .unwrap();
            }
            let plan: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "explain (costs off) select count(*) from reporting.{view} l \
                  where l.business_id = '{business}'::uuid and l.day >= '2083-01-31'::date and l.day <= '2083-01-31'::date \
                    and l.at >= ('2083-01-31'::date - 2)::timestamptz and l.at < ('2083-01-31'::date + 3)::timestamptz"
            )))
            .fetch_all(&mut *tx)
            .await
            .unwrap();
            let plan = plan.join("\n");
            // found by its moments, not only filtered by them
            assert!(
                plan.contains("entry_effective_key")
                    && plan.lines().any(
                        |line| line.contains("Index Cond:") && line.contains("effective_at >=")
                    ),
                "{view} {scope}: {plan}"
            );
        }
    }
}

/// RPT-023: the bound is set by the gate's own question, not only by the builder's tests: where the view gives every row a
/// moment long ago, a question for a day finds none, and one without days finds them all.
#[tokio::test]
async fn rpt_023_the_gate_s_question_carries_the_bound() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let lines = |period: Option<&str>| {
        let mut inputs = json!({"measures": ["line_count"], "group_by": ["account_kind"]});
        if let Some(period) = period {
            inputs["period"] = json!(period);
        }
        inputs
    };
    let january = answer(&g, "owner", lines(Some("2083-01"))).await;
    assert_ne!(january["rows"], json!([]), "{january}");
    let made: String =
        sqlx::query_scalar("select pg_get_viewdef('reporting.journal_line'::regclass)")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    let long_ago = made.replace(
        "l.effective_at AS at",
        "'1990-01-01 00:00:00+00'::timestamptz AS at",
    );
    assert_ne!(made, long_ago, "the view gives a row's moment as `at`");
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "create or replace view reporting.journal_line with (security_barrier) as {long_ago}"
    )))
    .execute(&db.owner)
    .await
    .unwrap();
    let january = answer(&g, "owner", lines(Some("2083-01"))).await;
    assert_eq!(january["rows"], json!([]), "{january}");
    let ever = answer(&g, "owner", lines(None)).await;
    assert_ne!(ever["rows"], json!([]), "{ever}");
}
