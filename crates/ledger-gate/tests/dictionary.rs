//! Tests of the data dictionary (milestone M5, task 4: cases DIC-001, 002, 003, 005, 006, 007, 009, 010, 011), through
//! the gate. Written before the code, from "Task 4 in detail" in `docs/design/m5-dictionary-rules-calculations.md`.
//!
//! As these tests use them:
//!   field.add     {record_type, name, data_type, scale?, currency?, required?, default?, allowed_values?}
//!                 record_type: item, party or line; data_type: text, whole, decimal, money, date, yes_no, choice
//!   field.rename  {record_type, name, new_name}
//!   field.retire  {record_type, name}          field.restore {record_type, name}
//!   field.update  {record_type, name, required?, default?, allowed_values?, data_type?, scale?, currency?}
//!   field.list    (read) {record_type?}
//!   item.add, item.update, party.add, party.update: the live fields of the record type are inputs, by name
//!   journal.post  lines[]: the live line fields are inputs of each line
//!   record.get    record.fields {name: value} (retired fields too), record.retired_fields [names]
//!   document.get  document.lines[].fields

use ledger_api::{CommandRequest, ErrorCode, Reply};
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

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A refusal of `code` whose message names each of `words`.
fn refused(reply: &Reply, code: ErrorCode, words: &[&str]) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("refused: {reply:?}"));
    assert_eq!(error.code, code, "{reply:?}");
    for word in words {
        assert!(
            error.message.contains(word),
            "the message names {word:?}: {}",
            error.message
        );
    }
}

async fn read(g: &Gate, name: &str, inputs: Value) -> Value {
    let reply = g
        .read(name, inputs.as_object().unwrap_or(&Map::new()))
        .await;
    assert!(reply.is_ok(), "{name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn record(g: &Gate, kind: &str, code: &str) -> Value {
    read(g, "record.get", json!({"type": kind, "code": code})).await["record"].clone()
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

fn shoe(code: &str, extra: Value) -> Value {
    let mut item = json!({"code": code, "name": "Black shoe", "unit": "pair",
                          "variants": [{"sku": format!("{code}-38")}]});
    for (name, value) in extra.as_object().cloned().unwrap_or_default() {
        item[name] = value;
    }
    item
}

/// `season` on items: a choice of SS26 and AW26, SS26 when not given (the case's own example).
async fn season(g: &Gate) {
    ok(
        g,
        "field.add",
        json!({"record_type": "item", "name": "season", "data_type": "choice",
               "allowed_values": ["SS26", "AW26"], "default": "SS26"}),
        "season",
    )
    .await;
}

// ---------------------------------------------------------------- DIC-001: a field is added

#[tokio::test]
async fn dic_001_a_field_added_is_taken_and_checked_by_the_next_command() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "warranty_months", "data_type": "whole"}),
        "f1",
    )
    .await;
    ok(
        &g,
        "item.add",
        shoe("SHOE", json!({"warranty_months": 12})),
        "i1",
    )
    .await;
    assert_eq!(
        record(&g, "item", "SHOE").await["fields"]["warranty_months"],
        json!(12)
    );
    refused(
        &run(
            &g,
            "item.add",
            shoe("BOOT", json!({"warranty_months": "twelve"})),
            "i2",
        )
        .await,
        ErrorCode::Invalid,
        &["warranty_months"],
    );
    let listed = read(&g, "field.list", json!({"record_type": "item"})).await;
    let field = listed["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "warranty_months")
        .cloned()
        .unwrap_or_else(|| panic!("listed: {listed}"));
    assert_eq!(field["slot"], "f1");
    assert_eq!(field["data_type"], "whole");
    assert_eq!(field["origin"], "business");
}

