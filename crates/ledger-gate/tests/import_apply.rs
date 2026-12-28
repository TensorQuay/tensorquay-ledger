//! Tests of an import's apply at the gate (milestone M7, task 6d: cases IMP-006 and IMP-007 as far as the gate, and a
//! row held for approval). Written before the code, from `docs/design/m7-shared-services.md`, "Task 6d in detail".
//!
//! As these tests use them:
//!   Gate::import_plan(principal, "import.apply", {batch, after?, limit?})   the plan of a page for apply: a batch
//!                   previewed or partly applied
//!   import.apply {batch, after?, limit?, mapping_digest?}   records each row of the page as the database finds it
//!                   (applied, skipped, held, failed); at the last page the batch is applied or partly applied;
//!                   answers {batch, kind, state, mapping_digest, total_rows, from, through, counts}
//!   control.import_row: outcome, event_id; control.import_batch: applied_counts, applied_event_id

use ledger_api::{CommandRequest, Reply};
use ledger_control::imports::{RowCommand, RowPlan, row_key};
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

fn who(code: &str) -> Principal {
    if code == "owner" {
        Principal::built_in("owner")
    } else {
        Principal {
            actor: code.into(),
            kind: "person".into(),
            on_behalf_of: None,
        }
    }
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn run_as(g: &Gate, code: &str, command: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(&who(code), command, &request(inputs), Some(key), false)
        .await
}

fn digest(of: char) -> String {
    std::iter::repeat_n(of, 128).collect()
}

const PARTIES: [&str; 5] = ["code", "name", "kind", "phone", "email"];

/// Ten parties: row 4 repeats row 1's code; row 6's kind is not one its field takes; row 9's code the business
/// holds. Every name is made up.
fn ten() -> Vec<Vec<String>> {
    (1..=10_usize)
        .map(|n| {
            let code = match n {
                4 => "C-0001".to_string(),
                _ => format!("C-{n:04}"),
            };
            let kind = if n == 6 { "company" } else { "person" };
            vec![
                code,
                format!("Party {n}"),
                kind.to_string(),
                format!("+65 8000 {n:04}"),
                format!("c{n:04}@example.com"),
            ]
        })
        .collect()
}

/// Four parties, every code its own.
fn four() -> Vec<Vec<String>> {
    (1..=4_usize)
        .map(|n| {
            vec![
                format!("C-{n:04}"),
                format!("Party {n}"),
                "person".to_string(),
                format!("+65 8000 {n:04}"),
                format!("c{n:04}@example.com"),
            ]
        })
        .collect()
}

/// A file uploaded in one part, mapped (the proposal, every row a customer) and previewed: its batch and the
/// mapping's digest.
async fn previewed(g: &Gate, rows: &[Vec<String>], mapping: Value, key: &str) -> (String, String) {
    let numbered: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(index, cells)| json!({"n": index + 1, "cells": cells}))
        .collect();
    let done = ok(
        g,
        "import.upload",
        json!({"kind": "parties", "file_name": format!("{key}.csv"), "file_digest": digest('a'), "headers": PARTIES,
               "total_rows": rows.len(), "rows": numbered}),
        &format!("{key}-up"),
    )
    .await;
    let batch = done["batch"].as_str().unwrap().to_string();
    let mut mapping = mapping;
    mapping["batch"] = json!(batch);
    let mapped = ok(g, "import.map", mapping, &format!("{key}-map")).await;
    ok(
        g,
        "import.preview",
        json!({"batch": batch}),
        &format!("{key}-pv"),
    )
    .await;
    (
        batch,
        mapped["mapping_digest"].as_str().unwrap().to_string(),
    )
}

async fn plan(g: &Gate, code: &str, batch: &str) -> ImportPlan {
    g.import_plan(&who(code), "import.apply", &inputs(json!({"batch": batch})))
        .await
        .unwrap()
}

