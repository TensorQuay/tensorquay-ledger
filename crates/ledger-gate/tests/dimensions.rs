//! Tests of dimensions (milestone M3, task 2: cases ORG-003, ORG-008, ORG-009, ORG-010), through the gate. Written
//! before the code, from `docs/design/m3-access-structure.md`.
//!
//! As these tests use them:
//!   dimension.define {code, name, applies_to?}   applies_to: documents, entries or both (both when not given)
//!   dimension.retire {dimension}                 no new line may use it; old lines keep their values
//!   dimvalue.add     {dimension, code, name, under?, valid_from?, valid_to?}   dates are the business's own days
//!   dimvalue.update  {dimension, code, name?, valid_from?, valid_to?}         the code never changes
//!   dimvalue.close   {dimension, code}
//!   dimension.list   (read)                      every dimension with its values
//!   journal.post     lines[].dims {dimension: value}   one value per dimension, open, in its dates, of an active
//!                                                     dimension that applies to entries
//!   document.get     shows the document's lines, each with its dims
//!   A reversal and the post of a hold carry the dims of the lines they come from, whatever has closed since.

use ledger_api::{CommandRequest, ErrorCode, Reply};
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

/// Invalid input (exit 4) whose message names `word`.
fn invalid_naming(reply: &Reply, word: &str) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("invalid: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Invalid, "{reply:?}");
    assert!(
        error.message.contains(word),
        "the message names {word}: {reply:?}"
    );
}

async fn read(g: &Gate, name: &str, inputs: Value) -> Value {
    let reply = g
        .read(name, inputs.as_object().unwrap_or(&Map::new()))
        .await;
    assert!(reply.is_ok(), "{name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The shop world's dimensions (fixtures, section 2.1): `channel` with `shop` and `online`; `project` with
/// `POPUP-DEC`, valid 1 to 31 December 2026. And the accounts a sale needs.
async fn shop(g: &Gate) {
    ok(
        g,
        "dimension.define",
        json!({"code": "channel", "name": "Sales channel"}),
        "d1",
    )
    .await;
    ok(
        g,
        "dimvalue.add",
        json!({"dimension": "channel", "code": "shop", "name": "In the shop"}),
        "d2",
    )
    .await;
    ok(
        g,
        "dimvalue.add",
        json!({"dimension": "channel", "code": "online", "name": "Online"}),
        "d3",
    )
    .await;
    ok(
        g,
        "dimension.define",
        json!({"code": "project", "name": "Project", "applies_to": "both"}),
        "d4",
    )
    .await;
    ok(
        g,
        "dimvalue.add",
        json!({"dimension": "project", "code": "POPUP-DEC", "name": "December pop-up",
               "valid_from": "2026-12-01", "valid_to": "2026-12-31"}),
        "d5",
    )
    .await;
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
}

/// A cash sale of SGD 60.00, its first line tagged with `dims`, taking effect at `at`.
fn sale(dims: Value, at: &str) -> Value {
    json!({"kind": "money", "effective_at": at, "lines": [
        {"account": "CASH", "amount_minor": 6000, "currency": "SGD", "dims": dims},
        {"account": "SALES", "amount_minor": -6000, "currency": "SGD"}
    ]})
}

const DEC_1: &str = "2026-12-01T10:00:00+08:00";

async fn lines_of(g: &Gate, number: &str) -> Vec<Value> {
    let got = read(g, "document.get", json!({"number": number})).await;
    got["document"]["lines"]
        .as_array()
        .unwrap_or_else(|| panic!("lines: {got}"))
        .clone()
}

#[tokio::test]
async fn dimensions_and_their_values_are_defined_by_commands_and_listed() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let listed = read(&g, "dimension.list", json!({})).await;
    let text = listed.to_string();
    for word in [
        "channel",
        "shop",
        "online",
        "project",
        "POPUP-DEC",
        "2026-12-01",
        "2026-12-31",
    ] {
        assert!(text.contains(word), "{word} in {listed}");
    }
    ok(
        &g,
        "dimvalue.update",
        json!({"dimension": "channel", "code": "online", "name": "Web shop"}),
        "u1",
    )
    .await;
    assert!(
        read(&g, "dimension.list", json!({}))
            .await
            .to_string()
            .contains("Web shop")
    );
    // a dimension's code and a value's code are used once
    let again = run(
        &g,
        "dimension.define",
        json!({"code": "channel", "name": "Again"}),
        "u2",
    )
    .await;
    assert_eq!(
        again.error_body().unwrap().rule.as_ref().unwrap().id,
        "record.code-unique",
        "{again:?}"
    );
    let twice = run(
        &g,
        "dimvalue.add",
        json!({"dimension": "channel", "code": "shop", "name": "Again"}),
        "u3",
    )
    .await;
    assert_eq!(
        twice.error_body().unwrap().rule.as_ref().unwrap().id,
        "record.code-unique",
        "{twice:?}"
    );
    invalid_naming(
        &run(
            &g,
            "dimvalue.add",
            json!({"dimension": "colour", "code": "red", "name": "Red"}),
            "u4",
        )
        .await,
        "colour",
    );
    invalid_naming(
        &run(
            &g,
            "dimvalue.add",
            json!({"dimension": "project", "code": "BACKWARDS", "name": "B",
            "valid_from": "2026-12-31", "valid_to": "2026-12-01"}),
            "u5",
        )
        .await,
        "BACKWARDS",
    );
}

#[tokio::test]
async fn org_003_a_value_that_cannot_be_used_is_named() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    invalid_naming(
        &run(
            &g,
            "journal.post",
            sale(json!({"project": "NOPE"}), DEC_1),
            "nope",
        )
        .await,
        "NOPE",
    );
    invalid_naming(
        &run(
            &g,
            "journal.post",
            sale(json!({"colour": "red"}), DEC_1),
            "colour",
        )
        .await,
        "colour",
    );
    ok(
        &g,
        "dimvalue.close",
        json!({"dimension": "channel", "code": "online"}),
        "close",
    )
    .await;
    invalid_naming(
        &run(
            &g,
            "journal.post",
            sale(json!({"channel": "online"}), DEC_1),
            "closed",
        )
        .await,
        "online",
    );
    let fine = ok(
        &g,
        "journal.post",
        sale(json!({"channel": "shop", "project": "POPUP-DEC"}), DEC_1),
        "fine",
    )
    .await;
    let lines = lines_of(&g, fine["document"].as_str().unwrap()).await;
    assert_eq!(
        lines[0]["dims"],
        json!({"channel": "shop", "project": "POPUP-DEC"}),
        "{lines:?}"
    );
    assert_eq!(
        lines[1]["dims"],
        json!({}),
        "a line with no dims has none: {lines:?}"
    );
}

