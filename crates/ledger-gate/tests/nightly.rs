//! Tests of the nightly jobs (milestone M6, task 2: JOB-001, JOB-003, JOB-005). Written before the code, from
//! `docs/design/m6-foundation-exit.md`, sections 6.2 and 6.3 and "Task 2 in detail".
//!
//! As these tests use them:
//!   `run_job("reconcile")` compares every balance with its entry lines (posted, and the open holds' outgoing
//!   lines). Nothing differs: nothing is written. Otherwise the job's command `reconcile.report` opens one task
//!   (kind `reconcile`) per difference not already open. `run_job("verify")` verifies the whole chain and writes
//!   `audit.checkpoint` by the job; a break opens a task of kind `chain`. Both commands are the job's only (rule
//!   `job.only`). `control.nightly_due(kind, at, now)` says whether a nightly kind is due.
//!   `run_due_jobs(kinds, worker)` is one pass: each of `kinds` that is due now, run once, in the usual order (the
//!   correction of 7 December 2026: the tests of a pass name the zone of their business, so no hour of the day fails).

use ledger_api::CommandRequest;
use ledger_gate::Gate;
use ledger_gate::jobs::{CORE_JOB_KINDS, JobRun};
use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect};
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

async fn gate(db: &TestDb) -> (Gate, String) {
    gate_in(db, "Asia/Singapore").await
}

/// A business in the fixed zone where the hour is `hour` now: 4 is inside both nightly windows, 12 outside both.
async fn gate_at(db: &TestDb, hour: i32) -> (Gate, String) {
    gate_in(db, &db.zone_at(hour).await).await
}

async fn gate_in(db: &TestDb, zone: &str) -> (Gate, String) {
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
    (Gate::open(db.app.clone()).await.unwrap(), id)
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn money(from: &str, to: &str, minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": to, "amount_minor": minor, "currency": "SGD"},
        {"account": from, "amount_minor": -minor, "currency": "SGD"}
    ]})
}