/// The command of a row of the plan, run for real as the service would: as the caller, with the row's key.
async fn apply_row(
    g: &Gate,
    code: &str,
    plan: &ImportPlan,
    mapping_digest: &str,
    row: i64,
) -> Reply {
    let Some((
        _,
        RowPlan::Command(RowCommand {
            command, inputs, ..
        }),
    )) = plan.rows.iter().find(|(number, _)| *number == row)
    else {
        panic!("row {row} has no command: {:?}", plan.rows)
    };
    g.run_as(
        &who(code),
        command,
        &request(Value::Object(inputs.clone())),
        Some(&row_key(&digest('a'), mapping_digest, row)),
        false,
    )
    .await
}

/// Each row of a batch as the database keeps it: (outcome, event).
async fn kept_rows(db: &TestDb, batch: &str) -> Vec<(Option<String>, Option<String>)> {
    sqlx::query(
        "select r.outcome, r.event_id::text from control.import_row r where r.batch_code = $1 order by r.row_no",
    )
    .bind(batch)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect()
}

async fn event_of_key(db: &TestDb, key: &str) -> Option<String> {
    sqlx::query_scalar("select e.id::text from kernel.event e where e.idempotency_key = $1")
        .bind(key)
        .fetch_optional(&db.owner)
        .await
        .unwrap()
}

