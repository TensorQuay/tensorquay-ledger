//! Tests of an import's upload at the gate (milestone M7, task 6a: cases IMP-001 and IMP-012, and IMP-011 as far as the
//! rows). Written before the code, from `docs/design/m7-shared-services.md`, "Task 6 in detail".
//!
//! As these tests use them:
//!   import.upload {kind, file_name, file_digest, headers, total_rows, rows: [{n, cells}]}   the first part: it makes
//!                 the batch and answers {batch, state, rows_held, total_rows}
//!   import.upload {batch, rows: [{n, cells}]}                                                a further part
//!   import.list   (read)   the batches: code, kind, the file's name and digest, columns, rows, state; never a cell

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

async fn run(g: &Gate, who: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(
        &person(who),
        "import.upload",
        &request(inputs),
        Some(key),
        false,
    )
    .await
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

/// The SHA-512 of a file, as `tql` sends it: 128 hex digits. Here any 128 will do.
fn digest(of: char) -> String {
    std::iter::repeat_n(of, 128).collect()
}

fn rows(from: i64, to: i64) -> Value {
    Value::Array(
        (from..=to)
            .map(|n| json!({"n": n, "cells": [format!("C-{n:04}"), format!("Party {n}"), ""]}))
            .collect(),
    )
}

fn first_part(total: i64, rows: Value) -> Value {
    json!({"kind": "parties", "file_name": "parties.csv", "file_digest": digest('a'),
           "headers": ["code", "name", "grade"], "total_rows": total, "rows": rows})
}

/// The rows a batch holds, in order: (row, cells).
async fn held(db: &TestDb, batch: &str) -> Vec<(i32, Value)> {
    sqlx::query("select r.row_no, r.cells from control.import_row r where r.batch_code = $1 order by r.row_no")
        .bind(batch)
        .fetch_all(&db.owner)
        .await
        .unwrap()
        .iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect()
}

/// People: `mgr` and `mgr2`, managers of the whole business; `acct`, the accountant; `staff`.
async fn people(g: &Gate) {
    for (code, role, units) in [
        ("mgr", "manager", Some("ROOT")),
        ("mgr2", "manager", Some("ROOT")),
        ("acct", "accountant", None),
        ("staff", "staff", Some("ROOT")),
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

/// IMP-001 at the gate, and IMP-011 as far as the rows: the batch holds the file's name and SHA-512 and each row as
/// the texts it was; neither the event nor the list holds a cell.
#[tokio::test]
async fn imp_001_a_file_is_kept_as_its_rows_and_never_as_the_file() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let cells = json!([
        {"n": 1, "cells": ["C-0001", "Tan Wei Ling", "+65 8000 0001", "00123"]},
        {"n": 2, "cells": ["C-0002", "=cmd|' /C calc'!A0", "", "1/2"]},
        {"n": 3, "cells": ["C-0003", "Harbour Supplies\n(Jurong branch)", "@SUM(A1)", "-5"]},
    ]);
    let done = ok(
        &g,
        "import.upload",
        json!({"kind": "parties", "file_name": "parties-clean.csv", "file_digest": digest('b'),
               "headers": ["Customer no.", "Full name", "Phone", ""], "total_rows": 3, "rows": cells}),
        "up-1",
    )
    .await;
    assert_eq!(
        done,
        json!({"batch": "IMP-000001", "state": "uploaded", "rows_held": 3, "total_rows": 3})
    );

    // the batch: the file's name and digest, its headers, never the file
    let batch = sqlx::query(
        "select b.kind, b.file_name, b.file_digest, b.hash_alg, b.headers, b.total_rows, b.state, a.code \
           from control.import_batch b join foundation.actor a on a.business_id = b.business_id and a.id = b.uploaded_by \
          where b.code = 'IMP-000001'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        (
            batch.get::<String, _>(0),
            batch.get::<String, _>(1),
            batch.get::<String, _>(2),
            batch.get::<String, _>(3)
        ),
        (
            "parties".into(),
            "parties-clean.csv".into(),
            digest('b'),
            "sha512".into()
        )
    );
    assert_eq!(
        batch.get::<Value, _>(4),
        json!(["Customer no.", "Full name", "Phone", ""])
    );
    assert_eq!(
        (
            batch.get::<i32, _>(5),
            batch.get::<String, _>(6),
            batch.get::<String, _>(7)
        ),
        (3, "uploaded".into(), "owner".into())
    );
    // the rows: each the texts it was, formula-like text and leading zeros among them
    assert_eq!(
        held(&db, "IMP-000001").await,
        vec![
            (
                1,
                json!(["C-0001", "Tan Wei Ling", "+65 8000 0001", "00123"])
            ),
            (2, json!(["C-0002", "=cmd|' /C calc'!A0", "", "1/2"])),
            (
                3,
                json!([
                    "C-0003",
                    "Harbour Supplies\n(Jurong branch)",
                    "@SUM(A1)",
                    "-5"
                ])
            ),
        ]
    );

    // the event keeps which rows the part carried, and no cell, no header and no file name (M8): it is for ever
    let event: (Value, Value) = sqlx::query_as(
        "select e.inputs, e.result from kernel.event e where e.command = 'import.upload' and e.idempotency_key = 'up-1'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        event.0,
        json!({"kind": "parties", "file_digest": digest('b'), "columns": 4,
               "total_rows": 3, "rows": {"count": 3, "first": 1, "last": 3}})
    );
    assert_eq!(event.1["batch"], "IMP-000001");
    let everything: String =
        sqlx::query_scalar("select coalesce(string_agg(e::text, ' '), '') from kernel.event e")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    for cell in [
        "Tan Wei Ling",
        "8000 0001",
        "calc",
        "Jurong",
        "Customer no.",
    ] {
        assert!(!everything.contains(cell), "an event holds {cell}");
    }

    // the list: the batch, and no cell
    let listed = g.read("import.list", &Map::new()).await;
    assert!(listed.is_ok(), "{listed:?}");
    let listed = listed.result_value().unwrap().clone();
    let one = &listed["batches"][0];
    assert_eq!(
        json!([
            one["batch"],
            one["kind"],
            one["file_name"],
            one["file_digest"],
            one["hash_alg"],
            one["columns"],
            one["total_rows"],
            one["rows_held"],
            one["state"],
            one["uploaded_by"]
        ]),
        json!([
            "IMP-000001",
            "parties",
            "parties-clean.csv",
            digest('b'),
            "sha512",
            4,
            3,
            3,
            "uploaded",
            "owner"
        ])
    );
    assert!(
        one["uploaded_at"].as_str().is_some_and(|at| at.len() >= 20),
        "{one}"
    );
    assert!(
        !listed.to_string().contains("Tan Wei Ling") && !listed.to_string().contains("Full name"),
        "{listed}"
    );

    // the next file is the next batch, also when it is the same file
    let again = ok(
        &g,
        "import.upload",
        json!({"kind": "parties", "file_name": "parties-clean.csv", "file_digest": digest('b'),
               "headers": ["Customer no.", "Full name", "Phone", ""], "total_rows": 3, "rows": cells}),
        "up-2",
    )
    .await;
    assert_eq!(again["batch"], "IMP-000002");
    assert_eq!(held(&db, "IMP-000002").await, held(&db, "IMP-000001").await);
    let listed = g
        .read("import.list", &Map::new())
        .await
        .result_value()
        .unwrap()
        .clone();
    assert_eq!(
        listed["batches"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["batch"].clone())
            .collect::<Vec<_>>(),
        vec![json!("IMP-000002"), json!("IMP-000001")],
        "the newest first"
    );
    db.drop().await;
}

/// IMP-012 at the gate: a file in parts; the batch holds every row once, in order; a part sent twice is a replay.
#[tokio::test]
async fn imp_012_a_file_goes_in_parts_and_a_row_is_kept_once() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let first = ok(&g, "import.upload", first_part(5, rows(1, 2)), "p-1").await;
    assert_eq!(
        first,
        json!({"batch": "IMP-000001", "state": "uploading", "rows_held": 2, "total_rows": 5})
    );
    let second = json!({"batch": "IMP-000001", "rows": rows(3, 4)});
    let done = ok(&g, "import.upload", second.clone(), "p-2").await;
    assert_eq!(
        done,
        json!({"batch": "IMP-000001", "state": "uploading", "rows_held": 4, "total_rows": 5})
    );

    // the part sent twice: the stored answer, and nothing more
    let events = count(&db, "select count(*) from kernel.event").await;
    let replay = g
        .run(
            "import.upload",
            &request(second.clone()),
            Some("p-2"),
            false,
        )
        .await;
    assert!(replay.is_ok() && replay.is_replayed(), "{replay:?}");
    assert_eq!(replay.result_value().unwrap(), &done);
    // the same rows under another key, a row beyond the file's rows, row 0, a row twice in one part: refused, and the
    // part keeps nothing, not even its good rows
    for (inputs, words) in [
        (second.clone(), vec!["row 3", "already"]),
        (
            json!({"batch": "IMP-000001", "rows": rows(5, 6)}),
            vec!["row 6", "5 rows"],
        ),
        (
            json!({"batch": "IMP-000001", "rows": rows(0, 0)}),
            vec!["row 0"],
        ),
        (
            json!({"batch": "IMP-000001", "rows": [{"n": 5, "cells": ["a", "b", "c"]}, {"n": 5, "cells": ["a", "b", "c"]}]}),
            vec!["row 5", "twice"],
        ),
        (
            json!({"batch": "IMP-000001", "rows": [{"n": 5, "cells": ["a", "b"]}]}),
            vec!["row 5", "2 values", "3 columns"],
        ),
        (
            json!({"batch": "IMP-000099", "rows": rows(5, 5)}),
            vec!["IMP-000099"],
        ),
    ] {
        let refused = g
            .run(
                "import.upload",
                &request(inputs.clone()),
                Some("p-bad"),
                false,
            )
            .await;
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
        count(&db, "select count(*) from control.import_row").await,
        4
    );

    // the last row in: Uploaded; no further part is taken, and the answer says the batch's state
    let last = ok(
        &g,
        "import.upload",
        json!({"batch": "IMP-000001", "rows": rows(5, 5)}),
        "p-3",
    )
    .await;
    assert_eq!(
        last,
        json!({"batch": "IMP-000001", "state": "uploaded", "rows_held": 5, "total_rows": 5})
    );
    let late = g
        .run(
            "import.upload",
            &request(json!({"batch": "IMP-000001", "rows": rows(5, 5)})),
            Some("p-4"),
            false,
        )
        .await;
    assert_eq!(late.exit_code(), 4, "{late:?}");
    assert!(
        late.error_body().unwrap().message.contains("uploaded"),
        "{late:?}"
    );
    assert_eq!(
        held(&db, "IMP-000001")
            .await
            .iter()
            .map(|(n, cells)| (*n, cells[0].clone()))
            .collect::<Vec<_>>(),
        (1..=5)
            .map(|n| (n, json!(format!("C-{n:04}"))))
            .collect::<Vec<_>>()
    );

    // parts may come in any order: the rows are held by their numbers
    ok(&g, "import.upload", first_part(4, rows(3, 4)), "q-1").await;
    let done = ok(
        &g,
        "import.upload",
        json!({"batch": "IMP-000002", "rows": rows(1, 2)}),
        "q-2",
    )
    .await;
    assert_eq!(done["state"], "uploaded");
    assert_eq!(
        held(&db, "IMP-000002")
            .await
            .iter()
            .map(|(n, _)| *n)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    db.drop().await;
}

#[tokio::test]
async fn an_upload_is_checked_before_anything_is_kept() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let events = count(&db, "select count(*) from kernel.event").await;
    let good = first_part(2, rows(1, 2));
    let with = |field: &str, value: Value| {
        let mut inputs = good.clone();
        inputs[field] = value;
        inputs
    };
    let without = |field: &str| {
        let mut inputs = good.clone();
        inputs.as_object_mut().unwrap().remove(field);
        inputs
    };
    for (inputs, words) in [
        // what the first part must say
        (without("kind"), vec!["kind"]),
        (without("file_name"), vec!["file_name"]),
        (without("file_digest"), vec!["file_digest"]),
        (without("headers"), vec!["headers"]),
        (without("total_rows"), vec!["total_rows"]),
        (without("rows"), vec!["rows"]),
        (with("kind", json!("payroll")), vec!["kind", "parties"]),
        // the digest is the SHA-512 of the file; the name is the file's, without its folders
        (with("file_digest", json!("ab12")), vec!["SHA-512"]),
        (
            with(
                "file_digest",
                json!(std::iter::repeat_n('a', 64).collect::<String>()),
            ),
            vec!["SHA-512"],
        ),
        (with("file_digest", json!(digest('G'))), vec!["SHA-512"]),
        (
            with("file_name", json!("files/2027/parties.csv")),
            vec!["file_name", "folder"],
        ),
        (
            with("file_name", json!("D:\\files\\parties.csv")),
            vec!["file_name", "folder"],
        ),
        // headers: at least one with a name, at most 200
        (with("headers", json!([])), vec!["headers"]),
        // as wide as its rows, so that the width is not what refuses it (a break went unnoticed behind that)
        (with("headers", json!(["", " ", ""])), vec!["no name"]),
        (with("headers", json!(vec!["h"; 201])), vec!["201", "200"]),
        (
            with("headers", json!(["code", 7, "grade"])),
            vec!["headers"],
        ),
        // rows: from 1 to 100,000; each row as wide as the header; a value is text of at most 10,000 characters
        (with("total_rows", json!(0)), vec!["total_rows"]),
        (with("total_rows", json!(100_001)), vec!["100000"]),
        (with("rows", json!([])), vec!["rows"]),
        (
            with(
                "rows",
                json!([{"n": 1, "cells": ["a", "b", "c"]}, {"n": 2, "cells": ["a", "b", "c", "d"]}]),
            ),
            vec!["row 2", "4 values", "3 columns"],
        ),
        (
            with("rows", json!([{"n": 1, "cells": ["a", 5, "c"]}])),
            vec!["cells"],
        ),
        (
            with(
                "rows",
                json!([{"n": 1, "cells": ["a", "x".repeat(10_001), "c"]}]),
            ),
            vec!["row 1", "10000"],
        ),
        (
            with("rows", json!([{"n": 1, "cells": ["a", "b\u{0}", "c"]}])),
            vec!["row 1", "not text"],
        ),
        (with("rows", json!([{"cells": ["a", "b", "c"]}])), vec!["n"]),
        // a batch is named by the parts after the first only, and they say nothing else
        (with("batch", json!("IMP-000001")), vec!["first part"]),
    ] {
        let refused = g
            .run(
                "import.upload",
                &request(inputs.clone()),
                Some("bad"),
                false,
            )
            .await;
        assert_eq!(
            refused.exit_code(),
            4,
            "{}: {refused:?}",
            inputs.to_string().chars().take(200).collect::<String>()
        );
        let message = &refused.error_body().unwrap().message;
        assert!(
            words.iter().all(|word| message.contains(word)),
            "{}: {message}",
            inputs.to_string().chars().take(200).collect::<String>()
        );
    }
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events,
        "nothing written"
    );
    assert_eq!(
        count(&db, "select count(*) from control.import_batch").await,
        0
    );
    assert_eq!(
        count(&db, "select count(*) from control.import_row").await,
        0
    );
    // at the limits it is taken: a value of 10,000 characters, 200 columns
    let wide: Vec<String> = (0..200).map(|n| format!("h{n}")).collect();
    let mut cells = vec![String::new(); 200];
    cells[0] = "é".repeat(10_000);
    ok(
        &g,
        "import.upload",
        json!({"kind": "items", "file_name": "items.csv", "file_digest": digest('c'), "headers": wide,
               "total_rows": 1, "rows": [{"n": 1, "cells": cells}]}),
        "wide",
    )
    .await;
    // a dry run keeps nothing and makes no batch number
    let preview = g
        .run("import.upload", &request(good.clone()), None, true)
        .await;
    assert!(preview.is_ok(), "{preview:?}");
    assert_eq!(
        count(&db, "select count(*) from control.import_batch").await,
        1
    );
    db.drop().await;
}