/// CASH, BANK and SALES in SGD; two sales into CASH, a banking, an open hold out of CASH and a voided one.
async fn shop(g: &Gate) {
    for code in ["CASH", "BANK", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": code == "SALES"}), code).await;
    }
    ok(g, "journal.post", money("SALES", "CASH", 12_000), "s1").await;
    ok(g, "journal.post", money("SALES", "CASH", 8_000), "s2").await;
    ok(g, "journal.post", money("CASH", "BANK", 15_000), "b1").await;
    let mut hold = money("CASH", "BANK", 2_000);
    hold["pending"] = json!(true);
    ok(g, "journal.post", hold.clone(), "h1").await;
    // stock: five shoes in, two out
    for (code, kind) in [
        ("LOC-BUGIS", "quantity"),
        ("BND-SUPPLIERS", "boundary"),
        ("BND-CUSTOMERS", "boundary"),
    ] {
        ok(
            g,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(g, "item.add", json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38-BLK"}]}), "i1").await;
    for (from, to, n, key) in [
        ("BND-SUPPLIERS", "LOC-BUGIS", 5, "q1"),
        ("LOC-BUGIS", "BND-CUSTOMERS", 2, "q2"),
    ] {
        ok(
            g,
            "journal.post",
            json!({"kind": "quantity", "lines": [
            {"account": to, "sku": "SHOE-38-BLK", "quantity": n.to_string()},
            {"account": from, "sku": "SHOE-38-BLK", "quantity": (-n).to_string()}]}),
            key,
        )
        .await;
    }
    // a hold already voided: it reserves nothing any more
    ok(g, "journal.post", hold, "h2").await;
    ok(g, "hold.void", json!({"hold": "h2"}), "void-h2").await;
}

async fn ran(g: &Gate, kind: &str) -> (String, Value) {
    match g.run_job(kind, "test").await.unwrap() {
        JobRun::Ran {
            status, outcome, ..
        } => (status, outcome),
        JobRun::Busy => panic!("busy"),
    }
}

async fn count(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

async fn tasks(db: &TestDb, kind: &str) -> Vec<(Value, String)> {
    sqlx::query(
        "select subject, sentence from control.task where kind = $1 order by created_event_id",
    )
    .bind(kind)
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|r| (r.get(0), r.get(1)))
    .collect()
}

/// What the database's administrator can do anyway: every trigger off for the session, then any change.
async fn tamper(db: &TestDb, sql: &'static str) {
    let values = db.env(Role::Admin);
    let settings = Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    let admin = connect(&settings, 1).await.unwrap();
    let mut tx = admin.begin().await.unwrap();
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(sql).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    admin.close().await;
}

const CASH_SGD: &str = "account_id = (select id from kernel.account where code = 'CASH') and currency = 'SGD' and party_id is null";

#[tokio::test]
async fn job_005_clean_data_reconciles_with_nothing_written() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    shop(&g).await;
    let events = count(&db, "select count(*) from kernel.event").await;
    let (status, outcome) = ran(&g, "reconcile").await;
    assert_eq!(status, "done");
    assert_eq!(outcome["count"], 0, "{outcome}");
    assert_eq!(
        count(&db, "select count(*) from kernel.event").await,
        events,
        "nothing written"
    );
    assert!(tasks(&db, "reconcile").await.is_empty());
}

#[tokio::test]
async fn job_001_a_tampered_balance_is_found_and_raised_as_a_task() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    shop(&g).await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "update kernel.balance set amount_posted_minor = amount_posted_minor + 500 where {CASH_SGD}"
    )))
    .execute(&db.owner)
    .await
    .unwrap();
    let (status, outcome) = ran(&g, "reconcile").await;
    assert_eq!(status, "done");
    assert_eq!(outcome["count"], 1, "{outcome}");
    assert_eq!(outcome["opened"], 1, "{outcome}");
    let reports: Vec<String> = sqlx::query_scalar(
        "select a.code from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = 'reconcile.report'",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(reports, ["job"]);
    let found = tasks(&db, "reconcile").await;
    assert_eq!(found.len(), 1);
    let (subject, sentence) = &found[0];
    assert_eq!(subject["account"], "CASH", "{subject}");
    assert_eq!(subject["currency"], "SGD");
    assert_eq!(subject["figure"], "posted");
    assert_eq!(subject["balance"], "5500", "{subject}");
    assert_eq!(subject["lines"], "5000", "{subject}");
    for words in ["CASH", "SGD", "55.00", "50.00"] {
        assert!(sentence.contains(words), "{words} in {sentence}");
    }
    // the next night: still different, but already open
    let (_, again) = ran(&g, "reconcile").await;
    assert_eq!(again["count"], 1);
    assert_eq!(again["opened"], 0, "{again}");
    assert_eq!(tasks(&db, "reconcile").await.len(), 1, "no second task");
}

#[tokio::test]
async fn a_tampered_hold_and_a_missing_balance_are_found_too() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    shop(&g).await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "update kernel.balance set amount_pending_out_minor = 0 where {CASH_SGD}"
    )))
    .execute(&db.owner)
    .await
    .unwrap();
    sqlx::query(
        "delete from kernel.balance where account_id = (select id from kernel.account where code = 'SALES')",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let (_, outcome) = ran(&g, "reconcile").await;
    assert_eq!(outcome["count"], 2, "{outcome}");
    let mut found: Vec<(String, String)> = tasks(&db, "reconcile")
        .await
        .into_iter()
        .map(|(s, _)| {
            (
                s["account"].as_str().unwrap().to_string(),
                s["figure"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            ("CASH".to_string(), "pending_out".to_string()),
            ("SALES".to_string(), "posted".to_string())
        ]
    );
}

#[tokio::test]
async fn job_003_the_nightly_verification_records_the_latest_hash() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    shop(&g).await;
    let verified = g
        .read("audit.verify", &Map::new())
        .await
        .result_value()
        .unwrap()
        .clone();
    let (status, outcome) = ran(&g, "verify").await;
    assert_eq!(status, "done");
    assert_eq!(outcome["ok"], true, "{outcome}");
    let row = sqlx::query(
        "select a.code, e.inputs from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = 'audit.checkpoint'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(row.get::<String, _>(0), "job");
    let checkpoint: Value = row.get(1);
    assert_eq!(checkpoint["ok"], true);
    assert_eq!(
        checkpoint["events"], verified["events"],
        "{checkpoint} vs {verified}"
    );
    assert_eq!(checkpoint["latest_hash"], verified["latest_hash"]);
    assert!(tasks(&db, "chain").await.is_empty());
}

#[tokio::test]
async fn a_broken_chain_is_recorded_and_raised_as_a_task() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    shop(&g).await;
    tamper(
        &db,
        "update kernel.event set inputs = '{\"code\": \"ELSEWHERE\"}' where seq = 2",
    )
    .await;
    let (_, outcome) = ran(&g, "verify").await;
    assert_eq!(outcome["ok"], false, "{outcome}");
    assert_eq!(outcome["at"], 2);
    let chain = tasks(&db, "chain").await;
    assert_eq!(chain.len(), 1, "{chain:?}");
    assert!(chain[0].1.contains("event 2"), "{}", chain[0].1);
}

#[tokio::test]
async fn only_the_job_writes_a_report_or_a_checkpoint() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    shop(&g).await;
    for (command, inputs) in [
        (
            "audit.checkpoint",
            json!({"ok": true, "events": 1, "latest_hash": "00"}),
        ),
        ("reconcile.report", json!({"differences": []})),
    ] {
        let reply = g.run(command, &request(inputs), Some(command), false).await;
        assert_eq!(reply.exit_code(), 5, "{command}: {reply:?}");
        assert_eq!(
            reply
                .error_body()
                .unwrap()
                .rule
                .as_ref()
                .map(|r| r.id.as_str()),
            Some("job.only"),
            "{reply:?}"
        );
    }
}

