//! The agent's path to the ledger, end to end (milestone M7, task 9a; F-AG-6 to F-AG-8, ACC-006, ACC-007, decision
//! D10). Written before the code, from `docs/design/m7-shared-services.md`, "Task 9a in detail".
//!
//! A shop, its people and their agents are set up by the owner through `tql`. Each agent then runs `tql` as it would
//! in its sandbox: at the ledger's https name, through a stand-in for its gateway (an https proxy), holding only a
//! stand-in for its key. The gateway puts the agent's credential in the stand-in's place. What the record then holds
//! is what the agent did, as itself, for its person.

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::Value;
use sqlx::Row;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

mod support;
use support::Service;
#[path = "support/gateway.rs"]
mod gateway;
use gateway::Gateway;

/// The ledger's name as the agent knows it: no machine answers to it but through the gateway.
const NAME: &str = "ledger.test";
const MEI_STAND_IN: &str = "standin-mei-agent";
const KIM_STAND_IN: &str = "standin-kim-agent";

fn program(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name(name);
    assert!(
        path.exists(),
        "{} is not built: run the whole check first",
        path.display()
    );
    path
}

/// `tql` as a person on this machine: straight to the service.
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

/// `tql` as an agent in its sandbox: the ledger's https name, the gateway as its proxy, a stand-in for its key.
fn agent_tql(gateway: &Gateway, stand_in: &str, arguments: &[&str]) -> (i32, Value) {
    let out = Command::new(program("tql"))
        .args(arguments)
        .env_clear()
        .env("LEDGER_URL", format!("https://{NAME}"))
        .env("LEDGER_CREDENTIAL", stand_in)
        .env("HTTPS_PROXY", &gateway.proxy)
        .env("SSL_CERT_FILE", &gateway.authority)
        .output()
        .unwrap();
    let reply = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (out.status.code().unwrap_or(-1), reply)
}

async fn events(db: &TestDb) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap()
}

/// The latest event of a command: who made it, and for whom.
async fn last_event_of(db: &TestDb, command: &str) -> (String, Option<String>) {
    let row = sqlx::query(
        "select a.code, p.code from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           left join foundation.actor p on p.business_id = e.business_id and p.id = e.on_behalf_of \
          where e.command = $1 order by e.seq desc limit 1",
    )
    .bind(command)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1))
}

