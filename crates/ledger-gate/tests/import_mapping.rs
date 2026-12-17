//! Tests of an import's mapping at the gate (milestone M7, task 6b: cases IMP-002 and IMP-003, and IMP-004 as far as
//! the gate). Written before the code, from `docs/design/m7-shared-services.md`, "Task 6b in detail".
//!
//! As these tests use them:
//!   import.describe (read) {batch}   the headers, three sample values of each column, the proposal, the targets, the
//!                   required targets the proposal does not fill, and the batch's mapping once it has one
//!   import.map {batch, columns?, proposed?, fixed?, new_fields?, on_duplicate?}   the mapping, checked against the
//!                   targets and the columns' values; answers {batch, kind, state, mapping, mapping_digest,
//!                   fields_added}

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

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

fn digest(of: char) -> String {
    std::iter::repeat_n(of, 128).collect()
}

/// A file uploaded in one part: its batch.
async fn uploaded(g: &Gate, kind: &str, headers: &[&str], rows: &[&[&str]], key: &str) -> String {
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

/// The messy file's headers, and five of its rows with what the mapping must see: an empty value, a grade, a day,
/// a count that is sometimes not a number.
const HEADERS: [&str; 8] = [
    "Customer no.",
    "Full name",
    "Type",
    "Phone",
    "E-mail",
    "Grade",
    "Joined",
    "Visits",
];
const ROWS: [&[&str]; 5] = [
    &[
        "C-0001",
        "Aisha Rahman",
        "person",
        "+65 8000 0001",
        "",
        "A",
        "2026-01-05",
        "3",
    ],
    &[
        "C-0002",
        "Bugis Bakery",
        "organisation",
        "+65 8000 0002",
        "c0002@example.com",
        "B",
        "2026-02-11",
        "many",
    ],
    &[
        "C-0003",
        "Ben Koh",
        "person",
        "",
        "c0003@example.com",
        "",
        "2026-03-02",
        "",
    ],
    &[
        "C-0004",
        "Kallang Cycles",
        "organisation",
        "+65 8000 0004",
        "c0004@example.com",
        "C",
        "2026-03-09",
        "12",
    ],
    &[
        "C-0005",
        "Chitra Nair",
        "person",
        "+65 8000 0005",
        "c0005@example.com",
        "A",
        "2026-04-20",
        "1",
    ],
];

async fn described(g: &Gate, who: &str, batch: &str) -> Reply {
    let inputs: Map<String, Value> = json!({"batch": batch}).as_object().unwrap().clone();
    g.read_as(&person(who), "import.describe", &inputs).await
}

async fn map(g: &Gate, who: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(
        &person(who),
        "import.map",
        &request(inputs),
        Some(key),
        false,
    )
    .await
}

/// The batch as the database has it: (state, mapping, mapping digest).
async fn kept(db: &TestDb, batch: &str) -> (String, Option<Value>, Option<String>) {
    let row = sqlx::query(
        "select b.state, b.mapping, b.mapping_digest from control.import_batch b where b.code = $1",
    )
    .bind(batch)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1), row.get(2))
}

/// People: `mgr`, a manager; `staff`; `clerk`, who may bring master data in and holds no class.
async fn people(g: &Gate) {
    for (code, role) in [("mgr", "manager"), ("staff", "staff")] {
        ok(
            g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        ok(
            g,
            "role.grant",
            json!({"actor": code, "role": role, "units": ["ROOT"]}),
            &format!("g-{code}"),
        )
        .await;
    }
    ok(
        g,
        "role.add",
        json!({"code": "importer", "name": "Importer"}),
        "r-imp",
    )
    .await;
    ok(
        g,
        "permission.set",
        json!({"role": "importer", "resource": "group:master-data"}),
        "p-imp",
    )
    .await;
    ok(
        g,
        "actor.add",
        json!({"code": "clerk", "kind": "person"}),
        "a-clerk",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "clerk", "role": "importer"}),
        "g-clerk",
    )
    .await;
}

