//! The shop over four weeks through `tql` and the real service, checked at every day end (milestone M6, task 6:
//! W1-010, W1-011, W1-012). Written before the code, from `docs/design/m6-foundation-exit.md`, section 10.5 and "Task 6
//! in detail".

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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A fresh business and its service.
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
    assert!(init.status.success(), "{}", text(&init.stderr));
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    (db, service)
}

fn replay(service: &Service, days: &str) -> Output {
    Command::new(program("ledger-sim"))
        .args(["replay", "--program"])
        .arg(program("tql"))
        .args(["--profile", "shop-tiny", "--seed", "7", "--days", days])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
        .output()
        .unwrap()
}

/// The content of the record: every row by its natural key, without generated ids, times or hashes.
async fn content(db: &TestDb) -> String {
    sqlx::query_scalar(
        r#"select md5(string_agg(x, E'\n' order by x)) from (
             select 'A ' || code || ' ' || kind || ' ' || coalesce(currency, '-') as x from kernel.account
             union all select 'I ' || code from kernel.item
             union all select 'V ' || sku from kernel.item_variant
             union all select 'P ' || p.code || ' ' || v.version || ' ' || coalesce(v.name, '-') || ' '
                              || coalesce(v.phone, '-') || ' ' || coalesce(v.email, '-')
                         from kernel.party p join kernel.party_version v on v.business_id = p.business_id and v.party_id = p.id
             union all select 'B ' || a.code || ' ' || coalesce(iv.sku, '-') || ' ' || coalesce(b.currency, '-') || ' '
                              || coalesce(p.code, '-') || ' ' || b.quantity_posted || ' ' || b.amount_posted_minor || ' '
                              || b.quantity_pending_out || ' ' || b.amount_pending_out_minor
                         from kernel.balance b join kernel.account a on a.business_id = b.business_id and a.id = b.account_id
                         left join kernel.item_variant iv on iv.business_id = b.business_id and iv.id = b.variant_id
                         left join kernel.party p on p.business_id = b.business_id and p.id = b.party_id
             union all select 'D ' || doc_type || ' ' || number || ' ' || status from kernel.document
             union all select 'E ' || seq || ' ' || command || ' ' || idempotency_key || ' '
                              || regexp_replace(inputs::text, '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}', 'id', 'g')
                         from kernel.event) rows"#,
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

#[tokio::test]
async fn w1_010_and_w1_011_four_weeks_at_every_day_end_and_the_same_seed_gives_the_same_tables() {
    let (first_db, first) = business().await;
    let run = replay(&first, "28");
    let report = text(&run.stdout);
    assert!(
        report.contains("replay: PASSED"),
        "{report}{}",
        text(&run.stderr)
    );
    assert!(
        report.contains("at 28 day ends"),
        "every day end compared: {report}"
    );
    let (second_db, second) = business().await;
    let again = replay(&second, "28");
    assert!(
        text(&again.stdout).contains("replay: PASSED"),
        "{}",
        text(&again.stdout)
    );
    assert_eq!(
        content(&first_db).await,
        content(&second_db).await,
        "W1-011: the same tables"
    );
}

#[tokio::test]
async fn w1_012_the_same_file_applied_twice_changes_nothing() {
    let (db, service) = business().await;
    let written = Command::new(program("ledger-sim"))
        .args([
            "tql-file",
            "--profile",
            "shop-tiny",
            "--seed",
            "7",
            "--days",
            "28",
        ])
        .output()
        .unwrap();
    assert!(written.status.success(), "{}", text(&written.stderr));
    let folder = std::env::temp_dir().join(format!("worlds-w1-012-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("shop-tiny-7-28.tql");
    std::fs::write(&path, &written.stdout).unwrap();
    let apply = || {
        let out = Command::new(program("tql"))
            .args(["apply", "-f", path.to_str().unwrap()])
            .env_clear()
            .env("LEDGER_URL", &service.url)
            .env("LEDGER_CREDENTIAL", &service.credential)
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap_or(Value::Null)
    };
    let first = apply();
    assert!(
        first["result"]["lines"]
            .as_array()
            .is_some_and(|l| l.len() > 150),
        "{first}"
    );
    let after_first = content(&db).await;
    let again = apply();
    let fresh: Vec<&Value> = again["result"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["exit"] == 0 && l["reply"]["replayed"] != true)
        .collect();
    assert_eq!(
        again["result"]["counts"]["done"], 0,
        "nothing new the second time: {fresh:#?}"
    );
    for (line, earlier) in again["result"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .zip(first["result"]["lines"].as_array().unwrap())
    {
        assert_eq!(line["exit"], earlier["exit"], "{line}");
        if line["exit"] == 0 || line["exit"] == 2 || line["exit"] == 3 {
            assert_eq!(line["reply"]["replayed"], true, "{line}");
        }
    }
    assert_eq!(content(&db).await, after_first, "the record unchanged");
    std::fs::remove_dir_all(&folder).ok();
}
