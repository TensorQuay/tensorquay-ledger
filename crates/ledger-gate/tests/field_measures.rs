//! Tests of a measure over a field and of a pack's measures at the gate (milestone M7, task 5e: case RPT-006). Written
//! before the code, from `docs/design/m7-shared-services.md`, "Task 5e in detail".
//!
//! As these tests use them:
//!   measure.install   {code, subject, aggregate, column? | field?, sign?, value_kind}   the installer's own: a base
//!                     measure of a pack, over a column of its subject or over a number field of the line
//!   measure.uninstall {code}                                                            the installer's own
//!   report.query      a measure that reads a field needs the field's class: refused, exit 5, naming the measure, the
//!                     field and its class, never answered with the hidden part left out; a business measure over it
//!                     needs the same; a line's field is a grouping too

use ledger_api::{CommandRequest, Reply, Source};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;

const PACK: &str = "ref-cost@1.0";

fn request(inputs: Value, source: Option<&str>) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: source.map(|reference| Source {
            kind: "pack".into(),
            reference: reference.into(),
        }),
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
    let reply = g
        .run(command, &request(inputs, None), Some(key), false)
        .await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A command of the installer, as a step of the pack.
async fn installed(installer: &Gate, command: &str, inputs: Value, step: &str) -> Reply {
    installer
        .run_as(
            &Principal::built_in("installer"),
            command,
            &request(inputs, Some(PACK)),
            Some(&format!("pack:{PACK}:{step}")),
            false,
        )
        .await
}

fn cost_total() -> Value {
    json!({"code": "cost_total", "subject": "journal_line", "aggregate": "sum", "field": "line.unit_cost", "value_kind": "number"})
}

