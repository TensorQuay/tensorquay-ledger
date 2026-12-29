//! Tests of `ledgerd serve` (milestone M1, task 6, case GAT-026): the real program, on a database of its own, spoken
//! to over plain HTTP. Written before the code.
//!
//! The service, as these tests use it:
//!   `ledgerd serve` reads `LEDGER_LISTEN` (an address of this machine and a port; port 0 lets the system choose)
//!   and the service role's database settings, prints `listening on <address>` on its first line, and stops cleanly
//!   on SIGTERM. Any address beyond this machine is refused at start (exit 78).
//!   POST /v1/commands/{name}[?dry_run=true] with an Idempotency-Key; GET /v1/reads/{name}; GET /v1/commands;
//!   GET /v1/health. Every reply, whatever happens, is the envelope.

mod support;

use ledger_api::{Reply, ReplyKind};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

/// The owner's credential of each running service, by its address: every request of these tests carries it (M3).
static CREDENTIALS: Mutex<Option<HashMap<SocketAddr, String>>> = Mutex::new(None);

/// One request of GAT-026: what it is, the method, the path, the headers and the body.
type Case<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str)], &'a str);

struct Service {
    child: Child,
    address: SocketAddr,
    /// The only pipe to the service's input; the test holds it (M5, task 1).
    input: Option<ChildStdin>,
}

impl Service {
    /// Start `ledgerd serve` on a port the system chooses, with the business of a fresh test database.
    async fn start(db: &TestDb) -> Self {
        Self::start_with(db, &[]).await
    }

    /// The same, with settings of its own (M4, task 7).
    async fn start_with(db: &TestDb, settings: &[(&str, &str)]) -> Self {
        Self::launch(db, settings, true).await
    }

    /// Without `LEDGER_STOP_WITH_STDIN`: only for the test that shows the input is then ignored (M5, task 1).
    async fn start_without_the_stop_setting(db: &TestDb) -> Self {
        Self::launch(db, &[], false).await
    }

    /// Every test service stops when its test ends, however it ends (M5, task 1), unless told otherwise.
    async fn launch(db: &TestDb, settings: &[(&str, &str)], stop_with_input: bool) -> Self {
        sqlx::query(
            "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore')",
        )
        .execute(&db.owner)
        .await
        .unwrap();
        sqlx::query(
            "insert into foundation.actor (business_id, code, kind) \
             select id, 'owner', 'person' from foundation.business",
        )
        .execute(&db.owner)
        .await
        .unwrap();
        // the command of every test service (the jobs of every tick only: M6, the correction of 7 December 2026)
        let mut command = support::service_command(db);
        if !stop_with_input {
            command.env_remove("LEDGER_STOP_WITH_STDIN");
        }
        let mut child = command
            .envs(settings.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("ledgerd starts");
        let input = child.stdin.take();
        let mut first = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut first)
            .unwrap();
        let address = first
            .trim()
            .strip_prefix("listening on ")
            .unwrap_or_else(|| panic!("the first line names the address: {first:?}"))
            .parse()
            .unwrap();
        let credential = db.credential("owner").await;
        CREDENTIALS
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(address, credential);
        Self {
            child,
            address,
            input,
        }
    }

