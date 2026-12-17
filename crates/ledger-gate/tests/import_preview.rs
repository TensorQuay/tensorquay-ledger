//! Tests of an import's preview at the gate (milestone M7, task 6c: case IMP-005 as far as the gate). Written before
//! the code, from `docs/design/m7-shared-services.md`, "Task 6c in detail".
//!
//! As these tests use them:
//!   Gate::import_plan(principal, "import.preview", {batch, after?, limit?})   a page of rows, each done, a duplicate, a fault of its
//!                   own, or the command it becomes with its inputs (`ledger_control::imports::RowPlan`); whether the
//!                   caller is given the reasons of this file
//!   import.preview {batch, after?, limit?, mapping_digest?}   marks the batch previewed when the page reaches the last
//!                   row; answers {batch, kind, state, mapping_digest, total_rows}

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_control::imports::{RowPlan, row_key};
use ledger_gate::{Gate, ImportPlan, Principal};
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

fn inputs(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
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

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

fn digest(of: char) -> String {
    std::iter::repeat_n(of, 128).collect()
}

/// A file uploaded in one part: its batch.
async fn uploaded(
    g: &Gate,
    kind: &str,
    headers: &[&str],
    rows: &[Vec<String>],
    key: &str,
) -> String {
    let rows: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(index, cells)| json!({"n": index + 1, "cells": cells}))
        .collect();
    let done = ok(
        g,
        "import.upload",
        json!({"kind": kind, "file_name": format!("{key}.csv"), "file_digest": digest('a'), "headers": headers,
               "total_rows": rows.len(), "rows": rows}),
        key,
    )
    .await;
    done["batch"].as_str().unwrap().to_string()
}

const PARTIES: [&str; 6] = ["code", "name", "kind", "phone", "email", "grade"];

/// The dups file of section 5, as rows: forty parties; rows 11, 22 and 33 repeat the codes of rows 1, 2 and 3; rows 39
/// and 40 have codes the business holds. Every name is made up.
fn dups() -> Vec<Vec<String>> {
    (1..=40_usize)
        .map(|n| {
            let code = match n {
                11 => "C-0001".to_string(),
                22 => "C-0002".to_string(),
                33 => "C-0003".to_string(),
                39 => "C-9001".to_string(),
                40 => "C-9002".to_string(),
                _ => format!("C-{n:04}"),
            };
            let kind = if n % 2 == 1 { "person" } else { "organisation" };
            vec![
                code,
                format!("Party {n}"),
                kind.to_string(),
                format!("+65 8000 {n:04}"),
                format!("c{n:04}@example.com"),
                ["A", "B", "C", ""][(n - 1) % 4].to_string(),
            ]
        })
        .collect()
}

async fn holds_parties(g: &Gate, codes: &[&str]) {
    for code in codes {
        ok(
            g,
            "party.add",
            json!({"code": code, "kind": "person", "name": "Held Already", "roles": ["customer"]}),
            &format!("held-{code}"),
        )
        .await;
    }
}

async fn plan(g: &Gate, who: &str, given: Value) -> Result<ImportPlan, ledger_api::ErrorBody> {
    let principal = if who == "owner" {
        Principal::built_in("owner")
    } else {
        person(who)
    };
    g.import_plan(&principal, "import.preview", &inputs(given))
        .await
}

async fn preview(g: &Gate, who: &str, given: Value, key: &str) -> Reply {
    let principal = if who == "owner" {
        Principal::built_in("owner")
    } else {
        person(who)
    };
    g.run_as(
        &principal,
        "import.preview",
        &request(given),
        Some(key),
        false,
    )
    .await
}

