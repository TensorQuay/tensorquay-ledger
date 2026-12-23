//! A pack's business measures (milestone M8, task 8b-1; design `m8-shop-track.md`, section 8.2: the fashion pack's
//! `sell_through` and `weeks_of_cover` are expressions over its base measures). Written before the code.
//!
//! A pack's business measure is `measure.define` run by the installer, as a step of the pack: checked as the
//! business's own are, and kept as the pack's (origin `pack`). The business can't define one under its code or retire
//! it. Defined again by the installer, it is its next version. The database holds these lines on its own.

use ledger_api::{CommandRequest, Reply, Source};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;

const PACK: &str = "ref-stock@1.0";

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

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

async fn ran(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run(command, &request(inputs, None), Some(key), false)
        .await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = ran(g, command, inputs, key).await;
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

async fn installed_ok(installer: &Gate, command: &str, inputs: Value, step: &str) -> Value {
    let reply = installed(installer, command, inputs, step).await;
    assert!(reply.is_ok(), "{command} {step}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A shop with one location: ten pairs received in December, four sold in January. The pack's three base measures
/// with their own filter and window (task 8a), and its two business measures over them.
async fn shop(db: &TestDb) -> (Gate, Gate) {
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
    let installer = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    for (code, kind) in [
        ("LOC", "quantity"),
        ("BND-SUPPLIERS", "boundary"),
        ("BND-CUSTOMERS", "boundary"),
    ] {
        ok(
            &g,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38"}]}),
        "i-shoe",
    )
    .await;
    for (key, day, from, to, quantity) in [
        ("m1", "2026-12-01", "BND-SUPPLIERS", "LOC", 10),
        ("m2", "2083-01-10", "LOC", "BND-CUSTOMERS", 4),
    ] {
        ok(
            &g,
            "journal.post",
            json!({"kind": "quantity", "effective_at": format!("{day}T10:00:00+08:00"), "lines": [
                {"account": from, "sku": "SHOE-38", "quantity": (-quantity).to_string()},
                {"account": to, "sku": "SHOE-38", "quantity": quantity.to_string()}
            ]}),
            key,
        )
        .await;
    }
    installed_ok(
        &installer,
        "pack.begin",
        json!({"code": "ref-stock", "kind": "domain", "version": "1.0", "digest": "cd".repeat(64)}),
        "begin",
    )
    .await;
    for (code, filter, window) in [
        ("units_sold", "account = BND-CUSTOMERS", "period"),
        ("on_hand_start", "account_kind = quantity", "before_period"),
        ("on_hand_change", "account_kind = quantity", "period"),
    ] {
        installed_ok(
            &installer,
            "measure.install",
            json!({"code": code, "subject": "journal_line", "aggregate": "sum", "column": "quantity",
                   "value_kind": "quantity", "filter": filter, "window": window}),
            &format!("measure:{code}"),
        )
        .await;
    }
    for (code, expression, places, note) in [
        ("on_hand_end", "on_hand_start + on_hand_change", 0, None),
        (
            "sell_through",
            "units_sold / on_hand_start",
            4,
            Some("No stock in the period"),
        ),
    ] {
        let mut inputs = json!({"code": code, "expression": expression, "places": places});
        if let Some(note) = note {
            inputs["empty_note"] = json!(note);
        }
        installed_ok(
            &installer,
            "measure.define",
            inputs,
            &format!("measure:{code}"),
        )
        .await;
    }
    (g, installer)
}

async fn answer(g: &Gate, inputs: Value) -> Value {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    let reply = g.read_as(&person("owner"), "report.query", &inputs).await;
    assert!(reply.is_ok(), "{inputs:?}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn row(answer: &Value) -> &Value {
    let rows = answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"));
    assert_eq!(rows.len(), 1, "{answer}");
    &rows[0]
}

/// The live measures of the subject as `measure.list` gives them, by code.
async fn listed(g: &Gate) -> Vec<Value> {
    let listed = g
        .read_as(&person("owner"), "measure.list", &Map::new())
        .await;
    listed
        .result_value()
        .unwrap_or_else(|| panic!("{listed:?}"))["subjects"][0]["measures"]
        .as_array()
        .unwrap()
        .clone()
}

fn refused(reply: &Reply, code: u8, words: &[&str]) {
    assert_eq!(reply.exit_code(), code, "{reply:?}");
    let message = &reply.error_body().unwrap().message;
    for word in words {
        assert!(message.contains(word), "{word}: {message}");
    }
}

#[tokio::test]
async fn a_pack_s_business_measure_answers_and_is_the_pack_s() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    let january = answer(
        &g,
        json!({"measures": ["sell_through", "on_hand_end"], "period": "2083-01"}),
    )
    .await;
    assert_eq!(
        (
            &row(&january)["sell_through"],
            &row(&january)["on_hand_end"]
        ),
        (&json!("0.4000"), &json!("6")),
        "{january}"
    );
    // nothing on hand before December: its empty note, not an error
    let december = answer(
        &g,
        json!({"measures": ["sell_through"], "period": "2026-12"}),
    )
    .await;
    assert_eq!(row(&december)["sell_through"], json!(null), "{december}");
    assert_eq!(
        december["notes"],
        json!([{"measure": "sell_through", "rows": 1, "why": "No stock in the period"}])
    );
    let measures = listed(&g).await;
    let sell_through = measures
        .iter()
        .find(|m| m["code"] == "sell_through")
        .unwrap_or_else(|| panic!("{measures:?}"));
    assert_eq!(
        (
            &sell_through["kind"],
            &sell_through["origin"],
            &sell_through["version"]
        ),
        (&json!("business"), &json!("pack"), &json!(1))
    );
}

#[tokio::test]
async fn a_pack_s_business_measure_is_checked_before_it_is_written() {
    let db = TestDb::fresh().await;
    let (g, installer) = shop(&db).await;
    ok(
        &g,
        "measure.define",
        json!({"code": "mine", "expression": "units_sold / 2"}),
        "d-mine",
    )
    .await;
    for (n, (inputs, words)) in [
        // what it reads must be there
        (json!({"code": "bad", "expression": "units_sold / stock_level"}), vec!["stock_level"]),
        // an expression, and none of a base measure's inputs
        (json!({"code": "bad", "expression": "units_sold / 2", "aggregate": "sum"}), vec!["aggregate"]),
        (json!({"code": "bad", "expression": "units_sold / 2", "filter": "account = BND-CUSTOMERS"}), vec!["filter"]),
        // a code of a base measure of the pack, or of the core
        (json!({"code": "units_sold", "expression": "on_hand_start / 2"}), vec!["units_sold"]),
        (json!({"code": "quantity_total", "expression": "on_hand_start / 2"}), vec!["quantity_total"]),
        (json!({"code": "bad", "expression": "units_sold / 2", "places": 9}), vec!["places"]),
        // the business's own measure: a pack's measure takes another code
        (json!({"code": "mine", "expression": "units_sold / 3"}), vec!["mine", "business"]),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = installed(&installer, "measure.define", inputs.clone(), &format!("bad:{n}")).await;
        refused(&reply, 4, &words);
    }
}

#[tokio::test]
async fn the_business_can_neither_take_nor_retire_a_pack_s_measure() {
    let db = TestDb::fresh().await;
    let (g, _installer) = shop(&db).await;
    let taken = ran(
        &g,
        "measure.define",
        json!({"code": "sell_through", "expression": "units_sold / 2"}),
        "d1",
    )
    .await;
    refused(&taken, 4, &["sell_through", "pack"]);
    let retired = ran(&g, "measure.retire", json!({"code": "sell_through"}), "r1").await;
    refused(&retired, 4, &["sell_through", "pack"]);
    // the business's own, over the pack's: its own to define and retire
    ok(
        &g,
        "measure.define",
        json!({"code": "half_sold", "expression": "units_sold / 2"}),
        "d2",
    )
    .await;
    ok(&g, "measure.retire", json!({"code": "half_sold"}), "r2").await;
    let measures = listed(&g).await;
    let sell_through = measures
        .iter()
        .find(|m| m["code"] == "sell_through")
        .unwrap();
    assert_eq!(
        (&sell_through["origin"], &sell_through["version"]),
        (&json!("pack"), &json!(1))
    );
}

/// Removed with its pack: `ledgerd`'s test `a_pack_s_business_measures_install_upgrade_and_go_with_it`.
#[tokio::test]
async fn defined_again_by_the_installer_it_is_its_next_version() {
    let db = TestDb::fresh().await;
    let (g, installer) = shop(&db).await;
    let again = installed_ok(
        &installer,
        "measure.define",
        json!({"code": "sell_through", "expression": "units_sold / (on_hand_start + on_hand_change + units_sold)",
               "places": 4, "empty_note": "No stock in the period"}),
        "measure:sell_through:2",
    )
    .await;
    assert_eq!(again["version"], 2, "{again}");
    let january = answer(
        &g,
        json!({"measures": ["sell_through"], "period": "2083-01"}),
    )
    .await;
    assert_eq!(row(&january)["sell_through"], json!("0.4000"), "{january}");
    let live: Vec<Value> = listed(&g)
        .await
        .into_iter()
        .filter(|m| m["code"] == "sell_through")
        .collect();
    assert_eq!(live.len(), 1, "{live:?}");
    assert_eq!(live[0]["version"], 2);
}

/// The database holds the same lines without the gate: called by any session but the installer's, define_measure
/// refuses a pack's measure's code, and retire_measure a pack's measure.
#[tokio::test]
async fn the_database_keeps_a_pack_s_measure_the_pack_s() {
    let db = TestDb::fresh().await;
    let (_g, _installer) = shop(&db).await;
    for (sql, inputs) in [
        (
            "select control.define_measure($1)",
            json!({"code": "sell_through", "subject": "journal_line", "expression": "units_sold / 2"}),
        ),
        (
            "select control.retire_measure($1)",
            json!({"code": "sell_through"}),
        ),
    ] {
        let mut tx = db.owner.begin().await.unwrap();
        sqlx::query("select set_config('ledger.business_id', (select id::text from foundation.business), true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        let said = sqlx::query(sql)
            .bind(inputs)
            .execute(&mut *tx)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            said.contains("sell_through") && said.contains("pack"),
            "{sql}: {said}"
        );
    }
}