    /// Wait for it to stop by itself, up to `limit`, and return its exit code; stop it if it has not (M5, task 1).
    fn stopped_by_itself_within(&mut self, limit: Duration) -> Option<i32> {
        let tries = limit.as_millis() / 100;
        for _ in 0..tries {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.child.kill().ok();
        self.child.wait().ok();
        None
    }

    /// What it wrote to its error output, once it has stopped.
    fn said(&mut self) -> String {
        let mut said = String::new();
        if let Some(mut err) = self.child.stderr.take() {
            err.read_to_string(&mut said).ok();
        }
        said
    }

    /// Stop it the way a system service manager does, and return its exit code.
    fn stop(mut self) -> Option<i32> {
        Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .unwrap();
        for _ in 0..50 {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.child.kill().ok();
        None
    }
}

/// A test that lets go of its service stops it, however the test ends (M5, the correction to task 1 of 7 December
/// 2026). After `stop()` or a stop by itself there is nothing left to stop.
impl Drop for Service {
    fn drop(&mut self) {
        let gone = self.child.kill().and_then(|()| self.child.wait());
        gone.ok();
    }
}

/// One HTTP/1.1 request, by hand, with the owner's credential: (status, body).
fn http(
    address: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String) {
    let credential = CREDENTIALS
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|all| all.get(&address).cloned());
    http_as(address, method, path, headers, body, credential.as_deref())
}

/// One HTTP/1.1 request, by hand, with the credential given, or none: (status, body).
fn http_as(
    address: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
    credential: Option<&str>,
) -> (u16, String) {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(5)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(credential) = credential {
        request.push_str(&format!("Authorization: Bearer {credential}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    (status, body.to_string())
}

fn post(address: SocketAddr, path: &str, key: Option<&str>, body: Value) -> (u16, Reply) {
    let mut headers = vec![("Content-Type", "application/json")];
    if let Some(key) = key {
        headers.push(("Idempotency-Key", key));
    }
    let (status, text) = http(address, "POST", path, &headers, &body.to_string());
    (
        status,
        Reply::from_json(&text).unwrap_or_else(|problem| panic!("{problem}: {text}")),
    )
}

fn get(address: SocketAddr, path: &str) -> (u16, Reply) {
    let (status, text) = http(address, "GET", path, &[], "");
    (
        status,
        Reply::from_json(&text).unwrap_or_else(|problem| panic!("{problem}: {text}")),
    )
}

fn account(code: &str) -> Value {
    json!({"inputs": {"code": code, "name": code, "kind": "quantity"}})
}

#[tokio::test]
async fn health_says_the_service_and_its_database_are_there() {
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    let (status, reply) = get(service.address, "/v1/health");
    assert_eq!(status, 200);
    assert!(reply.is_ok(), "{reply:?}");
    assert_eq!(reply.result_value().unwrap()["database"], "up");
    assert_eq!(service.stop(), Some(0), "SIGTERM stops it cleanly");
}

#[tokio::test]
async fn the_registry_is_served() {
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    let (status, reply) = get(service.address, "/v1/commands");
    assert_eq!(status, 200);
    let registry = reply.result_value().unwrap();
    assert!(registry["version"].is_string(), "{registry}");
    let names: Vec<&str> = registry["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|command| command["name"].as_str().unwrap())
        .collect();
    // the core's commands, in their order, then the modules' (M8, task 4: stock brings the first)
    let core = [
        "account.add",
        "item.add",
        "item.update",
        "variant.add",
        "variant.close",
        "externalid.map",
        "journal.post",
        "party.add",
        "party.update",
        "hold.post",
        "hold.void",
        "document.move",
        "event.reverse",
        "party.redact",
        "party.merge",
        "unit.add",
        "unit.update",
        "unit.move",
        "unit.close",
        "dimension.define",
        "dimension.retire",
        "dimvalue.add",
        "dimvalue.update",
        "dimvalue.close",
        "actor.add",
        "actor.disable",
        "credential.issue",
        "credential.revoke",
        "role.add",
        "permission.set",
        "role.grant",
        "role.revoke",
        "rule.set",
        "rule.retire",
        "approval.approve",
        "approval.reject",
        "approval.expire",
        "field.add",
        "field.rename",
        "field.retire",
        "field.restore",
        "field.update",
        "followup.close",
        "reconcile.report",
        "audit.checkpoint",
        "ratetable.define",
        "raterow.set",
        "calculation.define",
        "calculation.retire",
        "calculation.post",
        "calculation.recheck",
        "task.close",
        "pack.begin",
        "pack.finish",
        "rule.install",
        "pack.retire",
        "pack.release",
        "rule.uninstall",
        "subject.install",
        "subject.retire",
        "measure.define",
        "measure.retire",
        "measure.install",
        "measure.uninstall",
        "report.save",
        "report.retire",
        "import.upload",
        "import.map",
        "import.preview",
        "import.apply",
        "import.cancel",
        "import.close",
        "profile.apply",
        "signin.enrol",
        "signin.revoke",
        "credential.connect",
        "doctype.define",
        "doctype.retire",
        "linkkind.define",
        "linkkind.retire",
        "taxcode.define",
        "taxcode.retire",
        "template.define",
        "template.retire",
        "taxreturn.define",
        "taxreturn.retire",
        "setting.define",
        "setting.retire",
        "setting.set",
        "setting.unset",
        "credential.takeback",
        "key.report",
        "unit.open",
    ];
    assert_eq!(names[..core.len().min(names.len())], core);
    let core_names: Vec<String> = ledger_gate::registry()
        .commands
        .iter()
        .map(|c| c.name.clone())
        .collect();
    let modules: Vec<String> = support::registry()
        .commands
        .iter()
        .map(|c| c.name.clone())
        .filter(|name| !core_names.contains(name))
        .collect();
    assert_eq!(names[core.len().min(names.len())..], modules);
    service.stop();
}

#[tokio::test]
async fn a_command_its_preview_and_a_read_over_http() {
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    let (status, preview) = post(
        service.address,
        "/v1/commands/account.add?dry_run=true",
        Some("a1"),
        account("LOC-BUGIS"),
    );
    assert_eq!(
        (status, preview.kind()),
        (200, ReplyKind::Preview),
        "{preview:?}"
    );
    let (status, done) = post(
        service.address,
        "/v1/commands/account.add",
        Some("a1"),
        account("LOC-BUGIS"),
    );
    assert_eq!((status, done.kind()), (200, ReplyKind::Result), "{done:?}");
    assert_eq!(done.idempotency_key(), Some("a1"));
    let (_, again) = post(
        service.address,
        "/v1/commands/account.add",
        Some("a1"),
        account("LOC-BUGIS"),
    );
    assert!(again.is_replayed(), "{again:?}");
    // a preview writes nothing and needs no key; a commit does (section 6)
    let (status, keyless) = post(
        service.address,
        "/v1/commands/account.add?dry_run=true",
        None,
        account("LOC-X"),
    );
    assert_eq!(
        (status, keyless.kind()),
        (200, ReplyKind::Preview),
        "{keyless:?}"
    );
    let (status, hash) = get(service.address, "/v1/reads/state.hash");
    assert_eq!(status, 200);
    assert_eq!(
        hash.result_value().unwrap()["seq"],
        1,
        "one event: the preview and the replay wrote nothing"
    );
    let (status, balances) = get(service.address, "/v1/reads/balance.list?account=LOC-BUGIS");
    assert_eq!(status, 200, "{balances:?}");
    assert!(balances.result_value().unwrap()["balances"].is_array());
    service.stop();
}

#[tokio::test]
async fn each_outcome_has_its_http_status() {
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    let at = service.address;
    post(at, "/v1/commands/account.add", Some("a1"), account("A1"));
    // a conflict: the key again, other inputs
    let (status, reply) = post(at, "/v1/commands/account.add", Some("a1"), account("A2"));
    assert_eq!((status, reply.exit_code()), (409, 6), "{reply:?}");
    // invalid: no key
    let (status, reply) = post(at, "/v1/commands/account.add", None, account("A3"));
    assert_eq!((status, reply.exit_code()), (400, 4), "{reply:?}");
    assert!(
        reply
            .error_body()
            .unwrap()
            .message
            .contains("Idempotency-Key")
    );
    // refused by a rule: the same code twice under two keys
    let (status, reply) = post(at, "/v1/commands/account.add", Some("a4"), account("A1"));
    assert_eq!((status, reply.exit_code()), (422, 2), "{reply:?}");
    assert_eq!(
        reply.error_body().unwrap().rule.as_ref().unwrap().id,
        "record.code-unique"
    );
    service.stop();
}

#[tokio::test]
async fn gat_026_every_reply_is_the_envelope() {
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    let at = service.address;
    let json = [("Content-Type", "application/json")];
    let keyed = [
        ("Content-Type", "application/json"),
        ("Idempotency-Key", "k"),
    ];
    let cases: Vec<Case> = vec![
        ("health", "GET", "/v1/health", &[], ""),
        ("registry", "GET", "/v1/commands", &[], ""),
        ("a read", "GET", "/v1/reads/state.hash", &[], ""),
        ("an unknown read", "GET", "/v1/reads/nothing.here", &[], ""),
        ("an unknown path", "GET", "/v2/elsewhere", &[], ""),
        ("a wrong method", "DELETE", "/v1/commands", &[], ""),
        (
            "an unknown command",
            "POST",
            "/v1/commands/nothing.do",
            &keyed,
            "{\"inputs\":{}}",
        ),
        (
            "a body that is not JSON",
            "POST",
            "/v1/commands/account.add",
            &keyed,
            "{not json",
        ),
        (
            "a body with an unknown field",
            "POST",
            "/v1/commands/account.add",
            &keyed,
            "{\"inputs\":{},\"extra\":1}",
        ),
        ("no body", "POST", "/v1/commands/account.add", &json, ""),
        (
            "a dry run that is not true or false",
            "POST",
            "/v1/commands/account.add?dry_run=maybe",
            &keyed,
            "{\"inputs\":{}}",
        ),
    ];
    for (what, method, path, headers, body) in cases {
        let (status, text) = http(at, method, path, headers, body);
        let envelope: Value = serde_json::from_str(&text)
            .unwrap_or_else(|_| panic!("{what}: not JSON: {status} {text}"));
        for field in ["ok", "type", "schema_version", "correlation_id"] {
            assert!(
                envelope.get(field).is_some(),
                "{what}: no {field}: {status} {text}"
            );
        }
        let reply =
            Reply::from_json(&text).unwrap_or_else(|problem| panic!("{what}: {problem}: {text}"));
        assert_eq!(
            reply.is_ok(),
            (200..300).contains(&status),
            "{what}: ok agrees with {status}"
        );
        if !reply.is_ok() {
            assert!(
                !reply.error_body().unwrap().message.is_empty(),
                "{what}: says what went wrong"
            );
        }
    }
    service.stop();
}

#[tokio::test]
async fn an_address_beyond_this_machine_is_refused_at_start() {
    let db = support::fresh().await;
    for address in ["0.0.0.0:0", "[::]:0", "192.0.2.10:0", "localhost:0"] {
        let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .arg("serve")
            .env_clear()
            .envs(db.env(Role::App))
            .env("LEDGER_LISTEN", address)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(78), "{address}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.contains("this machine"), "{address}: {said}");
    }
}

#[tokio::test]
async fn the_container_form_is_refused_on_a_machine() {
    assert!(
        !std::path::Path::new("/.dockerenv").exists()
            && !std::path::Path::new("/run/.containerenv").exists(),
        "these tests run on a machine, not in a container"
    );
    let db = support::fresh().await;
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .arg("serve")
        .env_clear()
        .envs(db.env(Role::App))
        .env("LEDGER_LISTEN", "container:7460")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(78));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("only inside a container"), "{said}");
}

#[tokio::test]
async fn a_request_from_another_address_of_this_machine_cannot_connect() {
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    // the address this machine shows to its network (no packet is sent to find it)
    let probe = UdpSocket::bind("0.0.0.0:0").unwrap();
    probe.connect("192.0.2.1:9").unwrap();
    let outward: IpAddr = probe.local_addr().unwrap().ip();
    assert!(
        !outward.is_loopback(),
        "this machine has a network address: {outward}"
    );
    let there = SocketAddr::new(outward, service.address.port());
    assert!(
        TcpStream::connect_timeout(&there, Duration::from_secs(3)).is_err(),
        "the service answers on {there}"
    );
    assert!(TcpStream::connect_timeout(&service.address, Duration::from_secs(3)).is_ok());
    service.stop();
}

#[tokio::test]
async fn serve_without_its_settings_says_which_is_missing() {
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .arg("serve")
        .env_clear()
        .env("LEDGER_LISTEN", "127.0.0.1:0")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(78));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("LEDGER_DB_"),
        "names the setting"
    );
}

#[tokio::test]
async fn ker_011_many_callers_at_once_get_numbers_without_gaps() {
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    let at = service.address;
    let callers: Vec<_> = (0..24)
        .map(|n| {
            std::thread::spawn(move || {
                let code = format!("LOC-{n:02}");
                post(
                    at,
                    "/v1/commands/account.add",
                    Some(&format!("k-{n}")),
                    account(&code),
                )
            })
        })
        .collect();
    for caller in callers {
        let (status, reply) = caller.join().unwrap();
        assert_eq!(status, 200, "{reply:?}");
    }
    let rows: Vec<(i64, bool)> = sqlx::query_as(
        "select seq, prev_hash is not distinct from lag(hash) over (order by seq) from kernel.event order by seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    let numbers: Vec<i64> = rows.iter().map(|(seq, _)| *seq).collect();
    assert_eq!(
        numbers,
        (1..=24).collect::<Vec<i64>>(),
        "24 events, numbered 1 to 24 without a gap"
    );
    assert!(
        rows.iter().all(|(_, linked)| *linked),
        "each event links to the one before"
    );
    service.stop();
}

#[tokio::test]
async fn a_read_takes_whole_numbers_from_the_query() {
    // the query of a URL is text; a read whose inputs are whole numbers (the feed) must still take them
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    for code in ["A1", "A2", "A3"] {
        post(
            service.address,
            "/v1/commands/account.add",
            Some(code),
            account(code),
        );
    }
    let (status, reply) = get(service.address, "/v1/reads/event.list?after=1&limit=1");
    assert_eq!(status, 200, "{reply:?}");
    let events = reply.result_value().unwrap()["events"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["seq"], 2);
    let (status, reply) = get(service.address, "/v1/reads/event.list?after=one");
    assert_eq!(status, 400, "not a whole number: {reply:?}");
    service.stop();
}

#[tokio::test]
async fn acc_009_without_a_credential_nothing_but_health_answers() {
    // M3, task 3: every path but /v1/health needs a credential; a wrong one is refused the same way, with no hint
    let db = support::fresh().await;
    let service = Service::start(&db).await;
    let body = account("LOC-BUGIS").to_string();
    for (method, path, credential) in [
        ("POST", "/v1/commands/account.add", None),
        ("GET", "/v1/commands", None),
        ("GET", "/v1/reads/balance.list", None),
        ("POST", "/v1/commands/account.add", Some("nonsense")),
        (
            "GET",
            "/v1/commands",
            Some("tqk1_00000000000000000000000000000000_00"),
        ),
    ] {
        let headers = [
            ("Content-Type", "application/json"),
            ("Idempotency-Key", "k1"),
        ];
        let (status, text) = http_as(service.address, method, path, &headers, &body, credential);
        let reply = Reply::from_json(&text).unwrap_or_else(|problem| panic!("{problem}: {text}"));
        assert_eq!(
            (status, reply.exit_code()),
            (403, 5),
            "{method} {path} {credential:?}: {text}"
        );
        assert_eq!(
            reply.error_body().unwrap().message,
            "not permitted",
            "{text}"
        );
    }
    let written: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(written, 0, "nothing was written");
    let (status, text) = http_as(service.address, "GET", "/v1/health", &[], "", None);
    assert_eq!(status, 200, "{text}");
    let (status, _) = post(
        service.address,
        "/v1/commands/account.add",
        Some("k2"),
        account("LOC-BUGIS"),
    );
    assert_eq!(status, 200, "with the owner's credential it is done");
    service.stop();
}

#[cfg(not(feature = "fault-points"))]
#[tokio::test]
async fn a_normal_build_never_reads_the_fault_point() {
    // M4, task 7: the fault points exist only in a build with the feature; here the variable changes nothing
    let db = support::fresh().await;
    let service = Service::start_with(&db, &[("LEDGER_FAULT_POINT", "before-event")]).await;
    let (status, reply) = post(
        service.address,
        "/v1/commands/account.add",
        Some("a1"),
        account("CASH"),
    );
    assert_eq!(status, 200, "{reply:?}");
    assert!(reply.is_ok(), "{reply:?}");
    assert_eq!(service.stop(), Some(0));
}

#[tokio::test]
async fn the_statement_time_limit_is_read_at_start() {
    // M4, task 7: LEDGER_STATEMENT_TIMEOUT, whole milliseconds or a number with ms, s or min; anything else stops it
    let db = support::fresh().await;
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .arg("serve")
        .env_clear()
        .envs(db.env(Role::App))
        .env("LEDGER_LISTEN", "127.0.0.1:0")
        .env("LEDGER_STATEMENT_TIMEOUT", "soon")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(78));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("LEDGER_STATEMENT_TIMEOUT"), "{said}");
    let service = Service::start_with(&db, &[("LEDGER_STATEMENT_TIMEOUT", "2s")]).await;
    let (status, reply) = post(
        service.address,
        "/v1/commands/account.add",
        Some("a1"),
        account("CASH"),
    );
    assert_eq!(status, 200, "{reply:?}");
    assert_eq!(service.stop(), Some(0));
}