/// IMP-005 at the gate: the plan of the dups file. Thirty-four rows become `party.add`; row 7 has a kind its field
/// does not take; rows 11, 22 and 33 are duplicates of rows 1, 2 and 3; rows 39 and 40 of the record. Nothing is
/// written.
#[tokio::test]
async fn imp_005_the_plan_of_the_dups_file() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    holds_parties(&g, &["C-9001", "C-9002"]).await;
    let mut rows = dups();
    rows[6][2] = "company".into();
    let batch = uploaded(&g, "parties", &PARTIES, &rows, "up-dups").await;
    let mapped = ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}}),
        "map-dups",
    )
    .await;
    let events = count(&db, "select count(*) from kernel.event").await;
    let plan = plan(&g, "owner", json!({"batch": batch})).await.unwrap();
    assert_eq!(
        json!([
            plan.batch,
            plan.kind,
            plan.state,
            plan.mapping_digest,
            plan.total_rows,
            plan.from,
            plan.through,
            plan.more
        ]),
        json!([
            batch,
            "parties",
            "mapped",
            mapped["mapping_digest"],
            40,
            1,
            40,
            false
        ])
    );
    assert_eq!(
        plan.rows.iter().map(|(row, _)| *row).collect::<Vec<_>>(),
        (1..=40).collect::<Vec<i64>>()
    );
    let mut commands = 0;
    for (row, what) in &plan.rows {
        match row {
            7 => {
                let RowPlan::Fault(fault) = what else {
                    panic!("row 7: {what:?}")
                };
                assert_eq!(
                    (
                        fault.column,
                        fault.header.as_deref(),
                        fault.field.as_deref()
                    ),
                    (Some(3), Some("kind"), Some("kind"))
                );
                assert!(fault.why.contains("company"), "{}", fault.why);
            }
            11 => assert_eq!(what, &RowPlan::DuplicateOfRow(1)),
            22 => assert_eq!(what, &RowPlan::DuplicateOfRow(2)),
            33 => assert_eq!(what, &RowPlan::DuplicateOfRow(3)),
            39 => assert_eq!(what, &RowPlan::DuplicateOfRecord("C-9001".into())),
            40 => assert_eq!(what, &RowPlan::DuplicateOfRecord("C-9002".into())),
            _ => {
                let RowPlan::Command(command) = what else {
                    panic!("row {row}: {what:?}")
                };
                assert_eq!(command.command, "party.add", "row {row}");
                assert_eq!(command.inputs["code"], json!(format!("C-{row:04}")));
                assert_eq!(command.inputs["name"], json!(format!("Party {row}")));
                assert_eq!(command.inputs["roles"], json!(["customer"]));
                assert!(
                    !command.inputs.contains_key("grade"),
                    "a column the mapping leaves out gives nothing"
                );
                commands += 1;
            }
        }
    }
    assert_eq!(commands, 34);
    // a plan writes nothing
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events
    );
    assert_eq!(count(&db, "select count(*) from kernel.party").await, 2);
    // a page: the rows after `after`, `limit` of them; `more` while rows remain
    let page = plan_page(&g, &batch, 30, 15).await;
    assert_eq!(
        (page.from, page.through, page.more, page.rows.len()),
        (31, 40, false, 10)
    );
    let page = plan_page(&g, &batch, 0, 15).await;
    assert_eq!(
        (page.from, page.through, page.more, page.rows.len()),
        (1, 15, true, 15)
    );
    // a duplicate is found in the whole batch, not in the page alone
    let page = plan_page(&g, &batch, 15, 15).await;
    assert_eq!(page.rows[22 - 16].1, RowPlan::DuplicateOfRow(2));
    // a mapping that updates what the business holds: party.update, with what it takes; kind and roles left out
    ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}, "on_duplicate": "update"}),
        "map-dups-update",
    )
    .await;
    let updating = plan_page(&g, &batch, 38, 2).await;
    let RowPlan::Command(update) = &updating.rows[0].1 else {
        panic!("{:?}", updating.rows[0])
    };
    assert_eq!(
        (
            update.command.as_str(),
            Value::Object(update.inputs.clone())
        ),
        (
            "party.update",
            json!({"code": "C-9001", "name": "Party 39", "phone": "+65 8000 0039", "email": "c0039@example.com"})
        )
    );
    db.drop().await;
}

async fn plan_page(g: &Gate, batch: &str, after: i64, limit: i64) -> ImportPlan {
    plan(
        g,
        "owner",
        json!({"batch": batch, "after": after, "limit": limit}),
    )
    .await
    .unwrap()
}

