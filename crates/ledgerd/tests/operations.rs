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
use serde_json::Value;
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
    sqlx::query("insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore')")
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
            .all(|r| r["status"] == "done"),
        "{result}"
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