/// The shop: stock of one shoe, a rule that holds a sale of more than two pairs for a manager, a manager (mei) and
/// a member of staff (kim), each with a back-office agent; the agents' credentials.
async fn shop_with_agents() -> (TestDb, Service, String, HashMap<String, String>) {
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
    let setup: &[&[&str]] = &[
        &[
            "account",
            "add",
            "--code",
            "LOC-BUGIS",
            "--name",
            "Bugis",
            "--kind",
            "quantity",
            "--key",
            "s1",
        ],
        &[
            "account",
            "add",
            "--code",
            "BND-SUPPLIERS",
            "--name",
            "Suppliers",
            "--kind",
            "boundary",
            "--key",
            "s2",
        ],
        &[
            "account",
            "add",
            "--code",
            "BND-CUSTOMERS",
            "--name",
            "Customers",
            "--kind",
            "boundary",
            "--key",
            "s3",
        ],
        &[
            "item",
            "add",
            "--code",
            "SHOE",
            "--name",
            "Shoe",
            "--variant",
            "sku=SHOE-38-BLK",
            "--key",
            "s4",
        ],
        &[
            "journal",
            "post",
            "--kind",
            "quantity",
            "--key",
            "s5",
            "--line",
            "account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=5",
            "--line",
            "account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5",
        ],
        &[
            "actor", "add", "--code", "mei", "--kind", "person", "--key", "s6",
        ],
        &[
            "role", "grant", "--actor", "mei", "--role", "manager", "--units", "ROOT", "--key",
            "s7",
        ],
        &[
            "actor", "add", "--code", "kim", "--kind", "person", "--key", "s8",
        ],
        &[
            "role", "grant", "--actor", "kim", "--role", "staff", "--units", "ROOT", "--key", "s9",
        ],
        &[
            "actor",
            "add",
            "--code",
            "mei-agent",
            "--kind",
            "agent",
            "--for",
            "mei",
            "--key",
            "s10",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "mei-agent",
            "--role",
            "back-office-agent",
            "--units",
            "ROOT",
            "--key",
            "s11",
        ],
        &[
            "actor",
            "add",
            "--code",
            "kim-agent",
            "--kind",
            "agent",
            "--for",
            "kim",
            "--key",
            "s12",
        ],
        &[
            "role",
            "grant",
            "--actor",
            "kim-agent",
            "--role",
            "back-office-agent",
            "--units",
            "ROOT",
            "--key",
            "s13",
        ],
        &[
            "rule",
            "set",
            "--code",
            "sale.big",
            "--applies-to",
            "group:journal",
            "--effect",
            "approval",
            "--fact",
            "quantity",
            "--over",
            "2",
            "--roles",
            "manager",
            "--key",
            "s14",
        ],
    ];
    for args in setup {
        let (code, reply) = tql(&service, &owner, args);
        assert_eq!(code, 0, "{args:?}: {reply}");
    }
    let mut keys = HashMap::new();
    for (agent, stand_in, key) in [
        ("mei-agent", MEI_STAND_IN, "c1"),
        ("kim-agent", KIM_STAND_IN, "c2"),
    ] {
        let (code, reply) = tql(
            &service,
            &owner,
            &[
                "credential",
                "issue",
                "--actor",
                agent,
                "--label",
                "TensorQuay Agent",
                "--key",
                key,
            ],
        );
        assert_eq!(code, 0, "{reply}");
        let secret = reply["result"]["credential"].as_str().unwrap().to_string();
        keys.insert(stand_in.to_string(), secret);
    }
    (db, service, owner, keys)
}

fn address_of(service: &Service) -> std::net::SocketAddr {
    service.url.trim_start_matches("http://").parse().unwrap()
}

fn sale(quantity: &str, key: &str) -> Vec<String> {
    [
        "journal",
        "post",
        "--kind",
        "quantity",
        "--line",
        &format!("account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-{quantity}"),
        "--line",
        &format!("account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity={quantity}"),
        "--key",
        key,
    ]
    .map(String::from)
    .to_vec()
}

fn words(line: &[String]) -> Vec<&str> {
    line.iter().map(String::as_str).collect()
}

#[tokio::test]
async fn an_agent_through_its_gateway_acts_as_itself_for_its_person() {
    let (db, service, _owner, keys) = shop_with_agents().await;
    let gateway = Gateway::start(NAME, address_of(&service), keys);

    // propose: a dry run writes nothing
    let before = events(&db).await;
    let mut dry = sale("1", "m1");
    dry.push("--dry-run".into());
    let (code, reply) = agent_tql(&gateway, MEI_STAND_IN, &words(&dry));
    assert_eq!(code, 0, "the dry run answers: {reply}");
    assert_eq!(events(&db).await, before, "a dry run writes nothing");

    // commit the same command: the event names the agent, and the person it acted for (F-AG-7)
    let (code, reply) = agent_tql(&gateway, MEI_STAND_IN, &words(&sale("1", "m1")));
    assert_eq!(code, 0, "the sale commits: {reply}");
    assert_eq!(
        last_event_of(&db, "journal.post").await,
        ("mei-agent".to_string(), Some("mei".to_string())),
        "the event names the agent and its person"
    );

    // every request reached the gateway with the stand-in, never the agent's credential (F-AG-8)
    let sent = gateway.sent.lock().unwrap().clone();
    assert!(!sent.is_empty(), "the requests went through the gateway");
    assert!(
        sent.iter()
            .all(|value| value.as_deref() == Some(&format!("Bearer {MEI_STAND_IN}")[..])),
        "the sandbox sent the stand-in only: {sent:?}"
    );
}