/// The shop: on a line, a unit cost (class cost) and a cost centre (public). Three sales, each with a cost on its
/// SALES line: 60.00 (cost 35.50, centre A), 40.00 (cost 20.25, centre B), 25.00 (cost 15.25, centre A). A clerk reads
/// the journal and holds no class. The pack ref-cost is begun, and left installing for the tests to add its measures.
async fn shop(service: &Gate, installer: &Gate) {
    ok(service, "field.add", json!({"record_type": "line", "name": "unit_cost", "data_type": "decimal", "scale": 2, "field_class": "cost"}), "f1").await;
    ok(service, "field.add", json!({"record_type": "line", "name": "cost_centre", "data_type": "choice", "allowed_values": ["A", "B"]}), "f2").await;
    ok(
        service,
        "field.add",
        json!({"record_type": "line", "name": "note", "data_type": "text"}),
        "f3",
    )
    .await;
    for code in ["CASH", "SALES"] {
        ok(service, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    for (n, (amount, cost, centre)) in [
        (6000, "35.50", "A"),
        (4000, "20.25", "B"),
        (2500, "15.25", "A"),
    ]
    .into_iter()
    .enumerate()
    {
        ok(
            service,
            "journal.post",
            json!({"kind": "money", "effective_at": "2027-01-05T10:00:00+08:00", "lines": [
                {"account": "CASH", "amount_minor": amount, "currency": "SGD"},
                {"account": "SALES", "amount_minor": -amount, "currency": "SGD", "unit_cost": cost, "cost_centre": centre}
            ]}),
            &format!("s{n}"),
        )
        .await;
    }
    ok(
        service,
        "role.add",
        json!({"code": "clerk", "name": "Clerk", "for_kind": "person"}),
        "c1",
    )
    .await;
    ok(
        service,
        "permission.set",
        json!({"role": "clerk", "resource": "group:journal-read", "scope": "all"}),
        "c2",
    )
    .await;
    ok(
        service,
        "actor.add",
        json!({"code": "clerk", "kind": "person"}),
        "c3",
    )
    .await;
    ok(
        service,
        "role.grant",
        json!({"actor": "clerk", "role": "clerk"}),
        "c4",
    )
    .await;
    let begun = installed(
        installer,
        "pack.begin",
        json!({"code": "ref-cost", "kind": "domain", "version": "1.0", "digest": "ab".repeat(64)}),
        "begin",
    )
    .await;
    assert!(begun.is_ok(), "{begun:?}");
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

#[tokio::test]
async fn rpt_006_a_measure_needing_a_hidden_field_class_is_refused_not_reduced() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let service = Gate::open(db.app.clone()).await.unwrap();
    let installer = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    shop(&service, &installer).await;
    let made = installed(
        &installer,
        "measure.install",
        cost_total(),
        "measure:cost_total",
    )
    .await;
    assert_eq!(
        made.result_value().unwrap_or_else(|| panic!("{made:?}")),
        &json!({"kind": "measure", "code": "cost_total", "version": 1, "subject": "journal_line"})
    );
    // the owner holds every class: the cost by account, and by the line's cost centre
    let cost = answer(
        &service,
        "owner",
        json!({"measures": ["cost_total", "amount_out"], "group_by": ["account"]}),
    )
    .await;
    // (the CASH lines have money and no cost: the cost of nothing is a decimal zero, as text)
    assert_eq!(
        cost["rows"],
        json!([{"account": "CASH", "currency": "SGD", "cost_total": "0", "amount_out": 0},
               {"account": "SALES", "currency": "SGD", "cost_total": "71.00", "amount_out": 12500}])
    );
    assert_eq!(
        cost["measures"][0],
        json!({"code": "cost_total", "version": 1, "definition": "the sum of line.unit_cost", "value": "number"})
    );
    let by_centre = answer(
        &service,
        "owner",
        json!({"measures": ["cost_total"], "group_by": ["line.cost_centre"]}),
    )
    .await;
    assert_eq!(
        by_centre["rows"],
        json!([{"line.cost_centre": "A", "cost_total": "50.75"}, {"line.cost_centre": "B", "cost_total": "20.25"}])
    );
    // a business measure over it: a margin in dollars, with no hundred written into it (money enters a business
    // measure in its currency's major units: task 5g, RPT-015)
    ok(
        &service,
        "measure.define",
        json!({"code": "margin", "expression": "amount_out - cost_total"}),
        "m1",
    )
    .await;
    let margin = answer(
        &service,
        "owner",
        json!({"measures": ["margin"], "where": "account = SALES"}),
    )
    .await;
    assert_eq!(
        margin["rows"],
        json!([{"currency": "SGD", "margin": "54.00"}])
    );

    // the clerk reads the journal and holds no class: money is answered; the cost, and the margin over it, are
    // refused, exit 5, naming the measure, the field and the class; no row comes back, and nothing is left out quietly
    let plain = answer(&service, "clerk", json!({"measures": ["amount_out"], "group_by": ["line.cost_centre"], "where": "account = SALES"})).await;
    assert_eq!(plain["rows"].as_array().unwrap().len(), 2, "{plain}");
    for (inputs, measure) in [
        (json!({"measures": ["cost_total"]}), "cost_total"),
        (
            json!({"measures": ["amount_out", "cost_total"], "group_by": ["account"]}),
            "cost_total",
        ),
        (json!({"measures": ["margin"]}), "cost_total"),
        (json!({"measures": ["amount_out", "margin"]}), "cost_total"),
    ] {
        let refused = asked(&service, "clerk", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 5, "{inputs}: {refused:?}");
        let message = &refused.error_body().unwrap().message;
        assert!(
            message.contains(measure)
                && message.contains("line.unit_cost")
                && message.contains("cost"),
            "{inputs}: {message}"
        );
        assert!(refused.result_value().is_none(), "{refused:?}");
    }
    // the line's cost as a grouping is refused to the clerk too
    let refused = asked(
        &service,
        "clerk",
        json!({"measures": ["line_count"], "group_by": ["line.unit_cost"]}),
    )
    .await;
    assert_eq!(refused.exit_code(), 5, "{refused:?}");
    // and the view gives the clerk's session no value of that class, whatever asks: the cost centre, not the cost
    let mut clerk = service.session(&person("clerk")).await.unwrap();
    let seen: Vec<Value> = sqlx::query_scalar("select line_fields from reporting.journal_line where account = 'SALES' order by line_fields::text")
        .fetch_all(&mut *clerk)
        .await
        .unwrap();
    assert_eq!(seen.len(), 3);
    assert!(
        seen.iter()
            .all(|fields| fields.as_object().is_some_and(|f| f.len() == 1)),
        "only the public field: {seen:?}"
    );
    drop(clerk);

    // the field retired: the measure over it is no longer a measure, the margin over that no longer checks, and every
    // other question is answered as before
    ok(
        &service,
        "field.retire",
        json!({"record_type": "line", "name": "unit_cost"}),
        "retire",
    )
    .await;
    let still = answer(
        &service,
        "owner",
        json!({"measures": ["amount_out"], "where": "account = SALES"}),
    )
    .await;
    assert_eq!(
        still["rows"],
        json!([{"currency": "SGD", "amount_out": 12500}])
    );
    for measure in ["cost_total", "margin"] {
        let gone = asked(&service, "owner", json!({"measures": [measure]})).await;
        assert_eq!(gone.exit_code(), 4, "{measure}: {gone:?}");
        assert!(
            gone.error_body().unwrap().message.contains("cost_total"),
            "{gone:?}"
        );
    }
    db.drop().await;
}

#[tokio::test]
async fn rpt_014_a_base_measure_is_installed_by_the_installer_and_by_no_one_else() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let service = Gate::open(db.app.clone()).await.unwrap();
    let installer = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    shop(&service, &installer).await;
    // the service's gate refuses the installer's commands, to the owner too: rule installer.only
    for (command, inputs) in [
        ("measure.install", cost_total()),
        ("measure.uninstall", json!({"code": "cost_total"})),
    ] {
        let refused = service
            .run(
                command,
                &request(inputs, None),
                Some(&format!("x-{command}")),
                false,
            )
            .await;
        assert_eq!(refused.exit_code(), 5, "{command}: {refused:?}");
        assert_eq!(
            refused
                .error_body()
                .unwrap()
                .rule
                .as_ref()
                .map(|rule| rule.id.as_str()),
            Some("installer.only"),
            "{refused:?}"
        );
    }
    // and the service's role cannot call their functions
    for sql in [
        "select control.install_measure('{\"code\": \"x\", \"subject\": \"journal_line\", \"aggregate\": \"count\", \"value_kind\": \"number\"}'::jsonb)",
        "select control.uninstall_measure('{\"code\": \"amount_total\"}'::jsonb)",
    ] {
        let refused = sqlx::query(sql)
            .execute(&db.app)
            .await
            .unwrap_err()
            .to_string();
        assert!(refused.contains("permission denied"), "{sql}: {refused}");
    }
    // what the installer may not install: each is refused, and nothing is written
    let before = count(&db, "select count(*) from control.report_measure").await;
    for (n, (change, word)) in [
        (json!({"aggregate": "median"}), "aggregate"),
        (json!({"field": "line.colour"}), "line.colour"),
        (json!({"field": "line.note"}), "number"),
        (json!({"field": "party.grade"}), "line"),
        (
            json!({"field": null, "column": "amount_minor; drop"}),
            "column",
        ),
        (
            json!({"field": null, "column": "no_such_column"}),
            "no_such_column",
        ),
        (json!({"column": "amount_minor"}), "not both"),
        (json!({"subject": "ledger"}), "ledger"),
        (json!({"code": "amount_total"}), "amount_total"),
        (json!({"value_kind": "text"}), "value_kind"),
        (json!({"sign": "up"}), "sign"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut inputs = cost_total();
        for (name, value) in change.as_object().unwrap() {
            if value.is_null() {
                inputs.as_object_mut().unwrap().remove(name);
            } else {
                inputs[name] = value.clone();
            }
        }
        let refused = installed(
            &installer,
            "measure.install",
            inputs.clone(),
            &format!("measure:bad{n}"),
        )
        .await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
        assert!(
            refused.error_body().unwrap().message.contains(word),
            "{inputs}: {refused:?}"
        );
    }
    assert_eq!(
        count(&db, "select count(*) from control.report_measure").await,
        before,
        "nothing written"
    );

    // installed: a base measure of the pack; installed again with a change: the next version, the earlier one retired
    // by the same event; the pack lists it as its own
    assert!(
        installed(
            &installer,
            "measure.install",
            cost_total(),
            "measure:cost_total"
        )
        .await
        .is_ok()
    );
    let mut changed = cost_total();
    changed["sign"] = json!("positive");
    let again = installed(
        &installer,
        "measure.install",
        changed,
        "measure:cost_total-again",
    )
    .await;
    assert_eq!(
        again.result_value().unwrap_or_else(|| panic!("{again:?}"))["version"],
        2
    );
    let versions: Vec<(i32, String, String, bool)> = sqlx::query_as(
        "select version, kind, origin, retired_event_id is null from control.report_measure where code = 'cost_total' order by version",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        versions,
        vec![
            (1, "base".into(), "pack".into(), false),
            (2, "base".into(), "pack".into(), true)
        ]
    );
    assert_eq!(count(&db, "select count(*) from control.pack_object where pack_code = 'ref-cost' and object_kind = 'measure' and object_code = 'cost_total'").await, 1);
    // a measure over a column, with a count: the pack may bring those too
    let lines = installed(&installer, "measure.install",
        json!({"code": "money_lines", "subject": "journal_line", "aggregate": "count", "column": "amount_minor", "value_kind": "number"}), "measure:money_lines").await;
    assert!(lines.is_ok(), "{lines:?}");
    let counted = answer(&service, "owner", json!({"measures": ["money_lines"]})).await;
    assert_eq!(counted["rows"], json!([{"money_lines": 6}]));

    // uninstalled: it is no longer a measure, and a business measure that read it no longer checks, and says so
    ok(
        &service,
        "measure.define",
        json!({"code": "margin", "expression": "amount_out - cost_total"}),
        "m1",
    )
    .await;
    // (an object leaves a pack only while the pack is being removed: it is finished, then retired)
    assert!(
        installed(
            &installer,
            "pack.finish",
            json!({"code": "ref-cost"}),
            "finish"
        )
        .await
        .is_ok()
    );
    let early = installed(
        &installer,
        "measure.uninstall",
        json!({"code": "cost_total"}),
        "remove:measure:cost_total-early",
    )
    .await;
    assert_eq!(
        early.exit_code(),
        4,
        "an installed pack's measure is not uninstalled: {early:?}"
    );
    assert!(
        installed(
            &installer,
            "pack.retire",
            json!({"code": "ref-cost"}),
            "remove:begin"
        )
        .await
        .is_ok()
    );
    let gone = installed(
        &installer,
        "measure.uninstall",
        json!({"code": "cost_total"}),
        "remove:measure:cost_total",
    )
    .await;
    assert_eq!(
        gone.result_value().unwrap_or_else(|| panic!("{gone:?}")),
        &json!({"kind": "measure", "code": "cost_total", "version": 2, "retired": true})
    );
    let unknown = asked(&service, "owner", json!({"measures": ["cost_total"]})).await;
    assert_eq!(unknown.exit_code(), 4, "{unknown:?}");
    let broken = asked(&service, "owner", json!({"measures": ["margin"]})).await;
    assert_eq!(broken.exit_code(), 4, "{broken:?}");
    assert!(
        broken.error_body().unwrap().message.contains("cost_total"),
        "{broken:?}"
    );
    // the installer does not uninstall a measure of the core or of the business
    for (n, code) in ["amount_total", "margin", "nothing"]
        .into_iter()
        .enumerate()
    {
        let refused = installed(
            &installer,
            "measure.uninstall",
            json!({"code": code}),
            &format!("remove:measure:x{n}"),
        )
        .await;
        assert_eq!(refused.exit_code(), 4, "{code}: {refused:?}");
    }
    // nor outside a pack's steps: with no pack named, nothing but the function itself stands in the way (the break
    // run of this task found that the pack's own record refused the cases above before the function was asked)
    let bare = installer
        .run_as(
            &Principal::built_in("installer"),
            "measure.uninstall",
            &request(json!({"code": "amount_total"}), None),
            Some("bare-1"),
            false,
        )
        .await;
    assert_eq!(bare.exit_code(), 4, "{bare:?}");
    assert!(
        bare.error_body().unwrap().message.contains("amount_total"),
        "{bare:?}"
    );
    let live: i64 = sqlx::query_scalar("select count(*) from control.report_measure where code = 'amount_total' and retired_event_id is null")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(live, 1, "the core's measure is as it was");
    db.drop().await;
}
