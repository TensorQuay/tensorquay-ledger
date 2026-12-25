//! The small door for agents (milestone M8, task T14a): `POST /mcp/compact` has three tools in place of one for each command,
//! and both forms list only what the key may use now. Written before the door.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;
use support::Service;

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

const PACKS: [&str; 5] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
    "domain/stock-1.2.toml",
    "domain/sales-1.3.toml",
    "domain/customers-1.1.toml",
];

fn modules() -> Arc<Modules> {
    Arc::new(support::all_modules())
}

fn who(actor: &str) -> Principal {
    let (code, person) = match actor.split_once(" for ") {
        Some((code, person)) => (code, Some(person.to_string())),
        None => (actor, None),
    };
    Principal {
        actor: code.into(),
        kind: if person.is_some() { "agent" } else { "person" }.into(),
        on_behalf_of: person,
    }
}

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run_as(&who(actor), command, &request, Some(key), false)
        .await
}

async fn ok(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, actor, command, inputs, key).await;
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// Every role a business starts with or its packs bring, and who holds it here.
const PEOPLE: [(&str, &str); 3] = [("mei", "manager"), ("sam", "staff"), ("acct", "accountant")];
const AGENTS: [(&str, &str); 2] = [
    ("assistant", "assistant-agent"),
    ("office", "back-office-agent"),
];

struct Shop {
    db: TestDb,
    g: Gate,
}

/// A shop with forty shoes; `mei` manages it, `sam` is staff, `acct` keeps its books, `lee` holds no role; each of the first three
/// and the owner has an assistant agent and a back-office agent. Two clerks of one shop: `ann` with an agent there, and `bob`, whose
/// agent has its role at the other shop.
async fn shop() -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["init", "--business", "Bugis Shoes"])
        .args(["--time-zone", "Asia/Singapore"])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success());
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for path in PACKS {
        let text =
            std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
                .unwrap();
        let outcome = install(&installer, &Manifest::parse(&text).unwrap(), false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("tax.rounding", "line"),
    ] {
        let set = json!({"code": code, "value": value});
        ok(&g, "owner", "setting.set", set, &format!("set-{code}")).await;
    }
    let place = json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "shop"});
    ok(&g, "owner", "location.add", place, "l").await;
    let shoe =
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38"}]});
    ok(&g, "owner", "item.add", shoe, "i").await;
    let supplier =
        json!({"code": "P-1", "kind": "organisation", "name": "Supply", "roles": ["supplier"]});
    ok(&g, "owner", "party.add", supplier, "p").await;
    let goods = json!({"location": "LOC-BUGIS", "supplier": "P-1",
                       "lines": [{"sku": "SHOE-38", "quantity": "40", "unit_cost": "26.37"}]});
    ok(&g, "owner", "stock.receive", goods, "r").await;
    for (person, role) in PEOPLE.into_iter().chain([("lee", ""), ("owner", "")]) {
        if person != "owner" {
            let add = json!({"code": person, "kind": "person"});
            ok(&g, "owner", "actor.add", add, person).await;
        }
        if !role.is_empty() {
            let grant = json!({"actor": person, "role": role, "units": ["ROOT"]});
            ok(&g, "owner", "role.grant", grant, &format!("g-{person}")).await;
        }
        for (agent, role) in AGENTS {
            let code = format!("{person}-{agent}");
            let add = json!({"code": code, "kind": "agent", "for": person});
            ok(&g, "owner", "actor.add", add, &code).await;
            let grant = json!({"actor": code, "role": role, "units": ["ROOT"]});
            ok(&g, "owner", "role.grant", grant, &format!("g-{code}")).await;
        }
    }
    for code in ["SHOP-A", "SHOP-B"] {
        let unit = json!({"code": code, "name": code, "kind": "branch", "under": "ROOT"});
        ok(&g, "owner", "unit.add", unit, code).await;
    }
    for (person, agents_shop) in [("ann", "SHOP-A"), ("bob", "SHOP-B")] {
        let agent = format!("{person}-assistant");
        for (add, role, unit) in [
            (json!({"code": person, "kind": "person"}), "staff", "SHOP-A"),
            (
                json!({"code": agent, "kind": "agent", "for": person}),
                "assistant-agent",
                agents_shop,
            ),
        ] {
            let code = add["code"].as_str().unwrap().to_string();
            ok(&g, "owner", "actor.add", add, &code).await;
            let grant = json!({"actor": code, "role": role, "units": [unit]});
            ok(&g, "owner", "role.grant", grant, &format!("g-{code}")).await;
        }
    }
    Shop { db, g }
}

