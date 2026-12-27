//! Tests of the business's own measures at the gate (milestone M7, task 5b: cases RPT-007, RPT-008, RPT-014). Written
//! before the code, from `docs/design/m7-shared-services.md`, "Task 5b in detail".
//!
//! As these tests use them:
//!   measure.define {code, expression, places?}  a business measure: arithmetic over base measures of one subject, in
//!                                               the expression language; version 1, or the next, the earlier retired
//!   measure.retire {code}                       the live version retired
//!   measure.list (read)                         each subject with its measures and groupings; the dimensions
//!   report.query                                a business measure is worked out from the base measures it reads, for
//!                                               each row; the answer names the versions used, and has `notes`

use ledger_api::{CommandRequest, Reply};
use ledger_gate::{Gate, Principal};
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

async fn asked_for(g: &Gate, who: &str, inputs: Value) -> Reply {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    g.read_as(&person(who), "report.query", &inputs).await
}

async fn answer(g: &Gate, who: &str, inputs: Value) -> Value {
    let reply = asked_for(g, who, inputs.clone()).await;
    assert!(reply.is_ok(), "{who} asks {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

async fn run(g: &Gate, who: &str, command: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(&person(who), command, &request(inputs), Some(key), false)
        .await
}

#[tokio::test]
async fn rpt_007_a_business_measure_combines_measures() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let defined = ok(
        &g,
        "measure.define",
        json!({"code": "avg_line", "expression": "amount_total / line_count"}),
        "m1",
    )
    .await;
    assert_eq!(
        defined,
        json!({"kind": "measure", "code": "avg_line", "version": 1, "subject": "journal_line"})
    );

    // its value is the two measures divided, to two places; the answer names it and what it read, with versions
    // (line_count counts every line, so the question keeps to the money accounts)
    let asked = answer(
        &g,
        "owner",
        json!({"measures": ["avg_line", "amount_total", "line_count"], "group_by": ["account"], "where": "account_kind = money"}),
    )
    .await;
    assert_eq!(
        asked["columns"],
        json!([
            "account",
            "currency",
            "avg_line",
            "amount_total",
            "line_count"
        ])
    );
    assert_eq!(
        asked["rows"],
        json!([
            {"account": "CASH", "currency": "SGD", "avg_line": "56.25", "amount_total": 22500, "line_count": 4},
            {"account": "SALES", "currency": "SGD", "avg_line": "-56.25", "amount_total": -22500, "line_count": 4}
        ])
    );
    assert_eq!(
        asked["measures"][0],
        json!({"code": "avg_line", "version": 1, "definition": "amount_total / line_count",
               "uses": [{"code": "amount_total", "version": 1}, {"code": "line_count", "version": 1}],
               "value": "number", "places": 2})
    );
    assert_eq!(asked["notes"], json!([]));
    // asked alone, it still sums what it reads; the scope of the asker limits it as any measure
    let alone = answer(
        &g,
        "bugis",
        json!({"measures": ["avg_line"], "where": "account = CASH"}),
    )
    .await;
    assert_eq!(
        alone["rows"],
        json!([{"currency": "SGD", "avg_line": "42.50"}])
    );

    // defined again: the next version, the earlier one retired by the same event
    let again = ok(
        &g,
        "measure.define",
        json!({"code": "avg_line", "expression": "amount_in / line_count", "places": 0}),
        "m2",
    )
    .await;
    assert_eq!(again["version"], 2);
    let versions: Vec<(i32, bool, bool)> = sqlx::query_as(
        "select m.version, m.retired_event_id is null, \
                coalesce(m.retired_event_id = (select n.created_event_id from control.report_measure n \
                                                where n.code = m.code and n.retired_event_id is null), false) \
           from control.report_measure m where m.code = 'avg_line' order by m.version",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(versions, vec![(1, false, true), (2, true, false)]);
    let now = answer(
        &g,
        "owner",
        json!({"measures": ["avg_line"], "where": "account = CASH"}),
    )
    .await;
    assert_eq!(now["rows"], json!([{"currency": "SGD", "avg_line": "56"}]));
    assert_eq!(
        (
            now["measures"][0]["version"].as_i64(),
            now["measures"][0]["definition"].as_str()
        ),
        (Some(2), Some("amount_in / line_count"))
    );

    // the list: the core's seven and the business's one, each with its definition; the groupings; the dimensions
    let listed = g.read_as(&person("mgr"), "measure.list", &Map::new()).await;
    let listed = listed
        .result_value()
        .unwrap_or_else(|| panic!("{listed:?}"))
        .clone();
    let subject = &listed["subjects"][0];
    assert_eq!(subject["code"], "journal_line");
    let measures = subject["measures"].as_array().unwrap();
    assert_eq!(measures.len(), 8, "{listed}");
    let mine = measures.iter().find(|m| m["code"] == "avg_line").unwrap();
    assert_eq!(
        mine,
        &json!({"code": "avg_line", "version": 2, "kind": "business", "definition": "amount_in / line_count",
                "value": "number", "places": 0, "origin": "business"})
    );
    let core = measures.iter().find(|m| m["code"] == "amount_out").unwrap();
    assert_eq!(
        core,
        &json!({"code": "amount_out", "version": 1, "kind": "base",
                "definition": "the sum of amount_minor below zero, given above zero", "value": "money", "origin": "core",
                "label": "Money out"})
    );
    assert_eq!(subject["groupings"].as_array().unwrap().len(), 11);
    assert_eq!(listed["dimensions"], json!(["channel"]));

    // retired: asking for it is an unknown measure; its code is free, and the next definition is version 3
    let retired = ok(&g, "measure.retire", json!({"code": "avg_line"}), "m3").await;
    assert_eq!(
        retired,
        json!({"kind": "measure", "code": "avg_line", "version": 2, "retired": true})
    );
    let gone = asked_for(&g, "owner", json!({"measures": ["avg_line"]})).await;
    assert_eq!(gone.exit_code(), 4, "{gone:?}");
    assert!(
        gone.error_body()
            .unwrap()
            .message
            .contains("measure avg_line"),
        "{gone:?}"
    );
    let twice = run(
        &g,
        "owner",
        "measure.retire",
        json!({"code": "avg_line"}),
        "m4",
    )
    .await;
    assert_eq!(twice.exit_code(), 4, "{twice:?}");
    assert!(
        twice.error_body().unwrap().message.contains("avg_line"),
        "{twice:?}"
    );
    assert_eq!(
        ok(
            &g,
            "measure.define",
            json!({"code": "avg_line", "expression": "amount_total"}),
            "m5"
        )
        .await["version"],
        3
    );
    db.drop().await;
}

#[tokio::test]
async fn exd_008_the_answer_says_what_kind_each_measure_is() {
    // a page and a file show money in its currency's decimals and a count as a whole number: the answer says which
    // is which, as measure.list does, so nothing is read twice (design m7, "Task 8d: what reading the code settled")
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    ok(
        &g,
        "measure.define",
        json!({"code": "avg_line", "expression": "amount_total / line_count", "places": 1}),
        "m1",
    )
    .await;
    let asked = answer(
        &g,
        "owner",
        json!({"measures": ["avg_line", "amount_total", "quantity_total", "line_count"], "group_by": ["account"]}),
    )
    .await;
    let kinds: Vec<(Value, Value, Value)> = asked["measures"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| (m["code"].clone(), m["value"].clone(), m["places"].clone()))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (json!("avg_line"), json!("number"), json!(1)),
            (json!("amount_total"), json!("money"), Value::Null),
            (json!("quantity_total"), json!("quantity"), Value::Null),
            (json!("line_count"), json!("number"), Value::Null),
        ],
        "{asked}"
    );
    // a business measure keeps what it read, beside its kind
    assert_eq!(
        asked["measures"][0]["uses"],
        json!([{"code": "amount_total", "version": 1}, {"code": "line_count", "version": 1}])
    );
}