#[tokio::test]
async fn org_008_a_value_has_dates() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let popup = json!({"project": "POPUP-DEC"});
    invalid_naming(
        &run(
            &g,
            "journal.post",
            sale(popup.clone(), "2026-11-30T23:30:00+08:00"),
            "30-nov",
        )
        .await,
        "POPUP-DEC",
    );
    ok(
        &g,
        "journal.post",
        sale(popup.clone(), "2026-12-01T00:30:00+08:00"),
        "1-dec",
    )
    .await;
    ok(
        &g,
        "journal.post",
        sale(popup.clone(), "2026-12-31T23:30:00+08:00"),
        "31-dec",
    )
    .await;
    invalid_naming(
        &run(
            &g,
            "journal.post",
            sale(popup, "2027-01-01T00:30:00+08:00"),
            "1-jan",
        )
        .await,
        "POPUP-DEC",
    );
    // the days are the business's own: 30 November 17:00 in Greenwich is 1 December in Singapore
    ok(
        &g,
        "journal.post",
        sale(json!({"project": "POPUP-DEC"}), "2026-11-30T17:00:00Z"),
        "tz",
    )
    .await;
}

#[tokio::test]
async fn org_009_one_value_for_each_dimension() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "dimvalue.add",
        json!({"dimension": "project", "code": "SALE-XMAS", "name": "Christmas sale"}),
        "x",
    )
    .await;
    invalid_naming(
        &run(
            &g,
            "journal.post",
            sale(json!({"project": ["POPUP-DEC", "SALE-XMAS"]}), DEC_1),
            "two",
        )
        .await,
        "project",
    );
}