/// A row whose key has its event is done: the same file with the same mapping was applied before. A code the business
/// holds in another case is the same code.
#[tokio::test]
async fn a_row_whose_key_has_its_event_is_done() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    holds_parties(&g, &["c-0008"]).await;
    let batch = uploaded(&g, "parties", &PARTIES, &dups()[..12], "up-done").await;
    let mapped = ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}}),
        "map-done",
    )
    .await;
    let digest_of_mapping = mapped["mapping_digest"].as_str().unwrap();
    let before = plan(&g, "owner", json!({"batch": batch})).await.unwrap();
    let RowPlan::Command(fifth) = &before.rows[4].1 else {
        panic!("{:?}", before.rows[4])
    };
    // row 5 applied, as apply will: its command, its inputs, its key
    let key = row_key(&digest('a'), digest_of_mapping, 5);
    assert!(key.starts_with("import:"), "{key}");
    let applied = g
        .run(
            &fifth.command,
            &request(Value::Object(fifth.inputs.clone())),
            Some(&key),
            false,
        )
        .await;
    assert!(applied.is_ok(), "{applied:?}");
    let after = plan(&g, "owner", json!({"batch": batch})).await.unwrap();
    assert_eq!(after.rows[4], (5, RowPlan::Done));
    assert_eq!(
        after.rows[7],
        (8, RowPlan::DuplicateOfRecord("c-0008".into()))
    );
    assert_eq!(after.rows[10], (11, RowPlan::DuplicateOfRow(1)));
    assert!(matches!(after.rows[0].1, RowPlan::Command(_)));
    // another mapping is another key: the row is a duplicate of the record now, not done
    ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "columns": {"5": "-"}, "fixed": {"roles": "customer"}}),
        "map-again",
    )
    .await;
    let remapped = plan(&g, "owner", json!({"batch": batch})).await.unwrap();
    assert_eq!(
        remapped.rows[4],
        (5, RowPlan::DuplicateOfRecord("C-0005".into()))
    );
    db.drop().await;
}

const ITEMS: [&str; 8] = [
    "code", "name", "kind", "unit", "sku", "barcode", "size", "colour",
];

/// The items fixture (`items-shoes.csv`) with row 2's name changed, and three more rows: 13, row 1's SKU in lower
/// case; 14, a new item whose first row has row 2's SKU; 15, that item's next row.
fn shoes() -> Vec<Vec<String>> {
    let text = include_str!("../../tql/tests/fixtures/import/items-shoes.csv");
    let mut rows: Vec<Vec<String>> = text
        .lines()
        .skip(1)
        .map(|line| line.split(',').map(str::to_string).collect())
        .collect();
    // a later row of an item may name it otherwise: the item is as its first row says
    rows[1][1] = "Runner Two".into();
    let mut again = rows[0].clone();
    again[4] = again[4].to_lowercase();
    again[5] = String::new();
    rows.push(again);
    let cells = |words: &[&str]| {
        words
            .iter()
            .map(|word| word.to_string())
            .collect::<Vec<_>>()
    };
    rows.push(cells(&[
        "SH-NEW",
        "Trainer",
        "good",
        "pair",
        "SH-RUN-41-BLK",
        "",
        "41",
        "black",
    ]));
    rows.push(cells(&[
        "SH-NEW",
        "Trainer",
        "good",
        "pair",
        "SH-NEW-40-GRN",
        "",
        "40",
        "green",
    ]));
    rows
}

