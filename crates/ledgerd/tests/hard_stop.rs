//! A hard stop (milestone M6, task 5: OPS-006). Written before the drill's scripts, from
//! `docs/design/m6-foundation-exit.md`, section 10.3 and "Task 5 in detail".
//!
//! The shop's 14 days run through `tql`. The service is killed (SIGKILL) three times in the middle (when the record reaches 20, 50 and 80 events) and started again on
//! the same database, and the run is started again after each. Its keys make every finished command a replay. At the
//! end the record equals the answer key, the chain verifies, the balances equal their entries, and no key is on two
//! events.

mod support;

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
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

/// A run of the replay. A run that will be cut short says nothing (its output would fill a pipe nobody reads, and it
/// would wait on it); the last run's output is read as it comes.
fn replay(service: &Service, quiet: bool) -> Child {
    let out = || if quiet { Stdio::null() } else { Stdio::piped() };
    Command::new(program("ledger-sim"))
        .args(["replay", "--program"])
        .arg(program("tql"))
        .args(["--profile", "shop-tiny", "--seed", "7", "--days", "14"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .stdout(out())
        .stderr(out())
        .spawn()
        .unwrap()
}

fn ledgerd(db: &TestDb, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(args)
        .env_clear()
        .envs(db.env(Role::App))
        .output()
        .unwrap()
}

async fn started(db: &TestDb) -> Service {
    let mut service = Service::start(db);
    service.credential = db.credential("owner").await;
    service
}

#[tokio::test]
async fn ops_006_killed_three_times_mid_run_the_run_completes_and_nothing_is_half_written() {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", text(&init.stderr));
    let mut service = started(&db).await;
    let mut killed = 0;
    // killed when the record has reached 20, 50 and 80 events: each time in the middle of new work, however fast the
    // replayed part goes
    for at in [20_i64, 50, 80] {
        let mut run = replay(&service, true);
        let begun = Instant::now();
        while run.try_wait().unwrap().is_none() && begun.elapsed() < Duration::from_secs(120) {
            let events: i64 = sqlx::query_scalar("select count(*) from kernel.event")
                .fetch_one(&db.owner)
                .await
                .unwrap();
            if events >= at {
                service.kill_now();
                killed += 1;
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        run.wait().ok();
        service = started(&db).await;
    }
    assert_eq!(killed, 3, "each kill landed in the middle of a run");
    let last = replay(&service, false).wait_with_output().unwrap();
    let report = text(&last.stdout);
    assert!(
        report.contains("replay: PASSED"),
        "{report}{}",
        text(&last.stderr)
    );

    let verified = ledgerd(&db, &["job", "run", "verify"]);
    let verified: Value = serde_json::from_slice(&verified.stdout).unwrap();
    assert_eq!(verified["outcome"]["ok"], true, "{verified}");
    let reconciled = ledgerd(&db, &["job", "run", "reconcile"]);
    let reconciled: Value = serde_json::from_slice(&reconciled.stdout).unwrap();
    assert_eq!(reconciled["outcome"]["count"], 0, "{reconciled}");
    let twice: i64 = sqlx::query_scalar(
        "select count(*) from (select idempotency_key from kernel.event group by 1 having count(*) > 1) x",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(twice, 0, "no key on two events");
}
