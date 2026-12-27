//! A busy shop through the real service, a day at a time (milestone M8, task 10a; design `m8-shop-track.md`, section 3.4:
//! SIM-024, SIM-032, SIM-033). Two years at 20,000 variants are run by a script; here a small shop of the same code: every
//! balance and every day's movement against the world's own books, the run stopped and gone on with, and something booked
//! beside it found on its day.

mod support;

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};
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

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A business with the packs a shop sells with, and its service.
async fn business() -> (TestDb, Service) {
    let db = support::fresh().await;
    let ledgerd = |words: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(words)
            .env_clear()
            .envs(db.env(Role::Owner))
            .output()
            .unwrap();
        assert!(out.status.success(), "{words:?}: {}", said(&out));
    };
    ledgerd(&[
        "init",
        "--business",
        "Busy Shoes",
        "--time-zone",
        "Asia/Singapore",
    ]);
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "reference/ref-sales-country-1.0.toml",
        "domain/stock-1.4.toml",
        "domain/sales-1.5.toml",
    ] {
        let path = format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR"));
        ledgerd(&["pack", "install", &path]);
    }
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    (db, service)
}

/// `ledger-sim run-world` of a shop of 200 variants and 40 sales a day; its exit code and its report.
fn run_world(service: &Service, days: &str, state: Option<&str>) -> (i32, Value) {
    let mut words = vec![
        "run-world",
        "--url",
        &service.url,
        "--styles",
        "20",
        "--sales",
        "40",
        "--seed",
        "7",
        "--days",
        days,
    ];
    if let Some(state) = state {
        words.extend(["--state", state]);
    }
    let out = Command::new(program("ledger-sim"))
        .args(&words)
        .env_clear()
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    let report = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", said(&out)));
    (out.status.code().unwrap_or(-1), report)
}

