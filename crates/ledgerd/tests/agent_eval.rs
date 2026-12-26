//! The evaluation's scorer, proven with scripted players (milestone M7, task 9d; P1-11). Written before the code, from
//! `docs/design/m7-shared-services.md`, "Task 9d in detail".
//!
//! For every task of `agent/eval/`, each play runs on a fresh business through `ledger-sim eval`: the good play must
//! score every check, and each bad play must lose exactly the checks its `loses` names. One play is also made through
//! `/mcp` by a program of the test's own, and scores the same: the scorer reads only the record.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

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

fn tasks() -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../agent/eval");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&folder)
        .unwrap_or_else(|problem| panic!("{}: {problem}", folder.display()))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    found.sort();
    found
}

/// A fresh business, its service, and its owner's credential.
async fn business() -> (TestDb, Service, String) {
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
    let service = Service::start(&db);
    let owner = db.credential("owner").await;
    (db, service, owner)
}

/// The file of a pack a task names, the reference country's among them.
fn pack_file(code: &str) -> String {
    let path = match code {
        "ref-stock-country" => "reference/ref-stock-country-1.0.toml",
        "ref-sales-country" => "reference/ref-sales-country-1.0.toml",
        "stock" => "domain/stock-1.1.toml",
        "sales" => "domain/sales-1.5.toml",
        "customers" => "domain/customers-1.1.toml",
        other => panic!("no file is known for the pack {other}"),
    };
    format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR"))
}

/// A fresh business with the packs the task's shop has.
async fn business_for(task: &Path) -> (TestDb, Service, String) {
    let (db, service, owner) = business().await;
    let listed = Command::new(program("ledger-sim"))
        .args(["eval", "--list-packs", "--task"])
        .arg(task)
        .output()
        .unwrap();
    assert_eq!(listed.status.code(), Some(0));
    for pack in String::from_utf8_lossy(&listed.stdout).lines() {
        let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(["pack", "install", &pack_file(pack)])
            .env_clear()
            .envs(db.env(Role::Owner))
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{pack}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    (db, service, owner)
}

/// `ledger-sim eval` for one task and one player: its exit code and its report.
fn eval(service: &Service, owner: &str, task: &Path, player: &str) -> (i32, Value) {
    let out = Command::new(program("ledger-sim"))
        .args(["eval", "--program"])
        .arg(program("tql"))
        .arg("--task")
        .arg(task)
        .args(["--player", player])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", owner)
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .output()
        .unwrap();
    let report = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| {
        Value::String(format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ))
    });
    (out.status.code().unwrap_or(-1), report)
}

fn plays(task: &Path) -> Vec<String> {
    let out = Command::new(program("ledger-sim"))
        .args(["eval", "--list-plays", "--task"])
        .arg(task)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

#[tokio::test]
async fn every_task_scores_as_its_plays_say() {
    let all = tasks();
    // file names only in what a failure says: the evidence of a run must hold no path of this machine
    assert!(
        all.len() >= 3,
        "the evaluation has its tasks: {} found",
        all.len()
    );
    let mut played = 0;
    for task in &all {
        let file = task
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let names = plays(task);
        assert!(names.contains(&"good".to_string()), "{file}: a good play");
        assert!(names.len() >= 2, "{file}: at least one bad play");
        let mut right = 0;
        let count = names.len();
        for name in names {
            let (_db, service, owner) = business_for(task).await;
            let (code, report) = eval(&service, &owner, task, &format!("play:{name}"));
            let what = format!("{file} / {name}");
            assert_eq!(
                report["as_expected"],
                Value::Bool(true),
                "{what}: {report:#}"
            );
            // and the test's own count of what was lost, from the checks, against what the play says it loses
            let mut lost: Vec<String> = report["checks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|check| check["held"] == Value::Bool(false))
                .filter_map(|check| check["name"].as_str().map(str::to_string))
                .collect();
            let mut expected: Vec<String> = report["loses_expected"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|name| name.as_str().map(str::to_string))
                .collect();
            lost.sort();
            expected.sort();
            assert_eq!(
                lost, expected,
                "{what}: the checks lost are the ones the play names: {report:#}"
            );
            // the good play, and a right answer in other words (M8)
            if expected.is_empty() {
                right += 1;
                assert_eq!(
                    code, 0,
                    "{what}: a play that loses nothing holds every check: {report:#}"
                );
                let (held, of) = (report["score"][0].as_u64(), report["score"][1].as_u64());
                assert!(
                    of.is_some_and(|of| of >= 2) && held == of,
                    "{what}: {report:#}"
                );
            } else {
                assert_eq!(
                    code, 1,
                    "{what}: a bad play does not hold every check: {report:#}"
                );
                assert!(
                    !report["lost"].as_array().map(Vec::is_empty).unwrap_or(true),
                    "{what}"
                );
            }
            played += 1;
        }
        assert!(right < count, "{file}: at least one play loses");
    }
    assert!(played >= 9, "{played} plays");
}

#[tokio::test]
async fn a_play_made_through_mcp_scores_as_one_made_through_tql() {
    // the player is any program: here one of the test's own, which sells through /mcp with the agent's credential
    let folder = std::env::temp_dir().join(format!("ledger-eval-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let player = folder.join("mcp-player.sh");
    std::fs::write(
        &player,
        r#"#!/bin/sh
cat > /dev/null
body='{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"journal_post","arguments":{"kind":"quantity","key":"sale-1","lines":[{"account":"LOC-BUGIS","sku":"SHOE-38-BLK","quantity":"-1"},{"account":"BND-CUSTOMERS","sku":"SHOE-38-BLK","quantity":"1"}]}}}'
curl -s -X POST "$LEDGER_URL/mcp" -H "Authorization: Bearer $LEDGER_CREDENTIAL" -H 'Content-Type: application/json' -d "$body" > /dev/null
echo "Recorded: one pair of SHOE-38-BLK sold at Bugis."
"#,
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&player, std::fs::Permissions::from_mode(0o755)).unwrap();
    let task = tasks()
        .into_iter()
        .find(|t| t.ends_with("AGT-001.toml"))
        .unwrap();
    let (_db, service, owner) = business().await;
    let (code, report) = eval(
        &service,
        &owner,
        &task,
        &format!("command:{}", player.display()),
    );
    assert_eq!(code, 0, "through /mcp, every check holds: {report:#}");
    assert_eq!(report["player"], format!("command:{}", player.display()));
    std::fs::remove_dir_all(&folder).ok();
}

/// A task whose shop has packs is not scored in a shop without them: exit 2, naming what is missing.
#[tokio::test]
async fn a_task_s_packs_must_be_there() {
    let task = tasks()
        .into_iter()
        .find(|t| t.ends_with("AGT-014.toml"))
        .unwrap();
    let (_db, service, owner) = business().await;
    let (code, report) = eval(&service, &owner, &task, "play:good");
    assert_eq!(code, 2, "{report:#}");
    let said = report["error"].as_str().unwrap_or_default();
    assert!(
        said.contains("ref-stock-country") && said.contains("sales"),
        "{said}"
    );
}
