//! Tests of what guards an import at the gate (milestone M7, task 6e: case IMP-013 as far as the gate). Written before
//! the code, from `docs/design/m7-shared-services.md`, "Task 6e in detail".
//!
//! As these tests use them:
//!   import.cancel {batch}   a batch uploading, uploaded, mapped or previewed becomes cancelled; answers
//!                   {batch, kind, state, was}

use ledger_api::{CommandRequest, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

fn refused_saying(reply: &Reply, words: &str) {
    assert_eq!(reply.exit_code(), 4, "{reply:?}");
    assert!(
        reply.error_body().unwrap().message.contains(words),
        "{reply:?}"
    );
}

/// A batch of three parties, uploaded in one part.
async fn uploaded(g: &Gate, key: &str) -> String {
    let rows: Vec<Value> = (1..=3)
        .map(|n| json!({"n": n, "cells": [format!("C-{n:04}"), format!("Party {n}"), "person"]}))
        .collect();
    let done = ok(
        g,
        "import.upload",
        json!({"kind": "parties", "file_name": format!("{key}.csv"), "file_digest": "c".repeat(128),
               "headers": ["code", "name", "kind"], "total_rows": 3, "rows": rows}),
        key,
    )
    .await;
    done["batch"].as_str().unwrap().to_string()
}

/// IMP-013 at the gate: a batch uploaded, mapped or previewed is cancelled; one applied, partly applied or cancelled is
/// refused, saying so; every step after refuses a cancelled batch; its event keeps no cell.
#[tokio::test]
async fn imp_013_a_batch_is_cancelled_before_it_is_applied() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    // uploaded
    let first = uploaded(&g, "up-1").await;
    let cancelled = ok(&g, "import.cancel", json!({"batch": first}), "cancel-1").await;
    assert_eq!(
        json!([
            cancelled["batch"],
            cancelled["kind"],
            cancelled["state"],
            cancelled["was"]
        ]),
        json!([first, "parties", "cancelled", "uploaded"])
    );
    // sent again with its key: a replay; with another: the batch is cancelled already
    let again = run(&g, "import.cancel", json!({"batch": first}), "cancel-1").await;
    assert!(again.is_replayed(), "{again:?}");
    refused_saying(
        &run(&g, "import.cancel", json!({"batch": first}), "cancel-1b").await,
        "it is cancelled already",
    );
    // every step after refuses it
    refused_saying(
        &run(
            &g,
            "import.map",
            json!({"batch": first, "proposed": true, "fixed": {"roles": "customer"}}),
            "map-1",
        )
        .await,
        "cancelled",
    );
    refused_saying(
        &run(&g, "import.preview", json!({"batch": first}), "pv-1").await,
        "cancelled",
    );
    refused_saying(
        &run(&g, "import.apply", json!({"batch": first}), "ap-1").await,
        "cancelled",
    );
    // its event: the batch, no cell
    let (inputs, result): (Value, Value) = {
        let row = sqlx::query(
            "select e.inputs, e.result from kernel.event e where e.command = 'import.cancel'",
        )
        .fetch_one(&db.owner)
        .await
        .unwrap();
        (row.get(0), row.get(1))
    };
    assert_eq!(inputs, json!({"batch": first}));
    assert!(
        !inputs.to_string().contains("Party") && !result.to_string().contains("Party"),
        "{inputs} {result}"
    );

    // mapped, and previewed: cancelled too
    for (step, key) in [("mapped", "up-2"), ("previewed", "up-3")] {
        let batch = uploaded(&g, key).await;
        ok(
            &g,
            "import.map",
            json!({"batch": batch, "proposed": true, "fixed": {"roles": "customer"}}),
            &format!("{key}-map"),
        )
        .await;
        if step == "previewed" {
            ok(
                &g,
                "import.preview",
                json!({"batch": batch}),
                &format!("{key}-pv"),
            )
            .await;
        }
        let done = ok(
            &g,
            "import.cancel",
            json!({"batch": batch}),
            &format!("{key}-cancel"),
        )
        .await;
        assert_eq!(
            json!([done["state"], done["was"]]),
            json!(["cancelled", step])
        );
    }

    // applied, or partly applied: its rows are events now
    for state in ["applied", "partly_applied"] {
        let batch = uploaded(&g, &format!("up-{state}")).await;
        sqlx::query("update control.import_batch set state = $1 where code = $2")
            .bind(state)
            .bind(&batch)
            .execute(&db.owner)
            .await
            .unwrap();
        refused_saying(
            &run(
                &g,
                "import.cancel",
                json!({"batch": batch}),
                &format!("cancel-{state}"),
            )
            .await,
            &format!("is {}: its rows are events now", state.replace('_', " ")),
        );
    }
    // a batch that is not there
    refused_saying(
        &run(
            &g,
            "import.cancel",
            json!({"batch": "IMP-999999"}),
            "cancel-none",
        )
        .await,
        "IMP-999999",
    );
    // who may not bring master data in may not cancel
    ok(
        &g,
        "actor.add",
        json!({"code": "staff", "kind": "person"}),
        "a-staff",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "staff", "units": ["ROOT"]}),
        "g-staff",
    )
    .await;
    let other = uploaded(&g, "up-staff").await;
    let staff = Principal {
        actor: "staff".into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    let refused = g
        .run_as(
            &staff,
            "import.cancel",
            &request(json!({"batch": other})),
            Some("cancel-staff"),
            false,
        )
        .await;
    assert_eq!(refused.exit_code(), 5, "{refused:?}");
    db.drop().await;
}
