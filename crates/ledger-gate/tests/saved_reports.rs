//! Tests of saved reports at the gate (milestone M7, task 5f: case RPT-012). Written before the code, from
//! `docs/design/m7-shared-services.md`, "Task 5f in detail".
//!
//! As these tests use them:
//!   report.save   {code, name?, measures, group_by?, where?, period?, unit_level?, limit?}   a question kept under a
//!                 code, checked against the model when it is saved; version 1, or the next
//!   report.retire {code}
//!   report.run    (read) {code, period?}   the saved question asked now, as its asker; `period` takes the place of the
//!                 saved one; the answer names the report and its version
//!   report.list   (read)                   the saved reports: code, name, version, origin, the question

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

async fn asked(g: &Gate, who: &str, inputs: Value) -> Reply {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    g.read_as(&person(who), "report.query", &inputs).await
}

async fn answer(g: &Gate, who: &str, inputs: Value) -> Value {
    let reply = asked(g, who, inputs.clone()).await;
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

async fn read(g: &Gate, who: &str, name: &str, inputs: Value) -> Reply {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    g.read_as(&person(who), name, &inputs).await
}

async fn ran(g: &Gate, who: &str, inputs: Value) -> Value {
    let reply = read(g, who, "report.run", inputs.clone()).await;
    assert!(reply.is_ok(), "{who} runs {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The answer without what differs between two askings of the same question: when it was answered, and the report.
/// Without `all_days`, which is asked for a page or a file only.
fn rows_and_shape(answer: &Value) -> Value {
    let mut period = answer["period"].clone();
    if let Some(period) = period.as_object_mut() {
        period.remove("all_days");
    }
    json!({"columns": answer["columns"], "rows": answer["rows"], "row_count": answer["row_count"], "period": period,
           "filters": answer["filters"], "measures": answer["measures"], "more": answer["more"]})
}

#[tokio::test]
async fn rpt_012_a_saved_report_runs_as_saved() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let question = json!({"measures": ["amount_in", "line_count"], "group_by": ["unit", "month"], "where": "account = CASH", "period": "2083-01"});
    let mut saving = question.clone();
    saving["code"] = json!("cash-by-unit");
    saving["name"] = json!("Cash in, by unit and month");
    let saved = ok(&g, "report.save", saving, "save-1").await;
    assert_eq!(
        saved,
        json!({"kind": "report", "code": "cash-by-unit", "version": 1})
    );

    // run: the same rows as the question asked directly; the answer names the report and its version
    let direct = answer(&g, "owner", question.clone()).await;
    let run = ran(&g, "owner", json!({"code": "cash-by-unit"})).await;
    assert_eq!(rows_and_shape(&run), rows_and_shape(&direct));
    assert_eq!(run["rows"].as_array().unwrap().len(), 3, "{run}");
    assert_eq!(
        run["report"],
        json!({"code": "cash-by-unit", "version": 1, "name": "Cash in, by unit and month"})
    );
    // it runs as its asker: the manager of Bugis gets Bugis's rows, as for the question asked directly
    let as_bugis = ran(&g, "bugis", json!({"code": "cash-by-unit"})).await;
    assert_eq!(
        rows_and_shape(&as_bugis),
        rows_and_shape(&answer(&g, "bugis", question.clone()).await)
    );
    assert_eq!(as_bugis["rows"].as_array().unwrap().len(), 1, "{as_bugis}");
    // a period given at the run takes the place of the saved one; everything else is as saved
    let mut february = question.clone();
    february["period"] = json!("2083-02");
    let run = ran(
        &g,
        "owner",
        json!({"code": "cash-by-unit", "period": "2083-02"}),
    )
    .await;
    assert_eq!(
        rows_and_shape(&run),
        rows_and_shape(&answer(&g, "owner", february).await)
    );
    assert_eq!(
        run["period"],
        json!({"from": "2083-02-01", "to": "2083-02-28"})
    );
    for (inputs, word) in [
        (
            json!({"code": "cash-by-unit", "period": "February"}),
            "period February",
        ),
        (
            json!({"code": "cash-by-unit", "measures": ["line_count"]}),
            "measures",
        ),
        (json!({"code": "no-such-report"}), "no-such-report"),
        (json!({}), "code"),
    ] {
        let refused = read(&g, "owner", "report.run", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
        assert!(
            refused.error_body().unwrap().message.contains(word),
            "{inputs}: {refused:?}"
        );
    }

    // saved again: the next version, the earlier one retired by the same event; the run is the new question
    let mut changed = json!({"code": "cash-by-unit", "measures": ["amount_in"], "group_by": ["unit"], "where": "account = CASH"});
    let again = ok(&g, "report.save", changed.clone(), "save-2").await;
    assert_eq!(again["version"], 2);
    let versions: Vec<(i32, bool, bool)> = sqlx::query_as(
        "select s.version, s.retired_event_id is null, \
                coalesce(s.retired_event_id = (select n.created_event_id from control.saved_report n \
                                                where n.code = s.code and n.retired_event_id is null), false) \
           from control.saved_report s where s.code = 'cash-by-unit' order by s.version",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(versions, vec![(1, false, true), (2, true, false)]);
    let run = ran(&g, "owner", json!({"code": "cash-by-unit"})).await;
    assert_eq!(
        (
            run["report"]["version"].as_i64(),
            run["report"]["name"].clone()
        ),
        (Some(2), Value::Null)
    );
    assert_eq!(run["columns"], json!(["unit", "currency", "amount_in"]));
    changed.as_object_mut().unwrap().remove("code");
    assert_eq!(
        rows_and_shape(&run),
        rows_and_shape(&answer(&g, "owner", changed).await)
    );

    // the list: each live report with its question as it was given
    ok(
        &g,
        "report.save",
        json!({"code": "lines", "measures": ["line_count"]}),
        "save-3",
    )
    .await;
    let listed = read(&g, "mgr", "report.list", json!({})).await;
    assert_eq!(
        listed
            .result_value()
            .unwrap_or_else(|| panic!("{listed:?}"))["reports"],
        json!([
            {"code": "cash-by-unit", "version": 2, "name": null, "origin": "business",
             "question": {"measures": ["amount_in"], "group_by": ["unit"], "where": "account = CASH"}},
            {"code": "lines", "version": 1, "name": null, "origin": "business", "question": {"measures": ["line_count"]}}
        ])
    );

    // retired: it no longer runs; it is not retired twice; saved once more it is the next version
    assert_eq!(
        ok(&g, "report.retire", json!({"code": "lines"}), "retire-4").await,
        json!({"kind": "report", "code": "lines", "version": 1, "retired": true})
    );
    for (command, inputs) in [
        ("report.retire", json!({"code": "lines"})),
        ("report.retire", json!({"code": "never"})),
    ] {
        let refused = run_refused(&g, command, inputs).await;
        assert_eq!(refused.exit_code(), 4, "{refused:?}");
    }
    let gone = read(&g, "owner", "report.run", json!({"code": "lines"})).await;
    assert_eq!(gone.exit_code(), 4, "{gone:?}");
    assert_eq!(
        ok(
            &g,
            "report.save",
            json!({"code": "lines", "measures": ["line_count"]}),
            "save-5"
        )
        .await["version"],
        2
    );
    db.drop().await;
}

async fn run_refused(g: &Gate, command: &str, inputs: Value) -> Reply {
    g.run(
        command,
        &request(inputs.clone()),
        Some(&format!("x-{command}-{inputs}")),
        false,
    )
    .await
}

#[tokio::test]
async fn a_report_is_checked_when_it_is_saved_and_again_when_it_is_run() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let events = count(&db, "select count(*) from kernel.event").await;
    // a question that does not build is not saved: each fault is named, and nothing is written
    for (inputs, words) in [
        (
            json!({"code": "bad", "measures": ["profit"], "group_by": ["colour"]}),
            vec!["measure profit", "grouping colour"],
        ),
        (
            json!({"code": "bad", "measures": ["line_count"], "where": "account"}),
            vec!["does not read"],
        ),
        (
            json!({"code": "bad", "measures": ["line_count"], "period": "January"}),
            vec!["period January"],
        ),
        (
            json!({"code": "bad", "measures": ["line_count"], "limit": 20000}),
            vec!["limit"],
        ),
        (json!({"code": "bad"}), vec!["measures"]),
        (
            json!({"code": "Bad Code", "measures": ["line_count"]}),
            vec!["code"],
        ),
        (json!({"measures": ["line_count"]}), vec!["code"]),
    ] {
        let refused = run_refused(&g, "report.save", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
        let message = &refused.error_body().unwrap().message;
        assert!(
            words.iter().all(|word| message.contains(word)),
            "{inputs}: {message}"
        );
    }
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events,
        "nothing written"
    );
    assert_eq!(
        count(&db, "select count(*) from control.saved_report").await,
        0
    );

    // a measure that has gone since the report was saved: a fault when it is run, naming it
    ok(
        &g,
        "measure.define",
        json!({"code": "avg_line", "expression": "amount_total / line_count"}),
        "m1",
    )
    .await;
    ok(
        &g,
        "report.save",
        json!({"code": "averages", "measures": ["avg_line"], "group_by": ["account"]}),
        "keep-1",
    )
    .await;
    assert!(
        read(&g, "owner", "report.run", json!({"code": "averages"}))
            .await
            .is_ok()
    );
    ok(&g, "measure.retire", json!({"code": "avg_line"}), "m2").await;
    let broken = read(&g, "owner", "report.run", json!({"code": "averages"})).await;
    assert_eq!(broken.exit_code(), 4, "{broken:?}");
    assert!(
        broken
            .error_body()
            .unwrap()
            .message
            .contains("measure avg_line"),
        "{broken:?}"
    );

    // who may: saving is configuration; running and listing read the journal
    for who in ["mgr", "acct", "staff"] {
        let refused = run(
            &g,
            who,
            "report.save",
            json!({"code": "mine", "measures": ["line_count"]}),
            &format!("p-{who}"),
        )
        .await;
        assert_eq!(refused.exit_code(), 5, "{who}: {refused:?}");
    }
    ok(
        &g,
        "report.save",
        json!({"code": "all-lines", "measures": ["line_count"]}),
        "keep-2",
    )
    .await;
    assert!(
        read(&g, "acct", "report.run", json!({"code": "all-lines"}))
            .await
            .is_ok()
    );
    for name in ["report.run", "report.list"] {
        let refused = read(&g, "staff", name, json!({"code": "all-lines"})).await;
        assert_eq!(refused.exit_code(), 5, "{name}: {refused:?}");
    }

    // the classes are the asker's: a report grouped by a cost field is saved by the owner, and refused to one who reads
    // the journal without the class
    ok(&g, "field.add", json!({"record_type": "line", "name": "unit_cost", "data_type": "decimal", "scale": 2, "field_class": "cost"}), "f1").await;
    ok(
        &g,
        "report.save",
        json!({"code": "by-cost", "measures": ["line_count"], "group_by": ["line.unit_cost"]}),
        "keep-3",
    )
    .await;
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
        json!({"role": "clerk", "resource": "group:journal-read", "scope": "all"}),
        "c2",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "clerk", "kind": "person"}),
        "c3",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "clerk", "role": "clerk"}),
        "c4",
    )
    .await;
    assert!(
        read(&g, "owner", "report.run", json!({"code": "by-cost"}))
            .await
            .is_ok()
    );
    let refused = read(&g, "clerk", "report.run", json!({"code": "by-cost"})).await;
    assert_eq!(refused.exit_code(), 5, "{refused:?}");
    assert!(
        refused
            .error_body()
            .unwrap()
            .message
            .contains("line.unit_cost"),
        "{refused:?}"
    );
    db.drop().await;
}