/// IMP-002: the headers, three sample rows, and a proposal: each header matched to a field by its name or a synonym;
/// an unmatched header is left for the person.
#[tokio::test]
async fn imp_002_a_mapping_is_proposed() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    people(&g).await;
    let batch = uploaded(&g, "parties", &HEADERS, &ROWS, "messy").await;
    let reply = described(&g, "owner", &batch).await;
    assert!(reply.is_ok(), "{reply:?}");
    let answer = reply.result_value().unwrap().clone();
    assert_eq!(
        json!([
            answer["batch"],
            answer["kind"],
            answer["file_name"],
            answer["state"],
            answer["total_rows"],
            answer["mapping"]
        ]),
        json!([batch, "parties", "messy.csv", "uploaded", 5, null])
    );
    assert_eq!(
        answer["columns"],
        json!([
            {"column": 1, "header": "Customer no.", "samples": ["C-0001", "C-0002", "C-0003"], "proposed": "code", "by": "synonym"},
            {"column": 2, "header": "Full name", "samples": ["Aisha Rahman", "Bugis Bakery", "Ben Koh"], "proposed": "name", "by": "synonym"},
            {"column": 3, "header": "Type", "samples": ["person", "organisation", "person"], "proposed": "kind", "by": "synonym"},
            // the first three values that are not empty
            {"column": 4, "header": "Phone", "samples": ["+65 8000 0001", "+65 8000 0002", "+65 8000 0004"], "proposed": "phone", "by": "name"},
            {"column": 5, "header": "E-mail", "samples": ["c0002@example.com", "c0003@example.com", "c0004@example.com"], "proposed": "email", "by": "name"},
            // no field is called grade, joined or visits: left for the person
            {"column": 6, "header": "Grade", "samples": ["A", "B", "C"], "proposed": null, "by": null},
            {"column": 7, "header": "Joined", "samples": ["2026-01-05", "2026-02-11", "2026-03-02"], "proposed": null, "by": null},
            {"column": 8, "header": "Visits", "samples": ["3", "many", "12"], "proposed": null, "by": null},
        ])
    );
    let targets: Vec<(String, String, bool)> = answer["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["field"].as_str().unwrap().into(),
                t["kind"].as_str().unwrap().into(),
                t["required"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        targets,
        [
            ("code", "code", true),
            ("kind", "choice", true),
            ("name", "text", true),
            ("roles", "codes", true),
            ("phone", "text", false),
            ("email", "text", false)
        ]
        .map(|(field, kind, required)| (field.to_string(), kind.to_string(), required))
    );
    assert_eq!(
        answer["targets"][1]["choices"],
        json!(["person", "organisation"])
    );
    assert_eq!(answer["missing"], json!(["roles"]));

    // a field of the business's own is a target from the moment it is added, and its column is proposed
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "visits", "data_type": "whole"}),
        "f-visits",
    )
    .await;
    let answer = described(&g, "owner", &batch)
        .await
        .result_value()
        .unwrap()
        .clone();
    assert_eq!(answer["columns"][7]["proposed"], "visits");
    assert_eq!(answer["columns"][7]["by"], "name");
    let last = answer["targets"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(
        json!([
            last["field"],
            last["kind"],
            last["required"],
            last["custom"]
        ]),
        json!(["visits", "integer", false, true])
    );

    // the samples of a parties file are personal: shown to who holds the class, and the read is logged
    let logged = "select count(*) from control.access_log where what = 'read-personal' and subject like 'import %'";
    assert_eq!(count(&db, logged).await, 2, "the owner's two reads");
    let manager = described(&g, "mgr", &batch)
        .await
        .result_value()
        .unwrap()
        .clone();
    assert_eq!(manager["columns"][1]["samples"][0], "Aisha Rahman");
    assert_eq!(count(&db, logged).await, 3);
    let clerk = described(&g, "clerk", &batch).await;
    assert!(clerk.is_ok(), "{clerk:?}");
    let clerk = clerk.result_value().unwrap().clone();
    assert!(
        clerk["columns"]
            .as_array()
            .unwrap()
            .iter()
            .all(|column| column["samples"].is_null()),
        "{clerk}"
    );
    assert_eq!(
        clerk["columns"][0]["proposed"], "code",
        "the proposal reads the headers only"
    );
    assert!(
        clerk["note"].as_str().unwrap().contains("personal"),
        "{clerk}"
    );
    assert!(
        !clerk.to_string().contains("Aisha") && !clerk.to_string().contains("8000"),
        "{clerk}"
    );
    assert_eq!(count(&db, logged).await, 3, "nothing personal was read");
    // who may not bring master data in is not shown a batch
    assert_eq!(described(&g, "staff", &batch).await.exit_code(), 5);

    // an items file: its own targets and synonyms; its samples are no one's personal data
    let items = uploaded(
        &g,
        "items",
        &["Item code", "Description", "SKU", "EAN", "Size"],
        &[&["SHOE", "Canvas shoe", "SHOE-38", "9550000000011", "38"]],
        "items",
    )
    .await;
    let answer = described(&g, "clerk", &items)
        .await
        .result_value()
        .unwrap()
        .clone();
    assert_eq!(
        answer["columns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["proposed"].clone())
            .collect::<Vec<_>>(),
        vec![
            json!("code"),
            json!("name"),
            json!("sku"),
            json!("barcode"),
            Value::Null
        ]
    );
    assert_eq!(answer["columns"][1]["samples"], json!(["Canvas shoe"]));
    assert_eq!(answer["missing"], json!([]));
    assert!(answer["note"].is_null(), "{answer}");
    assert_eq!(count(&db, logged).await, 3);
    // opening balances (mapped since M7, task 7b): the account, its SKU and quantity or its amount, and when it takes
    // effect, which no column gives
    let opening = uploaded(
        &g,
        "opening_balances",
        &["Account", "Amount"],
        &[&["CASH", "100.00"]],
        "opening",
    )
    .await;
    let answer = described(&g, "owner", &opening)
        .await
        .result_value()
        .unwrap()
        .clone();
    let fields: Vec<&str> = answer["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|target| target["field"].as_str().unwrap())
        .collect();
    assert_eq!(
        fields,
        ["account", "sku", "quantity", "amount", "effective_at"]
    );
    assert_eq!(answer["columns"][0]["proposed"], "account");
    assert_eq!(answer["columns"][1]["proposed"], "amount");
    assert_eq!(answer["missing"], json!(["effective_at"]));
    assert!(answer["note"].is_null(), "{answer}");
    // a batch that is not there
    let none = described(&g, "owner", "IMP-000099").await;
    assert_eq!(none.exit_code(), 4, "{none:?}");
    assert!(none.error_body().unwrap().message.contains("IMP-000099"));
    db.drop().await;
}

/// IMP-003: a mapping is checked against the dictionary. A field that does not exist, a date column on a number
/// field: exit 4, naming the column and the field; the batch stays Uploaded.
#[tokio::test]
async fn imp_003_a_mapping_is_checked_against_the_dictionary() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    people(&g).await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "visits", "data_type": "whole"}),
        "f-visits",
    )
    .await;
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "tier", "data_type": "choice", "allowed_values": ["gold", "silver"]}),
        "f-tier",
    )
    .await;
    let batch = uploaded(&g, "parties", &HEADERS, &ROWS, "messy").await;
    let events = count(&db, "select count(*) from kernel.event").await;
    let base = |more: Value| {
        let mut inputs = json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}});
        for (field, value) in more.as_object().unwrap() {
            inputs[field] = value.clone();
        }
        inputs
    };
    for (inputs, words) in [
        // a field that does not exist, by its column
        (
            base(json!({"columns": {"6": "grade"}})),
            vec![
                "column 6",
                "Grade",
                "grade",
                "code, kind, name, roles, phone, email, tier, visits",
            ],
        ),
        // a date column on a number field: none of its values fits
        (
            base(json!({"columns": {"7": "visits", "8": "-"}})),
            vec!["column 7", "Joined", "whole number", "2026-01-05", "visits"],
        ),
        // a column of grades on a choice of other words
        (
            base(json!({"columns": {"6": "tier"}})),
            vec!["column 6", "Grade", "gold, silver", "\"A\"", "tier"],
        ),
        // a required field nothing fills; a field filled twice; a column that is not there
        (
            json!({"batch": batch, "proposed": true}),
            vec!["roles", "required"],
        ),
        (
            base(json!({"columns": {"2": "phone"}})),
            vec!["column 4", "Phone", "phone", "column 2", "Full name"],
        ),
        (
            base(json!({"columns": {"9": "email", "5": "-"}})),
            vec!["column 9", "8 columns"],
        ),
        // a fixed value that its field does not take
        (
            base(json!({"fixed": {"roles": "customer", "kind": "company"}, "columns": {"3": "-"}})),
            vec!["kind", "company", "person, organisation"],
        ),
        (
            base(json!({"fixed": {"roles": "two words"}})),
            vec!["roles", "two words"],
        ),
        // nothing mapped; a word that is not a column's number; a way with duplicates that is not one
        (
            json!({"batch": batch, "fixed": {"roles": "customer"}}),
            vec!["maps nothing"],
        ),
        (base(json!({"columns": {"first": "code"}})), vec!["first"]),
        (base(json!({"on_duplicate": "merge"})), vec!["on_duplicate"]),
        // a batch that is not there
        (
            json!({"batch": "IMP-000099", "proposed": true}),
            vec!["IMP-000099"],
        ),
    ] {
        let refused = map(&g, "owner", inputs.clone(), "bad").await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
        let message = &refused.error_body().unwrap().message;
        assert!(
            words.iter().all(|word| message.contains(word)),
            "{inputs}: {message}"
        );
    }
    // several faults are said together
    let refused = map(
        &g,
        "owner",
        base(json!({"columns": {"6": "grade", "7": "visits", "8": "-"}})),
        "bad",
    )
    .await;
    let message = refused.error_body().unwrap().message.clone();
    assert!(
        message.contains("column 6") && message.contains("column 7"),
        "{message}"
    );
    // the batch stays Uploaded, with no mapping, and nothing was written
    assert_eq!(kept(&db, &batch).await, ("uploaded".into(), None, None));
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events
    );

    // a mapping that stands: the proposal, the count of visits (some of its values are numbers: the preview names the
    // others), the day ignored, and a role for every row
    let done = map(
        &g,
        "owner",
        base(json!({"columns": {"6": "-", "7": "-"}})),
        "m-1",
    )
    .await;
    assert!(done.is_ok(), "{done:?}");
    let done = done.result_value().unwrap().clone();
    let mapping = json!({"columns": {"1": "code", "2": "name", "3": "kind", "4": "phone", "5": "email", "8": "visits"},
                         "fixed": {"roles": "customer"}, "on_duplicate": "skip"});
    assert_eq!(
        json!([
            done["batch"],
            done["kind"],
            done["state"],
            done["mapping"],
            done["fields_added"]
        ]),
        json!([batch, "parties", "mapped", mapping, []])
    );
    let digest = done["mapping_digest"].as_str().unwrap().to_string();
    assert!(
        digest.len() == 128 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "{digest}"
    );
    assert_eq!(
        kept(&db, &batch).await,
        ("mapped".into(), Some(mapping.clone()), Some(digest.clone()))
    );
    // the digest is the SHA-512 of the mapping as the database writes it
    let of_text: String = sqlx::query_scalar(
        "select encode(sha512(convert_to(b.mapping::text, 'UTF8')), 'hex') from control.import_batch b where b.code = $1",
    )
    .bind(&batch)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(of_text, digest);
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where command = 'import.map'"
        )
        .await,
        1
    );
    // the proposal now reads as the mapping it became
    let answer = described(&g, "owner", &batch)
        .await
        .result_value()
        .unwrap()
        .clone();
    assert_eq!(
        json!([answer["state"], answer["mapping"], answer["mapping_digest"]]),
        json!(["mapped", mapping, digest])
    );

    // the same mapping said another way has the same digest; another mapping has another
    let same = map(
        &g,
        "owner",
        json!({"batch": batch, "columns": {"8": "visits", "5": "email", "4": "phone", "3": "kind", "2": "name", "1": "code"},
               "fixed": {"roles": "customer"}, "on_duplicate": "skip"}),
        "m-2",
    )
    .await;
    assert_eq!(
        same.result_value().unwrap()["mapping_digest"],
        digest.as_str(),
        "{same:?}"
    );
    let other = map(
        &g,
        "owner",
        base(json!({"columns": {"6": "-", "7": "-", "8": "-"}, "on_duplicate": "update"})),
        "m-3",
    )
    .await;
    let other = other.result_value().unwrap().clone();
    assert_ne!(other["mapping_digest"], digest.as_str());
    assert_eq!(other["mapping"]["on_duplicate"], "update");
    assert_eq!(kept(&db, &batch).await.0, "mapped");

    // a dry run writes nothing
    let before = kept(&db, &batch).await;
    let preview = g
        .run(
            "import.map",
            &request(base(json!({"columns": {"6": "-", "7": "-"}}))),
            None,
            true,
        )
        .await;
    assert!(preview.is_ok(), "{preview:?}");
    assert_eq!(kept(&db, &batch).await, before);

    // an items file: an attribute of the variant is a target by its name
    let items = uploaded(
        &g,
        "items",
        &["Item code", "Description", "SKU", "Size"],
        &[&["SHOE", "Canvas shoe", "SHOE-38", "38"]],
        "items",
    )
    .await;
    let done = map(
        &g,
        "owner",
        json!({"batch": items, "proposed": true, "columns": {"4": "attribute.size"}}),
        "i-1",
    )
    .await;
    assert_eq!(
        done.result_value().unwrap()["mapping"]["columns"],
        json!({"1": "code", "2": "name", "3": "sku", "4": "attribute.size"}),
        "{done:?}"
    );
    // a column with no value at all is no misfit: there is nothing in it that its field does not take
    let empty = uploaded(
        &g,
        "parties",
        &["code", "name", "kind", "visits"],
        &[&["C-1", "Tan", "person", ""], &["C-2", "Lim", "person", ""]],
        "empty",
    )
    .await;
    let done = map(
        &g,
        "owner",
        json!({"batch": empty, "proposed": true, "fixed": {"roles": "customer"}}),
        "e-1",
    )
    .await;
    assert_eq!(
        done.result_value().unwrap()["mapping"]["columns"]["4"],
        "visits",
        "{done:?}"
    );
    // opening balances (M7, task 7b): a mapping without when they take effect is refused, naming it; with it, mapped.
    // A batch still uploading is not mapped
    let opening = uploaded(
        &g,
        "opening_balances",
        &["Account", "Amount"],
        &[&["CASH", "100.00"]],
        "opening",
    )
    .await;
    let refused = map(
        &g,
        "owner",
        json!({"batch": opening, "columns": {"1": "account"}}),
        "o-1",
    )
    .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    assert!(
        refused
            .error_body()
            .unwrap()
            .message
            .contains("effective_at: required"),
        "{refused:?}"
    );
    let dated = map(
        &g,
        "owner",
        json!({"batch": opening, "columns": {"1": "account", "2": "amount"},
               "fixed": {"effective_at": "2026-12-13T00:00:00+08:00"}}),
        "o-2",
    )
    .await;
    assert!(dated.is_ok(), "{dated:?}");
    let part = ok(
        &g,
        "import.upload",
        json!({"kind": "parties", "file_name": "half.csv", "file_digest": digest_of('c'), "headers": ["code", "name"],
               "total_rows": 2, "rows": [{"n": 1, "cells": ["C-1", "Tan"]}]}),
        "half",
    )
    .await;
    let refused = map(&g, "owner", json!({"batch": part["batch"], "proposed": true, "fixed": {"roles": "customer", "kind": "person"}}), "h-1").await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    assert!(
        refused.error_body().unwrap().message.contains("uploading"),
        "{refused:?}"
    );
    // who may: mapping is master data's; staff may not
    let refused = map(
        &g,
        "staff",
        base(json!({"columns": {"6": "-", "7": "-"}})),
        "s-1",
    )
    .await;
    assert_eq!(refused.exit_code(), 5, "{refused:?}");
    let by_manager = map(
        &g,
        "mgr",
        base(json!({"columns": {"6": "-", "7": "-"}})),
        "mgr-1",
    )
    .await;
    assert!(
        by_manager.is_ok(),
        "another person who may bring master data in may map it: {by_manager:?}"
    );
    db.drop().await;
}