#[tokio::test]
async fn gat_024_through_the_service_its_limit_holds() {
    // M4, task 7: the service gives its limit to the gate; a command held up past it is an error that may be retried
    let db = support::fresh().await;
    let service = Service::start_with(&db, &[("LEDGER_STATEMENT_TIMEOUT", "300ms")]).await;
    let mut other = db.owner.begin().await.unwrap();
    sqlx::query("lock table kernel.event in exclusive mode")
        .execute(&mut *other)
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let (_, reply) = post(
        service.address,
        "/v1/commands/account.add",
        Some("a1"),
        account("CASH"),
    );
    let took = started.elapsed();
    other.rollback().await.unwrap();
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert!(error.retry, "{reply:?}");
    assert_eq!(reply.exit_code(), 1, "{reply:?}");
    assert!(
        took < Duration::from_secs(5),
        "the limit ended it: {took:?}"
    );
    assert_eq!(service.stop(), Some(0));
}

// M5, task 1: a test service stops when its test ends, however the test ends. The service is told so by the
// setting LEDGER_STOP_WITH_STDIN=1, and stops when its input closes. Each test holds the only pipe to that input;
// the system closes it when the test process ends, a SIGKILL included.

#[tokio::test]
async fn a_service_told_to_stop_with_its_input_stops_when_its_input_closes() {
    let db = support::fresh().await;
    let mut service = Service::start_with(&db, &[("LEDGER_STOP_WITH_STDIN", "1")]).await;
    let (status, _) = get(service.address, "/v1/health");
    assert_eq!(status, 200, "it serves while its input is open");
    drop(service.input.take()); // what the system does when the test process ends
    let code = service.stopped_by_itself_within(Duration::from_secs(5));
    assert_eq!(code, Some(0), "it stops by itself, cleanly");
    let said = service.said();
    assert!(said.contains("its input closed"), "it says why: {said}");
}