#[tokio::test]
async fn a_row_a_measure_cannot_be_worked_out_for_is_empty_there_and_the_answer_says_so() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    // money out for each unit of money in: SALES has nothing in
    ok(
        &g,
        "measure.define",
        json!({"code": "out_per_in", "expression": "amount_out / amount_in", "places": 4}),
        "m1",
    )
    .await;
    let asked = answer(
        &g,
        "owner",
        json!({"measures": ["out_per_in", "amount_out"], "group_by": ["account"]}),
    )
    .await;
    assert_eq!(
        asked["rows"],
        json!([
            {"account": "CASH", "currency": "SGD", "out_per_in": "0.0000", "amount_out": 0},
            {"account": "SALES", "currency": "SGD", "out_per_in": null, "amount_out": 22500}
        ])
    );
    let notes = asked["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "{asked}");
    assert_eq!(
        (notes[0]["measure"].as_str(), notes[0]["rows"].as_i64()),
        (Some("out_per_in"), Some(1))
    );
    assert!(
        notes[0]["why"].as_str().unwrap().contains("zero"),
        "{asked}"
    );
    db.drop().await;
}

#[tokio::test]
async fn rpt_008_a_business_measure_cannot_reach_outside_the_model() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let events = count(&db, "select count(*) from kernel.event").await;
    for (n, (expression, word)) in [
        ("amount_minor * 2", "amount_minor"),
        ("kernel.event", "kernel"),
        ("pg_sleep(1)", "pg_sleep"),
        ("amount_total + (select 1)", "line 1"),
        ("amount_total; drop table kernel.event", "line 1"),
        ("amount_total > 0", "number"),
        ("1 + 2", "at least one measure"),
        ("", "expression"),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = run(
            &g,
            "owner",
            "measure.define",
            json!({"code": "mine", "expression": expression}),
            &format!("x{n}"),
        )
        .await;
        assert_eq!(refused.exit_code(), 4, "{expression}: {refused:?}");
        assert!(
            refused.error_body().unwrap().message.contains(word),
            "{expression}: {refused:?}"
        );
    }
    // places from 0 to 6; a code that is a plain word
    for (n, inputs) in [
        json!({"code": "mine", "expression": "amount_total", "places": 7}),
        json!({"code": "My Measure", "expression": "amount_total"}),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = run(
            &g,
            "owner",
            "measure.define",
            inputs.clone(),
            &format!("y{n}"),
        )
        .await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
    }
    // nothing written: no event, no measure
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from control.report_measure where kind = 'business'"
        )
        .await,
        0
    );
    // a dry run of a good one checks it and writes nothing
    let dry = g
        .run_as(
            &person("owner"),
            "measure.define",
            &request(json!({"code": "mine", "expression": "amount_total * 2"})),
            Some("d1"),
            true,
        )
        .await;
    assert!(dry.is_ok(), "{dry:?}");
    assert_eq!(
        count(
            &db,
            "select count(*) from control.report_measure where kind = 'business'"
        )
        .await,
        0
    );
    db.drop().await;
}

