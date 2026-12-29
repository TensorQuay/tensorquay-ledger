//! The world `shop-online` (milestone M8, tasks 10a and 10b; cases SIM-019 to SIM-023): weeks of an online shop, brought in through `tql`
//! by the files its platform writes, as its owner would, and compared at each week's end with what the simulator worked out from the
//! platform's own records: every account, every shelf, every day's sales. Each week's file of orders overlaps the last, and each file is
//! brought in twice.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_kernel::Role;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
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

fn tql(service: &Service, line: &[&str]) -> Value {
    let out = Command::new(program("tql"))
        .args(line)
        .args(["--output", "json"])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap();
    let said: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{line:?}: {said} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    said["result"].clone()
}

/// A file as its owner brings it in: uploaded, mapped as proposed, looked at, applied. What applying it said.
fn brought(service: &Service, file: &Path, kind: &str, fixed: &str, key: &str) -> Value {
    let (path, keys) = (file.to_str().unwrap(), |step: &str| format!("{key}-{step}"));
    let up = tql(
        service,
        &[
            "import",
            "upload",
            path,
            "--kind",
            kind,
            "--key",
            &keys("up"),
        ],
    );
    let batch = up["batch"].as_str().unwrap().to_string();
    tql(
        service,
        &[
            "import",
            "map",
            "--batch",
            &batch,
            "--proposed",
            "--fixed",
            fixed,
            "--key",
            &keys("map"),
        ],
    );
    tql(
        service,
        &[
            "import",
            "preview",
            "--batch",
            &batch,
            "--key",
            &keys("look"),
        ],
    );
    tql(
        service,
        &["import", "apply", "--batch", &batch, "--key", &keys("do")],
    )
}

fn count(done: &Value, what: &str) -> i64 {
    done["counts"][what].as_i64().unwrap_or(0)
}

