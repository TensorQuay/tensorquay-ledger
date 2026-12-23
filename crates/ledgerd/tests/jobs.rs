//! The jobs through `ledgerd` (milestone M6, task 1: JOB-004 with a real process killed, and the subcommand
//! `ledgerd job run`). Written before the code, from `docs/design/m6-foundation-exit.md`, "Task 1 in detail".
//!
//! As these tests use it:
//!   `ledgerd job run <kind>` signs in as the service does, runs the kind once and prints the run as JSON
//!   (`{"kind", "status", "outcome"}`, or `{"status": "busy"}`), exit 0; an unknown kind exits 2 naming the kinds.
//!   Built with the feature `fault-points`, `LEDGER_FAULT_POINT=job.after-one` aborts the process after the first item.
//!
//! The jobs a service runs itself (the correction of 7 December 2026, the same design):
//!   `LEDGER_JOBS` names the kinds `ledgerd serve` runs, with a comma between them; unset, all four. An empty value or
//!   a word that is no kind stops the start, exit 78. When it is set the service says so on its error output.
//!   A test service runs `expire` and `follow-up` only. These tests put their business in the zone where it is four in
//!   the night now, so the nightly kinds are due whatever the hour the tests are run at.

mod support;

use ledger_api::CommandRequest;
use ledger_gate::Gate;
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use sqlx::Row;
use std::process::{Command, Output};

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

/// A business with `holds` holds of SGD, each past its time once this returns.
async fn overdue_holds(db: &TestDb, holds: usize) {
    overdue_holds_in(db, holds, "Asia/Singapore").await
}

/// The same, in a time zone the test names: with `TestDb::zone_at(4)` it is night there now, whatever the hour here.
async fn overdue_holds_in(db: &TestDb, holds: usize, zone: &str) {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', $1) returning id::text",
    )
    .bind(zone)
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
    for code in ["CASH", "SALES"] {
        let reply = g
            .run("account.add", &request(json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true})), Some(code), false)
            .await;
        assert!(reply.is_ok(), "{reply:?}");
    }
    let soon: String = sqlx::query_scalar(
        "select to_char(now() + interval '1 second', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"+00:00\"')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    for n in 0..holds {
        let hold = json!({"kind": "money", "pending": true, "expires_at": soon, "lines": [
            {"account": "CASH", "amount_minor": 100 + n as i64, "currency": "SGD"},
            {"account": "SALES", "amount_minor": -(100 + n as i64), "currency": "SGD"}]});
        let reply = g
            .run(
                "journal.post",
                &request(hold),
                Some(&format!("h{n}")),
                false,
            )
            .await;
        assert!(reply.is_ok(), "{reply:?}");
    }
    tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
}

fn job_run(db: &TestDb, kind: &str, fault: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ledgerd"));
    command
        .args(["job", "run", kind])
        .env_clear()
        .envs(db.env(Role::App));
    if let Some(point) = fault {
        command.env("LEDGER_FAULT_POINT", point);
    }
    command.output().expect("ledgerd runs")
}

async fn voids(db: &TestDb) -> Vec<(String, i64)> {
    sqlx::query(
        "select idempotency_key, count(*) from kernel.event where command = 'hold.void' group by 1 order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|r| (r.get(0), r.get(1)))
    .collect()
}

#[tokio::test]
async fn ledgerd_job_run_runs_a_kind_once_and_prints_the_run() {
    let db = support::fresh().await;
    overdue_holds(&db, 2).await;
    let out = job_run(&db, "expire", None);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(run["kind"], "expire");
    assert_eq!(run["status"], "done");
    assert_eq!(run["outcome"]["count"], 2, "{run}");
    assert_eq!(voids(&db).await.len(), 2);
}

#[tokio::test]
async fn an_unknown_kind_is_named() {
    let db = support::fresh().await;
    overdue_holds(&db, 0).await;
    let out = job_run(&db, "nightly", None);
    assert_eq!(out.status.code(), Some(2));
    let words = String::from_utf8_lossy(&out.stderr);
    assert!(
        words.contains("expire") && words.contains("follow-up"),
        "{words}"
    );
}

#[cfg(feature = "fault-points")]
#[tokio::test]
async fn job_004_a_killed_worker_s_job_is_run_by_another_once() {
    let db = support::fresh().await;
    overdue_holds(&db, 2).await;
    let killed = job_run(&db, "expire", Some("job.after-one"));
    assert!(!killed.status.success(), "the worker is killed mid-run");
    assert_eq!(
        voids(&db).await,
        [("expire:h0".to_string(), 1)],
        "it voided one first"
    );
    let left: Vec<String> = sqlx::query_scalar("select status from control.job_run")
        .fetch_all(&db.owner)
        .await
        .unwrap();
    assert_eq!(left, ["running"], "its run is left running");
    let out = job_run(&db, "expire", None);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        run["outcome"]["count"], 1,
        "only the second hold is left: {run}"
    );
    assert_eq!(
        voids(&db).await,
        [("expire:h0".to_string(), 1), ("expire:h1".to_string(), 1)],
        "each hold once"
    );
    let statuses: Vec<String> =
        sqlx::query_scalar("select status from control.job_run order by started_at")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    assert_eq!(statuses, ["abandoned", "done"]);
}