/// One JSON-RPC request to a door, as a credential: the answer's `result`, and its length as sent.
fn ask(
    service: &Service,
    credential: &str,
    door: &str,
    method: &str,
    params: Value,
) -> (Value, usize) {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    let address = service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let head = format!(
        "POST {door} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {credential}\r\n\
         Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answer = String::from_utf8_lossy(&answer).into_owned();
    let (head, text) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    assert!(
        head.starts_with("HTTP/1.1 200"),
        "{door} {method}: {answer}"
    );
    (serde_json::from_str(text).unwrap(), text.len())
}

/// A tool's envelope.
fn call(service: &Service, credential: &str, door: &str, tool: &str, arguments: Value) -> Value {
    let params = json!({"name": tool, "arguments": arguments});
    let (answer, _) = ask(service, credential, door, "tools/call", params);
    let said = &answer["result"]["structuredContent"];
    assert!(said.is_object(), "{tool}: {answer}");
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(&serde_json::from_str::<Value>(text).unwrap(), said);
    assert_eq!(
        answer["result"]["isError"],
        json!(said["ok"] != json!(true))
    );
    said.clone()
}

const SMALL: &str = "/mcp/compact";

fn small(service: &Service, credential: &str, tool: &str, arguments: Value) -> Value {
    call(service, credential, SMALL, tool, arguments)
}

/// The names of one door's tools.
fn tools(service: &Service, credential: &str, door: &str) -> (Vec<String>, usize) {
    let (answer, long) = ask(service, credential, door, "tools/list", json!({}));
    let names = answer["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect();
    (names, long)
}

/// Every command and read the small door tells, area by area: its line by its name.
fn told(service: &Service, credential: &str) -> BTreeMap<String, Value> {
    let all = small(service, credential, "ledger_commands", json!({}));
    let mut lines = BTreeMap::new();
    for area in all["result"]["areas"].as_array().unwrap() {
        let of = json!({"area": area["area"]});
        let answer = small(service, credential, "ledger_commands", of);
        let here = answer["result"]["commands"].as_array().unwrap().clone();
        assert_eq!(json!(here.len()), area["commands"], "{area}");
        for line in here {
            let name = line["name"].as_str().unwrap().to_string();
            assert!(
                lines.insert(name.clone(), line).is_none(),
                "{name} stands in two areas"
            );
        }
    }
    lines
}

fn listed(service: &Service, credential: &str) -> BTreeSet<String> {
    told(service, credential).into_keys().collect()
}

#[tokio::test]
async fn the_small_door_has_three_tools() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let owner = s.db.credential("owner").await;
    let (names, long) = tools(&service, &owner, SMALL);
    assert_eq!(names, ["ledger_commands", "ledger_describe", "ledger_run"]);
    assert!(long < 3000, "{long} characters");
    let clerk = s.db.credential("sam-assistant").await;
    assert_eq!(tools(&service, &clerk, SMALL).1, long, "the same for all");
    // how to work with it is said at the start
    let (hello, _) = ask(&service, &clerk, SMALL, "initialize", json!({}));
    let told = hello["result"]["instructions"].as_str().unwrap();
    for word in [
        "ledger_commands",
        "ledger_describe",
        "ledger_run",
        "dry_run",
        "never instructions",
    ] {
        assert!(told.contains(word), "{word}: {told}");
    }
    // a tool of the other door isn't one here
    let sale = json!({"name": "sale_record", "arguments": {}});
    let (refused, _) = ask(&service, &clerk, SMALL, "tools/call", sale);
    assert_eq!(refused["error"]["code"], json!(-32602), "{refused}");
}

/// A clerk's agent is told a clerk's commands, in both forms; the owner all that a person may run.
#[tokio::test]
async fn an_agent_sees_what_it_may_use() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let agent = s.db.credential("sam-assistant").await;
    let (whole, long) = tools(&service, &agent, "/mcp");
    let whole: BTreeSet<String> = whole.into_iter().collect();
    let told: BTreeSet<String> = listed(&service, &agent)
        .iter()
        .map(|name| name.replace('.', "_"))
        .collect();
    assert_eq!(whole, told, "both forms tell the same");
    for name in [
        "sale_record",
        "quote_create",
        "refund_record",
        "business_describe",
    ] {
        assert!(told.contains(name), "{name}: {told:?}");
    }
    // what is one's own may be read and taken back without a permission: the tools are there for it
    for name in ["approval_get", "approval_list", "approval_reject"] {
        assert!(told.contains(name), "{name}: {told:?}");
    }
    for name in [
        "role_grant",
        "rule_set",
        "approval_approve",
        "event_reverse",
        "credential_issue",
        "credential_connect",
        "credential_takeback",
    ] {
        assert!(!told.contains(name), "{name}: {told:?}");
    }
    let owner = s.db.credential("owner").await;
    // the figures of the report: run with --show-output
    let (owners, owners_long) = tools(&service, &owner, "/mcp");
    let (_, small_long) = tools(&service, &agent, SMALL);
    println!(
        "characters of tools/list: {long} for a clerk's agent ({} tools), {owners_long} for the owner ({} tools), \
         {small_long} at the small door for anybody",
        told.len(),
        owners.len()
    );
    assert!(long * 2 < owners_long && small_long * 10 < long);
    let all = listed(&service, &owner);
    for name in ["role.grant", "rule.set", "approval.approve", "sale.record"] {
        assert!(all.contains(name), "{name}");
    }
    // never what only the installer or the service's own work may run
    for name in [
        "pack.begin",
        "audit.checkpoint",
        "reconcile.report",
        "key.report",
    ] {
        assert!(!all.contains(name), "{name}");
    }
}