#[tokio::test]
async fn dic_001_describe_shows_a_field_at_once_and_its_old_name_no_more() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let before = g.describe("item.add").await.unwrap();
    assert!(!before.to_string().contains("season"), "{before}");
    season(&g).await;
    let after = g.describe("item.add").await.unwrap();
    let input = after["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "season")
        .cloned()
        .unwrap_or_else(|| panic!("described: {after}"));
    assert_eq!(input["custom"], json!(true));
    assert_eq!(input["choices"], json!(["SS26", "AW26"]));
    ok(
        &g,
        "field.rename",
        json!({"record_type": "item", "name": "season", "new_name": "collection"}),
        "r1",
    )
    .await;
    let renamed = g.describe("item.add").await.unwrap().to_string();
    assert!(
        renamed.contains("collection") && !renamed.contains("\"season\""),
        "{renamed}"
    );
    // the registry the service gives `tql` is the business's own too
    let registry = g.registry_now().await.unwrap();
    let update = registry.command("item.update").unwrap();
    assert!(
        update.inputs.iter().any(|i| i.name == "collection"),
        "{update:?}"
    );
}

// ---------------------------------------------------------------- DIC-002: renamed, retired

#[tokio::test]
async fn dic_002_a_renamed_field_keeps_its_values_and_a_retired_one_takes_no_new_value() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    season(&g).await;
    ok(
        &g,
        "item.add",
        shoe("SHOE", json!({"season": "AW26"})),
        "i1",
    )
    .await;
    ok(
        &g,
        "field.rename",
        json!({"record_type": "item", "name": "season", "new_name": "collection"}),
        "r1",
    )
    .await;
    let shoe_now = record(&g, "item", "SHOE").await;
    assert_eq!(shoe_now["fields"]["collection"], "AW26", "{shoe_now}");
    assert!(shoe_now["fields"].get("season").is_none(), "{shoe_now}");

    ok(
        &g,
        "field.retire",
        json!({"record_type": "item", "name": "collection"}),
        "x1",
    )
    .await;
    let kept = record(&g, "item", "SHOE").await;
    assert_eq!(
        kept["fields"]["collection"], "AW26",
        "kept and readable: {kept}"
    );
    assert_eq!(kept["retired_fields"], json!(["collection"]));
    refused(
        &run(
            &g,
            "item.update",
            json!({"code": "SHOE", "collection": "SS26"}),
            "u1",
        )
        .await,
        ErrorCode::Invalid,
        &["collection", "retired"],
    );
    // a retired field is no input, and a new item takes no default for it
    ok(&g, "item.add", shoe("BOOT", json!({})), "i2").await;
    assert!(
        record(&g, "item", "BOOT").await["fields"]
            .get("collection")
            .is_none(),
        "no default for a retired field"
    );

    ok(
        &g,
        "field.restore",
        json!({"record_type": "item", "name": "collection"}),
        "x2",
    )
    .await;
    ok(
        &g,
        "item.update",
        json!({"code": "SHOE", "collection": "SS26"}),
        "u2",
    )
    .await;
    assert_eq!(
        record(&g, "item", "SHOE").await["fields"]["collection"],
        "SS26"
    );
}

#[tokio::test]
async fn dic_002_a_slot_is_never_used_again() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    season(&g).await;
    ok(
        &g,
        "field.retire",
        json!({"record_type": "item", "name": "season"}),
        "x1",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "colour_story", "data_type": "text"}),
        "f2",
    )
    .await;
    let listed = read(&g, "field.list", json!({"record_type": "item"})).await;
    let slots: Vec<(String, String)> = listed["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["origin"] == "business")
        .map(|f| {
            (
                f["name"].as_str().unwrap().to_string(),
                f["slot"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        slots,
        [
            ("colour_story".to_string(), "f2".to_string()),
            ("season".to_string(), "f1".to_string())
        ],
        "{listed}"
    );
}

#[tokio::test]
async fn dic_002_an_update_keeps_the_values_it_does_not_give() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    season(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "warranty_months", "data_type": "whole"}),
        "f2",
    )
    .await;
    ok(
        &g,
        "item.add",
        shoe("SHOE", json!({"season": "AW26", "warranty_months": 6})),
        "i1",
    )
    .await;
    ok(
        &g,
        "item.update",
        json!({"code": "SHOE", "warranty_months": 12}),
        "u1",
    )
    .await;
    let now = record(&g, "item", "SHOE").await;
    assert_eq!(now["fields"]["season"], "AW26", "kept: {now}");
    assert_eq!(now["fields"]["warranty_months"], json!(12), "{now}");
}

// ---------------------------------------------------------------- DIC-003: a core field stays

