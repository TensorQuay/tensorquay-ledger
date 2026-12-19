//! Tests of the jobs (milestone M6, task 1: JOB-002, JOB-004's takeover, JOB-006). Written before the code, from
//! `docs/design/m6-foundation-exit.md`, sections 5 and 6 and "Task 1 in detail".
//!
//! As these tests use them:
//!   `Gate::run_job(kind, worker)` takes the kind's session advisory lock on a connection of its own. Busy when another
//!   holds it. Otherwise any run of the kind still `running` is abandoned (its worker died), a run is recorded in
//!   `control.job_run`, the kind's work is done as commands of the actor `job`, and the run ends `done` with
//!   `{"count": n}`. `job_kind` knows `expire` and `follow-up` among the core's kinds (M8, task 2c: the enum became a registry).

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::jobs::{CORE_JOB_KINDS, JobRun, job_kind};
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

async fn gate(db: &TestDb) -> (Gate, String) {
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
    (Gate::open(db.app.clone()).await.unwrap(), id)
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn mgr() -> Principal {
    Principal {
        actor: "mgr".into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

fn cash(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

/// Money accounts; `mgr`, a manager whose journals over SGD 500.00 wait for approval for one second; then a request
/// (mgr's 600.00) and `holds` holds of the owner, all past their time after the sleep. The request's number.
async fn overdue(g: &Gate, db: &TestDb, holds: usize) -> String {
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    ok(
        g,
        "actor.add",
        json!({"code": "mgr", "kind": "person"}),
        "a1",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["ROOT"]}),
        "g1",
    )
    .await;
    ok(g, "rule.set", json!({"code": "journal.limit", "applies_to": "group:journal", "effect": "approval",
        "fact": "amount_minor", "currency": "SGD", "over": "50000", "roles": ["manager"], "expires_after": "1 second"}), "r1").await;
    let held = g
        .run_as(
            &mgr(),
            "journal.post",
            &request(cash(60_000)),
            Some("p1"),
            false,
        )
        .await;
    assert_eq!(
        held.error_body().map(|e| e.code),
        Some(ErrorCode::NeedsApproval),
        "{held:?}"
    );
    let number = held.error_body().unwrap().facts["request"]
        .as_str()
        .unwrap()
        .to_string();
    let soon: String = sqlx::query_scalar(
        "select to_char(now() + interval '1 second', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"+00:00\"')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    for n in 0..holds {
        let mut hold = cash(100 + n as i64);
        hold["pending"] = json!(true);
        hold["expires_at"] = json!(soon);
        ok(g, "journal.post", hold, &format!("h{n}")).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
    number
}

async fn runs(db: &TestDb) -> Vec<(String, String, Value)> {
    sqlx::query("select kind, status, outcome from control.job_run order by started_at")
        .fetch_all(&db.owner)
        .await
        .unwrap()
        .iter()
        .map(|r| (r.get(0), r.get(1), r.get(2)))
        .collect()
}

/// The actor of every event of a command.
async fn actors(db: &TestDb, command: &str) -> Vec<String> {
    sqlx::query_scalar(
        "select a.code from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = $1 order by e.seq",
    )
    .bind(command)
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

#[tokio::test]
async fn job_002_held_commands_and_holds_past_their_time_expire_as_events_of_the_job() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    overdue(&g, &db, 1).await;
    let run = g.run_job("expire", "test-worker").await.unwrap();
    let JobRun::Ran {
        status, outcome, ..
    } = run
    else {
        panic!("not busy: {run:?}")
    };
    assert_eq!(status, "done");
    assert_eq!(outcome["count"], 2, "{outcome}");
    assert_eq!(actors(&db, "hold.void").await, ["job"]);
    assert_eq!(actors(&db, "approval.expire").await, ["job"]);
    let recorded = runs(&db).await;
    assert_eq!(recorded.len(), 1);
    assert_eq!(
        (recorded[0].0.as_str(), recorded[0].1.as_str()),
        ("expire", "done")
    );
    // a second run finds nothing to do, and is recorded too
    let JobRun::Ran { outcome, .. } = g.run_job("expire", "test-worker").await.unwrap() else {
        panic!("busy")
    };
    assert_eq!(outcome["count"], 0);
    assert_eq!(actors(&db, "hold.void").await.len(), 1, "nothing twice");
}

#[tokio::test]
async fn a_second_worker_finds_the_kind_busy_and_writes_nothing() {
    let db = TestDb::fresh().await;
    let (g, business) = gate(&db).await;
    overdue(&g, &db, 1).await;
    let mut holder = db.owner.acquire().await.unwrap();
    let held: bool = sqlx::query_scalar(
        "select pg_try_advisory_lock(hashtextextended('ledger-job:' || $1 || ':expire', 0))",
    )
    .bind(&business)
    .fetch_one(&mut *holder)
    .await
    .unwrap();
    assert!(held);
    let run = g.run_job("expire", "second").await.unwrap();
    assert!(matches!(run, JobRun::Busy), "{run:?}");
    assert!(runs(&db).await.is_empty(), "a busy worker records no run");
    assert!(actors(&db, "hold.void").await.is_empty());
    // another kind is not blocked by this one
    let other = g.run_job("follow-up", "second").await.unwrap();
    assert!(matches!(other, JobRun::Ran { .. }), "{other:?}");
    sqlx::query("select pg_advisory_unlock_all()")
        .execute(&mut *holder)
        .await
        .unwrap();
    drop(holder);
    assert!(matches!(
        g.run_job("expire", "second").await.unwrap(),
        JobRun::Ran { .. }
    ));
}

#[tokio::test]
async fn job_004_a_run_left_running_by_a_dead_worker_is_abandoned_and_its_work_done_once() {
    let db = TestDb::fresh().await;
    let (g, business) = gate(&db).await;
    overdue(&g, &db, 2).await;
    // a worker that died after voiding the first hold: its run left `running`, its hold voided by key expire:h0
    sqlx::query(
        "insert into control.job_run (business_id, kind, worker) values ($1::uuid, 'expire', 'dead-worker')",
    )
    .bind(&business)
    .execute(&db.owner)
    .await
    .unwrap();
    let mut void = request(json!({"hold": "h0"}));
    void.reason = Some("expired".into());
    let first = g
        .run_as(
            &Principal::built_in("job"),
            "hold.void",
            &void,
            Some("expire:h0"),
            false,
        )
        .await;
    assert!(first.is_ok(), "{first:?}");
    let JobRun::Ran {
        status, outcome, ..
    } = g.run_job("expire", "live-worker").await.unwrap()
    else {
        panic!("busy")
    };
    assert_eq!(status, "done");
    assert_eq!(
        outcome["count"], 2,
        "the second hold and the request: {outcome}"
    );
    let recorded = runs(&db).await;
    assert_eq!(
        recorded.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(),
        ["abandoned", "done"]
    );
    assert_eq!(recorded[0].2["abandoned_by"], "live-worker");
    let voids: Vec<(String, i64)> = sqlx::query(
        "select idempotency_key, count(*) from kernel.event where command = 'hold.void' group by 1 order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|r| (r.get(0), r.get(1)))
    .collect();
    assert_eq!(
        voids,
        [("expire:h0".to_string(), 1), ("expire:h1".to_string(), 1)],
        "each hold voided once"
    );
}

#[tokio::test]
async fn job_006_every_write_of_a_job_names_the_job() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    overdue(&g, &db, 2).await;
    g.run_job("expire", "w").await.unwrap();
    g.run_job("follow-up", "w").await.unwrap();
    let not_job: Vec<String> = sqlx::query_scalar(
        "select e.command || ' ' || e.idempotency_key from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where (e.idempotency_key like 'expire:%' or e.idempotency_key like 'follow-up:%' or e.idempotency_key like 'close:%') \
            and a.code <> 'job'",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert!(not_job.is_empty(), "{not_job:?}");
    let by_job: i64 = sqlx::query_scalar(
        "select count(*) from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where a.code = 'job'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(by_job, 3, "two holds and a request");
}

#[test]
fn the_kinds_are_named() {
    assert_eq!(job_kind(&CORE_JOB_KINDS, "expire").unwrap(), "expire");
    assert_eq!(job_kind(&CORE_JOB_KINDS, "follow-up").unwrap(), "follow-up");
    let unknown = job_kind(&CORE_JOB_KINDS, "nightly").unwrap_err();
    assert!(
        unknown.contains("expire") && unknown.contains("follow-up"),
        "{unknown}"
    );
}