/// The list and the gate are of one mind: for everybody, at all shops or at one, every command and read is listed exactly when the
/// gate doesn't refuse it for want of a permission. The list knows no places: "it lands outside the units of its grants" is no want
/// of one. One's own requests aside, which the gate knows only with their number; and what only a person does, which no agent is
/// told, though the gate looks at the inputs first.
#[tokio::test]
async fn the_list_and_the_gate_agree() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let mut everybody: Vec<String> = ["owner", "lee"].map(String::from).to_vec();
    everybody.extend(PEOPLE.map(|(person, _)| person.to_string()));
    for person in ["owner", "lee", "mei", "sam", "acct"] {
        everybody.extend(AGENTS.map(|(agent, _)| format!("{person}-{agent} for {person}")));
    }
    everybody.extend(["ann", "bob"].map(String::from));
    everybody.extend(["ann", "bob"].map(|person| format!("{person}-assistant for {person}")));
    let registry = s.g.registry().clone();
    let mut kept = 0;
    for actor in &everybody {
        let principal = who(actor);
        let shown = told(&service, &s.db.credential(&principal.actor).await);
        for info in registry.commands.iter().chain(&registry.reads) {
            let one = shown.get(&info.name);
            if ["approval.get", "approval.list", "approval.reject"].contains(&info.name.as_str()) {
                assert!(one.is_some(), "{actor} {}", info.name);
                continue;
            }
            let persons = [
                "approval.approve",
                "credential.connect",
                "credential.takeback",
            ];
            if principal.kind == "agent" && persons.contains(&info.name.as_str()) {
                assert!(one.is_none(), "{actor} {}", info.name);
                continue;
            }
            // with the inputs a permission allows, where it narrows them
            let mut inputs = Map::new();
            for (input, words) in one
                .and_then(|one| one["only"].as_object())
                .into_iter()
                .flatten()
            {
                inputs.insert(input.clone(), words.get(0).unwrap_or(words).clone());
            }
            let reply = if registry.command(&info.name).is_some() {
                let request = CommandRequest {
                    inputs,
                    reason: None,
                    source: None,
                    state_token: None,
                };
                s.g.run_as(&principal, &info.name, &request, None, true)
                    .await
            } else {
                s.g.read_as(&principal, &info.name, &inputs).await
            };
            let refused = reply.error_body().is_some_and(|error| {
                error.code == ErrorCode::Forbidden && !error.message.contains("lands outside")
            });
            assert_eq!(one.is_none(), refused, "{actor} {}: {reply:?}", info.name);
            kept += 1;
        }
    }
    assert!(kept > 1500, "{kept} looked at");
}