/// IMP-005 for items: the first row of an item code adds the item with its variant; the rows after it are its
/// variants; a variant of an item the business holds is `variant.add`; a SKU it holds is a duplicate of the record.
/// The row that adds an item is the first of its code that is not itself a duplicate, wherever the page begins.
#[tokio::test]
async fn imp_005_the_plan_of_an_items_file() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    ok(
        &g,
        "item.add",
        json!({"code": "SH-BT", "name": "Boot", "unit": "pair",
               "variants": [{"sku": "SH-BT-41-BRN", "attributes": {"size": "41", "colour": "brown"}}]}),
        "held-boot",
    )
    .await;
    // the sandal's first SKU is held, under an item of another code
    ok(
        &g,
        "item.add",
        json!({"code": "SH-OLD", "name": "Old Sandal", "unit": "pair",
               "variants": [{"sku": "SH-SND-39-TAN"}]}),
        "held-old",
    )
    .await;
    let rows = shoes();
    assert_eq!(rows.len(), 15);
    let batch = uploaded(&g, "items", &ITEMS, &rows, "up-shoes").await;
    // a variant has no update
    let refused = g
        .run(
            "import.map",
            &request(
                json!({"batch": batch, "proposed": true, "on_duplicate": "update",
                            "columns": {"7": "attribute.size", "8": "attribute.colour"}}),
            ),
            Some("map-update"),
            false,
        )
        .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    assert!(
        refused
            .error_body()
            .unwrap()
            .message
            .contains("variant has no update"),
        "{refused:?}"
    );
    ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "columns": {"7": "attribute.size", "8": "attribute.colour"}}),
        "map-shoes",
    )
    .await;
    let plan = plan(&g, "owner", json!({"batch": batch})).await.unwrap();
    let command = |row: usize| match &plan.rows[row - 1].1 {
        RowPlan::Command(command) => command.clone(),
        other => panic!("row {row}: {other:?}"),
    };
    // row 1 adds the item, with its one variant
    let first = command(1);
    assert_eq!(first.command, "item.add");
    assert_eq!(
        Value::Object(first.inputs),
        json!({"code": "SH-RUN", "name": "Runner", "kind": "good", "unit": "pair",
               "variants": [{"sku": "SH-RUN-40-BLK", "barcode": "9550000000001",
                             "attributes": {"size": "40", "colour": "black"}}]})
    );
    // rows 2 to 6 are its variants: variant.add when applied, checked now as the item with that variant alone
    for row in 2..=6 {
        let variant = command(row);
        assert_eq!(
            (variant.command.as_str(), variant.item_of_row),
            ("variant.add", Some(1)),
            "row {row}"
        );
        assert_eq!(variant.inputs["item"], "SH-RUN");
        let (check, inputs) = variant.check_as.unwrap();
        assert_eq!(check, "item.add");
        assert_eq!(inputs["name"], "Runner", "the item as row 1 says");
        assert_eq!(
            inputs["variants"][0]["sku"],
            json!(rows[row - 1][4]),
            "row {row}"
        );
    }
    assert!(
        !command(4).inputs.contains_key("barcode"),
        "an empty cell gives no input"
    );
    // row 7's SKU is held: row 8 adds the sandal, and 9 is its variant
    assert_eq!(
        plan.rows[6].1,
        RowPlan::DuplicateOfRecord("SH-SND-39-TAN".into())
    );
    assert_eq!(command(8).command, "item.add");
    assert_eq!(command(8).inputs["code"], "SH-SND");
    assert_eq!(command(9).item_of_row, Some(8));
    // the same, on a page that begins after row 7
    let page = plan_page(&g, &batch, 7, 2).await;
    let RowPlan::Command(adds) = &page.rows[0].1 else {
        panic!("{:?}", page.rows[0])
    };
    assert_eq!((page.rows[0].0, adds.command.as_str()), (8, "item.add"));
    let RowPlan::Command(variant) = &page.rows[1].1 else {
        panic!("{:?}", page.rows[1])
    };
    assert_eq!(variant.item_of_row, Some(8));
    // a SKU the business holds; then variants of the item it holds
    assert_eq!(
        plan.rows[9].1,
        RowPlan::DuplicateOfRecord("SH-BT-41-BRN".into())
    );
    for row in [11, 12] {
        let variant = command(row);
        assert_eq!(
            (
                variant.command.as_str(),
                variant.item_of_row,
                variant.check_as.is_none()
            ),
            ("variant.add", None, true),
            "row {row}"
        );
        assert_eq!(variant.inputs["item"], "SH-BT");
    }
    // a SKU an earlier row has, in another case
    assert_eq!(plan.rows[12].1, RowPlan::DuplicateOfRow(1));
    // a new item whose first row is a duplicate: its next row adds it
    assert_eq!(plan.rows[13].1, RowPlan::DuplicateOfRow(2));
    assert_eq!(
        (
            command(15).command.as_str(),
            command(15).inputs["code"].clone()
        ),
        ("item.add", json!("SH-NEW"))
    );
    // an items file is no one's personal data: its reasons are given to anyone who may preview it
    assert!(plan.reasons_shown);

    // the item's code set for every row: every row not a duplicate is a variant of the item row 1 adds
    ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "columns": {"1": "-", "7": "attribute.size", "8": "attribute.colour"},
               "fixed": {"code": "SH-RUN"}}),
        "map-fixed",
    )
    .await;
    let fixed = plan_page(&g, &batch, 0, 1000).await;
    let RowPlan::Command(first) = &fixed.rows[0].1 else {
        panic!("{:?}", fixed.rows[0])
    };
    assert_eq!(
        (first.command.as_str(), first.inputs["code"].clone()),
        ("item.add", json!("SH-RUN"))
    );
    for row in [8, 15] {
        let RowPlan::Command(variant) = &fixed.rows[row - 1].1 else {
            panic!("row {row}: {:?}", fixed.rows[row - 1])
        };
        assert_eq!(
            (
                variant.command.as_str(),
                variant.item_of_row,
                variant.inputs["item"].clone()
            ),
            ("variant.add", Some(1), json!("SH-RUN")),
            "row {row}"
        );
    }
    db.drop().await;
}