#[tokio::test]
async fn rpt_014_the_base_measures_are_the_installer_s() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let before = count(&db, "select count(*) from control.report_measure").await;
    // the command takes no aggregate and no column: an input it does not have is refused
    for (n, inputs) in [
        json!({"code": "mine", "aggregate": "sum", "column": "amount_minor"}),
        json!({"code": "mine", "expression": "amount_total", "aggregate": "sum"}),
        json!({"code": "mine", "expression": "amount_total", "column_name": "amount_minor"}),
        json!({"code": "mine", "expression": "amount_total", "kind": "base"}),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = run(
            &g,
            "owner",
            "measure.define",
            inputs.clone(),
            &format!("a{n}"),
        )
        .await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
    }
    // a base measure's code is not the business's to define or to retire
    for (n, (command, inputs)) in [
        (
            "measure.define",
            json!({"code": "amount_total", "expression": "amount_in"}),
        ),
        ("measure.retire", json!({"code": "amount_total"})),
    ]
    .into_iter()
    .enumerate()
    {
        let refused = run(&g, "owner", command, inputs, &format!("b{n}")).await;
        assert_eq!(refused.exit_code(), 4, "{command}: {refused:?}");
        assert!(
            refused.error_body().unwrap().message.contains("installer"),
            "{command}: {refused:?}"
        );
    }
    // a credential without the configuration: refused, exit 5; it may still read the list
    for who in ["mgr", "acct", "staff"] {
        let refused = run(
            &g,
            who,
            "measure.define",
            json!({"code": "mine", "expression": "amount_total"}),
            &format!("c-{who}"),
        )
        .await;
        assert_eq!(refused.exit_code(), 5, "{who}: {refused:?}");
    }
    // the service's own role, outside the gate: the tables are not its to write, and the function needs the gate's event
    for sql in [
        "insert into control.report_measure (business_id, subject_code, code, kind, aggregate, column_name, value_kind, origin) \
         select business_id, code, 'mine', 'base', 'sum', 'amount_minor', 'money', 'business' from control.report_subject",
        "update control.report_measure set aggregate = 'max' where code = 'amount_total'",
        "select control.define_measure('{\"code\": \"mine\", \"expression\": \"amount_total\", \"subject\": \"journal_line\"}'::jsonb)",
    ] {
        assert!(sqlx::query(sql).execute(&db.app).await.is_err(), "{sql}");
    }
    assert_eq!(
        count(&db, "select count(*) from control.report_measure").await,
        before,
        "nothing written"
    );
    // and the function itself writes a business measure only: never a base one, whatever it is handed
    let defined = ok(
        &g,
        "measure.define",
        json!({"code": "mine", "expression": "amount_total"}),
        "ok1",
    )
    .await;
    assert_eq!(defined["version"], 1);
    let kinds: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "select kind, aggregate, column_name from control.report_measure where code = 'mine'",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(kinds, vec![("business".to_string(), None, None)]);
    db.drop().await;
}
