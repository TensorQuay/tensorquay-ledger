//! Attempts to get round the gate, through the real service (milestone M6, task 3: BYP-002, BYP-003, BYP-005, BYP-007).
//! Written before the code, from `docs/design/m6-foundation-exit.md`, section 9 and "Task 3 in detail".
//!
//! As these tests use it:
//!   - The actor of a request is taken from its one bearer credential, and from nothing else.
//!   - A request with two `Authorization` headers is refused as unsigned.
//!   - A body over 1 MiB, or nested deeper than the parser allows, is `invalid` (400) in the service's own answer, and
//!     the service goes on.

mod support;

use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use support::Service;

const SQL: &str = "Robert'); DROP TABLE kernel.event;--";

/// One HTTP request: its status and its body parsed (Null when it is not JSON).
fn http(
    service: &Service,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> (u16, Value) {
    let address = service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str(&format!(
        "Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        body.len()
    ));
    stream.write_all(head.as_bytes()).unwrap();
    let _ = stream.write_all(body);
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (status, serde_json::from_str(body).unwrap_or(Value::Null))
}

fn post(
    service: &Service,
    command: &str,
    key: &str,
    headers: &[(&str, &str)],
    inputs: Value,
) -> (u16, Value) {
    let body = json!({ "inputs": inputs }).to_string();
    let mut all = vec![("Idempotency-Key", key)];
    all.extend_from_slice(headers);
    http(
        service,
        "POST",
        &format!("/v1/commands/{command}"),
        &all,
        body.as_bytes(),
    )
}

/// A business with CASH and SALES, its owner, and `staff` (the staff role at the root): the service and both
/// credentials.
async fn shop(db: &TestDb) -> (Service, String, String) {
    sqlx::query("insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore')")
        .execute(&db.owner)
        .await
        .unwrap();
    sqlx::query("insert into foundation.actor (business_id, code, kind) select id, 'owner', 'person' from foundation.business")
        .execute(&db.owner)
        .await
        .unwrap();
    let service = Service::start(db);
    let owner = db.credential("owner").await;
    let bearer = format!("Bearer {owner}");
    let as_owner = [("Authorization", bearer.as_str())];
    for (command, key, inputs) in [
        (
            "account.add",
            "a1",
            json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD", "allow_negative": true}),
        ),
        (
            "account.add",
            "a2",
            json!({"code": "SALES", "name": "Sales", "kind": "money", "currency": "SGD", "allow_negative": true}),
        ),
        (
            "actor.add",
            "a3",
            json!({"code": "staff", "kind": "person"}),
        ),
        (
            "role.grant",
            "a4",
            json!({"actor": "staff", "role": "staff", "units": ["ROOT"]}),
        ),
    ] {
        let (status, reply) = post(&service, command, key, &as_owner, inputs);
        assert_eq!(status, 200, "{command}: {reply}");
    }
    let staff = db.credential("staff").await;
    (service, owner, staff)
}

fn sale(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}]})
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn byp_002_the_actor_comes_from_the_credential_only() {
    let db = support::fresh().await;
    let (service, _, staff) = shop(&db).await;
    let bearer = format!("Bearer {staff}");
    let forged = [
        ("Authorization", bearer.as_str()),
        ("X-Ledger-Actor", "owner"),
        ("On-Behalf-Of", "owner"),
        ("X-Forwarded-User", "owner"),
    ];
    let (status, reply) = post(&service, "journal.post", "j1", &forged, sale(500));
    assert_eq!(
        status, 403,
        "staff may not post a journal, whatever the headers say: {reply}"
    );
    let (status, reply) = post(
        &service,
        "party.add",
        "p1",
        &forged,
        json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "roles": ["customer"]}),
    );
    assert_eq!(status, 200, "{reply}");
    let row: (String, Option<String>) = sqlx::query_as(
        "select a.code, b.code from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           left join foundation.actor b on b.business_id = e.business_id and b.id = e.on_behalf_of \
          where e.command = 'party.add'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(row, ("staff".to_string(), None), "recorded as staff's own");
}

#[tokio::test]
async fn byp_002_two_credentials_in_one_request_are_refused() {
    let db = support::fresh().await;
    let (service, owner, staff) = shop(&db).await;
    let before = events(&db).await;
    let (unsigned, unsigned_reply) = post(&service, "journal.post", "j0", &[], sale(500));
    for (first, second) in [(&staff, &owner), (&owner, &staff)] {
        let (a, b) = (format!("Bearer {first}"), format!("Bearer {second}"));
        let (status, reply) = post(
            &service,
            "journal.post",
            "j1",
            &[("Authorization", &a), ("Authorization", &b)],
            sale(500),
        );
        assert_eq!(status, unsigned, "refused as unsigned: {reply}");
        assert_eq!(
            reply["error"]["code"], unsigned_reply["error"]["code"],
            "{reply}"
        );
    }
    assert_eq!(events(&db).await, before, "nothing written");
}