#[tokio::test]
async fn without_the_setting_a_closed_input_changes_nothing() {
    // a service manager gives a service an empty input: the service must keep running
    let db = support::fresh().await;
    let mut service = Service::start_without_the_stop_setting(&db).await;
    drop(service.input.take());
    std::thread::sleep(Duration::from_millis(1500));
    let (status, _) = get(service.address, "/v1/health");
    assert_eq!(status, 200, "still serving");
    assert_eq!(service.stop(), Some(0));
}

/// A test that ends early, as on a failed assertion, leaves no service behind, even one started without the stop
/// setting (M5, the correction to task 1 of 7 December 2026: a break of M1's task 6 left one running).
#[tokio::test]
async fn a_service_whose_test_ends_early_is_stopped() {
    let db = support::fresh().await;
    let service = Service::start_without_the_stop_setting(&db).await;
    let process = service.child.id();
    let (status, _) = get(service.address, "/v1/health");
    assert_eq!(status, 200, "it serves");
    // the test lets go of it without stopping it
    drop(service);
    let left = std::path::Path::new(&format!("/proc/{process}")).exists();
    if left {
        // not left behind by this test either, while it fails
        Command::new("kill")
            .args(["-KILL", &process.to_string()])
            .status()
            .ok();
    }
    assert!(!left, "the service (process {process}) was left running");
}

#[tokio::test]
async fn a_wrong_value_of_the_stop_setting_is_refused_at_start() {
    let db = support::fresh().await;
    let mut child = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .arg("serve")
        .env_clear()
        .envs(db.env(Role::App))
        .env("LEDGER_LISTEN", "127.0.0.1:0")
        .env("LEDGER_STOP_WITH_STDIN", "yes")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut code = None;
    for _ in 0..50 {
        if let Some(status) = child.try_wait().unwrap() {
            code = status.code();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if code.is_none() {
        child.kill().ok();
        child.wait().ok();
    }
    assert_eq!(
        code,
        Some(78),
        "refused at start, as the other settings are"
    );
    let mut said = String::new();
    child.stderr.take().unwrap().read_to_string(&mut said).ok();
    assert!(
        said.contains("LEDGER_STOP_WITH_STDIN"),
        "it names the setting: {said}"
    );
}
