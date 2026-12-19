//! Who may export, the time limit and MCP, through `tql` and the running service (milestone M7, task 8e: EXD-009, the
//! rest of EXD-010 and of EXD-011). Written before any change, from `docs/design/m7-shared-services.md`, "Task 8e: what
//! reading the code settled".
//!
//! As these tests use them:
//!   tql export entries --from <day> --to <day> --file <path>, as the person whose credential it is: what they may read.
//!   tql export records party --file <path>: the parties file; its answer's `withheld` names each field a class kept out.
//!   tools/call export_entries over /mcp: the same file answer (`bytes` base64, `digest`, `hash_alg`).

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

mod support;
use support::{Service, service_command};

const DAY: &str = "2026-12-14";

fn fixture(name: &str) -> String {
    format!(
        "{}/../tql/tests/fixtures/setup/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

/// A folder of the test's own, for its files.
fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "ledger-export-access-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|time| time.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

/// `tql` as the holder of `credential`: its exit code and what it said.
fn tql_as(service: &Service, credential: &str, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .arg("--output")
        .arg("json")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
    )
}

fn tql_ok(service: &Service, arguments: &[&str]) -> Value {
    let (code, said) = tql_as(service, &service.credential, arguments);
    assert_eq!(code, 0, "{arguments:?}: {said}");
    said["result"].clone()
}

/// The business of SET-012, set up from its answers, its service started by `command` (the tests' own settings).
async fn business_with(db: &TestDb, settings: &[(&str, &str)]) -> Service {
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
    let mut command = service_command(db);
    for (name, value) in settings {
        command.env(name, value);
    }
    let mut service = Service::start_from(command, Stdio::null());
    service.credential = db.credential("owner").await;
    tql_ok(&service, &["setup", "--answers", &fixture("setup.toml")]);
    service
}

/// A taking from CASH to SALES on the day, at a unit (none: the whole business's).
fn taking(service: &Service, key: &str, time: &str, minor: i64, unit: Option<&str>) {
    let at = format!("{DAY}T{time}+08:00");
    let cash = format!("account=CASH,currency=SGD,amount_minor={minor}");
    let sales = format!("account=SALES,currency=SGD,amount_minor={}", -minor);
    let mut words = vec![
        "journal",
        "post",
        "--kind",
        "money",
        "--effective-at",
        &at,
        "--line",
        &cash,
        "--line",
        &sales,
        "--reason",
        "Counter sale",
        "--key",
        key,
    ];
    if let Some(unit) = unit {
        words.extend(["--unit", unit]);
    }
    tql_ok(service, &words);
}

/// `export entries` for the day as the holder of `credential`, into `here/name`: exit code, what it said, the file.
fn export_as(
    service: &Service,
    credential: &str,
    here: &Path,
    name: &str,
) -> (i32, Value, Option<String>) {
    let path = here.join(name);
    let (code, said) = tql_as(
        service,
        credential,
        &[
            "export",
            "entries",
            "--from",
            DAY,
            "--to",
            DAY,
            "--file",
            path.to_str().unwrap(),
        ],
    );
    (code, said, std::fs::read_to_string(&path).ok())
}

/// A CSV file's header and the values of one column, by name (the files here hold no quoted comma or line break).
fn column(text: &str, name: &str) -> Vec<String> {
    let mut lines = text.split("\r\n").filter(|line| !line.is_empty());
    let header: Vec<&str> = lines.next().unwrap_or_default().split(',').collect();
    let at = header
        .iter()
        .position(|h| *h == name)
        .unwrap_or_else(|| panic!("no column {name}: {header:?}"));
    lines
        .map(|line| line.split(',').nth(at).unwrap_or_default().to_string())
        .collect()
}

fn header(text: &str) -> Vec<String> {
    text.split("\r\n")
        .next()
        .unwrap_or_default()
        .split(',')
        .map(str::to_string)
        .collect()
}

#[tokio::test]
async fn exd_009_each_exports_what_they_may_read() {
    let db = support::fresh().await;
    let service = business_with(&db, &[]).await;
    tql_ok(
        &service,
        &[
            "unit", "add", "--code", "ORCHARD", "--name", "Orchard", "--key", "u1",
        ],
    );
    taking(&service, "t-bugis-1", "10:00:00", 12000, Some("BUGIS"));
    taking(&service, "t-bugis-2", "11:00:00", 4550, Some("BUGIS"));
    taking(&service, "t-orchard", "12:00:00", 9900, Some("ORCHARD"));
    tql_ok(
        &service,
        &[
            "party",
            "add",
            "--code",
            "CHAN",
            "--kind",
            "person",
            "--name",
            "Chan Tai Man",
            "--phone",
            "+65 9000 2468",
            "--roles",
            "customer",
            "--key",
            "p1",
        ],
    );
    for (code, role, unit) in [
        ("sam", "staff", "BUGIS"),
        ("mgr", "manager", "BUGIS"),
        ("acc", "accountant", "ROOT"),
    ] {
        tql_ok(
            &service,
            &[
                "actor",
                "add",
                "--code",
                code,
                "--kind",
                "person",
                "--key",
                &format!("a-{code}"),
            ],
        );
        tql_ok(
            &service,
            &[
                "role",
                "grant",
                "--actor",
                code,
                "--role",
                role,
                "--units",
                unit,
                "--key",
                &format!("g-{code}"),
            ],
        );
    }
    let here = folder("009");

    // staff: refused, and no file
    let sam = db.credential("sam").await;
    let (code, said, file) = export_as(&service, &sam, &here, "sam.csv");
    assert_eq!(code, 5, "{said}");
    assert!(file.is_none(), "no file for staff");

    // the manager at Bugis: Bugis's lines only
    let mgr = db.credential("mgr").await;
    let (code, said, file) = export_as(&service, &mgr, &here, "mgr.csv");
    assert_eq!(code, 0, "{said}");
    let file = file.expect("the manager's file");
    let units = column(&file, "unit");
    assert_eq!(
        units.len(),
        4,
        "two takings at Bugis, two lines each: {file}"
    );
    assert!(units.iter().all(|u| u == "BUGIS"), "{file}");

    // the accountant: both units
    let acc = db.credential("acc").await;
    let (code, said, file) = export_as(&service, &acc, &here, "acc.csv");
    assert_eq!(code, 0, "{said}");
    let file = file.expect("the accountant's file");
    let mut units = column(&file, "unit");
    units.sort();
    units.dedup();
    assert_eq!(units, ["BUGIS", "ORCHARD"], "{file}");
    assert_eq!(column(&file, "unit").len(), 6, "{file}");

    // the accountant's parties file: no name, phone or email column; the answer names them with their class
    let path = here.join("parties.csv");
    let (code, said) = tql_as(
        &service,
        &acc,
        &[
            "export",
            "records",
            "party",
            "--file",
            path.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{said}");
    let parties = std::fs::read_to_string(&path).unwrap();
    let columns = header(&parties);
    for personal in ["name", "phone", "email"] {
        assert!(
            !columns.contains(&personal.to_string()),
            "{personal}: {columns:?}"
        );
        assert!(
            said["result"]["withheld"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|w| w["field"] == personal && w["class"] == "personal"),
            "{personal} withheld with its class: {said}"
        );
    }
    assert!(parties.contains("CHAN"), "the party by its code: {parties}");
    assert!(
        !parties.contains("Chan Tai Man") && !parties.contains("2468"),
        "{parties}"
    );
    // the owner's has them
    let path = here.join("owner-parties.csv");
    tql_ok(
        &service,
        &[
            "export",
            "records",
            "party",
            "--file",
            path.to_str().unwrap(),
        ],
    );
    let owners = std::fs::read_to_string(&path).unwrap();
    assert!(
        owners.contains("Chan Tai Man") && owners.contains("+65 9000 2468"),
        "{owners}"
    );
}

#[tokio::test]
async fn a_file_read_past_the_time_limit_is_an_error_and_writes_no_file() {
    let db = support::fresh().await;
    let service = business_with(&db, &[("LEDGER_STATEMENT_TIMEOUT", "150ms")]).await;
    taking(&service, "t1", "10:00:00", 12000, Some("BUGIS"));
    taking(&service, "t2", "11:00:00", 4550, Some("BUGIS"));
    let here = folder("slow");
    // the same file is made at once before the read is slowed
    let (code, said, file) = export_as(&service, &service.credential, &here, "fast.csv");
    assert_eq!(code, 0, "{said}");
    assert!(file.is_some());
    // each entry read sleeps a tenth of a second: the read passes its limit of 150 milliseconds
    sqlx::query(
        "create policy test_slow on kernel.entry as restrictive for select to ledger_app \
         using (pg_sleep(0.1) is not null)",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let (code, said, file) = export_as(&service, &service.credential, &here, "slow.csv");
    assert_eq!(code, 1, "an error that may be retried: {said}");
    let message = said["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("time limit"), "{said}");
    assert!(file.is_none(), "no file: {said}");
}

/// One `tools/call` over `/mcp` as the holder of `credential`: the tool's result.
fn mcp_call(service: &Service, credential: &str, tool: &str, arguments: Value) -> Value {
    let address = service.url.trim_start_matches("http://");
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                      "params": {"name": tool, "arguments": arguments}})
    .to_string();
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {credential}\r\n\
         Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    let (_, text) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let reply: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    reply["result"].clone()
}

#[tokio::test]
async fn exd_011_mcp_gives_the_bytes_tql_wrote() {
    let db = support::fresh().await;
    let service = business_with(&db, &[]).await;
    taking(&service, "t1", "10:00:00", 12000, Some("BUGIS"));
    taking(&service, "t2", "11:00:00", 4550, None);
    let here = folder("011");
    let path = here.join("day.csv");
    let wrote = tql_ok(
        &service,
        &[
            "export",
            "entries",
            "--from",
            DAY,
            "--to",
            DAY,
            "--file",
            path.to_str().unwrap(),
        ],
    );
    let bytes = std::fs::read(&path).unwrap();
    let result = mcp_call(
        &service,
        &service.credential,
        "export_entries",
        json!({"from": DAY, "to": DAY}),
    );
    assert_eq!(result["isError"], false, "{result}");
    let file = &result["structuredContent"]["result"]["file"];
    assert_eq!(file["hash_alg"], "sha512", "{result}");
    assert_eq!(file["digest"], wrote["digest"], "the digest tql checked");
    let answer: ledger_api::file::FileAnswer = serde_json::from_value(file.clone()).unwrap();
    assert_eq!(
        answer.checked_bytes().expect("its bytes are its digest"),
        bytes,
        "MCP's bytes are the file tql wrote"
    );
}