#[tokio::test]
async fn a_nightly_kind_is_due_once_a_night_within_four_hours_of_its_hour() {
    let db = TestDb::fresh().await;
    let (g, business) = gate(&db).await;
    shop(&g).await;
    assert!(
        !due(&db, &business, "2027-03-10 01:59:00+08").await,
        "before its hour"
    );
    assert!(
        due(&db, &business, "2027-03-10 02:00:00+08").await,
        "at its hour, never run"
    );
    assert!(
        due(&db, &business, "2027-03-10 05:59:00+08").await,
        "a late start at night catches up"
    );
    assert!(
        !due(&db, &business, "2027-03-10 06:00:00+08").await,
        "not in the day: last night's work waits for tonight"
    );
    sqlx::query(
        "insert into control.job_run (business_id, kind, worker, started_at, finished_at, status) \
         values ($1::uuid, 'reconcile', 'w', '2027-03-10 02:00:05+08', '2027-03-10 02:00:06+08', 'done')",
    )
    .bind(&business)
    .execute(&db.owner)
    .await
    .unwrap();
    assert!(
        !due(&db, &business, "2027-03-10 03:00:00+08").await,
        "done tonight, still in its window: not again"
    );
    assert!(
        !due(&db, &business, "2027-03-10 09:00:00+08").await,
        "done tonight"
    );
    assert!(
        !due(&db, &business, "2027-03-11 01:00:00+08").await,
        "not yet tomorrow"
    );
    assert!(
        due(&db, &business, "2027-03-11 02:00:00+08").await,
        "tomorrow at its hour"
    );
}

async fn due(db: &TestDb, business: &str, now: &str) -> bool {
    let mut tx = db.owner.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let d: bool =
        sqlx::query_scalar("select control.nightly_due('reconcile', '02:00', $1::timestamptz)")
            .bind(now)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    tx.rollback().await.unwrap();
    d
}