#[tokio::test]
async fn an_agent_can_do_nothing_its_person_cannot() {
    // ACC-006 through the agent's path: kim's agent holds the back-office role, but kim is staff and posts nothing
    let (db, service, _owner, keys) = shop_with_agents().await;
    let gateway = Gateway::start(NAME, address_of(&service), keys);
    let before = events(&db).await;
    let (code, reply) = agent_tql(&gateway, KIM_STAND_IN, &words(&sale("1", "k1")));
    assert_eq!(code, 5, "refused as forbidden: {reply}");
    assert_eq!(events(&db).await, before, "nothing is written");
}

#[tokio::test]
async fn an_agent_cannot_approve_and_the_command_stays_held() {
    // ACC-007 through the agent's path (F-AG-6)
    let (db, service, owner, keys) = shop_with_agents().await;
    let gateway = Gateway::start(NAME, address_of(&service), keys);
    let (code, reply) = agent_tql(&gateway, MEI_STAND_IN, &words(&sale("3", "h1")));
    assert_eq!(code, 3, "a sale of three pairs is held: {reply}");
    let request = reply["error"]["facts"]["request"]
        .as_str()
        .unwrap_or_else(|| panic!("no request in {reply}"))
        .to_string();
    let before = events(&db).await;
    let (code, reply) = agent_tql(
        &gateway,
        MEI_STAND_IN,
        &["approval", "approve", "--request", &request, "--key", "h2"],
    );
    assert_eq!(
        code, 5,
        "the agent's approval is refused as forbidden: {reply}"
    );
    let (code, reply) = tql(
        &service,
        &owner,
        &["approval", "get", "--request", &request],
    );
    assert_eq!(code, 0, "{reply}");
    assert_eq!(
        reply["result"]["status"], "pending",
        "the command stays held"
    );
    assert_eq!(events(&db).await, before, "nothing is written");
}

#[tokio::test]
async fn an_agent_reads_how_the_request_it_made_ended() {
    // GAT-029 through the agent's path: its own request, and no one else's
    let (_db, service, owner, keys) = shop_with_agents().await;
    let gateway = Gateway::start(NAME, address_of(&service), keys);
    let (code, reply) = agent_tql(&gateway, MEI_STAND_IN, &words(&sale("3", "h1")));
    assert_eq!(code, 3, "a sale of three pairs is held: {reply}");
    let request = reply["error"]["facts"]["request"]
        .as_str()
        .unwrap_or_else(|| panic!("no request in {reply}"))
        .to_string();
    let asked = ["approval", "get", "--request", &request];
    let (code, reply) = agent_tql(&gateway, MEI_STAND_IN, &asked);
    assert_eq!(code, 0, "it reads its own request: {reply}");
    assert_eq!(reply["result"]["status"], "pending", "{reply}");
    let (code, reply) = agent_tql(&gateway, KIM_STAND_IN, &asked);
    assert_eq!(code, 5, "another agent does not: {reply}");
    let (code, reply) = tql(
        &service,
        &owner,
        &["approval", "approve", "--request", &request, "--key", "o1"],
    );
    assert_eq!(code, 0, "{reply}");
    let (code, reply) = agent_tql(&gateway, MEI_STAND_IN, &asked);
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["result"]["status"], "committed", "{reply}");
    assert_eq!(reply["result"]["decided_by"], "owner", "{reply}");
}

#[tokio::test]
async fn the_stand_in_is_worth_nothing_at_the_service() {
    let (db, service, _owner, _keys) = shop_with_agents().await;
    let before = events(&db).await;
    let (code, reply) = tql(&service, MEI_STAND_IN, &words(&sale("1", "x1")));
    assert_eq!(
        code, 5,
        "the stand-in, sent straight to the service, is refused: {reply}"
    );
    assert_eq!(events(&db).await, before, "nothing is written");
}

