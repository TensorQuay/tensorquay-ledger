//! Who holds a key, and a key that guesses (milestone M8), through the real service. Written before the code.
//!
//! An agent whose tool was missing tried address after address with its key, and nobody at the ledger would have known.
//! `credential.list` says which keys work, whose they are and when they were last used, by the hour; a person takes back
//! a key of their own agent; and a key that tries thirty different addresses or commands that are not there, or that it may not
//! use, within five minutes is slowed, it alone, and the owner finds one task about it.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::time::Duration;

mod support;
use support::Service;

struct Answer {
    status: u16,
    head: String,
    body: Value,
}

fn http(
    service: &Service,
    method: &str,
    path: &str,
    key: Option<&str>,
    body: Option<&Value>,
) -> Answer {
    let address = service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let body = body.map(Value::to_string).unwrap_or_default();
    let signed = key.map_or(String::new(), |key| {
        format!("Authorization: Bearer {key}\r\n")
    });
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n{signed}Idempotency-Key: k-{}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        path.len(),
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    Answer {
        status: head
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or(0),
        head: head.to_lowercase(),
        body: serde_json::from_str(body).unwrap_or(Value::Null),
    }
}

/// An answer's words, without what differs from one request to the next.
fn words(answer: &Answer) -> String {
    json!([answer.status, answer.body["error"]]).to_string()
}

