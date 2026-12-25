//! The old runs of the jobs, more of them than one statement deletes in its time (milestone M8, OPS-013).

mod support;

use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::time::Duration;

/// A run put into the past, as the service of that day wrote it.
async fn ran_before(db: &TestDb, kind: &str, status: &str, outcome: &str, days: i32) {
    sqlx::query(
        "insert into control.job_run (business_id, kind, worker, started_at, finished_at, status, outcome) \
         select id, $1, 'old', now() - $4 * interval '1 day', now() - $4 * interval '1 day', $2, $3::jsonb \
           from foundation.business",
    )
    .bind(kind)
    .bind(status)
    .bind(outcome)
    .bind(days)
    .execute(&db.owner)
    .await
    .unwrap();
}

/// What is left of the old runs, by kind and status.
async fn old_runs(db: &TestDb) -> Vec<(String, String, i64)> {
    sqlx::query_as(
        "select kind, status, count(*) from control.job_run where worker = 'old' group by kind, status order by kind, status",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// How the night's clean-up ended, and what it said.
async fn cleared(g: &ledger_gate::Gate) -> (String, Value) {
    match g.run_job("clear-imports", "night").await.unwrap() {
        ledger_gate::jobs::JobRun::Ran {
            status, outcome, ..
        } => (status, outcome),
        busy => panic!("{busy:?}"),
    }
}

/// A shop that was upgraded late has more old runs than one statement deletes in its time: they go part by part, what a night has
/// no time for goes the next, and a clean-up that fails takes nothing from the files' answer (M8).
#[tokio::test]
async fn old_runs_go_part_by_part() {
    let db = support::fresh().await;
    sqlx::query("insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore')")
        .execute(&db.owner)
        .await
        .unwrap();
    let g = |time| {
        let app = db.app.clone();
        async move {
            ledger_gate::Gate::open(app)
                .await
                .unwrap()
                .with_clear_part(100, Duration::from_secs(time))
        }
    };
    let (night, short) = (g(60).await, g(0).await);
    ran_before(&db, "expire", "done", r#"{"count": 0}"#, 1).await;
    sqlx::query(
        "insert into control.job_run (business_id, kind, worker, started_at, finished_at, status, outcome) \
         select b.id, 'expire', 'old', now() - interval '31 days' - n * interval '15 seconds', now(), 'done', '{\"count\": 0}' \
           from foundation.business b, generate_series(1, 350) n",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let (status, outcome) = cleared(&short).await;
    assert_eq!(
        (status.as_str(), &outcome["runs_cleared"]),
        ("done", &json!(100))
    );
    assert!(outcome["runs_left"].is_string(), "{outcome}");
    let grant = |what: &str| {
        format!(
            "{what} execute on function control.clear_job_runs(integer, integer, text[], integer)"
        )
    };
    sqlx::query(sqlx::AssertSqlSafe(grant("revoke") + " from ledger_app"))
        .execute(&db.owner)
        .await
        .unwrap();
    let (status, outcome) = cleared(&night).await;
    assert_eq!((status.as_str(), &outcome["count"]), ("done", &json!(0)));
    assert!(outcome["runs_error"].is_string(), "{outcome}");
    sqlx::query(sqlx::AssertSqlSafe(grant("grant") + " to ledger_app"))
        .execute(&db.owner)
        .await
        .unwrap();
    let (_, outcome) = cleared(&night).await;
    assert_eq!(outcome["runs_cleared"], 250, "{outcome}");
    assert!(outcome["runs_left"].is_null() && outcome["runs_error"].is_null());
    assert_eq!(old_runs(&db).await.len(), 1);
}