/// IMP-006 and IMP-007 at the gate: `import.apply` records each row as the database finds it. A row whose command
/// committed under its key is applied, with that event; a duplicate is skipped; every other row failed, a row whose
/// command was never run among them. The last page decides the batch's state. A fix to the mapping: the rows applied
/// before are done, whatever their new key.
#[tokio::test]
async fn imp_006_the_command_records_each_row_as_the_database_finds_it() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    ok(
        &g,
        "party.add",
        json!({"code": "C-0009", "kind": "person", "name": "Held Already", "roles": ["customer"]}),
        "held",
    )
    .await;
    let (batch, digest_1) = previewed(
        &g,
        &ten(),
        json!({"proposed": true, "fixed": {"roles": "customer"}}),
        "ten",
    )
    .await;
    // rows 1 and 2 applied, as the service would; nothing else run
    let first = plan(&g, "owner", &batch).await;
    for row in [1, 2] {
        let reply = apply_row(&g, "owner", &first, &digest_1, row).await;
        assert!(reply.is_ok(), "row {row}: {reply:?}");
    }
    let page = ok(&g, "import.apply", json!({"batch": batch}), "ap-1").await;
    assert_eq!(
        json!([page["state"], page["from"], page["through"], page["counts"]]),
        json!(["partly_applied", 1, 10, {"applied": 2, "skipped": 2, "held": 0, "failed": 6}])
    );
    let kept = kept_rows(&db, &batch).await;
    let key_1 = row_key(&digest('a'), &digest_1, 1);
    assert_eq!(
        kept[0],
        (Some("applied".to_string()), event_of_key(&db, &key_1).await)
    );
    assert!(kept[0].1.is_some());
    assert_eq!(
        kept[2],
        (Some("failed".to_string()), None),
        "a row never run is not applied"
    );
    assert_eq!(
        kept[3].0.as_deref(),
        Some("skipped"),
        "a duplicate of row 1"
    );
    assert_eq!(
        kept[5].0.as_deref(),
        Some("failed"),
        "a kind its field does not take"
    );
    assert_eq!(
        kept[8].0.as_deref(),
        Some("skipped"),
        "a code the business holds"
    );
    let (state, counts, event): (String, Value, Option<String>) = {
        let row = sqlx::query(
            "select b.state, b.applied_counts, b.applied_event_id::text from control.import_batch b where b.code = $1",
        )
        .bind(&batch)
        .fetch_one(&db.owner)
        .await
        .unwrap();
        (row.get(0), row.get(1), row.get(2))
    };
    assert_eq!(
        (state.as_str(), counts),
        (
            "partly_applied",
            json!({"applied": 2, "skipped": 2, "held": 0, "failed": 6})
        )
    );
    assert!(event.is_some());
    // its event: the batch, the mapping's digest, the page and its counts; no cell
    let kept_inputs: Value = sqlx::query_scalar(
        "select e.inputs from kernel.event e where e.command = 'import.apply' and e.idempotency_key = 'ap-1'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        kept_inputs,
        json!({"batch": batch, "mapping_digest": digest_1, "from": 1, "through": 10,
               "counts": {"applied": 2, "skipped": 2, "held": 0, "failed": 6}})
    );
    assert!(!kept_inputs.to_string().contains("Party"));

    // the rest run; applied again: row 6 alone fails
    let second = plan(&g, "owner", &batch).await;
    assert_eq!(second.rows[0].1, RowPlan::Done, "applied before");
    for row in [3, 5, 7, 8, 10] {
        let reply = apply_row(&g, "owner", &second, &digest_1, row).await;
        assert!(reply.is_ok(), "row {row}: {reply:?}");
    }
    let page = ok(&g, "import.apply", json!({"batch": batch}), "ap-2").await;
    assert_eq!(
        json!([page["state"], page["counts"]]),
        json!(["partly_applied", {"applied": 7, "skipped": 2, "held": 0, "failed": 1}])
    );

    // the fix: the kind set for every row; the batch partly applied takes a new mapping
    let remapped = ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "columns": {"3": "-"},
               "fixed": {"roles": "customer", "kind": "person"}}),
        "ten-map-2",
    )
    .await;
    assert_eq!(remapped["state"], "mapped");
    let digest_2 = remapped["mapping_digest"].as_str().unwrap().to_string();
    assert_ne!(digest_1, digest_2);
    // mapped, not previewed: apply is refused
    let early = g
        .run(
            "import.apply",
            &request(json!({"batch": batch})),
            Some("ap-early"),
            false,
        )
        .await;
    assert_eq!(early.exit_code(), 4, "{early:?}");
    assert!(
        early
            .error_body()
            .unwrap()
            .message
            .contains("preview it first"),
        "{early:?}"
    );
    ok(&g, "import.preview", json!({"batch": batch}), "ten-pv-2").await;
    let third = plan(&g, "owner", &batch).await;
    for row in [1, 2, 3, 5, 7, 8, 10] {
        assert_eq!(
            third.rows[row - 1].1,
            RowPlan::Done,
            "row {row} keeps its event, whatever its new key"
        );
    }
    let reply = apply_row(&g, "owner", &third, &digest_2, 6).await;
    assert!(reply.is_ok(), "{reply:?}");
    // applied in two pages: the first leaves the batch as it was (previewed again, after the fix); the last decides
    // it, from every row
    let first_half = ok(
        &g,
        "import.apply",
        json!({"batch": batch, "limit": 5}),
        "ap-3a",
    )
    .await;
    assert_eq!(
        json!([
            first_half["state"],
            first_half["through"],
            first_half["counts"]
        ]),
        json!(["previewed", 5, {"applied": 4, "skipped": 1, "held": 0, "failed": 0}])
    );
    let page = ok(
        &g,
        "import.apply",
        json!({"batch": batch, "after": 5, "limit": 5}),
        "ap-3b",
    )
    .await;
    assert_eq!(
        json!([page["state"], page["counts"]]),
        json!(["applied", {"applied": 4, "skipped": 1, "held": 0, "failed": 0}])
    );
    let whole: Value =
        sqlx::query_scalar("select b.applied_counts from control.import_batch b where b.code = $1")
            .bind(&batch)
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(
        whole,
        json!({"applied": 8, "skipped": 2, "held": 0, "failed": 0}),
        "the batch's counts are of every row"
    );
    // applied again: every row as it was, nothing run, still applied (task 6e's correction)
    let again = ok(&g, "import.apply", json!({"batch": batch}), "ap-4").await;
    assert_eq!(
        json!([again["state"], again["counts"]]),
        json!(["applied", {"applied": 8, "skipped": 2, "held": 0, "failed": 0}])
    );
    // the rows applied before kept their first events
    assert_eq!(kept_rows(&db, &batch).await[0].1, kept[0].1);
    db.drop().await;
}

