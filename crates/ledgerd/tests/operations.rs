//! Operations at start and at rest (milestone M6, task 4: OPS-003, OPS-004, OPS-005, OPS-007). Written before the code,
//! from `docs/design/m6-foundation-exit.md`, section 10.1 and "Task 4 in detail".
//!
//! As these tests use them:
//!   - `ledgerd serve` and `ledgerd job run` compare the database's schema version with the migrations they carry. A
//!     newer or older one stops them (exit 1) with words naming both; `ledgerd migrate` moves an older one forward once
//!     and refuses a newer one in words.
//!   - `status.get` holds the last checkpoint of the chain and the last run of each job.
//!   - A wrong database address stops the service with a clear error.
//!   - The service's log holds no personal value and no credential.

mod support;

use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, migrate_to, migrations};
use serde_json::{Value, json};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn known() -> i64 {
    migrations().last().unwrap().0
}

async fn business(db: &TestDb) {
    business_in(db, "Asia/Singapore").await;
}

async fn business_in(db: &TestDb, zone: &str) {
    sqlx::query("insert into foundation.business (name, time_zone) values ('Bugis Shoes', $1)")
        .bind(zone)
        .execute(&db.owner)
        .await
        .unwrap();
    sqlx::query("insert into foundation.actor (business_id, code, kind) select id, 'owner', 'person' from foundation.business")
        .execute(&db.owner)
        .await
        .unwrap();
}