async fn a_shop_agrees_every_week(seed: &str, taxed: bool, oversells: bool) {
    let folder = std::env::temp_dir().join(format!("ledger-online-{}-{seed}", std::process::id()));
    let mut export = Command::new(program("ledger-sim"));
    export
        .args([
            "export",
            "--seed",
            seed,
            "--products",
            "24",
            "--weeks",
            "6",
            "--orders",
            "15",
            "--out",
        ])
        .arg(&folder);
    if taxed {
        export.arg("--taxed");
    }
    if oversells {
        export.arg("--oversells");
    }
    let out = export.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let key: Value =
        serde_json::from_slice(&std::fs::read(folder.join("key.json")).unwrap()).unwrap();

    let db = support::fresh().await;
    for line in [
        vec![
            "init",
            "--business",
            "Linen Shop",
            "--time-zone",
            "Asia/Singapore",
        ],
        vec!["pack", "install", "reference/ref-stock-country-1.0.toml"],
        vec!["pack", "install", "reference/ref-sales-country-1.0.toml"],
        vec!["pack", "install", "domain/stock-1.4.toml"],
        vec!["pack", "install", "domain/sales-1.5.toml"],
    ] {
        let packs = format!("{}/../../packs", env!("CARGO_MANIFEST_DIR"));
        let line: Vec<String> = (line.iter())
            .map(|word| {
                if word.ends_with(".toml") {
                    format!("{packs}/{word}")
                } else {
                    (*word).to_string()
                }
            })
            .collect();
        let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(&line)
            .env_clear()
            .envs(db.env(Role::Owner))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{line:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    for line in [
        "account add --code BND-OPENING --name Opening --kind boundary --allow-negative true --key a1",
        "account add --code OPENING --name Opening --kind money --currency SGD --allow-negative true --key a2",
        "location add --code LOC-HOME --name Stockroom --kind shop --key l1",
        "party add --code P-SUPPLY --kind organisation --name Supply --roles supplier --key p1",
        "field add --record-type variant --name size --data-type text --key f1",
        "setting set --code sales.sales_account --value SALES --key s1",
        "setting set --code sales.customers_boundary --value BND-CUSTOMERS --key s2",
        "setting set --code sales.method.card --value PLATFORM-CLEARING --key s3",
        "setting set --code sales.shipping_account --value SALES --key s4",
        "setting set --code sales.payout_clearing_account --value PLATFORM-CLEARING --key s5",
        "setting set --code sales.payout_account --value BANK --key s6",
        "setting set --code sales.fee_account --value FEES --key s7",
        "setting set --code tax.rounding --value document --key s8",
    ] {
        tql(&service, &line.split(' ').collect::<Vec<_>>());
    }

    if oversells {
        let line = "location set --location LOC-HOME --back-orders true --key l2";
        tql(&service, &line.split(' ').collect::<Vec<_>>());
    }

    let sales = format!(
        "source:myshop;location:LOC-HOME;method.shop-payments:card;tax_code:{}",
        if taxed { "SR" } else { "ZR" }
    );
    let mut booked = 0;
    // a question about an order stays until somebody answers it, also when the file doesn't have the order any more
    let mut asked: BTreeSet<(String, String)> = BTreeSet::new();
    for (n, week) in key.as_array().unwrap().iter().enumerate() {
        let at = folder.join(format!("week-{:02}", n + 1));
        let named = |what: &str| format!("w{n}-{what}");
        if at.join("products.csv").exists() {
            brought(
                &service,
                &at.join("products.csv"),
                "products",
                "source:myshop",
                &named("products"),
            );
            let shelf = "source:myshop;location:LOC-HOME;effective_at:2026-08-03T00:00:00+08:00";
            brought(
                &service,
                &at.join("products.csv"),
                "stock_levels",
                shelf,
                &named("shelf"),
            );
        }
        for (d, one) in week["deliveries"].as_array().unwrap().iter().enumerate() {
            let cost = one["unit_cost_minor"].as_i64().unwrap();
            let line = format!(
                "sku={},quantity={},unit_cost={}.{:02}",
                one["sku"].as_str().unwrap(),
                one["pieces"],
                cost / 100,
                cost % 100
            );
            let key = named(&format!("came-{d}"));
            tql(
                &service,
                &[
                    "stock",
                    "receive",
                    "--location",
                    "LOC-HOME",
                    "--supplier",
                    "P-SUPPLY",
                    "--line",
                    &line,
                    "--key",
                    &key,
                ],
            );
        }
        // each file twice: what it brings is there once
        let mut batch = String::new();
        for round in ["one", "two"] {
            // the second time by the file brought in anew, or by the same batch applied once more
            let orders = if round == "two" && n % 2 == 1 {
                tql(
                    &service,
                    &[
                        "import",
                        "apply",
                        "--batch",
                        &batch,
                        "--key",
                        &named("orders-once-more"),
                    ],
                )
            } else {
                brought(
                    &service,
                    &at.join("orders.csv"),
                    "orders",
                    &sales,
                    &named(&format!("orders-{round}")),
                )
            };
            batch = orders["batch"].as_str().unwrap().to_string();
            let list = at.join("refunds.csv");
            let back = if list.exists() {
                brought(
                    &service,
                    &list,
                    "refunds",
                    "source:myshop",
                    &named(&format!("back-{round}")),
                )
            } else {
                Value::Null
            };
            let paid = brought(
                &service,
                &at.join("payouts.csv"),
                "payout_transactions",
                "source:myshop",
                &named(&format!("paid-{round}")),
            );
            // the platform lists the newest first: who bought what somebody else sent back stands before the parcel that came back. Such an
            // order waits for the second time, and nothing else does: the key has which
            let failed: Vec<(String, String)> = (orders["rows"].as_array().unwrap().iter())
                .filter(|row| row["outcome"] == "failed")
                .map(|row| {
                    (
                        row["name"].as_str().unwrap().into(),
                        row["rule"].as_str().unwrap_or_default().into(),
                    )
                })
                .collect();
            let doesnt_add_up: Vec<&str> = week["not_booked"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            let (short, other): (Vec<_>, Vec<_>) = failed
                .iter()
                .partition(|(_, rule)| rule == "account.no-negative");
            let short: Vec<&str> = short.iter().map(|(name, _)| name.as_str()).collect();
            if round == "one" {
                assert_eq!(json!(short), week["waits"], "week {}: {orders}", n + 1);
            }
            assert_eq!(
                other
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
                doesnt_add_up,
                "week {}: {orders}",
                n + 1
            );
            for (what, done) in [("refunds", &back), ("payouts", &paid)] {
                let failed: Vec<&Value> = (done["rows"].as_array().into_iter().flatten())
                    .filter(|row| row["outcome"] == "failed")
                    .collect();
                assert!(
                    failed.is_empty(),
                    "week {}, {round}: {what}: {failed:?}",
                    n + 1
                );
            }
            booked += count(&orders, "applied");
            if round == "two" {
                assert!(
                    short.is_empty(),
                    "week {}: {short:?} waits still: {orders}",
                    n + 1
                );
                for (what, done) in [("refunds", &back), ("payouts", &paid)] {
                    assert_eq!(
                        count(done, "applied"),
                        0,
                        "week {}: {what} again: {done}",
                        n + 1
                    );
                }
            }
        }
        for (about, orders) in [("order", "not_booked"), ("refund", "without_goods")] {
            for name in week[orders].as_array().unwrap() {
                asked.insert((format!("sales.{about}"), name.as_str().unwrap().to_string()));
            }
        }
        agrees(&db, week, &asked, &format!("seed {seed}, week {}", n + 1)).await;
    }
    assert!(booked > 300, "{booked} commands from the files of orders");
    let _ = std::fs::remove_dir_all(&folder);
}

/// The books at a week's end against the platform's own.
async fn agrees(
    db: &ledger_kernel::testing::TestDb,
    week: &Value,
    asked: &BTreeSet<(String, String)>,
    when: &str,
) {
    // every difference at once: one alone seldom says why
    let mut wrong: Vec<String> = Vec::new();
    for (account, minor) in week["accounts"].as_object().unwrap() {
        let have: i64 = sqlx::query_scalar(
            "select coalesce(sum(b.amount_posted_minor), 0)::bigint from kernel.account a \
               left join kernel.balance b on b.business_id = a.business_id and b.account_id = a.id where a.code = $1",
        )
        .bind(account)
        .fetch_one(&db.owner)
        .await
        .unwrap();
        if json!(have) != *minor {
            wrong.push(format!(
                "{account} is {have}, and the platform's records come to {minor}"
            ));
        }
    }
    // and money anywhere else is money in the wrong place
    let moved: Vec<(String, i64)> = sqlx::query_as(
        "select a.code, sum(b.amount_posted_minor)::bigint from kernel.account a \
           join kernel.balance b on b.business_id = a.business_id and b.account_id = a.id \
          group by a.code having sum(b.amount_posted_minor) <> 0 order by a.code",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    for (account, have) in moved {
        if week["accounts"].get(&account).is_none() {
            wrong.push(format!(
                "{account} is {have}, and the platform's records move nothing there"
            ));
        }
    }
    let shelf: Vec<(String, i64)> = sqlx::query_as(
        "select v.sku, coalesce(sum(b.quantity_posted), 0)::bigint from kernel.item_variant v \
           left join kernel.balance b on b.business_id = v.business_id and b.variant_id = v.id \
                and b.account_id = (select a.id from kernel.account a where a.code = 'LOC-HOME') group by v.sku",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    for (sku, pieces) in week["shelf"].as_object().unwrap() {
        let have = shelf
            .iter()
            .find(|(code, _)| code == sku)
            .map(|(_, have)| *have);
        if have != pieces.as_i64() {
            wrong.push(format!(
                "{sku}: {have:?} on the shelf, and {pieces} by the platform"
            ));
        }
    }
    assert!(wrong.is_empty(), "{when}: {wrong:#?}");
    // the days: what was sold and given back stands on the day the platform has it
    let days: Vec<(String, i64)> = sqlx::query_as(
        "select to_char(e.effective_at at time zone 'Asia/Singapore', 'YYYY-MM-DD'), -sum(l.amount_minor)::bigint \
           from kernel.entry e join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id \
           join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
          where a.code in ('SALES', 'GST-OUTPUT') group by 1 having sum(l.amount_minor) <> 0 order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    let theirs: Vec<(String, i64)> = (week["sold_by_day"].as_object().unwrap().iter())
        .map(|(day, minor)| (day.clone(), minor.as_i64().unwrap()))
        .filter(|(_, minor)| *minor != 0)
        .collect();
    assert_eq!(days, theirs, "{when}: sales by day");
    let sales: i64 =
        sqlx::query_scalar("select count(*) from kernel.document where doc_type = 'sale'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(json!(sales), week["booked"], "{when}: orders booked");
    // paid is sold, whether it was sent or not; which ones have no day of sending stands in the books
    let waiting: i64 = sqlx::query_scalar(
        "select count(*) from mod_sales.platform_order where shipped_on is null",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(json!(waiting), week["not_shipped"], "{when}: not shipped");
    // an order that doesn't add up, money given back without goods, and a payout with the money of an order that isn't booked: those are
    // asked about, by the order's name, and nothing else is
    let open: Vec<(String, String)> = sqlx::query_as(
        "select split_part(t.subject_key, ':', 1), coalesce(t.subject ->> 'order', (select string_agg(distinct m[1], ' ') \
                    from regexp_matches(t.sentence, '(#[0-9]+)', 'g') m), t.sentence) from control.task t \
          where t.status = 'open' order by 1, 2",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    let unbooked = (week["paid_unbooked"].as_array().unwrap().iter()).map(|name| {
        (
            "sales.payout".to_string(),
            name.as_str().unwrap().to_string(),
        )
    });
    let asked: BTreeSet<_> = asked.iter().cloned().chain(unbooked).collect();
    assert_eq!(
        open,
        asked.into_iter().collect::<Vec<_>>(),
        "{when}: what a person is asked"
    );
}

#[tokio::test]
async fn an_online_shop_agrees_with_its_platform_every_week() {
    a_shop_agrees_every_week("1", false, false).await;
}

#[tokio::test]
async fn and_one_that_is_registered_for_tax() {
    a_shop_agrees_every_week("2", true, false).await;
}

/// It sells on when the shelf is empty: the goods cost what was known then, and what comes on Monday settles the difference.
#[tokio::test]
async fn and_one_that_sells_what_it_has_not_got() {
    a_shop_agrees_every_week("3", false, true).await;
}
