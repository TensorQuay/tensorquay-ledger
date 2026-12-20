//! A sale through the running service and `tql` (milestone M8, task 5a; design `m8-shop-track.md`, section 21.3):
//! `tql` builds `sale.record` from the service's registry, and the shop world's first day, sales and all, runs through
//! it with the answer key's figures. Written before the code.
//!
//! A line and a payment are written in their long form, `--line sku=...,quantity=...,unit_price=...,tax_code=...` and
//! `--payment method=...,amount=...`, as task 4's records: the replay writes the world's short form so.
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

mod support;

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::collections::BTreeMap;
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

/// The sales settings a business gives, as `tql` lines: the sales pack's have no default.
const SETTINGS: [(&str, &str); 5] = [
    ("sales.sales_account", "SALES"),
    ("sales.customers_boundary", "BND-CUSTOMERS"),
    ("sales.method.cash", "CASH"),
    ("sales.method.card", "CARD-CLEARING"),
    ("tax.rounding", "line"),
];

/// A business with the two reference country packs and the stock and sales packs installed, by `ledgerd pack`, its
/// sales settings set, and its service.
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
        "reference/ref-sales-country-1.0.toml",
        "domain/stock-1.0.toml",
        "domain/sales-1.0.toml",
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
    for (n, (code, value)) in SETTINGS.iter().enumerate() {
        let key = format!("set-{n}");
        let (exit, _, words) = tql(
            &service,
            &[
                "setting", "set", "--code", code, "--value", value, "--key", &key,
            ],
        );
        assert_eq!(exit, 0, "{code}: {words}");
    }
    (db, service)
}

#[tokio::test]
async fn tql_records_a_sale() {
    let (_db, service) = business().await;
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
    ] {
        let (code, _, words) = tql(&service, arguments);
        assert_eq!(code, 0, "{arguments:?}: {words}");
    }
    let (code, answer, words) = tql(
        &service,
        &[
            "sale",
            "record",
            "--location",
            "LOC-BUGIS",
            "--line",
            "sku=SHOE-43,quantity=2,unit_price=60.00,tax_code=SR",
            "--payment",
            "method=cash,amount=120.00",
            "--key",
            "s1",
        ],
    );
    assert_eq!(code, 0, "{words}");
    assert_eq!(answer["result"]["document"], "S-000001", "{answer}");
    assert_eq!(answer["result"]["tax_minor"], 991, "{answer}");
}

/// An invoice issued and paid in two through `tql` (task 5b, section 22.3), and its void refused with exit 2: the
/// commands built from the service's registry, a line and a payment in their long form.
#[tokio::test]
async fn tql_invoice_and_payment() {
    let (_db, service) = business().await;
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
        &[
            "party", "add", "--code", "P-AMY", "--kind", "person", "--name", "Amy", "--roles",
            "customer", "--key", "p2",
        ],
        &[
            "stock",
            "receive",
            "--location",
            "LOC-BUGIS",
            "--supplier",
            "P-SUPPLY",
            "--line",
            "sku=SHOE-43,quantity=10,unit_cost=20.00",
            "--key",
            "r1",
        ],
        &[
            "setting",
            "set",
            "--code",
            "sales.receivable_account",
            "--value",
            "RECEIVABLE",
            "--key",
            "s-r",
        ],
        &[
            "setting",
            "set",
            "--code",
            "sales.method.bank",
            "--value",
            "BANK",
            "--key",
            "s-b",
        ],
    ] {
        let (code, _, words) = tql(&service, arguments);
        assert_eq!(code, 0, "{arguments:?}: {words}");
    }
    let (code, answer, words) = tql(
        &service,
        &[
            "invoice",
            "issue",
            "--party",
            "P-AMY",
            "--location",
            "LOC-BUGIS",
            "--line",
            "sku=SHOE-43,quantity=1,unit_price=500.00,tax_code=SR",
            "--key",
            "inv1",
        ],
    );
    assert_eq!(code, 0, "{words}");
    assert_eq!(answer["result"]["document"], "I-000001", "{answer}");
    for (amount, key, status) in [("200.00", "pay1", "part_paid"), ("300.00", "pay2", "paid")] {
        let (code, answer, words) = tql(
            &service,
            &[
                "payment",
                "record",
                "--invoice",
                "I-000001",
                "--method",
                "bank",
                "--amount",
                amount,
                "--key",
                key,
            ],
        );
        assert_eq!(code, 0, "{words}");
        assert_eq!(answer["result"]["invoice_status"], status, "{answer}");
    }
    let (code, _, words) = tql(
        &service,
        &["invoice", "void", "--invoice", "I-000001", "--key", "void1"],
    );
    assert_eq!(code, 2, "{words}");
    assert!(words.contains("refund"), "{words}");
}