/// `ledgerd serve` started and given `wait` to stop by itself: its exit code and its error output, or None if it was
/// still serving (then it is stopped).
fn serve_briefly(env: Vec<(String, String)>, wait: Duration) -> (Option<i32>, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .arg("serve")
        .env_clear()
        .envs(env)
        .env("LEDGER_LISTEN", "127.0.0.1:0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while started.elapsed() < wait {
        if let Some(status) = child.try_wait().unwrap() {
            let mut errors = String::new();
            child
                .stderr
                .take()
                .unwrap()
                .read_to_string(&mut errors)
                .unwrap();
            return (status.code(), errors);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    child.kill().ok();
    child.wait().ok();
    (None, String::new())
}

fn ledgerd(env: Vec<(String, String)>, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(args)
        .env_clear()
        .envs(env)
        .output()
        .unwrap()
}

async fn add_newer_version(db: &TestDb) {
    sqlx::query(
        "insert into _sqlx_migrations (version, description, success, checksum, execution_time) \
         values (9999, 'from a newer release', true, '\\x00'::bytea, 0)",
    )
    .execute(&db.owner)
    .await
    .unwrap();
}

#[tokio::test]
async fn ops_003_a_newer_schema_stops_the_service() {
    let db = support::fresh().await;
    business(&db).await;
    add_newer_version(&db).await;
    let (code, words) = serve_briefly(db.env(Role::App), Duration::from_secs(15));
    assert_eq!(code, Some(1), "it stops: {words}");
    assert!(
        words.contains("9999") && words.contains(&known().to_string()),
        "{words}"
    );
    let job = ledgerd(db.env(Role::App), &["job", "run", "expire"]);
    assert_eq!(job.status.code(), Some(1), "{}", text(&job.stderr));
    assert!(text(&job.stderr).contains("9999"), "{}", text(&job.stderr));
}

#[tokio::test]
async fn ops_003_an_older_schema_stops_the_service_until_it_is_migrated() {
    let db = TestDb::empty().await;
    migrate_to(&db.owner, 30).await.unwrap();
    business(&db).await;
    let (code, words) = serve_briefly(db.env(Role::App), Duration::from_secs(15));
    assert_eq!(code, Some(1), "it stops: {words}");
    assert!(
        words.contains("ledgerd migrate") && words.contains("30"),
        "{words}"
    );
    let migrated = ledgerd(db.env(Role::Owner), &["migrate"]);
    assert!(migrated.status.success(), "{}", text(&migrated.stderr));
    let (code, words) = serve_briefly(db.env(Role::App), Duration::from_secs(3));
    assert_eq!(code, None, "now it serves: {words}");
    let again = ledgerd(db.env(Role::Owner), &["migrate"]);
    assert!(
        text(&again.stdout).contains("nothing to apply"),
        "{}",
        text(&again.stdout)
    );
}

#[tokio::test]
async fn ops_003_migrate_refuses_a_newer_schema_in_words() {
    let db = support::fresh().await;
    add_newer_version(&db).await;
    let out = ledgerd(db.env(Role::Owner), &["migrate"]);
    assert_eq!(out.status.code(), Some(1));
    let words = text(&out.stderr);
    assert!(
        words.contains("9999") && words.contains(&known().to_string()) && words.contains("newer"),
        "{words}"
    );
}

#[tokio::test]
async fn ops_005_health_and_status_say_how_the_service_stands() {
    let db = support::fresh().await;
    business(&db).await;
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    let health: Value = {
        use std::io::Write;
        let address = service.url.trim_start_matches("http://");
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        write!(
            stream,
            "GET /v1/health HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap()
    };
    assert_eq!(health["result"]["service"], "up", "{health}");
    assert_eq!(health["result"]["database"], "up");
    for kind in ["verify", "reconcile"] {
        let out = ledgerd(db.env(Role::App), &["job", "run", kind]);
        assert!(out.status.success(), "{}", text(&out.stderr));
    }
    let status = Command::new(program("tql"))
        .arg("status")
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    let status: Value = serde_json::from_slice(&status.stdout).expect("JSON");
    let result = &status["result"];
    assert_eq!(result["last_verification"]["ok"], true, "{result}");
    // a business made by SQL has no event before the checkpoint: the count is 0, and it is a number
    assert!(result["last_verification"]["events"].is_i64(), "{result}");
    assert!(result["last_verification"]["at"].is_string(), "{result}");
    let kinds: Vec<&str> = result["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["kind"].as_str())
        .collect();
    assert!(
        kinds.contains(&"verify") && kinds.contains(&"reconcile"),
        "{result}"
    );
    assert!(
        result["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["kind"] == "verify" || r["kind"] == "reconcile")
            .all(|r| r["status"] == "done"),
        "{result}"
    );
    // every kind the service knows is there, also one that has not run (M8)
    for kind in ledger_gate::jobs::CORE_JOB_KINDS {
        assert!(kinds.contains(&kind), "{kind}: {result}");
    }
}

/// The night's result is there in the morning (M8), however often the jobs of every tick ran since: the last run of each kind,
/// failed or not. Out of the newest hundred of all kinds it was gone after six minutes.
#[tokio::test]
async fn the_status_keeps_the_last_run_of_every_job() {
    let db = support::fresh().await;
    business(&db).await;
    let g = ledger_gate::Gate::open(db.app.clone()).await.unwrap();
    for kind in ["reconcile", "verify", "clear-imports"] {
        g.run_job(kind, "night").await.unwrap();
    }
    // a night that failed, and the ticks of the hours after it, as the service writes them
    let ticks = "insert into control.job_run (business_id, kind, worker, started_at, finished_at, status, outcome) \
                 select b.id, k, 'tick', now() + n * interval '15 seconds', now() + n * interval '15 seconds', 'done', '{\"count\": 0}' \
                   from foundation.business b, generate_series(1, 1000) n, unnest(array['expire', 'follow-up']) k";
    sqlx::query("update control.job_run set status = 'failed', outcome = '{\"error\": \"the disk is full\"}' where kind = 'reconcile'")
        .execute(&db.owner)
        .await
        .unwrap();
    sqlx::query(ticks).execute(&db.owner).await.unwrap();
    let status = g.read("status.get", &serde_json::Map::new()).await;
    let jobs = status.result_value().unwrap()["jobs"].clone();
    let of = |kind: &str| {
        jobs.as_array()
            .unwrap()
            .iter()
            .find(|job| job["kind"] == kind)
            .cloned()
            .unwrap_or_else(|| panic!("{kind} is not there: {jobs}"))
    };
    assert_eq!(of("reconcile")["status"], "failed");
    assert_eq!(of("reconcile")["outcome"]["error"], "the disk is full");
    assert_eq!(of("verify")["status"], "done");
    assert_eq!(of("expire")["status"], "done");
    // it began again and the machine stopped: nobody runs it, and it doesn't hide how the last that ended went
    sqlx::query(
        "insert into control.job_run (business_id, kind, worker, started_at) \
         select id, 'reconcile', 'cut', now() + interval '1 day' from foundation.business",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let cut = job(&g, "reconcile").await;
    assert_eq!(cut["status"], "cut off", "{cut}");
    assert!(cut["started_at"].is_string() && cut["finished_at"].is_null());
    assert_eq!(cut["before"]["status"], "failed", "{cut}");
}

/// What `tql status` says of one kind.
async fn job(g: &ledger_gate::Gate, kind: &str) -> Value {
    let status = g.read("status.get", &serde_json::Map::new()).await;
    status.result_value().unwrap()["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|job| job["kind"] == kind)
        .unwrap_or_else(|| panic!("{kind} is not there: {status:?}"))
        .clone()
}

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

/// A job that runs says so while somebody runs it, however the row of its run was left (M8).
#[tokio::test]
async fn a_job_that_runs_is_told_from_one_that_was_cut_off() {
    let db = support::fresh().await;
    business(&db).await;
    let g = ledger_gate::Gate::open(db.app.clone()).await.unwrap();
    // who asks has connections of their own: the job holds both of the first gate's
    let env = db.env(Role::App);
    let settings = ledger_kernel::Settings::from_lookup(Role::App, |name| {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    })
    .unwrap();
    let asks = ledger_gate::Gate::open(ledger_kernel::connect(&settings, 2).await.unwrap())
        .await
        .unwrap();
    // the balances are held: a reconcile stops in the middle of its work
    let mut held = db.owner.begin().await.unwrap();
    sqlx::query("lock table kernel.balance in access exclusive mode")
        .execute(&mut *held)
        .await
        .unwrap();
    let (ran, reconcile) = tokio::join!(g.run_job("reconcile", "night"), async {
        for _ in 0..100 {
            let waits: i64 = sqlx::query_scalar("select count(distinct l.pid) from pg_locks l join pg_stat_activity a on a.pid = l.pid \
                  where not l.granted and a.datname = current_database()")
                .fetch_one(&db.owner)
                .await
                .unwrap();
            if waits > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let now = job(&asks, "reconcile").await;
        held.commit().await.unwrap();
        now
    });
    ran.unwrap();
    assert_eq!(reconcile["status"], "running", "{reconcile}");
    assert!(reconcile["started_at"].is_string(), "{reconcile}");
    assert_eq!(job(&g, "reconcile").await["status"], "done");
}

/// A job that never ran is there and says so; a night that went by without its run is missed, with the hour it was due and how the
/// run before it ended (M8).
#[tokio::test]
async fn a_night_that_did_not_happen_is_told() {
    let db = support::fresh().await;
    // past four at night there: tonight's run may still come, and only yesterday's night is over
    business_in(&db, &db.zone_at(4).await).await;
    let g = ledger_gate::Gate::open(db.app.clone()).await.unwrap();
    let never = job(&g, "verify").await;
    assert_eq!(never["status"], "never", "{never}");
    assert_eq!(never["nightly_at"], "02:30", "{never}");
    assert_eq!(job(&g, "expire").await["status"], "never");
    ran_before(&db, "verify", "failed", r#"{"error": "x"}"#, 3).await;
    // one of every tick is never missed: it has no hour
    ran_before(&db, "expire", "done", r#"{"count": 0}"#, 3).await;
    let missed = job(&g, "verify").await;
    assert_eq!(missed["status"], "missed", "{missed}");
    assert!(missed["due"].is_string(), "{missed}");
    assert_eq!(missed["before"]["status"], "failed", "{missed}");
    assert_eq!(job(&g, "expire").await["status"], "done");
    // the hour is the one the night itself goes by: the last that is over, in the shop's time
    let as_due: bool = sqlx::query_scalar(
        "select ($1::timestamptz at time zone time_zone)::time = '02:30' \
                and $1::timestamptz between now() - interval '29 hours' and now() - interval '4 hours' from foundation.business",
    )
    .bind(missed["due"].as_str().unwrap())
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert!(as_due, "{missed}");
    // yesterday's came: nothing is missed yet
    ran_before(&db, "verify", "done", "{}", 1).await;
    assert_eq!(job(&g, "verify").await["status"], "done");
    g.run_job("verify", "by hand").await.unwrap();
    assert_eq!(job(&g, "verify").await["status"], "done");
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

/// The runs that did nothing go after 30 days and those that failed after a year, by the night's own job; what did something, every
/// nightly run and the last of each kind stay (M8).
#[tokio::test]
async fn empty_runs_go_after_thirty_days() {
    let db = support::fresh().await;
    business(&db).await;
    let g = ledger_gate::Gate::open(db.app.clone()).await.unwrap();
    for (kind, status, outcome, days) in [
        ("expire", "done", r#"{"count": 0}"#, 31),
        ("expire", "done", r#"{"acted": 0, "read": 9}"#, 31),
        ("expire", "done", r#"{"count": 0}"#, 29),
        ("expire", "done", r#"{"count": 2}"#, 31),
        // no whole number: it did something, and it stops nothing
        ("expire", "done", r#"{"count": "3 files"}"#, 31),
        ("expire", "failed", r#"{"error": "x"}"#, 364),
        ("expire", "failed", r#"{"error": "x"}"#, 366),
        ("reconcile", "done", r#"{"count": 0}"#, 31),
        // a newer one of its kind, so the older stays as a nightly run, not as the last
        ("reconcile", "done", r#"{"count": 0}"#, 29),
        ("follow-up", "done", r#"{"count": 0}"#, 40),
    ] {
        ran_before(&db, kind, status, outcome, days).await;
    }
    let (status, outcome) = cleared(&g).await;
    assert_eq!(
        (status.as_str(), &outcome["runs_cleared"]),
        ("done", &json!(3))
    );
    let is = |kind: &str, status: &str, n: i64| (kind.to_string(), status.to_string(), n);
    assert_eq!(
        old_runs(&db).await,
        [
            is("expire", "done", 3),
            is("expire", "failed", 1),
            is("follow-up", "done", 1),
            is("reconcile", "done", 2)
        ]
    );
}

#[tokio::test]
async fn ops_007_a_wrong_address_stops_with_a_clear_error() {
    let db = support::fresh().await;
    business(&db).await;
    let password = db
        .env(Role::App)
        .into_iter()
        .find(|(n, _)| n.ends_with("_PASSWORD"))
        .unwrap()
        .1;
    for (setting, value) in [
        ("LEDGER_DB_PORT", "1"),
        ("LEDGER_DB_HOST", "no-such-host.invalid"),
    ] {
        let mut env = db.env(Role::App);
        env.retain(|(n, _)| n != setting);
        env.push((setting.to_string(), value.to_string()));
        let started = Instant::now();
        let (code, words) = serve_briefly(env, Duration::from_secs(20));
        assert_eq!(code, Some(1), "{setting}={value}: {words}");
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "{setting}: it took {:?}",
            started.elapsed()
        );
        assert!(words.contains(value), "the address is named: {words}");
        assert!(!words.contains(&password), "no password in the words");
    }
}

#[tokio::test]
async fn ops_004_the_logs_of_both_worlds_hold_no_personal_data_or_credential() {
    let scratch = std::env::temp_dir().join(format!("ledger-ops004-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).unwrap();
    let mut secrets: Vec<String> = Vec::new();
    let mut logs = String::new();
    for (profile, days) in [("shop-tiny", "28"), ("office-tiny", "28")] {
        let db = support::fresh().await;
        let init = ledgerd(
            db.env(Role::Owner),
            &[
                "init",
                "--business",
                "A Business",
                "--time-zone",
                "Asia/Singapore",
            ],
        );
        assert!(init.status.success(), "{}", text(&init.stderr));
        let log = scratch.join(format!("{profile}.log"));
        let mut service = Service::start_logged(&db, &log);
        service.credential = db.credential("owner").await;
        let replay = Command::new(program("ledger-sim"))
            .args(["replay", "--program"])
            .arg(program("tql"))
            .args(["--profile", profile, "--seed", "7", "--days", days])
            .env_clear()
            .env("LEDGER_URL", &service.url)
            .env("LEDGER_CREDENTIAL", &service.credential)
            .output()
            .unwrap();
        assert!(
            text(&replay.stdout).contains("replay: PASSED"),
            "{profile}: {}{}",
            text(&replay.stdout),
            text(&replay.stderr)
        );
        secrets.push(service.credential.clone());
        // every personal value the world wrote, read back from the record itself
        let personal: Vec<Option<String>> = sqlx::query_scalar(
            "select x from kernel.party_version v, lateral (values (v.name), (v.phone), (v.email)) as t(x) \
             union select c.value #>> '{}' from kernel.record_custom_personal p, jsonb_each(p.custom) c",
        )
        .fetch_all(&db.owner)
        .await
        .unwrap();
        secrets.extend(
            personal
                .into_iter()
                .flatten()
                .filter(|value| value.len() >= 4),
        );
        drop(service);
        logs.push_str(&std::fs::read_to_string(&log).unwrap());
    }
    assert!(
        secrets.len() > 5,
        "the worlds wrote personal values to look for: {secrets:?}"
    );
    let found: Vec<&String> = secrets
        .iter()
        .filter(|secret| logs.contains(secret.as_str()))
        .collect();
    assert!(found.is_empty(), "in the log: {found:?}");
    std::fs::remove_dir_all(&scratch).ok();
}