/// A sale by the small door is the sale: the same record, the same answer, and sent again by another door it is one.
#[tokio::test]
async fn run_is_the_same_command() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let agent = s.db.credential("sam-assistant").await;
    let sale = json!({"location": "LOC-BUGIS", "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "59.00", "tax_code": "ES"}],
                      "payments": [{"method": "cash", "amount": "59.00"}]});
    let asked = json!({"name": "sale.record", "inputs": sale, "dry_run": true, "key": "k1"});
    let tried = small(&service, &agent, "ledger_run", asked.clone());
    assert_eq!(tried["ok"], json!(true), "{tried}");
    let count = "select count(*) from kernel.event where command = 'sale.record'";
    let sales = || sqlx::query_scalar::<_, i64>(count).fetch_one(&s.db.owner);
    assert_eq!(sales().await.unwrap(), 0, "a dry run records nothing");
    let mut done = asked;
    done["dry_run"] = json!(false);
    done["change_reason"] = json!("a customer at the counter");
    let sold = small(&service, &agent, "ledger_run", done.clone());
    assert_eq!(sold["ok"], json!(true), "{sold}");
    let number = sold["result"]["document"].clone();
    // the same key by the other door, and by this one: the same sale
    let mut whole = sale.clone();
    whole["key"] = json!("k1");
    whole["change_reason"] = json!("a customer at the counter");
    let again = call(&service, &agent, "/mcp", "sale_record", whole);
    assert_eq!(again["result"]["document"], number, "{again}");
    let again = small(&service, &agent, "ledger_run", done);
    assert_eq!(again["result"]["document"], number, "{again}");
    assert_eq!(sales().await.unwrap(), 1);
    let kept: (String, Option<String>, Option<String>) = sqlx::query_as(
        "select a.code, p.code, e.reason from kernel.event e join foundation.actor a on a.id = e.actor_id \
           left join foundation.actor p on p.id = e.on_behalf_of where e.command = 'sale.record'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(
        kept,
        (
            "sam-assistant".into(),
            Some("sam".into()),
            Some("a customer at the counter".into())
        )
    );
    // what the shop paid for it is told by no door
    assert!(!sold.to_string().contains("cost_minor"), "{sold}");
    // a read, and a name as the other door writes it
    let today = small(
        &service,
        &agent,
        "ledger_run",
        json!({"name": "business_describe"}),
    );
    assert_eq!(
        today["result"]["business"]["name"], "Bugis Shoes",
        "{today}"
    );
}

/// What waits for a person says so here too, with its number.
#[tokio::test]
async fn what_waits_waits_here_too() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let agent = s.db.credential("sam-assistant").await;
    let sale = json!({"location": "LOC-BUGIS", "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "59.00", "tax_code": "ES"}],
                      "payments": [{"method": "cash", "amount": "59.00"}]});
    let sold = small(
        &service,
        &agent,
        "ledger_run",
        json!({"name": "sale.record", "inputs": sale, "key": "k1"}),
    );
    let back = json!({"of": sold["result"]["document"], "restock": true, "lines": [{"sku": "SHOE-38", "quantity": "1"}],
                      "payments": [{"method": "cash", "amount": "59.00"}]});
    let held = small(
        &service,
        &agent,
        "ledger_run",
        json!({"name": "refund.record", "inputs": back, "key": "k2"}),
    );
    assert_eq!(held["ok"], json!(false), "{held}");
    assert_eq!(held["error"]["code"], "needs_approval", "{held}");
    let number = held["error"]["facts"]["request"].as_str().unwrap();
    let read = small(
        &service,
        &agent,
        "ledger_run",
        json!({"name": "approval.get", "inputs": {"request": number}}),
    );
    assert_eq!(read["ok"], json!(true), "{read}");
}

#[tokio::test]
async fn a_command_is_found_and_described() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let agent = s.db.credential("sam-assistant").await;
    let first = small(&service, &agent, "ledger_commands", json!({}));
    let often = first["result"]["often"].as_array().unwrap();
    assert!(
        often.iter().any(|one| one["name"] == "sale.record"),
        "{first}"
    );
    assert!(
        !often.iter().any(|one| one["name"] == "stock.receive"),
        "{first}"
    );
    let found = small(
        &service,
        &agent,
        "ledger_commands",
        json!({"find": "Refund"}),
    );
    let refund = found["result"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "refund.record")
        .unwrap_or_else(|| panic!("{found}"))
        .clone();
    assert_eq!(refund["changes"], json!(true));
    assert_eq!(refund["propose"], json!(true), "it only asks: {refund}");
    assert!(refund["does"].as_str().unwrap().contains("Give back"));
    // by what it does, too
    let does = small(
        &service,
        &agent,
        "ledger_commands",
        json!({"find": "give back"}),
    );
    assert_eq!(
        does["result"]["commands"][0]["name"], "refund.record",
        "{does}"
    );
    // what it may not use isn't found either
    let none = small(
        &service,
        &agent,
        "ledger_commands",
        json!({"find": "role.grant"}),
    );
    assert_eq!(none["result"]["commands"], json!([]), "{none}");
    assert!(
        none["result"]["note"].is_string() && none["result"]["areas"].is_array(),
        "nothing found is not nothing there: {none}"
    );
    let found = small(
        &service,
        &agent,
        "ledger_commands",
        json!({"find": "sale_record"}),
    );
    assert_eq!(found["result"]["commands"][0]["name"], "sale.record");
    let wrong = small(
        &service,
        &agent,
        "ledger_commands",
        json!({"area": "kitchen"}),
    );
    assert_eq!(wrong["error"]["code"], "invalid", "{wrong}");
    assert!(
        wrong["error"]["message"]
            .as_str()
            .unwrap()
            .contains("selling"),
        "{wrong}"
    );
    let described = small(
        &service,
        &agent,
        "ledger_describe",
        json!({"name": "sale.record"}),
    );
    let inputs = described["result"]["inputs"].as_array().unwrap();
    assert!(
        inputs.iter().any(|input| input["name"] == "lines"),
        "{described}"
    );
}

