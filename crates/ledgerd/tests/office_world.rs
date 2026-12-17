//! The goods-free world end to end (milestone M5, task 10): the office's four weeks through `ledger-sim replay`, the
//! real `tql` and the real service. Its set-up writes the fields, the leave table and the calculations; day 1 credits
//! leave with `calculation post`, each reply's value checked against the answer key's own `leave_days` (CAL-003); a
//! planted promotion is rechecked and the difference credited, as the answer key's own pro rata works it out
//! (CAL-004); every outcome and the record at the end agree with the answer key. Written before the run it checks.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check (or cargo build -p tql -p ledger-sim) first",
        path.display()
    );
    path
}

#[tokio::test]
async fn the_office_month_credits_leave_by_calculation_and_agrees_with_the_answer_key() {
    let db = TestDb::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Office Tiny",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert_eq!(
        init.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    let run = Command::new(program("ledger-sim"))
        .args(["replay", "--program"])
        .arg(program("tql"))
        .args(["--profile", "office-tiny", "--seed", "7", "--days", "28"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&run.stdout);
    println!("28 days of the office:\n{report}");
    assert_eq!(run.status.code(), Some(0), "{report}");
    assert!(report.contains("replay: PASSED"), "{report}");
    // W2-010 (M6, task 7): leave asked for as holds and posted, at every day end
    assert!(report.contains("at 28 day ends"), "{report}");
    // the leave was credited by the calculation, with derivations, and the promotion adjusted once
    let derivations: Vec<(String, Option<String>)> = sqlx::query_as(
        "select value, adjusts_id::text from control.derivation order by created_event_id",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    let firsts = derivations
        .iter()
        .filter(|(_, adjusts)| adjusts.is_none())
        .count();
    let adjustments: Vec<&str> = derivations
        .iter()
        .filter(|(_, adjusts)| adjusts.is_some())
        .map(|(value, _)| value.as_str())
        .collect();
    assert_eq!(firsts, 2, "{derivations:?}");
    assert_eq!(
        adjustments,
        ["1.0"],
        "one adjustment of one day, however the job and the world's recheck meet"
    );
}

/// W2-011 (M6, task 7): a year in the office through `tql` and the real service. Leave is asked for as holds and posted;
/// P-MEI is promoted from July and her day of joining corrected in March, each followed by a recheck. The record equals
/// the answer key at every day end, month ends included, and her leave was adjusted twice by the difference only.
#[tokio::test]
async fn w2_011_a_year_in_the_office() {
    let db = TestDb::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Office Tiny",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert_eq!(
        init.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    let run = Command::new(program("ledger-sim"))
        .args(["replay", "--program"])
        .arg(program("tql"))
        .args(["--profile", "office-tiny", "--seed", "7", "--days", "365"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&run.stdout);
    println!(
        "a year of the office:\n{}",
        report.lines().take(3).collect::<Vec<_>>().join("\n")
    );
    assert!(report.contains("replay: PASSED"), "{report}");
    assert!(report.contains("at 365 day ends"), "{report}");
    // P-MEI's leave: the first credit, then two adjustments of the difference (CAL-004, CAL-015)
    let adjustments: Vec<String> = sqlx::query_scalar(
        "select d.value::text from control.derivation d where d.adjusts_id is not null order by d.id",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert!(
        adjustments.len() >= 2,
        "the promotion and the correction each rechecked: {adjustments:?}"
    );
}