/// `import.preview` marks the batch previewed when the page reaches its last row, and refuses a batch with no mapping,
/// one applied or cancelled, a page that does not reach the last row, and a mapping that changed. Its event holds no
/// cell.
#[tokio::test]
async fn import_preview_marks_a_batch_whose_last_row_is_looked_at() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let batch = uploaded(&g, "parties", &PARTIES, &dups(), "up-mark").await;
    // no mapping yet
    let unmapped = plan(&g, "owner", json!({"batch": batch}))
        .await
        .unwrap_err();
    assert_eq!(unmapped.code, ErrorCode::Invalid);
    assert!(unmapped.message.contains("map it first"), "{unmapped:?}");
    let refused = preview(&g, "owner", json!({"batch": batch}), "pv-0").await;
    assert!(
        refused
            .error_body()
            .unwrap()
            .message
            .contains("map it first"),
        "{refused:?}"
    );
    assert_eq!(
        preview(&g, "owner", json!({"batch": batch}), "pv-0")
            .await
            .exit_code(),
        4
    );
    let missing = plan(&g, "owner", json!({"batch": "IMP-999999"}))
        .await
        .unwrap_err();
    assert!(missing.message.contains("IMP-999999"), "{missing:?}");
    let mapped = ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}}),
        "map-mark",
    )
    .await;
    let mapping_digest = mapped["mapping_digest"].as_str().unwrap().to_string();
    // a page that is not there, or too large
    let not_a_number = plan(&g, "owner", json!({"batch": batch, "after": "ten"}))
        .await
        .unwrap_err();
    assert_eq!(not_a_number.code, ErrorCode::Invalid, "{not_a_number:?}");
    for (after, limit) in [(40, 10), (0, 0), (0, 1001), (-1, 10)] {
        let given = json!({"batch": batch, "after": after, "limit": limit});
        let refused = plan(&g, "owner", given.clone()).await.unwrap_err();
        assert_eq!(refused.code, ErrorCode::Invalid, "{after} {limit}");
        assert_eq!(
            preview(&g, "owner", given, &format!("pv-{after}-{limit}"))
                .await
                .exit_code(),
            4
        );
    }
    let marks = "select count(*) from kernel.event where command = 'import.preview'";
    // a page that does not reach the last row does not mark the batch
    let early = preview(
        &g,
        "owner",
        json!({"batch": batch, "limit": 15}),
        "pv-early",
    )
    .await;
    assert_eq!(early.exit_code(), 4, "{early:?}");
    assert!(
        early.error_body().unwrap().message.contains("row 15 of 40"),
        "{early:?}"
    );
    // a mapping that changed since the rows were looked at
    let changed = preview(
        &g,
        "owner",
        json!({"batch": batch, "after": 30, "mapping_digest": "0".repeat(128)}),
        "pv-changed",
    )
    .await;
    assert_eq!(changed.exit_code(), 6, "{changed:?}");
    assert_eq!(count(&db, marks).await, 0);
    // the plan is not made with a mapping the caller did not see
    let stale = plan(
        &g,
        "owner",
        json!({"batch": batch, "mapping_digest": "0".repeat(128)}),
    )
    .await
    .unwrap_err();
    assert_eq!(stale.code, ErrorCode::Conflict, "{stale:?}");
    // the last page marks it
    let marked = preview(
        &g,
        "owner",
        json!({"batch": batch, "after": 30, "mapping_digest": mapping_digest}),
        "pv-1",
    )
    .await;
    assert!(marked.is_ok(), "{marked:?}");
    assert_eq!(
        marked.result_value().unwrap(),
        &json!({"batch": batch, "kind": "parties", "state": "previewed", "mapping_digest": mapping_digest,
                "total_rows": 40})
    );
    let (state, event): (String, Option<String>) = {
        let row = sqlx::query(
            "select b.state, b.previewed_event_id::text from control.import_batch b where b.code = $1",
        )
        .bind(&batch)
        .fetch_one(&db.owner)
        .await
        .unwrap();
        (row.get(0), row.get(1))
    };
    assert_eq!(state, "previewed");
    assert!(event.is_some());
    // its event: the batch, the mapping's digest, the number of rows; no cell
    let (kept, result): (Value, Value) = {
        let row = sqlx::query(
            "select e.inputs, e.result from kernel.event e where e.command = 'import.preview'",
        )
        .fetch_one(&db.owner)
        .await
        .unwrap();
        (row.get(0), row.get(1))
    };
    assert_eq!(
        kept,
        json!({"batch": batch, "mapping_digest": mapping_digest, "total_rows": 40})
    );
    for word in ["Party", "8000", "example.com"] {
        assert!(
            !kept.to_string().contains(word) && !result.to_string().contains(word),
            "{kept} {result}"
        );
    }
    // sent again with its key: a replay, no second event
    let again = preview(
        &g,
        "owner",
        json!({"batch": batch, "after": 30, "mapping_digest": mapping_digest}),
        "pv-1",
    )
    .await;
    assert!(again.is_replayed(), "{again:?}");
    assert_eq!(count(&db, marks).await, 1);
    // previewed again, with another key: its own event
    assert!(
        preview(&g, "owner", json!({"batch": batch}), "pv-2")
            .await
            .is_ok()
    );
    assert_eq!(count(&db, marks).await, 2);
    // a new mapping makes it mapped again
    ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "columns": {"5": "-"}, "fixed": {"roles": "customer"}}),
        "map-mark-2",
    )
    .await;
    assert_eq!(
        plan(&g, "owner", json!({"batch": batch}))
            .await
            .unwrap()
            .state,
        "mapped"
    );
    // a batch applied or cancelled is not previewed
    for state in ["applied", "cancelled"] {
        sqlx::query("update control.import_batch set state = $1 where code = $2")
            .bind(state)
            .bind(&batch)
            .execute(&db.owner)
            .await
            .unwrap();
        let refused = plan(&g, "owner", json!({"batch": batch}))
            .await
            .unwrap_err();
        assert!(refused.message.contains(state), "{refused:?}");
        let refused = preview(&g, "owner", json!({"batch": batch}), &format!("pv-{state}")).await;
        assert_eq!(refused.exit_code(), 4, "{refused:?}");
        assert!(
            refused.error_body().unwrap().message.contains(state),
            "{refused:?}"
        );
    }
    assert_eq!(count(&db, marks).await, 2);
    db.drop().await;
}

