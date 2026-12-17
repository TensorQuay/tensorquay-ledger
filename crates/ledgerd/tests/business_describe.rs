//! `business.describe` through the running service: `tql business describe` and the MCP tool `business_describe`
//! (milestone M7, task 9f; design `m7-shared-services.md`, "Task 9f in detail"). The read's own promises are the
//! gate's tests (`crates/ledger-gate/tests/business_describe.rs`, SET-024); here, that both ways in reach it and give
//! the same answer.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

mod support;
use support::{Service, service_command};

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

fn tql(service: &Service, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &service.credential)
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

/// One JSON-RPC request to `/mcp` as the service's credential: the reply's `result`.
fn mcp(service: &Service, method: &str, params: Value) -> Value {
    let address = service.url.trim_start_matches("http://");
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {}\r\n\
         Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n\r\n",
        service.credential,
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    let (_, text) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    serde_json::from_str::<Value>(text).unwrap_or(Value::Null)["result"].clone()
}

#[tokio::test]
async fn tql_and_mcp_reach_business_describe_and_give_the_same_answer() {
    let db = TestDb::fresh().await;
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
    let mut service = Service::start_from(service_command(&db), Stdio::null());
    service.credential = db.credential("owner").await;
    let (code, said) = tql(&service, &["setup", "--answers", &fixture("setup.toml")]);
    assert_eq!(code, 0, "{said}");

    // tql: the service answers, not tql
    let (code, said) = tql(&service, &["business", "describe"]);
    assert_eq!(code, 0, "{said}");
    assert!(
        said["correlation_id"]
            .as_str()
            .is_some_and(|id| id.starts_with("business.describe-")),
        "{said}"
    );
    let answer = &said["result"];
    assert_eq!(answer["business"]["name"], json!("Bugis Shoes"), "{said}");
    let money: Vec<&str> = answer["accounts"]["money"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["code"].as_str())
        .collect();
    assert!(money.contains(&"CASH"), "{said}");
    assert!(
        answer["may"]
            .as_array()
            .is_some_and(|may| may.iter().any(|m| m["name"] == json!("rule.set"))),
        "the owner may set rules: {said}"
    );

    // MCP: the tool is listed, and its answer is tql's
    let tools = mcp(&service, "tools/list", json!({}));
    assert!(
        tools["tools"]
            .as_array()
            .is_some_and(|all| all.iter().any(|t| t["name"] == json!("business_describe"))),
        "{tools}"
    );
    let called = mcp(
        &service,
        "tools/call",
        json!({"name": "business_describe", "arguments": {}}),
    );
    assert_eq!(called["isError"], json!(false), "{called}");
    assert_eq!(
        called["structuredContent"]["result"], *answer,
        "MCP's answer is tql's"
    );
}