#[tokio::test]
async fn a_revoked_key_and_a_disabled_agent_stop_at_once() {
    // the guide's last step (docs/OPERATING.md, "The agent's credential"), through the agent's path
    let (_db, service, owner, mut keys) = shop_with_agents().await;
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "credential",
            "issue",
            "--actor",
            "mei-agent",
            "--label",
            "second",
            "--key",
            "c3",
        ],
    );
    assert_eq!(code, 0, "{reply}");
    let second = reply["result"]["credential"].as_str().unwrap().to_string();
    let second_id = reply["result"]["credential_id"]
        .as_str()
        .unwrap()
        .to_string();
    keys.insert("standin-second".to_string(), second);
    let gateway = Gateway::start(NAME, address_of(&service), keys);
    let read = ["balance", "list", "--account", "LOC-BUGIS"];
    assert_eq!(
        agent_tql(&gateway, "standin-second", &read).0,
        0,
        "the second key works"
    );

    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "credential",
            "revoke",
            "--credential",
            &second_id,
            "--key",
            "r1",
        ],
    );
    assert_eq!(code, 0, "{reply}");
    let (code, reply) = agent_tql(&gateway, "standin-second", &read);
    assert_eq!(code, 5, "a revoked key stops at once: {reply}");
    assert_eq!(
        agent_tql(&gateway, MEI_STAND_IN, &read).0,
        0,
        "the agent's other key still works"
    );

    let (code, reply) = tql(
        &service,
        &owner,
        &["actor", "disable", "--actor", "mei-agent", "--key", "r2"],
    );
    assert_eq!(code, 0, "{reply}");
    let (code, reply) = agent_tql(&gateway, MEI_STAND_IN, &read);
    assert_eq!(code, 5, "a disabled agent's keys stop at once: {reply}");
}

#[tokio::test]
async fn the_feed_names_the_person_an_agent_acted_for() {
    // F-AG-7 read back from the record (M7, task 9d: the evaluation scores "by the agent for its person" from it)
    let (_db, service, owner, keys) = shop_with_agents().await;
    let (code, status) = tql(&service, &owner, &["status", "get"]);
    assert_eq!(code, 0, "{status}");
    let after = status["result"]["last_event"]["seq"]
        .as_i64()
        .unwrap_or(0)
        .to_string();
    let gateway = Gateway::start(NAME, address_of(&service), keys);
    let (code, reply) = agent_tql(&gateway, MEI_STAND_IN, &words(&sale("1", "f1")));
    assert_eq!(code, 0, "{reply}");
    let (code, reply) = tql(
        &service,
        &owner,
        &[
            "account",
            "add",
            "--code",
            "BND-OTHER",
            "--name",
            "Other",
            "--kind",
            "boundary",
            "--key",
            "f2",
        ],
    );
    assert_eq!(code, 0, "{reply}");
    let (code, feed) = tql(&service, &owner, &["event", "list", "--after", &after]);
    assert_eq!(code, 0, "{feed}");
    let events = feed["result"]["events"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let sale = events
        .iter()
        .find(|e| e["command"] == "journal.post")
        .cloned()
        .unwrap_or_default();
    assert_eq!(sale["actor"], "mei-agent", "{feed}");
    assert_eq!(
        sale["for"], "mei",
        "the agent's event names its person: {sale}"
    );
    let own = events
        .iter()
        .find(|e| e["command"] == "account.add")
        .cloned()
        .unwrap_or_default();
    assert_eq!(own["actor"], "owner", "{feed}");
    assert_eq!(
        own["for"],
        Value::Null,
        "a person's own event names nobody: {own}"
    );
    let (code, some) = tql(
        &service,
        &owner,
        &["event", "list", "--after", &after, "--fields", "actor,for"],
    );
    assert_eq!(code, 0, "the field can be asked for by name: {some}");
    assert_eq!(
        some["result"]["events"][0],
        serde_json::json!({"actor": "mei-agent", "for": "mei"}),
        "{some}"
    );
}