#[tokio::test]
async fn a_tampered_quantity_is_found() {
    let db = TestDb::fresh().await;
    let (g, _) = gate(&db).await;
    shop(&g).await;
    sqlx::query(
        "update kernel.balance set quantity_posted = 4 where account_id = (select id from kernel.account where code = 'LOC-BUGIS')",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let (_, outcome) = ran(&g, "reconcile").await;
    assert_eq!(outcome["count"], 1, "{outcome}");
    let (subject, sentence) = &tasks(&db, "reconcile").await[0];
    assert_eq!(subject["account"], "LOC-BUGIS");
    assert_eq!(subject["sku"], "SHOE-38-BLK");
    assert!(
        sentence.contains("SHOE-38-BLK") && sentence.contains(" 4,") && sentence.contains(" 3."),
        "{sentence}"
    );
}

/// The kinds a pass ran, in its order; each must have ended `done`.
fn kinds_done(pass: &[(&'static str, Result<JobRun, ledger_api::ErrorBody>)]) -> Vec<&'static str> {
    pass.iter()
        .map(|(kind, run)| {
            assert!(
                matches!(run, Ok(JobRun::Ran { status, .. }) if status == "done"),
                "{kind}: {run:?}"
            );
            *kind
        })
        .collect()
}

const CHECKPOINTS: &str = "select count(*) from kernel.event where command = 'audit.checkpoint'";
const NIGHTLY_RUNS: &str =
    "select count(*) from control.job_run where kind in ('reconcile', 'verify')";

#[tokio::test]
async fn one_pass_runs_each_kind_that_is_due_once() {
    // at noon: the kinds of every tick only, and nothing is written to the record
    let day = TestDb::fresh().await;
    let (g, _) = gate_at(&day, 12).await;
    let pass = g.run_due_jobs(&CORE_JOB_KINDS, "test").await;
    assert_eq!(kinds_done(&pass), ["expire", "follow-up"]);
    assert_eq!(count(&day, NIGHTLY_RUNS).await, 0, "no nightly kind by day");
    assert_eq!(count(&day, "select count(*) from kernel.event").await, 0);

    // at four in the night: all four, in order; the verification writes its checkpoint
    let night = TestDb::fresh().await;
    let (g, _) = gate_at(&night, 4).await;
    let pass = g.run_due_jobs(&CORE_JOB_KINDS, "test").await;
    assert_eq!(
        kinds_done(&pass),
        [
            "expire",
            "follow-up",
            "reconcile",
            "clear-imports",
            "verify"
        ]
    );
    assert_eq!(count(&night, CHECKPOINTS).await, 1);

    // the same night again: the nightly kinds are done, the kinds of every tick run
    let again = g.run_due_jobs(&CORE_JOB_KINDS, "test").await;
    assert_eq!(kinds_done(&again), ["expire", "follow-up"]);
    assert_eq!(count(&night, NIGHTLY_RUNS).await, 2, "one run each");
    assert_eq!(count(&night, CHECKPOINTS).await, 1);
}

#[tokio::test]
async fn a_pass_runs_only_the_kinds_it_is_given() {
    let db = TestDb::fresh().await;
    let (g, _) = gate_at(&db, 4).await;
    // written out of order and twice: the usual order, each once
    let pass = g
        .run_due_jobs(&["verify", "expire", "verify"], "test")
        .await;
    assert_eq!(kinds_done(&pass), ["expire", "verify"]);
    assert_eq!(
        count(&db, "select count(*) from control.job_run").await,
        2,
        "no run of a kind it was not given"
    );
    assert_eq!(count(&db, CHECKPOINTS).await, 1);
    // none given: nothing is run
    assert!(g.run_due_jobs(&[], "test").await.is_empty());
}

#[tokio::test]
async fn a_kind_whose_hour_cannot_be_read_is_not_run_and_says_so() {
    let db = TestDb::fresh().await;
    let (g, _) = gate_at(&db, 4).await;
    // the service's role loses the function that says whether a nightly kind is due
    sqlx::query(
        "revoke execute on function control.nightly_due(text, time, timestamptz) from ledger_app",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let pass = g.run_due_jobs(&CORE_JOB_KINDS, "test").await;
    let said: Vec<(&str, Option<String>)> = pass
        .iter()
        .map(|(kind, run)| {
            (
                *kind,
                run.as_ref().err().map(|problem| problem.message.clone()),
            )
        })
        .collect();
    assert_eq!(
        said.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(),
        [
            "expire",
            "follow-up",
            "reconcile",
            "clear-imports",
            "verify"
        ],
        "each kind has its line: {said:?}"
    );
    assert!(
        said[0].1.is_none() && said[1].1.is_none(),
        "the kinds of every tick still run: {said:?}"
    );
    for (kind, problem) in &said[2..] {
        assert!(
            problem
                .as_deref()
                .is_some_and(|words| words.starts_with("whether it is due is not known")),
            "{kind}: {problem:?}"
        );
    }
    assert_eq!(
        count(&db, NIGHTLY_RUNS).await,
        0,
        "a kind that may not be due is not run"
    );
    assert_eq!(count(&db, CHECKPOINTS).await, 0);
}