/// Apply is refused for a batch with no mapping, mapped but not previewed, or cancelled; for a mapping changed
/// since the preview (exit 6); and as a dry run, which the preview is.
#[tokio::test]
async fn apply_is_refused_where_the_batch_does_not_take_it() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let apply = |batch: &str, extra: Value, key: &str, dry_run: bool| {
        let mut given = json!({"batch": batch});
        for (name, value) in extra.as_object().cloned().unwrap_or_default() {
            given[name] = value;
        }
        let key = key.to_string();
        let g = &g;
        async move {
            g.run("import.apply", &request(given), Some(&key), dry_run)
                .await
        }
    };
    let numbered: Vec<Value> = ten()[..3]
        .iter()
        .enumerate()
        .map(|(index, cells)| json!({"n": index + 1, "cells": cells}))
        .collect();
    let uploaded = ok(
        &g,
        "import.upload",
        json!({"kind": "parties", "file_name": "three.csv", "file_digest": digest('b'), "headers": PARTIES,
               "total_rows": 3, "rows": numbered}),
        "three-up",
    )
    .await;
    let batch = uploaded["batch"].as_str().unwrap().to_string();
    let refused = apply(&batch, json!({}), "a-1", false).await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    assert!(
        refused
            .error_body()
            .unwrap()
            .message
            .contains("map it first"),
        "{refused:?}"
    );
    ok(
        &g,
        "import.map",
        json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}}),
        "three-map",
    )
    .await;
    let refused = apply(&batch, json!({}), "a-2", false).await;
    assert!(
        refused
            .error_body()
            .unwrap()
            .message
            .contains("preview it first"),
        "{refused:?}"
    );
    let unplanned = g
        .import_plan(
            &who("owner"),
            "import.apply",
            &inputs(json!({"batch": batch})),
        )
        .await
        .unwrap_err();
    assert!(
        unplanned.message.contains("preview it first"),
        "{unplanned:?}"
    );
    ok(&g, "import.preview", json!({"batch": batch}), "three-pv").await;
    // a page beyond the batch
    let beyond = apply(&batch, json!({"after": 3}), "a-beyond", false).await;
    assert_eq!(beyond.exit_code(), 4, "{beyond:?}");
    // a dry run of apply: the preview is the dry run
    let dry = apply(&batch, json!({}), "a-3", true).await;
    assert_eq!(dry.exit_code(), 4, "{dry:?}");
    assert!(
        dry.error_body().unwrap().message.contains("preview"),
        "{dry:?}"
    );
    // a mapping changed since
    let stale = apply(
        &batch,
        json!({"mapping_digest": "0".repeat(128)}),
        "a-4",
        false,
    )
    .await;
    assert_eq!(stale.exit_code(), 6, "{stale:?}");
    // applied, or cancelled: refused, saying the state
    for state in ["cancelled"] {
        sqlx::query("update control.import_batch set state = $1 where code = $2")
            .bind(state)
            .bind(&batch)
            .execute(&db.owner)
            .await
            .unwrap();
        let refused = apply(&batch, json!({}), &format!("a-{state}"), false).await;
        assert_eq!(refused.exit_code(), 4, "{refused:?}");
        assert!(
            refused.error_body().unwrap().message.contains(state),
            "{refused:?}"
        );
        // the plan for apply says so too, before any row is run
        let unplanned = g
            .import_plan(
                &who("owner"),
                "import.apply",
                &inputs(json!({"batch": batch})),
            )
            .await
            .unwrap_err();
        assert!(unplanned.message.contains(state), "{unplanned:?}");
    }
    let events: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where command = 'import.apply'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(events, 0);
    db.drop().await;
}

/// A file applied by an owner who is alone: a row that a rule would hold for another person is recorded, with a warning.
#[tokio::test]
async fn a_row_of_an_owner_alone_waits_for_nobody() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let there =
        json!({"code": "C-0003", "kind": "person", "name": "Held Already", "roles": ["customer"]});
    ok(&g, "party.add", there, "there").await;
    let rule = json!({"code": "party.phone-change", "applies_to": "command:party.update", "effect": "approval",
                      "condition": "changed.any(f, f.name == \"phone\")"});
    ok(&g, "rule.set", rule, "rule-phone").await;
    let mapping =
        json!({"proposed": true, "fixed": {"roles": "customer"}, "on_duplicate": "update"});
    let (batch, mapping_digest) = previewed(&g, &four(), mapping, "four").await;
    let first = plan(&g, "owner", &batch).await;
    let reply = apply_row(&g, "owner", &first, &mapping_digest, 3).await;
    assert!(reply.is_ok(), "{reply:?}");
    assert_eq!(
        reply.warnings()[0]["rule"],
        "party.phone-change",
        "{reply:?}"
    );
}

