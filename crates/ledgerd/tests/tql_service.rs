//! `tql` for people and for agents, through the real service (milestone M4, task 8: CLI-010, and CLI-011, 013, 016,
//! 021 end to end). Written before the code, from `docs/design/m4-gate-tql.md`, section 9 ("Task 8 in detail").
//!
//! CLI-010: every command and read of the real registry is reached through `tql` by its words, with placeholder
//! inputs: each answer comes from the service (its correlation id names the command), never from `tql` refusing words
//! or flags it does not know. Commands are sent as previews.

use ledger_api::{InputKind, InputSpec};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use std::path::PathBuf;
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

fn tql(service: &Service, credential: &str, arguments: &[String]) -> (i32, Value) {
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

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}

async fn shop() -> (TestDb, Service, String) {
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

/// A value of each kind that `tql` accepts; the service may still refuse it, which is its own answer.
fn placeholder(spec: &InputSpec) -> Option<String> {
    Some(match spec.kind {
        InputKind::Text | InputKind::Texts => "x".into(),
        InputKind::Code | InputKind::Codes => "X1".into(),
        InputKind::Decimal | InputKind::Integer => "1".into(),
        InputKind::Time => "2026-11-30T09:00:00+08:00".into(),
        InputKind::Date => "2026-11-30".into(),
        InputKind::Choice => spec.choices.first().cloned().unwrap_or_else(|| "x".into()),
        InputKind::Flag => return None,
        InputKind::Pairs => "a:b".into(),
        // of a record that asks for nothing by itself, its first field
        InputKind::Records => spec
            .fields
            .iter()
            .enumerate()
            .filter(|(n, f)| f.required || (*n == 0 && !spec.fields.iter().any(|f| f.required)))
            .map(|(_, f)| {
                format!(
                    "{}={}",
                    f.name,
                    placeholder(f).unwrap_or_else(|| "true".into())
                )
            })
            .collect::<Vec<_>>()
            .join(","),
    })
}

fn flag_of(spec: &InputSpec) -> String {
    let name = spec.name.replace('_', "-");
    match spec.kind {
        InputKind::Records => name.strip_suffix('s').map(str::to_string).unwrap_or(name),
        _ => name,
    }
}

#[tokio::test]
async fn cli_010_every_command_and_read_of_the_registry_is_reached_through_tql() {
    let (db, service, owner) = shop().await;
    // half each: what only the installer runs counts as a guess, and a key that guesses too often rests
    let keys = [owner, db.credential("owner").await];
    let registry = support::registry();
    let all = registry
        .commands
        .iter()
        .map(|c| (c, true))
        .chain(registry.reads.iter().map(|r| (r, false)));
    let mut reached = 0;
    for (info, is_command) in all {
        let mut arguments: Vec<String> = info.name.split('.').map(str::to_string).collect();
        for spec in info.inputs.iter().filter(|s| s.required) {
            arguments.push(format!("--{}", flag_of(spec)));
            if let Some(value) = placeholder(spec) {
                arguments.push(value);
            }
        }
        if is_command {
            arguments.push("--dry-run".into());
        }
        let (code, reply) = tql(&service, &keys[reached % 2], &arguments);
        let correlation = reply["correlation_id"].as_str().unwrap_or_default();
        assert!(
            correlation.starts_with(&format!("{}-", info.name)),
            "{} was not answered by the service (exit {code}): {reply}",
            arguments.join(" ")
        );
        reached += 1;
    }
    assert_eq!(reached, registry.commands.len() + registry.reads.len());
}

#[tokio::test]
async fn describe_status_commands_and_pages_through_the_real_service() {
    let (_db, service, owner) = shop().await;
    // CLI-016
    let (code, listed) = tql(&service, &owner, &words(&["commands", "--json"]));
    assert_eq!(code, 0, "{listed}");
    let names: Vec<&str> = listed["result"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"journal.post") && names.contains(&"event.list"),
        "{names:?}"
    );
    // CLI-011
    let (code, described) = tql(
        &service,
        &owner,
        &words(&["describe", "journal", "post", "--json"]),
    );
    assert_eq!(code, 0, "{described}");
    assert_eq!(described["result"]["permission"]["group"], "group:journal");
    // the core's version and this build's modules' (M8, task 2c)
    assert_eq!(
        described["result"]["registry_version"],
        support::registry_version()
    );
    // CLI-021
    let (code, status) = tql(&service, &owner, &words(&["status", "--json"]));
    assert_eq!(code, 0, "{status}");
    // the newest migration built into the program (M5, task 1b: a fixed number broke with each new migration)
    assert_eq!(
        status["result"]["schema_version"],
        ledger_kernel::migrations().last().unwrap().0
    );
    // CLI-013: 30 events, pages of 10, two fields
    for n in 0..30 {
        let code_name = format!("A{n:02}");
        let (code, reply) = tql(
            &service,
            &owner,
            &words(&[
                "account",
                "add",
                "--code",
                &code_name,
                "--name",
                "An account",
                "--kind",
                "quantity",
            ]),
        );
        assert_eq!(code, 0, "{reply}");
    }
    let mut seqs: Vec<i64> = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..10 {
        let mut arguments = words(&[
            "event",
            "list",
            "--limit",
            "10",
            "--fields",
            "seq,command",
            "--output",
            "json",
        ]);
        if let Some(cursor) = &cursor {
            arguments.extend(words(&["--cursor", cursor]));
        }
        let (code, page) = tql(&service, &owner, &arguments);
        assert_eq!(code, 0, "{page}");
        for event in page["result"]["events"].as_array().unwrap() {
            assert_eq!(event.as_object().unwrap().len(), 2, "two fields: {event}");
            seqs.push(event["seq"].as_i64().unwrap());
        }
        match page["result"]["next_cursor"].as_str() {
            Some(next) => cursor = Some(next.to_string()),
            None => break,
        }
    }
    let expected: Vec<i64> = (seqs[0]..seqs[0] + seqs.len() as i64).collect();
    assert_eq!(seqs, expected, "no gap, no repeat");
    assert!(seqs.len() >= 30);
}