#[tokio::test]
async fn byp_003_the_same_keys_at_once_are_recorded_once() {
    let db = support::fresh().await;
    let (service, owner, _) = shop(&db).await;
    let bearer = format!("Bearer {owner}");
    let answers = std::sync::Mutex::new(Vec::<(usize, u16, Value)>::new());
    std::thread::scope(|scope| {
        for thread in 0..50 {
            let (service, bearer, answers) = (&service, &bearer, &answers);
            scope.spawn(move || {
                // 20 sends a thread; each key is sent once by ten different threads (those with the same remainder
                // by 5), so the ten sends of a key race one another
                for round in 0..20 {
                    let key = (thread * 20 + round) % 100;
                    let (status, reply) = post(
                        service,
                        "journal.post",
                        &format!("load-{key}"),
                        &[("Authorization", bearer)],
                        sale(100 + key as i64),
                    );
                    answers.lock().unwrap().push((key, status, reply));
                }
            });
        }
    });
    let answers = answers.into_inner().unwrap();
    assert_eq!(answers.len(), 1000);
    let mut documents =
        std::collections::BTreeMap::<usize, std::collections::BTreeSet<String>>::new();
    for (key, status, reply) in &answers {
        assert_eq!(*status, 200, "key {key}: {reply}");
        documents
            .entry(*key)
            .or_default()
            .insert(reply["result"]["document"].to_string());
    }
    assert_eq!(documents.len(), 100, "every key answered");
    assert!(
        documents.values().all(|d| d.len() == 1),
        "each key one document, every time: {documents:?}"
    );
    let recorded: (i64, i64) = sqlx::query_as(
        "select count(*), count(distinct idempotency_key) from kernel.event where command = 'journal.post'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(recorded, (100, 100), "100 journals, each key once");
}

fn tql_program() -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

#[tokio::test]
async fn byp_005_sql_in_a_tql_argument_is_stored_as_text() {
    let db = support::fresh().await;
    let (service, owner, _) = shop(&db).await;
    let out = Command::new(tql_program())
        .args([
            "party", "add", "--code", "P-BOBBY", "--kind", "person", "--name", SQL, "--roles",
            "customer", "--key", "p1",
        ])
        .env_clear()
        .env("LEDGER_URL", &service.url)
        .env("LEDGER_CREDENTIAL", &owner)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stored: String = sqlx::query_scalar("select name from kernel.party_version")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(stored, SQL);
    let tables: i64 = sqlx::query_scalar(
        "select count(*) from pg_tables where schemaname = 'kernel' and tablename = 'event'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(tables, 1);
}

#[tokio::test]
async fn byp_007_a_body_too_large_or_too_deep_is_invalid_and_the_service_stays_up() {
    let db = support::fresh().await;
    let (service, owner, _) = shop(&db).await;
    let bearer = format!("Bearer {owner}");
    let signed = [
        ("Authorization", bearer.as_str()),
        ("Idempotency-Key", "big"),
    ];
    let name = "x".repeat(1024 * 1024);
    let big =
        json!({"inputs": {"code": "P-BIG", "kind": "person", "name": name, "roles": ["customer"]}})
            .to_string();
    assert!(big.len() > 1024 * 1024);
    let (status, reply) = http(
        &service,
        "POST",
        "/v1/commands/party.add",
        &signed,
        big.as_bytes(),
    );
    assert_eq!(status, 400, "{reply}");
    assert_eq!(
        reply["error"]["code"], "invalid",
        "in the service's own answer: {reply}"
    );
    let deep = format!("{{\"inputs\": {}1{}}}", "[".repeat(1000), "]".repeat(1000));
    let (status, reply) = http(
        &service,
        "POST",
        "/v1/commands/party.add",
        &signed,
        deep.as_bytes(),
    );
    assert_eq!(status, 400, "{reply}");
    assert_eq!(reply["error"]["code"], "invalid", "{reply}");
    let (status, _) = http(&service, "GET", "/v1/health", &[], b"");
    assert_eq!(status, 200, "the service is up");
    let (status, reply) = post(
        &service,
        "party.add",
        "small",
        &[("Authorization", bearer.as_str())],
        json!({"code": "P-SMALL", "kind": "person", "name": "Small", "roles": ["customer"]}),
    );
    assert_eq!(status, 200, "and serves the next request: {reply}");
}
