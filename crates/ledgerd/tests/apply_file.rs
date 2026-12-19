//! SIM-006 and `tql apply -f` through the real service (milestone M4, task 9: CLI-012 end to end). Written before the
//! code, from `docs/design/m4-gate-tql.md`, section 9 ("Task 9 in detail").
//!
//! The simulator writes two days of the tiny shop, the setup included, as a file (`ledger-sim tql-file`). Before it is
//! applied, every command it uses is checked against the service's own contract, `tql describe <name> --json`: each
//! flag is an input, and each required input is given (SIM-006). Then the file is applied: each line ends as the answer
//! key says. Then it is applied again: every command replays and nothing is written twice. As in W1-001, no crate
//! depends on another for this: the test runs the programs the workspace builds.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use sqlx::Row;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;

mod support;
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

fn tql(service: &Service, credential: &str, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    let reply = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code().unwrap_or(-1), reply)
}

/// The words a real shell reads from a line.
fn shell_split(line: &str) -> Vec<String> {
    let out = Command::new("bash")
        .args(["-c", "eval \"set -- $1\"; printf '%s\\0' \"$@\"", "split"])
        .arg(line)
        .env_clear()
        .output()
        .unwrap();
    assert!(out.status.success(), "bash could not read {line:?}");
    String::from_utf8(out.stdout)
        .unwrap()
        .split('\0')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0)
}

/// The flag of an input, as `tql` names it: dashes, and the singular for a list of records.
fn flag_of(input: &Value) -> String {
    let name = input["name"].as_str().unwrap().replace('_', "-");
    if input["kind"] == "records" {
        name.strip_suffix('s').map(str::to_string).unwrap_or(name)
    } else {
        name
    }
}

#[tokio::test]
async fn sim_006_and_cli_012_two_days_of_the_shop_as_a_file_applied_twice() {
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

    let written = Command::new(program("ledger-sim"))
        .args([
            "tql-file",
            "--profile",
            "shop-tiny",
            "--seed",
            "7",
            "--days",
            "2",
        ])
        .output()
        .unwrap();
    assert_eq!(
        written.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    let text = String::from_utf8(written.stdout).unwrap();
    let folder = std::env::temp_dir().join(format!("apply-file-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("shop-tiny-7-2.tql");
    std::fs::write(&path, &text).unwrap();

    // what each line must end as: the line number, then the rule that refuses it (none: recorded)
    let mut expected: BTreeMap<i64, Option<String>> = BTreeMap::new();
    let mut lines: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    let mut refused_by: Option<String> = None;
    for (n, line) in text.lines().enumerate() {
        let number = n as i64 + 1;
        if let Some(rule) = line.strip_prefix("# expect: refused by ") {
            refused_by = Some(rule.to_string());
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            expected.insert(number, refused_by.take());
            lines.insert(number, shell_split(line));
        }
    }
    assert!(lines.len() > 20, "the setup and two days: {}", lines.len());
    assert!(
        expected.values().any(Option::is_some),
        "two days hold a refusal"
    );

    // SIM-006: every command the file uses, against the service's own description of it
    let names: BTreeSet<String> = lines
        .values()
        .map(|words| {
            words
                .iter()
                .take_while(|w| !w.starts_with("--"))
                .cloned()
                .collect::<Vec<_>>()
                .join(".")
        })
        .collect();
    let mut described = BTreeMap::new();
    for name in &names {
        let (code, reply) = tql(&service, &owner, &["describe", name, "--json"]);
        assert_eq!(code, 0, "{name} is not a command of the service: {reply}");
        described.insert(
            name.clone(),
            reply["result"]["inputs"].as_array().unwrap().clone(),
        );
    }
    let mut own_fields: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for words in lines.values() {
        if words.len() > 1 && words[0] == "field" && words[1] == "add" {
            let value = |flag: &str| {
                words
                    .iter()
                    .position(|w| w == flag)
                    .and_then(|at| words.get(at + 1))
                    .cloned()
                    .unwrap_or_default()
            };
            own_fields
                .entry(value("--record-type"))
                .or_default()
                .insert(value("--name").replace('_', "-"));
        }
    }
    for (number, words) in &lines {
        let name: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .take_while(|w| !w.starts_with("--"))
            .collect();
        let inputs = &described[&name.join(".")];
        let given: BTreeSet<&str> = words
            .iter()
            .filter_map(|w| w.strip_prefix("--"))
            .filter(|f| !matches!(*f, "key" | "dry-run" | "reason" | "state-token"))
            .collect();
        let mut flags: BTreeSet<String> = inputs.iter().map(flag_of).collect();
        // M5, task 10: a field the file itself adds is an input of its record type's commands from then on, which a
        // description taken before the file runs cannot know
        flags.extend(own_fields.get(name[0]).into_iter().flatten().cloned());
        for flag in &given {
            assert!(
                flags.contains(*flag),
                "line {number}: --{flag} is not an input of {}: {words:?}",
                name.join(".")
            );
        }
        for input in inputs.iter().filter(|i| i["required"] == true) {
            assert!(
                given.contains(flag_of(input).as_str()),
                "line {number}: the required input {} is not given: {words:?}",
                input["name"]
            );
        }
    }

    // applied: each line ends as the answer key says
    let before = events(&db).await;
    let (code, first) = tql(&service, &owner, &["apply", "-f", path.to_str().unwrap()]);
    assert_eq!(code, 2, "the worst outcome is the planted refusal: {first}");
    let report = &first["result"];
    assert_eq!(report["lines"].as_array().unwrap().len(), lines.len());
    for line in report["lines"].as_array().unwrap() {
        let number = line["line"].as_i64().unwrap();
        match &expected[&number] {
            None => assert_eq!(line["exit"], 0, "line {number}: {line}"),
            Some(rule) => {
                assert_eq!(line["exit"], 2, "line {number}: {line}");
                assert_eq!(
                    line["reply"]["error"]["rule"]["id"],
                    rule.as_str(),
                    "line {number}"
                );
            }
        }
    }
    let written_once = events(&db).await;
    assert!(written_once > before);

    // applied again: every command replays, and nothing is written twice
    let (code, again) = tql(&service, &owner, &["apply", "-f", path.to_str().unwrap()]);
    assert_eq!(code, 2, "{again}");
    for (line, earlier) in again["result"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .zip(report["lines"].as_array().unwrap())
    {
        assert_eq!(line["exit"], earlier["exit"], "{line}");
        assert_eq!(line["key"], earlier["key"]);
        if line["exit"] == 0 {
            assert_eq!(line["reply"]["replayed"], true, "{line}");
        }
    }
    assert_eq!(again["result"]["counts"]["done"], 0);
    assert_eq!(events(&db).await, written_once, "nothing written twice");
}