#[tokio::test]
async fn dic_003_a_core_field_cannot_be_retired_renamed_or_retyped() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for (command, inputs) in [
        (
            "field.retire",
            json!({"record_type": "item", "name": "name"}),
        ),
        (
            "field.rename",
            json!({"record_type": "party", "name": "phone", "new_name": "mobile"}),
        ),
        (
            "field.update",
            json!({"record_type": "item", "name": "unit", "data_type": "whole"}),
        ),
        (
            "field.retire",
            json!({"record_type": "line", "name": "account"}),
        ),
    ] {
        let reply = run(&g, command, inputs.clone(), &format!("{command}{inputs}")).await;
        assert_eq!(reply.exit_code(), 2, "{command} {inputs}: {reply:?}");
        let error = reply.error_body().unwrap();
        assert_eq!(
            error.rule.as_ref().map(|r| r.id.as_str()),
            Some("field.core"),
            "{reply:?}"
        );
    }
    // nor may a field take a core name
    let reply = run(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "unit", "data_type": "text"}),
        "dup",
    )
    .await;
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    assert_eq!(
        reply
            .error_body()
            .unwrap()
            .rule
            .as_ref()
            .map(|r| r.id.as_str()),
        Some("field.name-unique")
    );
    let listed = read(&g, "field.list", json!({"record_type": "item"})).await;
    assert!(
        listed["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["name"] == "name" && f["origin"] == "core" && f["slot"].is_null()),
        "{listed}"
    );
}

#[tokio::test]
async fn a_type_change_is_refused_while_values_are_stored() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "warranty_months", "data_type": "text"}),
        "f1",
    )
    .await;
    // no value yet: the type may change
    ok(
        &g,
        "field.update",
        json!({"record_type": "item", "name": "warranty_months", "data_type": "whole"}),
        "u1",
    )
    .await;
    ok(
        &g,
        "item.add",
        shoe("SHOE", json!({"warranty_months": 12})),
        "i1",
    )
    .await;
    let reply = run(
        &g,
        "field.update",
        json!({"record_type": "item", "name": "warranty_months", "data_type": "text"}),
        "u2",
    )
    .await;
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    assert_eq!(
        reply
            .error_body()
            .unwrap()
            .rule
            .as_ref()
            .map(|r| r.id.as_str()),
        Some("field.type-in-use")
    );
}

// ---------------------------------------------------------------- DIC-005, DIC-006: required, allowed values, defaults

#[tokio::test]
async fn dic_005_a_required_field_is_named_when_missing_on_add_only() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "tax_number", "data_type": "text", "required": true}),
        "f1",
    )
    .await;
    let alice =
        json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "roles": ["customer"]});
    refused(
        &run(&g, "party.add", alice.clone(), "p1").await,
        ErrorCode::Invalid,
        &["tax_number", "required"],
    );
    let mut with = alice.clone();
    with["tax_number"] = json!("T26-0001");
    ok(&g, "party.add", with, "p2").await;
    // an update gives only what changes
    ok(
        &g,
        "party.update",
        json!({"code": "P-ALICE", "phone": "+65 9000 0000"}),
        "p3",
    )
    .await;
    assert_eq!(
        record(&g, "party", "P-ALICE").await["fields"]["tax_number"],
        "T26-0001"
    );
}

#[tokio::test]
async fn dic_006_a_value_outside_the_allowed_ones_is_refused_and_the_default_applied() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    season(&g).await;
    refused(
        &run(
            &g,
            "item.add",
            shoe("SHOE", json!({"season": "XX99"})),
            "bad",
        )
        .await,
        ErrorCode::Invalid,
        &["season", "SS26", "AW26"],
    );
    ok(&g, "item.add", shoe("SHOE", json!({})), "good").await;
    assert_eq!(record(&g, "item", "SHOE").await["fields"]["season"], "SS26");
    // a default must itself fit
    let reply = run(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "drop", "data_type": "choice",
               "allowed_values": ["D1", "D2"], "default": "D9"}),
        "bad-default",
    )
    .await;
    refused(&reply, ErrorCode::Invalid, &["D9"]);
}

// ---------------------------------------------------------------- DIC-007: types