/// Who may: the group `master-data`. The reasons of a parties file are personal: given to who holds the class, and
/// the read is logged; to anyone else they are left out.
#[tokio::test]
async fn who_may_preview_and_who_is_given_the_reasons() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    for (code, role) in [("mgr", "manager"), ("staff", "staff")] {
        ok(
            &g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        ok(
            &g,
            "role.grant",
            json!({"actor": code, "role": role, "units": ["ROOT"]}),
            &format!("g-{code}"),
        )
        .await;
    }
    ok(
        &g,
        "role.add",
        json!({"code": "importer", "name": "Importer"}),
        "r-imp",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "importer", "resource": "group:master-data"}),
        "p-imp",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "clerk", "kind": "person"}),
        "a-clerk",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "clerk", "role": "importer"}),
        "g-clerk",
    )
    .await;
    let batch = uploaded(&g, "parties", &PARTIES, &dups()[..5], "up-who").await;
    ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}}),
        "map-who",
    )
    .await;
    let logged = "select count(*) from control.access_log where what = 'read-personal' and subject like 'import %'";
    // who may not bring master data in may not preview: nothing is looked at
    let refused = plan(&g, "staff", json!({"batch": batch}))
        .await
        .unwrap_err();
    assert_eq!(refused.code, ErrorCode::Forbidden, "{refused:?}");
    assert_eq!(
        preview(&g, "staff", json!({"batch": batch}), "pv-staff")
            .await
            .exit_code(),
        5
    );
    // the clerk previews and is not given the reasons; nothing personal was read
    let clerk = plan(&g, "clerk", json!({"batch": batch})).await.unwrap();
    assert!(!clerk.reasons_shown);
    assert_eq!(clerk.rows.len(), 5);
    assert_eq!(count(&db, logged).await, 0);
    assert!(
        preview(&g, "clerk", json!({"batch": batch}), "pv-clerk")
            .await
            .is_ok()
    );
    // a manager holds the class: given the reasons, and the read is logged
    let manager = plan(&g, "mgr", json!({"batch": batch})).await.unwrap();
    assert!(manager.reasons_shown);
    assert_eq!(count(&db, logged).await, 1);
    db.drop().await;
}
