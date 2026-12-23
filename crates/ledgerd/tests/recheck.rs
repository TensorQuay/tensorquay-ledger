//! The proof end to end of the recheck (milestone M5, task 9, through `tql` and the real service): P-MEI's 2027
//! entitlement posted (15.0); her join day corrected, and the job's recheck adds one day (CAL-015); a promotion from
//! 1 July 2027, and the job adds one more (CAL-004: the year in parts); a second recheck writes nothing (CAL-011);
//! `tql explain` on the balance shows the chain, each with its cause (CAL-014). Written from "Task 9 in detail".
//!
//! The job worker runs a round when the service starts and every 15 seconds after.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

mod support;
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

fn tql(service: &Service, credential: &str, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .arg("--output")
        .arg("json")
        .output()
        .unwrap();
    let reply = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code().unwrap_or(-1), reply)
}

async fn adjustments(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from control.derivation where adjusts_id is not null")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// Wait for the job's round (every 15 seconds) to have written this many adjustments.
async fn job_until(db: &TestDb, wanted: i64) {
    for _ in 0..300 {
        if adjustments(db).await >= wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!(
        "the job wrote {} adjustments, not {wanted}",
        adjustments(db).await
    );
}

#[tokio::test]
async fn cal_004_015_011_014_the_job_rechecks_and_explain_shows_the_chain() {
    let db = support::fresh().await;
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
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let owner = db.credential("owner").await;
    let service = Service::start(&db);

    let steps: Vec<(Vec<&str>, &str)> = vec![
        (
            vec![
                "account",
                "add",
                "--code",
                "LEAVE-ANNUAL",
                "--name",
                "Annual leave",
                "--kind",
                "quantity",
            ],
            "o1",
        ),
        (
            vec![
                "account",
                "add",
                "--code",
                "BND-ENTITLEMENT",
                "--name",
                "Entitlement",
                "--kind",
                "boundary",
            ],
            "o2",
        ),
        (
            vec![
                "item",
                "add",
                "--code",
                "LEAVE",
                "--name",
                "Leave",
                "--kind",
                "day",
                "--unit",
                "day",
                "--variant",
                "sku=LEAVE-DAY",
            ],
            "o3",
        ),
        (
            vec![
                "field",
                "add",
                "--record-type",
                "party",
                "--name",
                "grade",
                "--data-type",
                "choice",
                "--allowed-values",
                "G1,G2,G3",
            ],
            "o4",
        ),
        (
            vec![
                "field",
                "add",
                "--record-type",
                "party",
                "--name",
                "joined",
                "--data-type",
                "date",
                "--time-kind",
                "fact",
            ],
            "o5",
        ),
        (
            vec![
                "party",
                "add",
                "--code",
                "P-MEI",
                "--kind",
                "person",
                "--name",
                "Mei Lin",
                "--roles",
                "employee",
                "--grade",
                "G2",
                "--joined",
                "2025-03-15",
                "--effective-at",
                "2026-01-01T00:00:00+08:00",
            ],
            "o6",
        ),
        (
            vec![
                "ratetable",
                "define",
                "--code",
                "leave_days",
                "--name",
                "Days of annual leave by grade",
                "--keys",
                "grade:text",
                "--values",
                "days:number",
            ],
            "o7",
        ),
        (
            vec![
                "raterow",
                "set",
                "--table",
                "leave_days",
                "--keys",
                "grade:G2",
                "--values",
                "days:14",
                "--valid-from",
                "2026-01-01",
            ],
            "o8",
        ),
        (
            vec![
                "calculation",
                "define",
                "--code",
                "leave_entitlement",
                "--formula",
                "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 18)",
                "--record-type",
                "party",
                "--fields",
                "grade,joined",
                "--tables",
                "leave_days",
                "--period",
                "year",
                "--output-scale",
                "1",
                "--on-input-change",
                "adjust",
                "--valid-from",
                "2026-01-01",
            ],
            "o9",
        ),
    ];
    for (args, key) in steps {
        let mut args = args.clone();
        args.extend(["--key", key]);
        let (code, reply) = tql(&service, &owner, &args);
        assert_eq!(code, 0, "{args:?}: {reply}");
    }

    let say = |args: &[&str]| tql(&service, &owner, args);
    let (code, reply) = say(&[
        "raterow",
        "set",
        "--table",
        "leave_days",
        "--keys",
        "grade:G3",
        "--values",
        "days:16",
        "--valid-from",
        "2026-01-01",
        "--key",
        "o10",
    ]);
    assert_eq!(code, 0, "{reply}");
    let (code, reply) = say(&[
        "calculation",
        "post",
        "--calculation",
        "leave_entitlement",
        "--for",
        "P-MEI",
        "--as-of",
        // later than today: the practice office's own year
        "2027-01-01",
        "--to",
        "LEAVE-ANNUAL",
        "--from",
        "BND-ENTITLEMENT",
        "--sku",
        "LEAVE-DAY",
        "--key",
        "p1",
    ]);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["result"]["value"], "15.0", "{reply}");

    // CAL-015: the join day corrected; the job's recheck adds one day (two full years by 1 January 2027)
    let (code, reply) = say(&[
        "party",
        "update",
        "--code",
        "P-MEI",
        "--joined",
        "2024-03-15",
        "--key",
        "fix",
    ]);
    assert_eq!(code, 0, "{reply}");
    job_until(&db, 1).await;

    // CAL-004: a G3 from 1 July 2027; January to June 16, July to December 18: 17.0, one more day
    let (code, reply) = say(&[
        "party",
        "update",
        "--code",
        "P-MEI",
        "--grade",
        "G3",
        "--effective-at",
        // later than today: the practice office's own year
        "2027-07-01T00:00:00+08:00",
        "--key",
        "promo",
    ]);
    assert_eq!(code, 0, "{reply}");
    job_until(&db, 2).await;

    // CAL-011: a recheck again writes nothing; its dry run shows the same
    let (code, preview) = say(&["calculation", "recheck", "--dry-run"]);
    assert_eq!(code, 0, "{preview}");
    assert_eq!(
        preview["result"]["values"][0]["done"], "unchanged",
        "{preview}"
    );
    let (code, again) = say(&["calculation", "recheck", "--key", "again"]);
    assert_eq!(code, 0, "{again}");
    assert_eq!(again["result"]["values"][0]["done"], "unchanged", "{again}");
    assert_eq!(adjustments(&db).await, 2);

    // CAL-014: the chain behind the balance, each with its reason
    let (code, explained) = say(&[
        "explain",
        "--account",
        "LEAVE-ANNUAL",
        "--party",
        "P-MEI",
        "--sku",
        "LEAVE-DAY",
    ]);
    assert_eq!(code, 0, "{explained}");
    let result = &explained["result"];
    let values: Vec<&str> = result["chain"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["value"].as_str())
        .collect();
    assert_eq!(values, ["15.0", "1.0", "1.0"], "{explained}");
    assert!(result["chain"][0]["cause"].is_null());
    assert_eq!(result["chain"][1]["cause"]["command"], "party.update");
    assert_eq!(result["chain"][2]["cause"]["command"], "party.update");
    assert_eq!(result["total"], "17.0", "{explained}");
    let (code, balance) = say(&[
        "balance",
        "list",
        "--account",
        "LEAVE-ANNUAL",
        "--party",
        "P-MEI",
    ]);
    assert_eq!(code, 0, "{balance}");
    assert!(balance.to_string().contains("17.0"), "{balance}");
    println!("explain -> {}", result);
    drop(service);
    db.drop().await;
}