// ---- M7, task 8d: report.render, the answer a page or a file is made from (design m7-shared-services.md, "Task 8d:
// what reading the code settled"). ledger-services draws it; the gate gives the answer, as the caller may read it.

async fn rendered(g: &Gate, who: &str, inputs: Value) -> Value {
    let reply = read(g, who, "report.render", inputs.clone()).await;
    assert!(reply.is_ok(), "{who} renders {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

#[tokio::test]
async fn exd_008_report_render_answers_as_report_run_or_report_query_do() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    let question = json!({"measures": ["amount_in", "line_count"], "group_by": ["unit", "month"], "where": "account = CASH", "period": "2083-01"});
    let mut saving = question.clone();
    saving["code"] = json!("cash-by-unit");
    saving["name"] = json!("Cash in, by unit and month");
    ok(&g, "report.save", saving, "save-1").await;

    // a saved report: report.run's answer, its name with it
    let page = rendered(
        &g,
        "owner",
        json!({"code": "cash-by-unit", "format": "pdf"}),
    )
    .await;
    let run = ran(&g, "owner", json!({"code": "cash-by-unit"})).await;
    assert_eq!(rows_and_shape(&page), rows_and_shape(&run));
    assert_eq!(page["report"], run["report"]);
    assert!(page["row_count"].as_i64().unwrap() > 0, "{page}");
    // its period replaced, as report.run takes it
    let february = rendered(
        &g,
        "owner",
        json!({"code": "cash-by-unit", "period": "2083-02", "format": "csv"}),
    )
    .await;
    let run = ran(
        &g,
        "owner",
        json!({"code": "cash-by-unit", "period": "2083-02"}),
    )
    .await;
    assert_eq!(rows_and_shape(&february), rows_and_shape(&run));
    // a question, as report.query answers it
    let mut asking = question.clone();
    asking["format"] = json!("csv");
    let file = rendered(&g, "owner", asking).await;
    assert_eq!(
        rows_and_shape(&file),
        rows_and_shape(&answer(&g, "owner", question).await)
    );
    assert_eq!(file["report"], Value::Null);

    // who may: those who read the journal; staff do not
    assert!(
        read(
            &g,
            "acct",
            "report.render",
            json!({"code": "cash-by-unit", "format": "pdf"})
        )
        .await
        .is_ok()
    );
    let refused = read(
        &g,
        "staff",
        "report.render",
        json!({"code": "cash-by-unit", "format": "pdf"}),
    )
    .await;
    assert_eq!(refused.exit_code(), 5, "{refused:?}");
}

#[tokio::test]
async fn report_render_takes_a_saved_report_or_a_question_and_a_format() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    shop(&g).await;
    ok(
        &g,
        "report.save",
        json!({"code": "lines", "measures": ["line_count"]}),
        "save-1",
    )
    .await;
    let message = |reply: &Reply| {
        reply
            .error_body()
            .map(|e| e.message.clone())
            .unwrap_or_default()
    };

    // both, or neither: refused, naming both
    for inputs in [
        json!({"code": "lines", "measures": ["line_count"], "format": "pdf"}),
        json!({"format": "pdf"}),
    ] {
        let refused = read(&g, "owner", "report.render", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
        assert!(
            message(&refused).contains("code") && message(&refused).contains("measures"),
            "{refused:?}"
        );
    }
    // a format that is neither pdf nor csv
    let refused = read(
        &g,
        "owner",
        "report.render",
        json!({"code": "lines", "format": "xls"}),
    )
    .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    assert!(
        message(&refused).contains("pdf") && message(&refused).contains("csv"),
        "{refused:?}"
    );
    // a saved report is asked as it was saved: a question's input beside its code is refused, naming it
    let refused = read(
        &g,
        "owner",
        "report.render",
        json!({"code": "lines", "group_by": ["unit"], "format": "pdf"}),
    )
    .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    assert!(message(&refused).contains("group_by"), "{refused:?}");
}

#[tokio::test]
async fn a_report_file_past_the_export_limit_is_refused_at_the_gate() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_export_max_rows(1);
    shop(&g).await;
    let question = json!({"measures": ["line_count"], "group_by": ["account"]});
    let rows = answer(&g, "owner", question.clone()).await["row_count"]
        .as_u64()
        .unwrap();
    assert!(
        rows > 1,
        "the question has more rows than the limit: {rows}"
    );
    let mut asking = question.clone();
    asking["format"] = json!("csv");
    let refused = read(&g, "owner", "report.render", asking).await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    let said = refused
        .error_body()
        .map(|e| e.message.clone())
        .unwrap_or_default();
    assert!(
        said.contains("LEDGER_EXPORT_MAX_ROWS") && said.contains(&rows.to_string()),
        "{said}"
    );
    // a page is not a file of rows: its own limit is the page's, drawn by ledger-services
    let mut asking = question;
    asking["format"] = json!("pdf");
    assert!(read(&g, "owner", "report.render", asking).await.is_ok());
}