// ---- the jobs a service runs itself (the correction of 7 December 2026)

/// The kinds of the runs recorded, in the order they began.
async fn kinds_run(db: &TestDb) -> Vec<String> {
    sqlx::query_scalar("select kind from control.job_run order by started_at, id")
        .fetch_all(&db.owner)
        .await
        .unwrap()
}

/// Wait until a kind has a run that ended `done`. A test waits for the last kind it expects: since task 4 of M8 the
/// modules' kinds run after the verification, so the verification's end is not the end of a pass.
async fn the_run_is_done(db: &TestDb, kind: &str) {
    for _ in 0..300 {
        let done: i64 = sqlx::query_scalar(
            "select count(*) from control.job_run where kind = $1 and status = 'done'",
        )
        .bind(kind)
        .fetch_one(&db.owner)
        .await
        .unwrap();
        if done > 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!(
        "no run of {kind} was recorded within 30 s; the runs: {:?}",
        kinds_run(db).await
    );
}

/// A file of this test's own for a service's error output.
fn log_file(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("ledgerd-jobs-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder.join(format!("{name}.err"))
}

async fn checkpoints(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event where command = 'audit.checkpoint'")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_wrong_value_of_the_jobs_setting_is_refused_at_start() {
    let db = support::fresh().await;
    overdue_holds(&db, 0).await;
    for value in ["", "nightly", "expire,nightly", "expire,,verify"] {
        let out = support::service_command(&db)
            .env("LEDGER_JOBS", value)
            .output()
            .expect("ledgerd runs");
        let words = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(78), "{value:?}: {words}");
        assert!(
            words.contains("LEDGER_JOBS")
                && [
                    "expire",
                    "follow-up",
                    "reconcile",
                    "clear-imports",
                    "verify"
                ]
                .iter()
                .all(|kind| words.contains(kind)),
            "{value:?}: the setting and the kinds are named: {words}"
        );
        assert!(out.stdout.is_empty(), "{value:?}: it did not listen");
    }
}

#[tokio::test]
async fn the_service_runs_the_jobs_it_is_told_and_no_other() {
    let db = support::fresh().await;
    overdue_holds_in(&db, 1, &db.zone_at(4).await).await;
    let log = log_file("told");
    let mut command = support::service_command(&db);
    // written twice, with a space: it is still the verification alone
    command.env("LEDGER_JOBS", "verify, verify");
    let _service = support::Service::start_from(
        command,
        std::process::Stdio::from(std::fs::File::create(&log).unwrap()),
    );
    the_run_is_done(&db, "verify").await;
    assert_eq!(kinds_run(&db).await, ["verify"], "no run of another kind");
    assert_eq!(checkpoints(&db).await, 1, "the verification is recorded");
    assert!(
        voids(&db).await.is_empty(),
        "the hold past its time is left: `expire` is not this service's"
    );
    let said = std::fs::read_to_string(&log).unwrap();
    assert!(
        said.lines()
            .any(|line| line.contains("(LEDGER_JOBS): verify. ")),
        "at start it says which jobs it runs: {said}"
    );
}

#[tokio::test]
async fn without_the_setting_the_service_runs_every_kind_that_is_due() {
    let db = support::fresh().await;
    overdue_holds_in(&db, 1, &db.zone_at(4).await).await;
    let log = log_file("every");
    let mut command = support::service_command(&db);
    command.env_remove("LEDGER_JOBS");
    let _service = support::Service::start_from(
        command,
        std::process::Stdio::from(std::fs::File::create(&log).unwrap()),
    );
    // the core's kinds, then the modules' (M8, task 4: stock's feed consumer and its nightly check)
    #[allow(unused_mut)]
    let mut every = vec![
        "expire",
        "follow-up",
        "reconcile",
        "clear-imports",
        "verify",
    ];
    #[cfg(feature = "mod-stock")]
    every.extend(["stock.low", "stock.no-cost", "stock.reorder-night"]);
    // the pass is over when its last kind is done (the modules' run after the verification)
    the_run_is_done(&db, every.last().unwrap()).await;
    assert_eq!(
        kinds_run(&db).await,
        every,
        "one pass: every kind, in order"
    );
    assert_eq!(
        voids(&db).await.len(),
        1,
        "the hold past its time is voided"
    );
    assert_eq!(checkpoints(&db).await, 1);
    let said = std::fs::read_to_string(&log).unwrap();
    assert!(
        !said.contains("LEDGER_JOBS"),
        "nothing to say when it runs them all: {said}"
    );
}

#[tokio::test]
async fn a_test_service_runs_the_jobs_of_every_tick_only() {
    let db = support::fresh().await;
    let command = support::service_command(&db);
    let set = |name: &str| {
        command
            .get_envs()
            .find(|(key, _)| key.to_str() == Some(name))
            .and_then(|(_, value)| value.and_then(|v| v.to_str()).map(str::to_string))
    };
    assert_eq!(set("LEDGER_JOBS").as_deref(), Some("expire,follow-up"));
    assert_eq!(set("LEDGER_LISTEN").as_deref(), Some("127.0.0.1:0"));
    assert_eq!(set("LEDGER_STOP_WITH_STDIN").as_deref(), Some("1"));
}
