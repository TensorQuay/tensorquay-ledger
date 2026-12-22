//! The proof end to end of follow-ups (milestone M5, task 7: RUL-014 through the real service): the service is stopped
//! between a command and its follow-up; started again, its job worker runs the follow-up once, and a third start runs
//! it no more. Written before the code is wired into the service, from "Task 7 in detail".
//!
//! The job worker runs a round when the service starts and every 15 seconds after: the command and the stop come well
//! inside the first 15 seconds.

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

async fn text(db: &TestDb, sql: &str) -> String {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

async fn count(db: &TestDb, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn rul_014_a_follow_up_runs_once_after_the_service_comes_back() {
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
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let owner = db.credential("owner").await;

    let first = Service::start(&db);
    for (args, key) in [
        (
            vec![
                "party",
                "add",
                "--code",
                "P-ALICE",
                "--kind",
                "person",
                "--name",
                "Alice Tan",
                "--roles",
                "customer",
            ],
            "k1",
        ),
        (
            vec![
                "field",
                "add",
                "--record-type",
                "party",
                "--name",
                "bank_account",
                "--data-type",
                "text",
                "--field-class",
                "bank",
            ],
            "k2",
        ),
        (
            vec![
                "field",
                "add",
                "--record-type",
                "party",
                "--name",
                "bank_checked",
                "--data-type",
                "text",
            ],
            "k3",
        ),
        (
            vec![
                "rule",
                "set",
                "--code",
                "party.bank-recheck",
                "--applies-to",
                "command:party.update",
                "--effect",
                "follow-up",
                "--condition",
                "changed.any(f, f.class == \"bank\")",
                "--follow-command",
                "party.update",
                "--follow-inputs",
                "code:{code};bank_checked:no",
            ],
            "k4",
        ),
        (
            vec![
                "party",
                "update",
                "--code",
                "P-ALICE",
                "--bank-account",
                "SG-DBS-0001",
            ],
            "k5",
        ),
    ] {
        let mut args = args.clone();
        args.extend(["--key", key]);
        let (code, reply) = tql(&first, &owner, &args);
        assert_eq!(code, 0, "{args:?}: {reply}");
    }
    // stopped before the job's next round: the follow-up waits
    drop(first);
    assert_eq!(
        text(&db, "select status from control.follow_up").await,
        "waiting"
    );
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where idempotency_key like 'follow:%'"
        )
        .await,
        0
    );

    // started again: the round at start runs it
    let second = Service::start(&db);
    let mut status = String::new();
    for _ in 0..100 {
        status = text(&db, "select status from control.follow_up").await;
        if status != "waiting" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let reason = text(&db, "select coalesce(reason, '') from control.follow_up").await;
    assert_eq!(status, "done", "{reason}");
    let (code, reply) = tql(
        &second,
        &owner,
        &["record", "get", "--type", "party", "--code", "P-ALICE"],
    );
    assert_eq!(code, 0, "{reply}");
    assert_eq!(
        reply["result"]["record"]["fields"]["bank_checked"], "no",
        "{reply}"
    );
    drop(second);

    // a third start runs it no more
    let third = Service::start(&db);
    tokio::time::sleep(Duration::from_secs(2)).await;
    drop(third);
    assert_eq!(
        count(
            &db,
            "select count(*) from kernel.event where idempotency_key like 'follow:%'"
        )
        .await,
        1,
        "the follow-up ran once"
    );
}

/// As the first end-to-end run found it (M8): a rule set through `tql` whose follow-up it matches itself, and rounds of the
/// job: one follow-up, and no more.
#[tokio::test]
async fn a_follow_up_does_not_set_itself_off_again() {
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
    assert!(init.status.success());
    let owner = db.credential("owner").await;
    let service = Service::start(&db);
    for (n, line) in [
        "item add --code LACE --name Lace --variant sku=LACE-3",
        "rule set --code thank --applies-to command:externalid.map --effect follow-up --condition true \
         --follow-command externalid.map --follow-inputs source:copy;external_id:F-1;type:variant;code:LACE-3",
        "externalid map --source webshop --external-id V-78 --type variant --code LACE-3",
    ]
    .iter()
    .enumerate()
    {
        let key = format!("k{n}");
        let mut words: Vec<&str> = line.split_whitespace().collect();
        words.extend(["--key", &key]);
        let (code, reply) = tql(&service, &owner, &words);
        assert_eq!(code, 0, "{line}: {reply}");
    }
    for _ in 0..4 {
        let round = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(["job", "run", "follow-up"])
            .env_clear()
            .envs(db.env(Role::App))
            .output()
            .unwrap();
        assert!(
            round.status.success(),
            "{}",
            String::from_utf8_lossy(&round.stderr)
        );
    }
    let ran = "select count(*) from kernel.event where idempotency_key like 'follow:%'";
    assert_eq!(count(&db, ran).await, 1);
    assert_eq!(
        count(
            &db,
            "select count(*) from control.follow_up where status = 'waiting'"
        )
        .await,
        0
    );
}