#[tokio::test]
async fn dic_007_each_type_refuses_a_value_that_is_not_of_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for (name, data_type, extra) in [
        ("warranty_months", "whole", json!({})),
        ("launch_date", "date", json!({})),
        ("weight_kg", "decimal", json!({"scale": 2})),
        ("list_price", "money", json!({"currency": "SGD"})),
        ("seasonal", "yes_no", json!({})),
    ] {
        let mut inputs = json!({"record_type": "item", "name": name, "data_type": data_type});
        for (k, v) in extra.as_object().unwrap() {
            inputs[k] = v.clone();
        }
        ok(&g, "field.add", inputs, name).await;
    }
    for (bad, word) in [
        (json!({"warranty_months": "12 months"}), "warranty_months"),
        (json!({"launch_date": "2027-02-30"}), "launch_date"),
        (json!({"weight_kg": "1.255"}), "weight_kg"),
        (json!({"list_price": "ten"}), "list_price"),
        (json!({"list_price": "10.001"}), "list_price"),
        (json!({"seasonal": "yes"}), "seasonal"),
    ] {
        refused(
            &run(
                &g,
                "item.add",
                shoe("SHOE", bad.clone()),
                &format!("bad{bad}"),
            )
            .await,
            ErrorCode::Invalid,
            &[word],
        );
    }
    ok(
        &g,
        "item.add",
        shoe(
            "SHOE",
            json!({"warranty_months": 12, "launch_date": "2027-03-01", "weight_kg": "1.25",
                            "list_price": "89.90", "seasonal": true}),
        ),
        "good",
    )
    .await;
    let fields = record(&g, "item", "SHOE").await["fields"].clone();
    assert_eq!(
        fields,
        json!({"warranty_months": 12, "launch_date": "2027-03-01", "weight_kg": "1.25",
               "list_price": "89.90", "seasonal": true})
    );
}

// ---------------------------------------------------------------- DIC-009: the old name

#[tokio::test]
async fn dic_009_an_old_name_is_refused_pointing_to_the_new_one() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    season(&g).await;
    ok(&g, "item.add", shoe("SHOE", json!({})), "i1").await;
    ok(
        &g,
        "field.rename",
        json!({"record_type": "item", "name": "season", "new_name": "collection"}),
        "r1",
    )
    .await;
    refused(
        &run(
            &g,
            "item.update",
            json!({"code": "SHOE", "season": "AW26"}),
            "u1",
        )
        .await,
        ErrorCode::Invalid,
        &["season", "collection"],
    );
    // and a name no field ever had is still just not an input
    refused(
        &run(
            &g,
            "item.update",
            json!({"code": "SHOE", "sesaon": "AW26"}),
            "u2",
        )
        .await,
        ErrorCode::Invalid,
        &["sesaon", "not an input"],
    );
}

// ---------------------------------------------------------------- DIC-010: on a line

#[tokio::test]
async fn dic_010_a_bad_line_is_named_and_nothing_is_written() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for code in ["CASH", "SALES"] {
        ok(
            &g,
            "account.add",
            json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "field.add",
        json!({"record_type": "line", "name": "cost_centre", "data_type": "choice",
               "allowed_values": ["SHOP", "ONLINE"]}),
        "f1",
    )
    .await;
    let journal = |second: &str| {
        json!({"kind": "money", "lines": [
            {"account": "CASH", "amount_minor": 6000, "currency": "SGD", "cost_centre": "SHOP"},
            {"account": "SALES", "amount_minor": -6000, "currency": "SGD", "cost_centre": second}
        ]})
    };
    let before = events(&db).await;
    refused(
        &run(&g, "journal.post", journal("MARS"), "bad").await,
        ErrorCode::Invalid,
        &["lines[2]", "cost_centre"],
    );
    assert_eq!(events(&db).await, before, "nothing written");
    let posted = ok(&g, "journal.post", journal("ONLINE"), "good").await;
    let number = posted["document"]
        .as_str()
        .unwrap_or_else(|| panic!("{posted}"));
    let document = read(&g, "document.get", json!({"number": number})).await;
    let lines = document["document"]["lines"].as_array().unwrap().clone();
    assert_eq!(
        lines[0]["fields"],
        json!({"cost_centre": "SHOP"}),
        "{document}"
    );
    assert_eq!(
        lines[1]["fields"],
        json!({"cost_centre": "ONLINE"}),
        "{document}"
    );
}