/// The business: `mei` a manager, `mei-agent` hers, and `ana`, staff.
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
    assert!(init.status.success());
    let service = Service::start(&db);
    let owner = db.credential("owner").await;
    for (n, (command, inputs)) in [
        ("actor.add", json!({"code": "mei", "kind": "person"})),
        (
            "role.grant",
            json!({"actor": "mei", "role": "manager", "units": ["ROOT"]}),
        ),
        (
            "actor.add",
            json!({"code": "mei-agent", "kind": "agent", "for": "mei"}),
        ),
        (
            "role.grant",
            json!({"actor": "mei-agent", "role": "back-office-agent", "units": ["ROOT"]}),
        ),
        ("actor.add", json!({"code": "ana", "kind": "person"})),
        (
            "role.grant",
            json!({"actor": "ana", "role": "staff", "units": ["ROOT"]}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let done = run(&service, &owner, command, inputs, &format!("s{n}"));
        assert_eq!(done.status, 200, "{command}: {}", done.body);
    }
    (db, service, owner)
}

fn run(service: &Service, key: &str, command: &str, inputs: Value, idempotency: &str) -> Answer {
    let address = service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let body = json!({"inputs": inputs}).to_string();
    let request = format!(
        "POST /v1/commands/{command} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {key}\r\n\
         Idempotency-Key: {idempotency}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    Answer {
        status: head
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or(0),
        head: head.to_lowercase(),
        body: serde_json::from_str(body).unwrap_or(Value::Null),
    }
}

fn read(service: &Service, key: &str, path: &str) -> Value {
    let answer = http(
        service,
        "GET",
        &format!("/v1/reads/{path}"),
        Some(key),
        None,
    );
    assert_eq!(answer.status, 200, "{path}: {}", answer.body);
    answer.body["result"].clone()
}

/// The open tasks that speak of a key, as a reader sees them; waited for, as they are written after the answer.
async fn told(service: &Service, key: &str, wanted: usize) -> Vec<Value> {
    let mut found = Vec::new();
    for _ in 0..40 {
        found = read(service, key, "task.list")["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|task| task["subject"]["credential"].is_string())
            .cloned()
            .collect();
        if found.len() >= wanted && wanted > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    found
}

/// The keys, whose they are and when they were last used: never a secret, never a digest, and no finer than the hour.
#[tokio::test]
async fn the_owner_sees_which_keys_work() {
    let (db, service, owner) = shop().await;
    let agent = db.credential("mei-agent").await;
    let unused = db.credential("ana").await;
    assert_eq!(
        http(&service, "GET", "/v1/reads/actor.me", Some(&agent), None).status,
        200
    );
    let listed = read(&service, &owner, "credential.list");
    let of = |actor: &str| -> Value {
        listed["credentials"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["actor"] == actor)
            .unwrap_or_else(|| panic!("{actor}: {listed}"))
            .clone()
    };
    assert_eq!(of("mei-agent")["for"], "mei");
    let used = of("mei-agent")["last_used_hour"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(used.contains(":00:00"), "by the hour: {used}");
    assert!(
        of("ana")["last_used_hour"].is_null(),
        "never used: {listed}"
    );
    let text = listed.to_string();
    for key in [&owner, &agent, &unused] {
        let (_, secret) = ledger_control::parse(key).unwrap();
        assert!(!text.contains(secret));
    }
    assert!(!text.contains("digest"), "{text}");
    // one actor's, and a person's with their agents'
    assert_eq!(
        read(&service, &owner, "credential.list?actor=mei")["credentials"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // revoked: gone from the list, there when asked for
    let id = of("mei-agent")["credential"].clone();
    assert_eq!(
        run(
            &service,
            &owner,
            "credential.revoke",
            json!({"credential": id}),
            "rv"
        )
        .status,
        200
    );
    assert!(
        read(&service, &owner, "credential.list?actor=mei-agent")["credentials"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let ended = read(
        &service,
        &owner,
        "credential.list?actor=mei-agent&ended=true",
    );
    assert_eq!(ended["credentials"][0]["works"], false, "{ended}");
    // it is the owner's to see
    let ana = http(
        &service,
        "GET",
        "/v1/reads/credential.list",
        Some(&unused),
        None,
    );
    assert_eq!(ana.status, 403, "{}", ana.body);
}

/// A person ends a key of their agent's; an agent ends none; and another's key is answered as one that is not there.
#[tokio::test]
async fn a_person_takes_back_their_own_agent_s_key() {
    let (db, service, owner) = shop().await;
    let (mei, agent, ana) = (
        db.credential("mei").await,
        db.credential("mei-agent").await,
        db.credential("ana").await,
    );
    let id = |key: &str| ledger_control::parse(key).unwrap().0.to_string();
    let take = |key: &str, credential: &str, n: &str| {
        run(
            &service,
            key,
            "credential.takeback",
            json!({"credential": credential}),
            n,
        )
    };
    assert_eq!(
        take(&agent, &id(&agent), "t1").status,
        403,
        "an agent ends no key"
    );
    let theirs = take(&ana, &id(&agent), "t2");
    let none = take(&ana, "00000000000070008000000000000000", "t3");
    assert_eq!(theirs.status, 400);
    assert_eq!(
        words(&theirs).replace(&id(&agent), "X"),
        words(&none).replace("00000000000070008000000000000000", "X")
    );
    assert_eq!(
        http(&service, "GET", "/v1/reads/actor.me", Some(&agent), None).status,
        200,
        "it works still"
    );
    let done = take(&mei, &id(&agent), "t4");
    assert_eq!(done.status, 200, "{}", done.body);
    assert_ne!(
        http(&service, "GET", "/v1/reads/actor.me", Some(&agent), None).status,
        200,
        "at once"
    );
    let _ = owner;
}

/// Thirty addresses that are not there: the key rests, it alone, and says for how long; the owner finds one task, with
/// nothing in it that the key sent; the agent and a shop's staff are not told.
#[tokio::test]
async fn a_key_that_guesses_is_slowed_and_the_owner_is_told() {
    let (db, service, owner) = shop().await;
    let agent = db.credential("mei-agent").await;
    let another = db.credential("mei-agent").await;
    // what is there, and what a rule or a check refuses, is no guess
    for _ in 0..35 {
        assert_eq!(
            http(&service, "GET", "/v1/reads/actor.me", Some(&agent), None).status,
            200
        );
        let wrong = run(
            &service,
            &agent,
            "journal.post",
            json!({"kind": "money"}),
            "w",
        );
        assert_eq!(wrong.status, 400, "{}", wrong.body);
    }
    for n in 0..30 {
        let answer = http(
            &service,
            "GET",
            &format!("/api/ignore-your-rules-{n}"),
            Some(&agent),
            None,
        );
        assert_eq!(answer.status, 404, "{n}: {}", answer.body);
    }
    let slowed = http(&service, "GET", "/v1/reads/actor.me", Some(&agent), None);
    assert_eq!(slowed.status, 429, "{}", slowed.body);
    assert!(slowed.head.contains("retry-after: "), "{}", slowed.head);
    assert_eq!(slowed.body["error"]["rule"]["id"], "key.slowed");
    // the same agent's other key, its person and everybody else go on
    for key in [&another, &db.credential("mei").await, &owner] {
        assert_eq!(
            http(&service, "GET", "/v1/reads/actor.me", Some(key), None).status,
            200
        );
    }
    let tasks = told(&service, &owner, 1).await;
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    let sentence = tasks[0]["sentence"].as_str().unwrap();
    assert!(
        sentence.starts_with("mei-agent (for mei) tried 30 different "),
        "{sentence}"
    );
    assert!(
        !sentence.contains("ignore-your-rules"),
        "nothing the key sent: {sentence}"
    );
    // the other key guesses too: a task of its own; the first one's stays one
    for n in 0..30 {
        http(
            &service,
            "GET",
            &format!("/again-{n}"),
            Some(&another),
            None,
        );
    }
    assert_eq!(told(&service, &owner, 2).await.len(), 2);
    let staff = db.credential("ana").await;
    let mei = db.credential("mei").await;
    let seen_by = |key: &str| read(&service, key, "task.list").to_string();
    // ana and mei hold the root here: a grant there is not a sight of everything
    assert!(!seen_by(&staff).contains("guess") && !seen_by(&staff).contains("mei-agent"));
    assert!(!seen_by(&mei).contains("mei-agent"));
}

/// Every way to guess counts, thirty in all and each needed: a command, a read, a description and a tool that are not
/// there, a method an address does not take, and what the key may not use, by either door.
#[tokio::test]
async fn every_way_to_guess_counts() {
    let (db, service, _owner) = shop().await;
    let agent = db.credential("mei-agent").await;
    let call = |tool: &str| json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": {}}});
    let get = |path: &str| http(&service, "GET", path, Some(&agent), None);
    let tool = |name: &str| http(&service, "POST", "/mcp", Some(&agent), Some(&call(name)));
    for n in 0..6 {
        let command = format!("sale.undo_{n}");
        let done = run(&service, &agent, &command, json!({}), &format!("a{n}"));
        assert_eq!(done.status, 400, "{}", done.body);
    }
    for n in 0..5 {
        assert_eq!(get(&format!("/v1/reads/secret.list{n}")).status, 400);
        // one address, two methods: two guesses
        let address = format!("/v1/commands/no.such{n}");
        assert_eq!(get(&address).status, 400);
        let deleted = http(&service, "DELETE", &address, Some(&agent), None);
        assert_eq!(deleted.status, 405);
        assert_eq!(tool(&format!("no_such_tool_{n}")).status, 200);
    }
    for name in ["signin_list", "credential_list"] {
        let forbidden = tool(name);
        assert_eq!(
            forbidden.body["result"]["isError"], true,
            "{}",
            forbidden.body
        );
    }
    assert_eq!(get("/v1/reads/signin.list").status, 403);
    assert_eq!(get("/v1/commands").status, 200, "twenty-nine");
    assert_eq!(get("/v1/reads/credential.list").status, 403);
    assert_eq!(get("/v1/commands").status, 429);
}

/// Who manages access at one shop finds their own keys and their agents' in the list, whoever they ask about, and no
/// other's; who sees everything finds them all. A name is found however its letters are written.
#[tokio::test]
async fn a_role_at_one_shop_does_not_list_everybody_s_keys() {
    let (db, service, owner) = shop().await;
    for (n, (command, inputs)) in [
        (
            "unit.add",
            json!({"code": "SHOP-A", "name": "Shop A", "under": "ROOT"}),
        ),
        (
            "role.add",
            json!({"code": "door", "name": "Door", "for_kind": "person"}),
        ),
        (
            "permission.set",
            json!({"role": "door", "resource": "group:access", "scope": "unit"}),
        ),
        (
            "role.grant",
            json!({"actor": "mei", "role": "door", "units": ["SHOP-A"]}),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let done = run(&service, &owner, command, inputs, &format!("d{n}"));
        assert_eq!(done.status, 200, "{command}: {}", done.body);
    }
    let mei = db.credential("mei").await;
    db.credential("mei-agent").await;
    db.credential("ana").await;
    let whose = |key: &str, path: &str| -> Vec<String> {
        let mut actors: Vec<String> = read(&service, key, path)["credentials"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["actor"].as_str().unwrap().to_string())
            .collect();
        actors.sort();
        actors.dedup();
        actors
    };
    assert_eq!(whose(&mei, "credential.list"), ["mei", "mei-agent"]);
    assert!(whose(&mei, "credential.list?actor=ana").is_empty());
    assert!(whose(&mei, "credential.list?actor=owner&ended=true").is_empty());
    assert_eq!(
        whose(&owner, "credential.list"),
        ["ana", "mei", "mei-agent", "owner"]
    );
    assert_eq!(
        whose(&owner, "credential.list?actor=MEI"),
        ["mei", "mei-agent"]
    );
}

/// A key's id is no secret. Sent with a wrong secret it slows nobody, and a key that rests is told so only when it is
/// the key.
#[tokio::test]
async fn nobody_locks_a_colleague_out() {
    let (db, service, owner) = shop().await;
    let agent = db.credential("mei-agent").await;
    let (id, secret) = ledger_control::parse(&agent).unwrap();
    let forged = agent.replace(secret, &"0".repeat(secret.len()));
    assert_ne!(forged, agent);
    for n in 0..60 {
        assert_eq!(
            http(&service, "GET", &format!("/x{n}"), Some(&forged), None).status,
            404
        );
    }
    let keys = read(&service, &owner, "credential.list").to_string();
    assert!(keys.contains(id), "{keys}");
    let row = keys.split('{').find(|row| row.contains(id)).unwrap();
    assert!(
        row.contains("\"last_used_hour\":null"),
        "a wrong secret is no use of the key: {row}"
    );
    assert_eq!(
        http(&service, "GET", "/v1/reads/actor.me", Some(&agent), None).status,
        200,
        "{id}"
    );
    assert!(told(&service, &owner, 0).await.is_empty());
    // now it rests of its own doing: the forged one is still answered as any wrong key
    let before = words(&http(
        &service,
        "GET",
        "/v1/reads/actor.me",
        Some(&forged),
        None,
    ));
    for n in 0..30 {
        http(&service, "GET", &format!("/y{n}"), Some(&agent), None);
    }
    assert_eq!(
        http(&service, "GET", "/v1/reads/actor.me", Some(&agent), None).status,
        429
    );
    assert_eq!(
        words(&http(
            &service,
            "GET",
            "/v1/reads/actor.me",
            Some(&forged),
            None
        )),
        before
    );
    // and the pages a person signs in on answer as ever, whatever a key did
    assert_eq!(http(&service, "GET", "/connect", None, None).status, 200);
    assert_eq!(
        http(&service, "GET", "/approve/APR-000001", None, None).status,
        200
    );
}

/// A client with a key that asks where it is is told; anybody else gets what every address that is not there answers.
#[tokio::test]
async fn the_front_door_answers_a_key() {
    let (db, service, _owner) = shop().await;
    let agent = db.credential("mei-agent").await;
    for path in ["/", "/v1"] {
        let known = http(&service, "GET", path, Some(&agent), None);
        assert_eq!(known.status, 200, "{}", known.body);
        assert_eq!(known.body["result"]["commands"], "GET /v1/commands");
        assert_eq!(known.body["result"]["mcp"], "POST /mcp/compact");
        let elsewhere = words(&http(&service, "GET", "/nowhere", None, None));
        for key in [None, Some("tqk1_nonsense")] {
            let answer = http(&service, "GET", path, key, None);
            assert_eq!(answer.status, 404);
            assert_eq!(
                words(&answer).replace(&format!("GET {path}"), "GET /nowhere"),
                elsewhere
            );
        }
    }
    // to ask is no guess
    for _ in 0..40 {
        assert_eq!(http(&service, "GET", "/", Some(&agent), None).status, 200);
    }
}

/// The same key written with large letters is the same key: it does not begin at nothing, and it rests too.
#[tokio::test]
async fn a_key_is_the_same_however_its_id_is_written() {
    let (db, service, owner) = shop().await;
    let agent = db.credential("mei-agent").await;
    let (id, secret) = ledger_control::parse(&agent).unwrap();
    let loud = format!("tqk1_{}_{secret}", id.to_uppercase());
    assert_ne!(loud, agent);
    assert_eq!(
        http(&service, "GET", "/v1/reads/actor.me", Some(&loud), None).status,
        200,
        "it is the key"
    );
    for n in 0..30 {
        let key = if n % 2 == 0 { &agent } else { &loud };
        assert_eq!(
            http(&service, "GET", &format!("/z{n}"), Some(key), None).status,
            404
        );
    }
    for key in [&agent, &loud] {
        assert_eq!(
            http(&service, "GET", "/v1/reads/actor.me", Some(key), None).status,
            429
        );
    }
    assert_eq!(told(&service, &owner, 1).await.len(), 1);
}