/// What the books hold, whatever the ids.
async fn books(db: &TestDb) -> String {
    sqlx::query_scalar(
        "select string_agg(line, E'\n' order by line) from ( \
           select a.code || ' ' || coalesce(v.sku, k.currency) || ' ' || case when k.variant_id is null then k.amount_posted_minor::text else k.quantity_posted::text end as line \
             from kernel.balance k join kernel.account a on a.id = k.account_id left join kernel.item_variant v on v.id = k.variant_id) x",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// SIM-024, small: every day of the shop agrees; and the pair too many is refused on the
/// thirtieth day.
#[tokio::test]
async fn sim_024_every_day_of_a_busy_shop_agrees() {
    let (db, service) = business().await;
    let (exit, report) = run_world(&service, "31", None);
    assert_eq!(exit, 0, "{report}");
    assert_eq!(report["days"], 31, "{report}");
    let events: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert!(events > 31 * 38, "{events} events");
}

/// SIM-032: the run is stopped after some days and gone on with; it ends as a run in one go does.
#[tokio::test]
async fn sim_032_stopped_and_gone_on_with_is_one_run() {
    let folder = std::env::temp_dir().join(format!("busy-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let state = folder.join("state.json");
    let state = state.to_str().unwrap();
    let (one, first) = business().await;
    let (exit, report) = run_world(&first, "3", Some(state));
    assert_eq!((exit, &report["days"]), (0, &Value::from(3)), "{report}");
    let (exit, report) = run_world(&first, "6", Some(state));
    assert_eq!((exit, &report["days"]), (0, &Value::from(6)), "{report}");
    let (two, second) = business().await;
    let (exit, report) = run_world(&second, "6", None);
    assert_eq!(exit, 0, "{report}");
    assert_eq!(books(&one).await, books(&two).await);
    // nothing left to do: the last day is compared again, and never is it said of nothing that it agrees
    let (exit, report) = run_world(&first, "6", Some(state));
    assert_eq!(
        (
            exit,
            &report["this_run"]["compared"],
            &report["this_run"]["sent"]
        ),
        (0, &Value::from(1), &Value::from(0)),
        "{report}"
    );
    let (_empty, third) = business().await;
    let (exit, report) = run_world(&third, "6", Some(state));
    assert_eq!(exit, 1, "the state is of another business: {report}");
    std::fs::remove_dir_all(&folder).ok();
}

/// Something the owner does beside the world.
fn beside(service: &Service, words: &[&str], day: &str, key: &str) {
    let at = format!("{day}T12:00:00+08:00");
    let out = Command::new(program("tql"))
        .args(words)
        .args(["--effective-at", &at, "--key", key])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", said(&out));
}

/// Five dollars from one account to the other.
fn five_dollars(service: &Service, from: &str, to: &str, day: &str, key: &str) {
    let lines = [
        format!("account={from},currency=SGD,amount_minor=-500"),
        format!("account={to},currency=SGD,amount_minor=500"),
    ];
    beside(
        service,
        &[
            "journal", "post", "--kind", "money", "--line", &lines[0], "--line", &lines[1],
        ],
        day,
        key,
    );
}

/// SIM-033: something is booked beside the world, right in its sum and on another day. The day it stands on is the one that is
/// named, with the account and both amounts.
#[tokio::test]
async fn sim_033_what_is_booked_beside_it_is_named() {
    let (_db, service) = business().await;
    let folder = std::env::temp_dir().join(format!("busy-beside-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let state = folder.join("state.json");
    let state = state.to_str().unwrap();
    assert_eq!(run_world(&service, "2", Some(state)).0, 0);
    five_dollars(&service, "CASH", "SALES", "2024-01-03", "beside");
    let (exit, report) = run_world(&service, "4", Some(state));
    assert_eq!(exit, 1, "{report}");
    assert_eq!(report["days"], 2, "the last day that agreed: {report}");
    let named = report["problems"].to_string();
    for word in [
        "2024-01-03, balances: CASH money",
        "2024-01-03, moved that day: SALES",
    ] {
        assert!(named.contains(word), "{word}: {named}");
    }
    // the state still says two: the third day is looked at again
    let (exit, report) = run_world(&service, "4", Some(state));
    assert_eq!((exit, &report["days"]), (1, &Value::from(2)), "{report}");
    std::fs::remove_dir_all(&folder).ok();
}

/// SIM-034: what nets to nothing is seen too. A sale booked beside the world and taken back, on the day that is compared; and
/// five dollars in and out on a day that agreed long before, which the look at every day again finds under its own date.
#[tokio::test]
async fn sim_034_what_nets_to_nothing_is_seen() {
    let folder = std::env::temp_dir().join(format!("busy-nets-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let state = folder.join("state.json");
    let state = state.to_str().unwrap();
    let (_db, service) = business().await;
    assert_eq!(run_world(&service, "2", Some(state)).0, 0);
    five_dollars(&service, "CASH", "SALES", "2024-01-01", "there");
    five_dollars(&service, "SALES", "CASH", "2024-01-01", "back");
    let (exit, report) = run_world(&service, "3", Some(state));
    assert_eq!(exit, 1, "{report}");
    let named = report["problems"].to_string();
    assert!(
        named.contains("2024-01, all its days again: 2024-01-01 CASH in"),
        "{named}"
    );
    assert!(!named.contains("moved that day"), "{named}");
    // another shop
    std::fs::remove_file(state).unwrap();
    let (_db, service) = business().await;
    assert_eq!(run_world(&service, "2", Some(state)).0, 0);
    let pay = ["--payment", "method=cash,amount=60.00"];
    let sale = ["sale", "record", "--location", "LOC-BUSY", "--line"];
    let line = "sku=B0020-45,quantity=1,unit_price=60.00,tax_code=SR";
    beside(
        &service,
        &[&sale[..], &[line], &pay[..]].concat(),
        "2024-01-03",
        "twice",
    );
    let refund = [
        "refund",
        "record",
        "--of",
        "twice",
        "--line",
        "sku=B0020-45,quantity=1",
        "--restock",
        "true",
    ];
    beside(
        &service,
        &[&refund[..], &pay[..]].concat(),
        "2024-01-03",
        "undone",
    );
    let (exit, report) = run_world(&service, "3", Some(state));
    assert_eq!(exit, 1, "{report}");
    let named = report["problems"].to_string();
    for word in ["B0020-45 LOC-BUSY in", "B0020-45 LOC-BUSY out", "CASH out"] {
        assert!(
            named.contains(&format!("2024-01-03, moved that day: {word}")),
            "{word}: {named}"
        );
    }
    assert!(!named.contains("balances"), "{named}");
    std::fs::remove_dir_all(&folder).ok();
}