/// The answer key's movements to the end of the world's first day (`ledger-sim world --moved-as-of`): per account and
/// SKU (or currency), what went in less what went out, in whole units for quantities, minor units for money.
fn key_moved() -> BTreeMap<(String, String), i64> {
    let out = Command::new(program("ledger-sim"))
        .args([
            "world",
            "--profile",
            "shop-small",
            "--seed",
            "7",
            "--days",
            "1",
            "--moved-as-of",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", said(&out));
    let mut moved = BTreeMap::new();
    for row in String::from_utf8_lossy(&out.stdout).lines() {
        let fields: Vec<&str> = row.split('\t').collect();
        if fields.len() != 6 {
            continue;
        }
        let net = fields[4].parse::<i64>().unwrap() - fields[5].parse::<i64>().unwrap();
        let net = if fields[1] == "quantity" {
            net / 10_000
        } else {
            net
        };
        moved.insert((fields[0].to_string(), fields[2].to_string()), net);
    }
    moved
}

async fn balance(db: &TestDb, account: &str) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.balance b \
           join kernel.account a on a.business_id = b.business_id and a.id = b.account_id where a.code = $1",
    )
    .bind(account)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// The world's first day, its receipts and its sales, through `tql apply`: every sale posted; output tax and cost of
/// goods as the key says; stock on hand by task 4's report as the key says, for every location and SKU.
#[tokio::test]
async fn the_world_s_first_day() {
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
    // the accounts the country packs make are theirs, not the world's
    let theirs = [
        "INVENTORY",
        "COGS",
        "RECEIVED-NOT-BILLED",
        "STOCK-LOSSES",
        "BND-SUPPLIERS",
        "BND-ADJUST",
        "BND-CUSTOMERS",
        "CASH",
        "CARD-CLEARING",
        "PAYNOW-CLEARING",
        "SALES",
        "GST-OUTPUT",
    ];
    let mut kept = Vec::new();
    let mut sales = 0;
    for line in script.lines() {
        let made_by_pack = theirs
            .iter()
            .any(|code| line.starts_with(&format!("account add --code {code} ")));
        if made_by_pack {
            continue;
        }
        if line.starts_with("sale record ") {
            sales += 1;
        }
        kept.push(line);
    }
    assert!(sales >= 28, "the first day's sales: {sales}");
    let folder = std::env::temp_dir().join(format!("sales-world-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("shop-small-7-1.tql");
    std::fs::write(&path, kept.join("\n") + "\n").unwrap();
    let (code, _, words) = tql(
        &service,
        &["apply", "-f", path.to_str().unwrap(), "--stop-on-error"],
    );
    assert_eq!(code, 0, "{words}");
    let posted: i64 = sqlx::query_scalar(
        "select count(*) from kernel.document where doc_type = 'sale' and status = 'posted'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(posted, sales, "every sale posted");
    let key = key_moved();
    for account in [
        "GST-OUTPUT",
        "COGS",
        "SALES",
        "CASH",
        "CARD-CLEARING",
        "PAYNOW-CLEARING",
    ] {
        assert_eq!(
            balance(&db, account).await,
            key[&(account.to_string(), "SGD".to_string())],
            "{account}"
        );
    }
    // stock on hand, by the stock pack's report, against the key's every location and SKU
    let (code, answer, words) = tql(&service, &["report", "run", "--code", "stock-on-hand"]);
    assert_eq!(code, 0, "{words}");
    let mut reported = BTreeMap::new();
    for row in answer["result"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
    {
        let location = row["account"].as_str().unwrap_or_default();
        if !location.starts_with("LOC-") {
            continue;
        }
        let units: i64 = row["on_hand_end"]
            .as_str()
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("{row}"));
        reported.insert(
            (
                location.to_string(),
                row["item"].as_str().unwrap_or_default().to_string(),
            ),
            units,
        );
    }
    let expected: BTreeMap<(String, String), i64> = key
        .into_iter()
        .filter(|((account, _), _)| account.starts_with("LOC-"))
        .collect();
    assert_eq!(expected.len(), 200, "every variant at the shop");
    assert_eq!(reported, expected);
}