/// Who may: uploading is master data's (the owner, a manager); the list is for those who read master data. A further
/// part is its uploader's.
#[tokio::test]
async fn an_upload_is_its_person_s() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    people(&g).await;
    for who in ["staff", "acct"] {
        let refused = run(&g, who, first_part(2, rows(1, 2)), &format!("no-{who}")).await;
        assert_eq!(refused.exit_code(), 5, "{who}: {refused:?}");
    }
    assert_eq!(
        count(&db, "select count(*) from control.import_batch").await,
        0
    );
    let first = run(&g, "mgr", first_part(2, rows(1, 1)), "m-1").await;
    assert!(first.is_ok(), "{first:?}");
    // another manager may upload a file of their own, and not add to this one
    let other = run(
        &g,
        "mgr2",
        json!({"batch": "IMP-000001", "rows": rows(2, 2)}),
        "m2-1",
    )
    .await;
    assert_eq!(other.exit_code(), 5, "{other:?}");
    assert!(
        other.error_body().unwrap().message.contains("mgr"),
        "{other:?}"
    );
    assert_eq!(
        count(&db, "select count(*) from control.import_row").await,
        1
    );
    let done = run(
        &g,
        "mgr",
        json!({"batch": "IMP-000001", "rows": rows(2, 2)}),
        "m-2",
    )
    .await;
    assert_eq!(
        done.result_value().unwrap()["state"],
        "uploaded",
        "{done:?}"
    );
    // the list: for those who read master data
    for who in ["mgr", "mgr2", "acct", "staff"] {
        let listed = g.read_as(&person(who), "import.list", &Map::new()).await;
        assert!(listed.is_ok(), "{who}: {listed:?}");
        assert_eq!(
            listed.result_value().unwrap()["batches"][0]["uploaded_by"],
            "mgr"
        );
    }
    db.drop().await;
}