// ---------------------------------------------------------------- DIC-011: an agent proposes

#[tokio::test]
async fn dic_011_an_agent_that_may_only_propose_has_its_field_held() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "mgr", "kind": "person"}),
        "a1",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["ROOT"]}),
        "g1",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "agent-b", "kind": "agent", "for": "mgr"}),
        "a2",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "agent-b", "role": "back-office-agent", "units": ["ROOT"]}),
        "g2",
    )
    .await;
    for (role, key) in [("manager", "s1"), ("back-office-agent", "s2")] {
        ok(
            &g,
            "permission.set",
            json!({"role": role, "resource": "group:configuration", "scope": "unit", "propose": true}),
            key,
        )
        .await;
    }
    let agent = Principal {
        actor: "agent-b".into(),
        kind: "agent".into(),
        on_behalf_of: Some("mgr".into()),
    };
    let proposed = g
        .run_as(
            &agent,
            "field.add",
            &request(json!({"record_type": "item", "name": "season", "data_type": "text"})),
            Some("p1"),
            false,
        )
        .await;
    assert_eq!(proposed.exit_code(), 3, "{proposed:?}");
    let listed = read(&g, "field.list", json!({"record_type": "item"})).await;
    assert!(
        !listed.to_string().contains("season"),
        "held, not added: {listed}"
    );
}

// ---------------------------------------------------------------- the guard below the gate

/// Run SQL as the service in one transaction with an event of its own, as the gate does, and give its error, if any.
async fn as_service(db: &TestDb, statements: &[&str]) -> Option<String> {
    let business: String = sqlx::query_scalar("select id::text from foundation.business limit 1")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let mut tx = db.app.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(&business)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("select set_config('ledger.scope', 'all', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    for statement in statements {
        if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(statement.to_string()))
            .execute(&mut *tx)
            .await
        {
            return Some(error.to_string());
        }
    }
    None
}

#[tokio::test]
async fn the_kernel_refuses_a_slot_or_value_the_dictionary_does_not_allow() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    season(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "warranty_months", "data_type": "whole"}),
        "f2",
    )
    .await;
    ok(
        &g,
        "field.retire",
        json!({"record_type": "item", "name": "warranty_months"}),
        "x2",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "item", "name": "launch_date", "data_type": "date"}),
        "f3",
    )
    .await;
    ok(&g, "item.add", shoe("SHOE", json!({})), "i1").await;
    // a version this transaction's event did not make is refused before anything else is looked at
    let error = as_service(
        &db,
        &[r#"select kernel.set_custom('{"kind": "item", "code": "SHOE", "custom": {"f1": "AW26"}}')"#],
    )
    .await
    .expect("refused");
    assert!(error.contains("event"), "{error}");
    for (custom, word) in [
        (r#"{"f9": "x"}"#, "f9"),
        (r#"{"f2": 12}"#, "retired"),
        (r#"{"f1": "XX99"}"#, "XX99"),
        (r#"{"f1": 12}"#, "f1"),
        (r#"{"f3": "2027-02-30"}"#, "launch_date"),
        (r#"{"f3": 20270301}"#, "launch_date"),
    ] {
        let error = as_service(
            &db,
            &[&format!(
                "select kernel.check_custom('item', '{custom}'::jsonb)"
            )],
        )
        .await
        .unwrap_or_else(|| panic!("{custom} was taken"));
        assert!(error.contains(word), "{custom}: {error}");
    }
}

#[tokio::test]
async fn custom_values_are_never_changed_once_written() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    season(&g).await;
    ok(
        &g,
        "item.add",
        shoe("SHOE", json!({"season": "AW26"})),
        "i1",
    )
    .await;
    for statement in [
        "update kernel.record_custom set custom = '{}'::jsonb",
        "delete from kernel.record_custom",
        "update kernel.line_custom set custom = '{}'::jsonb",
    ] {
        let error = sqlx::query(statement).execute(&db.owner).await.unwrap_err();
        assert!(
            error.to_string().contains("history is not changed"),
            "{statement}: {error}"
        );
    }
}