fn digest_of(of: char) -> String {
    digest(of)
}

/// IMP-004 as far as the gate: a new field is taken as there in a preview only. The command itself adds no field.
#[tokio::test]
async fn imp_004_a_new_field_is_taken_as_there_in_a_preview_only() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let batch = uploaded(&g, "parties", &HEADERS, &ROWS, "messy").await;
    let grade = json!({"name": "grade", "data_type": "choice", "allowed_values": ["A", "B", "C"]});
    let with = |fields: Value, columns: Value| json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}, "columns": columns, "new_fields": fields});
    let inputs = with(json!([grade]), json!({"6": "grade"}));
    // as a preview: the mapping would stand, with the field it would add
    let preview = g
        .run("import.map", &request(inputs.clone()), None, true)
        .await;
    assert!(preview.is_ok(), "{preview:?}");
    let would = preview.result_value().unwrap().clone();
    assert_eq!(would["fields_added"], json!(["grade"]));
    assert_eq!(would["mapping"]["columns"]["6"], "grade");
    assert_eq!(
        count(
            &db,
            "select count(*) from foundation.field_def where name = 'grade'"
        )
        .await,
        0
    );
    assert_eq!(kept(&db, &batch).await.0, "uploaded");
    // the new field is checked as a field: a column none of whose values it takes, a name that is no field's name
    let refused = g
        .run(
            "import.map",
            &request(with(json!([grade]), json!({"7": "grade"}))),
            None,
            true,
        )
        .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    let message = refused.error_body().unwrap().message.clone();
    assert!(
        message.contains("column 7") && message.contains("A, B, C") && message.contains("grade"),
        "{message}"
    );
    for (fields, word) in [
        (
            json!([{"name": "Grade Of Customer", "data_type": "choice", "allowed_values": ["A"]}]),
            "new_fields[1].name: \"Grade Of Customer\" is not a code",
        ),
        (
            json!([{"name": "grade", "data_type": "colour"}]),
            "new_fields[1].data_type: \"colour\" is not one of",
        ),
        (
            json!([{"data_type": "text"}]),
            "new_fields[1].name: required",
        ),
        (json!([grade, grade]), "grade is given twice"),
        // a field of the record's own is not a new one: the words say so, whatever else the mapping holds
        (
            json!([{"name": "phone", "data_type": "text"}]),
            "phone is already a field of the party",
        ),
        (
            json!([grade, {"name": "name", "data_type": "text"}]),
            "name is already a field of the party",
        ),
    ] {
        let refused = g
            .run(
                "import.map",
                &request(with(fields.clone(), json!({"6": "grade"}))),
                None,
                true,
            )
            .await;
        assert_eq!(refused.exit_code(), 4, "{fields}: {refused:?}");
        assert!(
            refused.error_body().unwrap().message.contains(word),
            "{fields}: {refused:?}"
        );
    }
    // for real, the command adds no field: it refuses, and says who does
    let refused = g
        .run("import.map", &request(inputs.clone()), Some("n-1"), false)
        .await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    let message = refused.error_body().unwrap().message.clone();
    assert!(
        message.contains("grade") && message.contains("field.add"),
        "{message}"
    );
    assert_eq!(kept(&db, &batch).await.0, "uploaded");
    // once the field is there, the same command stands
    ok(
        &g,
        "field.add",
        json!({"record_type": "party", "name": "grade", "data_type": "choice", "allowed_values": ["A", "B", "C"]}),
        "f-grade",
    )
    .await;
    let done = ok(&g, "import.map", inputs, "n-1").await;
    assert_eq!(
        json!([
            done["state"],
            done["fields_added"],
            done["mapping"]["columns"]["6"]
        ]),
        json!(["mapped", ["grade"], "grade"])
    );
    db.drop().await;
}