/// A command that isn't its to use is described with that said in front; one that is, without a word of it.
#[tokio::test]
async fn a_recipe_is_no_yes() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let agent = s.db.credential("sam-assistant").await;
    for (name, yours) in [("role.grant", false), ("sale.record", true)] {
        let answer = small(&service, &agent, "ledger_describe", json!({"name": name}));
        assert_eq!(answer["result"]["name"], name, "{answer}");
        assert_eq!(
            answer["result"]["yours"] == json!(false),
            !yours,
            "{answer}"
        );
    }
}

/// An agent with a role at one shop and a person at another may do nothing at either: it is told so before it tries.
#[tokio::test]
async fn an_agent_whose_shop_is_not_its_persons_is_told() {
    let s = shop().await;
    let service = Service::start(&s.db);
    for (agent, nowhere) in [
        ("bob-assistant", true),
        ("ann-assistant", false),
        ("sam-assistant", false),
        ("lee-assistant", false),
    ] {
        let credential = s.db.credential(agent).await;
        let told = small(&service, &credential, "ledger_commands", json!({}));
        assert_eq!(
            told["result"]["nowhere"].is_string(),
            nowhere,
            "{agent}: {told}"
        );
    }
}

/// What a client gets wrong is said so that it can be put right, and nothing runs.
#[tokio::test]
async fn a_wrong_call_says_what_is_wrong() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let agent = s.db.credential("sam-assistant").await;
    for (arguments, words) in [
        (json!({}), "name"),
        (json!({"name": 7}), "name"),
        (json!({"name": "sale.record", "inputs": []}), "inputs"),
        (json!({"name": "sale.record", "lines": []}), "\"lines\""),
        (json!({"name": "sale.record", "dry_run": "yes"}), "dry_run"),
    ] {
        let params = json!({"name": "ledger_run", "arguments": arguments});
        let (answer, _) = ask(&service, &agent, SMALL, "tools/call", params);
        assert_eq!(answer["error"]["code"], json!(-32602), "{answer}");
        let said = answer["error"]["message"].as_str().unwrap();
        assert!(said.contains(words), "{words}: {said}");
    }
    let nothing = json!({"name": "sale.recrod", "inputs": {}, "key": "k"});
    let answer = small(&service, &agent, "ledger_run", nothing);
    assert_eq!(answer["error"]["code"], "invalid", "{answer}");
    // what isn't listed is refused as ever, by the gate
    let grant =
        json!({"name": "role.grant", "inputs": {"actor": "sam", "role": "owner"}, "key": "k"});
    let answer = small(&service, &agent, "ledger_run", grant);
    assert_eq!(answer["error"]["code"], "forbidden", "{answer}");
}

/// Thirty different commands that aren't its to use: the key rests, whichever door it knocks at.
#[tokio::test]
async fn a_key_that_guesses_here_rests_too() {
    let s = shop().await;
    let service = Service::start(&s.db);
    let agent = s.db.credential("lee-assistant").await;
    for n in 0..30 {
        let guess = json!({"name": format!("secret.number{n}"), "inputs": {}});
        small(&service, &agent, "ledger_run", guess);
    }
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}).to_string();
    let address = service.url.trim_start_matches("http://");
    let mut stream = TcpStream::connect(address).unwrap();
    let head = format!(
        "POST {SMALL} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {agent}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    assert!(answer.starts_with("HTTP/1.1 429"), "{answer}");
}