/// A row whose command is held for approval is held, with the request's number; it is not run again. Once the request
/// is approved, the row is done, and its event is the approval's.
#[tokio::test]
async fn a_row_held_for_approval_is_held_then_done_once_approved() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    for (code, key) in [("mgr", "a-mgr"), ("mgr2", "a-mgr2")] {
        ok(
            &g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            key,
        )
        .await;
        ok(
            &g,
            "role.grant",
            json!({"actor": code, "role": "manager", "units": ["ROOT"]}),
            &format!("g-{code}"),
        )
        .await;
    }
    // the business holds rows 3 and 4's codes; a change of phone waits for a manager's approval
    for code in ["C-0003", "C-0004"] {
        ok(
            &g,
            "party.add",
            json!({"code": code, "kind": "person", "name": "Held Already", "roles": ["customer"]}),
            &format!("held-{code}"),
        )
        .await;
    }
    ok(
        &g,
        "rule.set",
        json!({"code": "party.phone-change", "applies_to": "command:party.update", "effect": "approval",
               "condition": "changed.any(f, f.name == \"phone\")", "roles": ["manager"]}),
        "rule-phone",
    )
    .await;
    let (batch, mapping_digest) = previewed(
        &g,
        &four(),
        json!({"proposed": true, "fixed": {"roles": "customer"}, "on_duplicate": "update"}),
        "four",
    )
    .await;
    let first = plan(&g, "mgr", &batch).await;
    let mut requests = Vec::new();
    for row in 1..=4 {
        let reply = apply_row(&g, "mgr", &first, &mapping_digest, row).await;
        if row >= 3 {
            assert_eq!(reply.exit_code(), 3, "row {row}: {reply:?}");
            requests.push(
                reply.error_body().unwrap().facts["request"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            );
        } else {
            assert!(reply.is_ok(), "row {row}: {reply:?}");
        }
    }
    let page = run_as(&g, "mgr", "import.apply", json!({"batch": batch}), "ap-1").await;
    assert!(page.is_ok(), "{page:?}");
    assert_eq!(
        json!([
            page.result_value().unwrap()["state"],
            page.result_value().unwrap()["counts"]
        ]),
        json!(["partly_applied", {"applied": 2, "skipped": 0, "held": 2, "failed": 0}])
    );
    let kept = kept_rows(&db, &batch).await;
    assert_eq!(kept[2], (Some("held".to_string()), None));
    // held: not run again
    let again = plan(&g, "mgr", &batch).await;
    assert_eq!(again.rows[2].1, RowPlan::Held(requests[0].clone()));
    assert_eq!(again.rows[3].1, RowPlan::Held(requests[1].clone()));
    // the first request approved by another manager: that row is done, with the approval's event
    let approved = run_as(
        &g,
        "mgr2",
        "approval.approve",
        json!({"request": requests[0]}),
        "approve-1",
    )
    .await;
    assert!(approved.is_ok(), "{approved:?}");
    let decided: Option<String> = sqlx::query_scalar(
        "select p.decided_event_id::text from control.pending_command p where p.number = $1",
    )
    .bind(&requests[0])
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(decided.is_some());
    let after = plan(&g, "mgr", &batch).await;
    assert_eq!(after.rows[2].1, RowPlan::Done);
    let page = run_as(&g, "mgr", "import.apply", json!({"batch": batch}), "ap-2").await;
    assert_eq!(
        page.result_value().unwrap()["counts"],
        json!({"applied": 3, "skipped": 0, "held": 1, "failed": 0})
    );
    assert_eq!(
        kept_rows(&db, &batch).await[2],
        (Some("applied".to_string()), decided)
    );
    db.drop().await;
}
