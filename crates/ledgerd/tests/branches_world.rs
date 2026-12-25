//! Two shops and a warehouse through the service (milestone M8, task 10a; design `m8-shop-track.md`, section 33.2): `shop-branches`
//! by `ledger-sim replay`, the real `tql` and the real service, everybody with a credential of their own. Every outcome and every
//! day's end agree with the answer key; and what each shop's manager reads of their stock is what lies there by the world's own
//! figures, which share no code with the service.
#![cfg(all(
    feature = "mod-stock",
    feature = "mod-sales",
    feature = "mod-customers"
))]

use ledger_kernel::Role;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Output};

mod support;
use support::Service;

const DAYS: &str = "7";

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

fn tql(service: &Service, credential: &str, line: &str) -> Value {
    let out = Command::new(program("tql"))
        .args(line.split_whitespace())
        .args(["--output", "json"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{line}: {}", said(&out));
    serde_json::from_slice::<Value>(&out.stdout).unwrap()["result"].clone()
}

fn sim(words: &[&str]) -> Command {
    let mut command = Command::new(program("ledger-sim"));
    command
        .args(words)
        .args(["--profile", "shop-branches", "--seed", "7", "--days", DAYS])
        .env_clear();
    command
}

/// The world's own figures of a unit, summed over its days: pairs sold, given back, GST; and the pairs in it at the end.
fn by_the_world() -> BTreeMap<String, (i64, i64, i64, i64)> {
    let out = sim(&["world", "--figures"]).output().unwrap();
    assert!(out.status.success(), "{}", said(&out));
    let mut units: BTreeMap<String, (i64, i64, i64, i64)> = BTreeMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        let number = |name: &str| row[name].as_i64().unwrap();
        let unit = units
            .entry(row["unit"].as_str().unwrap().to_string())
            .or_default();
        unit.0 += number("sold");
        unit.1 += number("back");
        unit.2 += number("gst");
        unit.3 = number("on_hand");
    }
    units
}

#[tokio::test]
async fn two_shops_and_a_warehouse_agree_with_the_answer_key_and_each_manager_reads_their_own() {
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
        "Bugis Shoes",
        "--time-zone",
        "Asia/Singapore",
    ]);
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "reference/ref-sales-country-1.0.toml",
        "domain/stock-1.2.toml",
        "domain/sales-1.3.toml",
        "domain/customers-1.1.toml",
    ] {
        ledgerd(&[
            "pack",
            "install",
            &format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")),
        ]);
    }
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    let owner = service.credential.clone();
    for (n, (code, value)) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.method.card", "CARD-CLEARING"),
        ("tax.rounding", "line"),
    ]
    .iter()
    .enumerate()
    {
        tql(
            &service,
            &owner,
            &format!("setting set --code {code} --value {value} --key set-{n}"),
        );
    }
    let run = sim(&["replay", "--program", program("tql").to_str().unwrap()])
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &owner)
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&run.stdout);
    println!("{DAYS} days of two shops:\n{report}");
    assert_eq!(run.status.code(), Some(0), "{}", said(&run));
    assert!(report.contains("replay: PASSED"), "{report}");
    assert!(report.contains(&format!("at {DAYS} day ends")), "{report}");
    // every sale is its seller's own
    let sellers: Vec<(String, i64)> = sqlx::query_as(
        "select a.code, count(*) from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = 'sale.record' group by 1 order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        sellers.iter().map(|row| row.0.as_str()).collect::<Vec<_>>(),
        ["staff-bugis", "staff-tamp"],
        "{sellers:?}"
    );

    // SIM-018: units sold by unit, as the owner reads them and as each manager does, against the world's figures
    let world = by_the_world();
    let pairs = |text: &Value| -> i64 {
        text.as_str()
            .unwrap()
            .split('.')
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    for (unit, place, manager) in [
        ("SHOP-BUGIS", "LOC-BUGIS", "manager-bugis"),
        ("SHOP-TAMP", "LOC-TAMP", "manager-tamp"),
    ] {
        let theirs = db.credential(manager).await;
        for reader in [&owner, &theirs] {
            let answer = tql(&service, reader, &format!("balance list --account {place}"));
            let there: i64 = answer["balances"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| pairs(&row["quantity"]))
                .sum();
            assert_eq!(there, world[unit].3, "{unit}: what lies there");
        }
        // and the report of stock says the same to its manager, of this place alone
        let report = tql(&service, &theirs, "report run --code stock-on-hand");
        let mut reported = 0;
        for row in report["rows"].as_array().unwrap() {
            let account = row["account"].as_str().unwrap();
            assert!(
                account == place || !account.starts_with("LOC-"),
                "{manager} reads {account}: {row}"
            );
            if account == place {
                reported += pairs(&row["on_hand_end"]);
            }
        }
        assert_eq!(reported, world[unit].3, "{unit}: the manager's report");
    }
    let on_hand: i64 = world.values().map(|unit| unit.3).sum();
    let (sold, back): (i64, i64) = world
        .values()
        .fold((0, 0), |all, unit| (all.0 + unit.0, all.1 + unit.1));
    assert!(sold > 150 && back >= 6 && on_hand > 1000, "{world:?}");
}
