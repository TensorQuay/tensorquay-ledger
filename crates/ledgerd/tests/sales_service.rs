//! A sale through the running service and `tql` (milestone M8, task 5a; design `m8-shop-track.md`, section 21.3):
//! `tql` builds `sale.record` from the service's registry, and the shop world's first day, sales and all, runs through
//! it with the answer key's figures. Written before the code. Task 5c (section 23.3): a refund and an exchange through
//! `tql`, and the world's first nine days, refunds, exchanges, holds and the rate change, through the service.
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
use std::sync::atomic::{AtomicUsize, Ordering};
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
    business_with(&[]).await
}

/// The same, with more packs installed after the four.
async fn business_with(more: &[&str]) -> (TestDb, Service) {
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
    ]
    .iter()
    .chain(more)
    {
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
    key_moved_to("1")
}

/// The same to the end of the world's `days`-th day: the last day's section of `--moved-as-of` (each row of a later
/// day takes the place of the earlier's).
fn key_moved_to(days: &str) -> BTreeMap<(String, String), i64> {
    let out = Command::new(program("ledger-sim"))
        .args([
            "world",
            "--profile",
            "shop-small",
            "--seed",
            "7",
            "--days",
            days,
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

fn tql_as(service: &Service, credential: &str, arguments: &[&str]) -> (i32, Value, String) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .args(["--output", "json"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        said(&out),
    )
}

/// A refund, an exchange paying back (a signed amount), and the refund's reversal through `tql` (task 5c): the
/// commands built from the service's registry, their records in their long form.
#[tokio::test]
async fn tql_refund_and_exchange() {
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
            "--variant",
            "sku=SHOE-44",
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
            "sku=SHOE-43,quantity=10,unit_cost=20.00",
            "--line",
            "sku=SHOE-44,quantity=10,unit_cost=20.00",
            "--key",
            "r1",
        ],
        &[
            "sale",
            "record",
            "--location",
            "LOC-BUGIS",
            "--line",
            "sku=SHOE-43,quantity=1,unit_price=60.00,tax_code=SR",
            "--line",
            "sku=SHOE-44,quantity=1,unit_price=65.00,tax_code=SR",
            "--payment",
            "method=cash,amount=125.00",
            "--key",
            "s1",
        ],
    ] {
        let (code, _, words) = tql(&service, arguments);
        assert_eq!(code, 0, "{arguments:?}: {words}");
    }
    let (code, answer, words) = tql(
        &service,
        &[
            "refund",
            "record",
            "--of",
            "s1",
            "--line",
            "sku=SHOE-43,quantity=1,unit_price=60.00,tax_code=SR",
            "--restock",
            "true",
            "--payment",
            "method=cash,amount=60.00",
            "--key",
            "f1",
        ],
    );
    assert_eq!(code, 0, "{words}");
    assert_eq!(answer["result"]["document"], "R-000001", "{answer}");
    assert_eq!(answer["result"]["left_minor"], 6_500, "{answer}");
    let (code, answer, words) = tql(
        &service,
        &[
            "exchange",
            "record",
            "--of",
            "S-000001",
            "--return",
            "sku=SHOE-44,quantity=1",
            "--line",
            "sku=SHOE-43,quantity=1,unit_price=60.00,tax_code=SR",
            "--payment",
            "method=cash,amount=-5.00",
            "--key",
            "e1",
        ],
    );
    assert_eq!(code, 0, "{words}");
    assert_eq!(answer["result"]["refund"], "R-000002", "{answer}");
    assert_eq!(answer["result"]["sale"], "S-000002", "{answer}");
    assert_eq!(answer["result"]["difference_minor"], -500, "{answer}");
    let (code, answer, words) = tql(
        &service,
        &["refund", "reverse", "--refund", "R-000001", "--key", "x1"],
    );
    assert_eq!(code, 0, "{words}");
    assert_eq!(answer["result"]["status"], "reversed", "{answer}");
    let (code, _, words) = tql(&service, &["describe", "refund.record"]);
    assert_eq!(code, 0, "{words}");
    for input in ["of", "lines", "restock", "payments", "effective_at"] {
        assert!(words.contains(input), "{input}: {words}");
    }
}

/// A payout through `tql` (task 5d, section 24): the payout's accounts and the fee's code set, then `payout record`
/// with its rows in their long form; `describe` names its inputs.
#[tokio::test]
async fn tql_payout() {
    let (_db, service) = business().await;
    for (n, (code, value)) in [
        ("sales.payout_clearing_account", "PLATFORM-CLEARING"),
        ("sales.payout_account", "BANK"),
        ("sales.fee_account", "FEES"),
        ("tax.input_account", "GST-INPUT"),
    ]
    .iter()
    .enumerate()
    {
        let key = format!("po-set-{n}");
        let (exit, _, words) = tql(
            &service,
            &[
                "setting", "set", "--code", code, "--value", value, "--key", &key,
            ],
        );
        assert_eq!(exit, 0, "{code}: {words}");
    }
    let (exit, _, words) = tql(
        &service,
        &[
            "setting",
            "set",
            "--code",
            "sales.fee_tax_code",
            "--value",
            "TX",
            "--valid-from",
            "2023-01-01",
            "--key",
            "po-set-tx",
        ],
    );
    assert_eq!(exit, 0, "{words}");
    let (code, answer, words) = tql(
        &service,
        &[
            "payout",
            "record",
            "--reference",
            "PAY-1",
            "--paid-on",
            "2024-03-01",
            "--transaction",
            "kind=charge,order=1001,amount=120.00,fee=3.60",
            "--transaction",
            "kind=refund,order=1001,amount=-60.00,fee=0.00",
            "--net",
            "56.40",
            "--key",
            "po1",
        ],
    );
    assert_eq!(code, 0, "{words}");
    assert_eq!(answer["result"]["document"], "PO-000001", "{answer}");
    assert_eq!(answer["result"]["fee_tax_minor"], 30, "{answer}");
    assert_eq!(
        answer["result"]["unmatched"],
        serde_json::json!(["1001"]),
        "{answer}"
    );
    let (code, _, words) = tql(&service, &["describe", "payout.record"]);
    assert_eq!(code, 0, "{words}");
    for input in [
        "reference",
        "paid_on",
        "transactions",
        "net",
        "source",
        "currency",
        "payouts",
    ] {
        assert!(words.contains(input), "{input}: {words}");
    }
}

/// CUS-009 (task 6b, section 19.2.6): the world's first nine days through `tql`, with the customers pack; per
/// customer, the subject `purchase` grouped by party equals the key's figures (`ledger-sim world --purchases`), the
/// duplicate merged after it bought counted under its survivor and listed nowhere itself.
#[tokio::test]
async fn cus_009_purchase_history() {
    let (db, service) = business_with(&["domain/customers-1.0.toml"]).await;
    apply_world(&db, &service, "9").await;
    let out = Command::new(program("ledger-sim"))
        .args([
            "world",
            "--profile",
            "shop-small",
            "--seed",
            "7",
            "--days",
            "9",
            "--purchases",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", said(&out));
    let key: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", said(&out)));
    let key = key.as_object().unwrap_or_else(|| panic!("{key}"));
    assert!(key.len() >= 3, "the world's customers: {key:?}");
    assert!(
        !key.contains_key("P-ALICE-2"),
        "a merged duplicate is its survivor's: {key:?}"
    );
    let (code, answer, words) = tql(
        &service,
        &[
            "report",
            "query",
            "--measures",
            "bought_qty,returned_qty,bought_net,visits",
            "--group-by",
            "party",
        ],
    );
    assert_eq!(code, 0, "{words}");
    let mut reported = serde_json::Map::new();
    for row in answer["result"]["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
    {
        let Some(party) = row["party"].as_str() else {
            continue;
        };
        reported.insert(
            party.to_string(),
            serde_json::json!({"bought_qty": row["bought_qty"], "returned_qty": row["returned_qty"],
                               "bought_net": row["bought_net"], "visits": row["visits"]}),
        );
    }
    assert_eq!(&reported, key);
}

/// The world's first `days` days through `tql apply`, as the owner; each step the key holds is run as a staff actor of
/// the shop and must be held by its rule (exit 3), and the step the key refuses must be refused by its rule (exit 2).
/// What it counted: held, refused, refunds, exchanges.
async fn apply_world(db: &TestDb, service: &Service, days: &str) -> (usize, usize, usize, usize) {
    let written = Command::new(program("ledger-sim"))
        .args([
            "tql-file",
            "--profile",
            "shop-small",
            "--seed",
            "7",
            "--days",
            days,
        ])
        .output()
        .unwrap();
    assert!(written.status.success(), "{}", said(&written));
    let script = String::from_utf8_lossy(&written.stdout).into_owned();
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
    // a folder of this call's own: the tests of this file run at once, and one must not read a part another is writing
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!(
        "refunds-world-{days}-{}-{call}",
        std::process::id()
    ));
    std::fs::create_dir_all(&folder).unwrap();
    let mut staff: Option<String> = None;
    let (mut segment, mut part) = (Vec::new(), 0);
    let mut expect: Option<(i32, String)> = None;
    let (mut held, mut refused, mut refunds, mut exchanges) = (0, 0, 0, 0);
    let apply = |lines: &mut Vec<String>, part: &mut usize| {
        if lines.is_empty() {
            return;
        }
        *part += 1;
        let path = folder.join(format!("part-{part}.tql"));
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        let (code, _, words) = tql(
            service,
            &["apply", "-f", path.to_str().unwrap(), "--stop-on-error"],
        );
        assert_eq!(code, 0, "part {part}: {words}");
        lines.clear();
    };
    for line in script.lines() {
        if let Some(rule) = line.strip_prefix("# expect: held by ") {
            expect = Some((3, rule.to_string()));
            continue;
        }
        if let Some(rule) = line.strip_prefix("# expect: refused by ") {
            expect = Some((2, rule.to_string()));
            continue;
        }
        let made_by_pack = theirs
            .iter()
            .any(|code| line.starts_with(&format!("account add --code {code} ")));
        if made_by_pack || line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        refunds += usize::from(line.starts_with("refund record "));
        exchanges += usize::from(line.starts_with("exchange record "));
        let Some((exit, rule)) = expect.take() else {
            segment.push(line.to_string());
            continue;
        };
        apply(&mut segment, &mut part);
        let words: Vec<&str> = line.split_whitespace().collect();
        let credential = if exit == 3 {
            if staff.is_none() {
                for arguments in [
                    &[
                        "actor", "add", "--code", "staff", "--kind", "person", "--key", "w-staff",
                    ][..],
                    &[
                        "role",
                        "grant",
                        "--actor",
                        "staff",
                        "--role",
                        "staff",
                        "--units",
                        "SHOP-BUGIS",
                        "--key",
                        "w-staff-role",
                    ],
                ] {
                    let (code, _, said) = tql(service, arguments);
                    assert_eq!(code, 0, "{arguments:?}: {said}");
                }
                staff = Some(db.credential("staff").await);
            }
            held += 1;
            staff.clone().unwrap()
        } else {
            refused += 1;
            service.credential.clone()
        };
        let (code, answer, said) = tql_as(service, &credential, &words);
        assert_eq!(code, exit, "{line}: {said}");
        assert!(
            said.contains(&rule) || answer.to_string().contains(&rule),
            "{rule}: {said}"
        );
    }
    apply(&mut segment, &mut part);
    (held, refused, refunds, exchanges)
}

/// The world's first nine days through `tql` (task 5c, section 23.3): the owner runs the world's commands, and each
/// step the key holds runs as a staff actor of the shop and is held by its rule (exit 3); the step the key refuses is
/// refused by its rule (exit 2). Refunds (from day 2, of earlier sales by their keys), the exchange (day 4), the rate
/// change on the country pack's table (from day 8) and the count (day 7) are recorded; at the end of day 9 every money
/// account and every location's stock is as the key says.
#[tokio::test]
async fn the_world_s_first_nine_days() {
    let (db, service) = business().await;
    let (held, refused, refunds, exchanges) = apply_world(&db, &service, "9").await;
    assert_eq!((held, refused), (2, 1), "the planted holds and the refusal");
    assert!(
        refunds >= 5 && exchanges == 1,
        "{refunds} refunds, {exchanges} exchanges"
    );
    let key = key_moved_to("9");
    for account in [
        "GST-OUTPUT",
        "COGS",
        "SALES",
        "CASH",
        "CARD-CLEARING",
        "PAYNOW-CLEARING",
        "INVENTORY",
        "STOCK-LOSSES",
    ] {
        assert_eq!(
            balance(&db, account).await,
            key[&(account.to_string(), "SGD".to_string())],
            "{account}"
        );
    }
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
    assert_eq!(reported, expected);
}

/// Every entry line of a business, in event order, by codes: the event's key, the entry's kind, the account, the
/// variant, the quantity, the amount and its currency, and the business's day.
#[allow(clippy::type_complexity)]
async fn entry_lines(
    db: &TestDb,
) -> Vec<(
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<String>,
    String,
)> {
    sqlx::query_as(
        "select v.idempotency_key, e.kind, a.code, iv.sku, l.quantity::text, l.amount_minor, l.currency, \
                (e.effective_at at time zone 'Asia/Singapore')::date::text \
           from kernel.entry_line l \
           join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
           join kernel.event v on v.business_id = e.business_id and v.id = e.event_id \
           join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
           left join kernel.item_variant iv on iv.business_id = l.business_id and iv.id = l.variant_id \
          order by v.seq, e.id, l.line_no",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// FSH-007 (task 8b-4, section 25.2.4): the world's nine days through the service into two businesses, one with the
/// fashion pack: the same steps held and refused, the world's exchange taken in both (within 14 days, the same item),
/// and every entry line equal, in event order.
#[tokio::test]
async fn fsh_007_the_world_with_and_without_the_pack() {
    let (plain_db, plain) = business_with(&["domain/customers-1.0.toml"]).await;
    let counted = apply_world(&plain_db, &plain, "9").await;
    let (fashion_db, fashion) =
        business_with(&["domain/customers-1.0.toml", "trade/fashion-retail-1.0.toml"]).await;
    assert_eq!(apply_world(&fashion_db, &fashion, "9").await, counted);
    assert_eq!(counted.3, 1, "the world's exchange");
    let (without, with) = (entry_lines(&plain_db).await, entry_lines(&fashion_db).await);
    assert!(!without.is_empty());
    assert_eq!(without.len(), with.len(), "as many entry lines");
    for (n, (a, b)) in without.iter().zip(&with).enumerate() {
        assert_eq!(a, b, "entry line {n}");
    }
}