#[tokio::test]
async fn org_010_a_retired_dimension_takes_no_new_line_and_old_lines_keep_theirs() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let old = ok(
        &g,
        "journal.post",
        sale(json!({"channel": "shop"}), DEC_1),
        "old",
    )
    .await;
    ok(
        &g,
        "dimension.retire",
        json!({"dimension": "channel"}),
        "retire",
    )
    .await;
    invalid_naming(
        &run(
            &g,
            "journal.post",
            sale(json!({"channel": "shop"}), DEC_1),
            "new",
        )
        .await,
        "channel",
    );
    let lines = lines_of(&g, old["document"].as_str().unwrap()).await;
    assert_eq!(lines[0]["dims"], json!({"channel": "shop"}), "{lines:?}");
}

#[tokio::test]
async fn a_dimension_for_documents_only_is_refused_on_an_entry_line() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "dimension.define",
        json!({"code": "season", "name": "Season", "applies_to": "documents"}),
        "s1",
    )
    .await;
    ok(
        &g,
        "dimvalue.add",
        json!({"dimension": "season", "code": "AW26", "name": "Autumn-winter 2026"}),
        "s2",
    )
    .await;
    invalid_naming(
        &run(
            &g,
            "journal.post",
            sale(json!({"season": "AW26"}), DEC_1),
            "season",
        )
        .await,
        "season",
    );
}

#[tokio::test]
async fn a_reversal_and_the_post_of_a_hold_carry_the_dims_of_their_lines() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    // a reversal keeps the dims, though the value has closed since
    let first = ok(
        &g,
        "journal.post",
        sale(json!({"project": "POPUP-DEC"}), DEC_1),
        "first",
    )
    .await;
    ok(
        &g,
        "dimvalue.close",
        json!({"dimension": "project", "code": "POPUP-DEC"}),
        "close",
    )
    .await;
    ok(&g, "event.reverse", json!({"event": "first"}), "reverse").await;
    let lines = lines_of(&g, first["document"].as_str().unwrap()).await;
    assert_eq!(lines.len(), 4, "the lines and their reversal: {lines:?}");
    for line in &lines {
        let expected = if line["account"] == "CASH" {
            json!({"project": "POPUP-DEC"})
        } else {
            json!({})
        };
        assert_eq!(line["dims"], expected, "{line}");
    }
    // the post of a hold carries the hold's dims
    let mut hold = sale(json!({"channel": "online"}), DEC_1);
    hold["pending"] = json!(true);
    let held = ok(&g, "journal.post", hold, "hold").await;
    ok(&g, "hold.post", json!({"hold": "hold"}), "post").await;
    let lines = lines_of(&g, held["document"].as_str().unwrap()).await;
    let tagged = lines
        .iter()
        .filter(|line| line["dims"] == json!({"channel": "online"}))
        .count();
    assert_eq!(tagged, 2, "the hold's CASH line and its post's: {lines:?}");
}

#[tokio::test]
async fn the_kernel_itself_takes_one_value_per_dimension() {
    // the gate refuses a list of values first; the kernel must refuse it too, for a caller that is not the gate
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "dimvalue.add",
        json!({"dimension": "project", "code": "SALE-XMAS", "name": "Christmas sale"}),
        "x",
    )
    .await;
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let mut tx = db.app.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(&business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let refused = sqlx::query("select kernel.post_entry($1)")
        .bind(sale(json!({"project": ["POPUP-DEC", "SALE-XMAS"]}), DEC_1))
        .execute(&mut *tx)
        .await
        .expect_err("two values of one dimension");
    let code = match &refused {
        sqlx::Error::Database(error) => error.code().map(|code| code.to_string()),
        _ => None,
    };
    assert_eq!(code.as_deref(), Some("LG004"), "invalid input: {refused}");
    assert!(refused.to_string().contains("project"), "{refused}");
    // and says why, so that an agent can correct it: a list is not "an unknown value", it is two values
    assert!(
        refused
            .to_string()
            .contains("one value for the dimension project"),
        "{refused}"
    );
}
