//! Case W1-001 (milestone M1, task 8): the hand-worked first day of the tiny shop, given through `tql` only, leaves
//! the record equal to the answer key. Written before the run it checks.
//!
//! Everything is the real thing: a fresh database, `ledgerd init` and `ledgerd serve`, the simulator's own program
//! (`ledger-sim replay`), which writes the day as `tql` commands and runs the real `tql`. No crate depends on another
//! for this: the test runs the three programs the workspace builds, from the same target directory as `ledgerd`.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use sqlx::Row;
use std::path::PathBuf;
use std::process::{Command, Output};

mod support;
use support::Service;

/// A program the workspace builds, next to `ledgerd`.
fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check (or cargo build -p tql -p ledger-sim) first",
        path.display()
    );
    path
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn replay(service: &Service) -> Output {
    replay_days(service, 1)
}

fn replay_days(service: &Service, days: u32) -> Output {
    Command::new(program("ledger-sim"))
        .args(["replay", "--program"])
        .arg(program("tql"))
        .args([
            "--profile",
            "shop-tiny",
            "--seed",
            "7",
            "--days",
            &days.to_string(),
        ])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap()
}

fn tql(service: &Service, arguments: &[&str]) -> Output {
    Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap()
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0)
}

#[tokio::test]
async fn w1_001_the_first_day_through_tql_leaves_the_record_equal_to_the_answer_key() {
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
    assert_eq!(init.status.code(), Some(0), "{}", text(&init.stderr));
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;

    let first = replay(&service);
    let report = text(&first.stdout);
    println!("first run:\n{report}");
    assert_eq!(
        first.status.code(),
        Some(0),
        "{report}{}",
        text(&first.stderr)
    );
    assert!(report.contains("replay: PASSED"), "{report}");
    assert!(
        report.contains("30 steps run"),
        "three units, four fields (M5), ten accounts, an item, three parties, two rules (M5), two openings, an approver and their role, three commands: {report}"
    );
    assert!(report.contains("8 balances compared"), "{report}");
    assert_eq!(events(&db).await, 30, "one event for each step");

    // the same day again: every key has been used, so every step is a replay; nothing is written, and the record
    // still equals the answer key
    let again = replay(&service);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again.stdout));
    assert_eq!(events(&db).await, 30, "a repeated key writes nothing");

    // the comparison is real: one more sale by hand, and the record no longer equals the answer key
    let sale = tql(
        &service,
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1",
            "--line",
            "account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1",
            "--key",
            "by-hand-1",
        ],
    );
    assert_eq!(sale.status.code(), Some(0), "{}", text(&sale.stdout));
    let differs = replay(&service);
    let report = text(&differs.stdout);
    println!("after one more sale by hand:\n{report}");
    assert_eq!(differs.status.code(), Some(1), "{report}");
    assert!(
        report.contains("LOC-BUGIS quantity SHOE-38-BLK")
            && report.contains("30000")
            && report.contains("20000"),
        "{report}"
    );
}

#[tokio::test]
async fn the_second_day_and_its_planted_oversell_agree_with_the_answer_key_too() {
    // day 2 plants an oversell; the real kernel must refuse it by the rule the answer key names, account.no-negative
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
    assert_eq!(init.status.code(), Some(0));
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    let run = replay_days(&service, 2);
    let report = text(&run.stdout);
    println!("two days:\n{report}");
    assert_eq!(run.status.code(), Some(0), "{report}");
    assert!(report.contains("replay: PASSED"), "{report}");
    let refused: i64 = sqlx::query(
        "select count(*) from kernel.event where idempotency_key = 'shop-tiny-7-00004'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(refused, 0, "the refused oversell left no event");
}

#[tokio::test]
async fn the_whole_month_of_the_shop_agrees_with_the_answer_key() {
    // now that lines may be kept under a party, all 28 days of shop-tiny can be given: credit sales, payments, and the
    // nine planted cases (oversells and unbalanced entries refused by the rules the answer key names)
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
    assert_eq!(init.status.code(), Some(0));
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    let run = replay_days(&service, 28);
    let report = text(&run.stdout);
    println!("28 days:\n{report}");
    assert_eq!(run.status.code(), Some(0), "{report}");
    assert!(report.contains("replay: PASSED"), "{report}");
    let owed: i64 = sqlx::query(
        "select count(*) from kernel.balance b join kernel.party p on p.business_id = b.business_id and p.id = b.party_id",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert!(owed > 0, "some balances are kept under a party");
    // M3, task 8: the month's documents land in the shop's units: sales and receipts at Bugis in SHOP-BUGIS, deliveries
    // to the warehouse in WHOLESALE, moves between the two at their common unit, money alone at the root
    let units: Vec<String> = sqlx::query_scalar(
        "select distinct u.code from kernel.document d \
           join foundation.org_unit u on u.business_id = d.business_id and u.id = d.org_unit_id order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert!(
        units.contains(&"SHOP-BUGIS".to_string()) && units.contains(&"WHOLESALE".to_string()),
        "documents in the shop's units: {units:?}"
    );
}
