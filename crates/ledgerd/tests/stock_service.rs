//! Stock through the running service and `tql` (milestone M8, task 4; design `m8-shop-track.md`, sections 18.2.12 and
//! 18.3): `tql` builds a module's command from the service's registry, as for any other, and the shop world's stock
//! commands, as `ledger-sim tql-file` writes them, run through it with the key's costs. Written before the code.
//!
//! A record is written in its long form, `--line sku=...,quantity=...,unit_cost=...` (task 4's answers: no short form
//! in tql). The world's count needs its sales (task 5a) to run in the world's own order: here it is run in the world's
//! shape (opened and recorded by its key, posted by the owner) on the receipts of the world's first day.
#![cfg(feature = "mod-stock")]

mod support;

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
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

fn said(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn pack(path: &str) -> String {
    format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR"))
}

/// A business with the reference country pack and the stock pack installed, by `ledgerd pack`, and its service.
async fn business() -> (TestDb, Service) {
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
    assert!(init.status.success(), "{}", said(&init));
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "domain/stock-1.1.toml",
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(["pack", "install", &pack(path)])
            .env_clear()
            .envs(db.env(Role::Owner))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{path}: {}", said(&out));
    }
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    (db, service)
}

fn tql(service: &Service, arguments: &[&str]) -> (i32, Value, String) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .args(["--output", "json"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        said(&out),
    )
}

async fn scalar_i64(db: &TestDb, sql: &'static str, bind: &str) -> i64 {
    sqlx::query_scalar(sql)
        .bind(bind)
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn tql_builds_a_stock_command() {
    let (db, service) = business().await;
    for arguments in [
        &[
            "location",
            "add",
            "--code",
            "LOC-BUGIS",
            "--name",
            "Bugis",
            "--kind",
            "shop",
            "--key",
            "l1",
        ][..],
        &[
            "item",
            "add",
            "--code",
            "SHOE",
            "--name",
            "Shoe",
            "--kind",
            "good",
            "--variant",
            "sku=SHOE-43",
            "--key",
            "i1",
        ],
        &[
            "party",
            "add",
            "--code",
            "P-SUPPLY",
            "--kind",
            "organisation",
            "--name",
            "Supply",
            "--roles",
            "supplier",
            "--key",
            "p1",
        ],
    ] {
        let (code, _, words) = tql(&service, arguments);
        assert_eq!(code, 0, "{arguments:?}: {words}");
    }
    let (code, answer, words) = tql(
        &service,
        &[
            "stock",
            "receive",
            "--location",
            "LOC-BUGIS",
            "--supplier",
            "P-SUPPLY",
            "--line",
            "sku=SHOE-43,quantity=10,unit_cost=26.00",
            "--key",
            "r1",
        ],
    );
    assert_eq!(code, 0, "{words}");
    assert_eq!(answer["result"]["document"], "GR-000001", "{answer}");
    let recorded = scalar_i64(
        &db,
        "select count(*) from kernel.event where idempotency_key = $1",
        "r1",
    )
    .await;
    assert_eq!(recorded, 1);
}

#[tokio::test]
async fn the_world_s_stock_commands() {
    let (db, service) = business().await;
    let written = Command::new(program("ledger-sim"))
        .args([
            "tql-file",
            "--profile",
            "shop-small",
            "--seed",
            "7",
            "--days",
            "1",
        ])
        .output()
        .unwrap();
    assert!(written.status.success(), "{}", said(&written));
    let script = String::from_utf8_lossy(&written.stdout).into_owned();
    // the accounts the country pack makes are its, not the world's; the world's sales of the day wait for task 5a
    let theirs = [
        "INVENTORY",
        "COGS",
        "RECEIVED-NOT-BILLED",
        "STOCK-LOSSES",
        "BND-SUPPLIERS",
        "BND-ADJUST",
    ];
    let mut kept = Vec::new();
    let mut receipts = Vec::new();
    for line in script.lines() {
        let made_by_pack = theirs
            .iter()
            .any(|code| line.starts_with(&format!("account add --code {code} ")));
        if line.starts_with("sale ") || line.starts_with("refund ") || made_by_pack {
            continue;
        }
        if line.starts_with("stock receive ") {
            receipts.push(line.to_string());
        }
        kept.push(line);
    }
    assert!(
        receipts.len() >= 20,
        "every style arrives on the first day: {}",
        receipts.len()
    );
    let folder = std::env::temp_dir().join(format!("stock-world-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("shop-small-7-1.tql");
    std::fs::write(&path, kept.join("\n") + "\n").unwrap();
    let (code, answer, words) = tql(
        &service,
        &["apply", "-f", path.to_str().unwrap(), "--stop-on-error"],
    );
    assert_eq!(code, 0, "{words}");
    assert!(answer["result"]["lines"].as_array().is_some(), "{answer}");
    // each variant received once: its valuation is the world's pairs times the world's cost
    for receipt in &receipts {
        let words: Vec<&str> = receipt.split_whitespace().collect();
        for pair in words.windows(2).filter(|w| w[0] == "--line") {
            let fields: std::collections::BTreeMap<&str, &str> = pair[1]
                .split(',')
                .filter_map(|f| f.split_once('='))
                .collect();
            let (sku, pairs, cost) = (fields["sku"], fields["quantity"], fields["unit_cost"]);
            let cents: i64 = cost.replace('.', "").parse().unwrap();
            let expected = cents * pairs.parse::<i64>().unwrap();
            let amount = scalar_i64(
                &db,
                "select x.amount_minor from kernel.valuation x join kernel.item_variant v \
                   on v.business_id = x.business_id and v.id = x.variant_id where v.sku = $1",
                sku,
            )
            .await;
            assert_eq!(amount, expected, "{sku}");
        }
    }
    // the world's count, in its shape: opened and recorded by staff, named by its key; posted by the owner
    let first: Vec<&str> = receipts[0].split_whitespace().collect();
    let line = first[first.iter().position(|w| *w == "--line").unwrap() + 1];
    let fields: std::collections::BTreeMap<&str, &str> =
        line.split(',').filter_map(|f| f.split_once('=')).collect();
    let (sku, pairs) = (fields["sku"], fields["quantity"].parse::<i64>().unwrap());
    let cents: i64 = fields["unit_cost"].replace('.', "").parse().unwrap();
    let counted = format!("sku={sku},counted={}", pairs - 1);
    for arguments in [
        &[
            "stockcount",
            "open",
            "--location",
            "LOC-BUGIS",
            "--key",
            "world-count",
        ][..],
        &[
            "stockcount",
            "record",
            "--count",
            "world-count",
            "--line",
            &counted,
            "--key",
            "world-count-1",
        ],
        &[
            "stockcount",
            "post",
            "--count",
            "world-count",
            "--key",
            "world-count-2",
        ],
    ] {
        let (code, _, words) = tql(&service, arguments);
        assert_eq!(code, 0, "{arguments:?}: {words}");
    }
    let losses = scalar_i64(
        &db,
        "select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id where a.code = $1",
        "STOCK-LOSSES",
    )
    .await;
    assert_eq!(losses, cents, "the missing pair at the key's average");
}
