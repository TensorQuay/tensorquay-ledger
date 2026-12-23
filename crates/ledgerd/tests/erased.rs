//! Erased means erased (milestone M8). A person goes through everything a shop does with a customer, is erased with
//! `party.redact`, and is then looked for in every column of every table, taken from the catalogue (`support::left_of`).
//! Before, the name, phone and e-mail stayed in the rows of imported files, in requests, in follow-ups, in kept
//! refusals, in tasks and in the reasons of events. Every person here is made up. Written before the migration.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;
use support::left_of;

const PACKS: [&str; 5] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
    "domain/stock-1.1.toml",
    "domain/sales-1.1.toml",
    "domain/customers-1.1.toml",
];

/// The person who is erased, by everything she is known by.
const NAME: &str = "Zoe Koh Mei Ling";
const PHONE: &str = "+65 8111 2233";
const DIGITS: &str = "81112233";
const EMAIL: &str = "zoe.koh@example.com";
const HANDLE: &str = "zoekicks";
const NOTE: &str = "mornings only";
const PROOF: &str = "paper slip 77";
const HERS: [&str; 6] = [NAME, DIGITS, EMAIL, HANDLE, NOTE, PROOF];

fn modules() -> Arc<Modules> {
    Arc::new(support::all_modules())
}

fn who(actor: &str) -> Principal {
    let (code, person) = match actor.split_once(" for ") {
        Some((agent, person)) => (agent, Some(person.to_string())),
        None => (actor, None),
    };
    Principal {
        actor: code.into(),
        kind: if person.is_some() { "agent" } else { "person" }.into(),
        on_behalf_of: person,
    }
}

async fn run_because(
    g: &Gate,
    actor: &str,
    command: &str,
    inputs: Value,
    key: &str,
    reason: Option<&str>,
) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: reason.map(str::to_string),
        source: None,
        state_token: None,
    };
    ledger_services::run_as(g, &who(actor), command, &request, Some(key), false).await
}

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    run_because(g, actor, command, inputs, key, None).await
}

async fn ok(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, actor, command, inputs, key).await;
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The command waits for a person: the request's number.
async fn held(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> String {
    let reply = run(g, actor, command, inputs, key).await;
    let e = reply
        .error_body()
        .unwrap_or_else(|| panic!("{command} {key} is not held: {reply:?}"));
    e.facts["request"]
        .as_str()
        .unwrap_or_else(|| panic!("{e:?}"))
        .to_string()
}

struct Shop {
    db: TestDb,
    g: Gate,
}

const AGENT: &str = "mei-office for mei";

/// A shop with its packs; `mei` manages it and has a back-office agent, `sam` is staff.
async fn shop() -> Shop {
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
        ("sales.method.bank", "BANK"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("tax.rounding", "line"),
    ] {
        ok(
            &g,
            "owner",
            "setting.set",
            json!({"code": code, "value": value}),
            &format!("set-{code}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "location.add",
        json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "shop"}),
        "loc",
    )
    .await;
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38"}]}),
        "shoe",
    )
    .await;
    ok(&g, "owner", "field.add",
       json!({"record_type": "party", "name": "instagram", "data_type": "text", "field_class": "personal"}), "f").await;
    for (person, role) in [("mei", "manager"), ("sam", "staff")] {
        ok(
            &g,
            "owner",
            "actor.add",
            json!({"code": person, "kind": "person"}),
            person,
        )
        .await;
        ok(
            &g,
            "owner",
            "role.grant",
            json!({"actor": person, "role": role, "units": ["ROOT"]}),
            &format!("g-{person}"),
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "actor.add",
        json!({"code": "mei-office", "kind": "agent", "for": "mei"}),
        "mo",
    )
    .await;
    ok(
        &g,
        "owner",
        "role.grant",
        json!({"actor": "mei-office", "role": "back-office-agent", "units": ["ROOT"]}),
        "g-mo",
    )
    .await;
    ok(&g, "owner", "party.add", json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]}), "sup").await;
    ok(
        &g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
        "lines": [{"sku": "SHOE-38", "quantity": "20", "unit_cost": "26.00"}]}),
        "r0",
    )
    .await;
    Shop { db, g }
}

/// A file of parties, mapped, previewed and applied: its batch.
async fn file(s: &Shop, name: &str, rows: &[[&str; 6]], key: &str) -> String {
    let rows: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(n, cells)| json!({"n": n + 1, "cells": cells}))
        .collect();
    let up = json!({"kind": "parties", "file_name": name, "file_digest": "a".repeat(128), "total_rows": rows.len(),
                    "headers": ["code", "name", "kind", "phone", "email", "instagram"], "rows": rows});
    let batch = ok(&s.g, "owner", "import.upload", up, &format!("{key}-up")).await["batch"]
        .as_str()
        .unwrap()
        .to_string();
    let columns = json!({"1": "code", "2": "name", "3": "kind", "4": "phone", "5": "email", "6": "instagram"});
    ok(
        &s.g,
        "owner",
        "import.map",
        json!({"batch": batch, "columns": columns, "fixed": {"roles": "customer"}}),
        &format!("{key}-map"),
    )
    .await;
    ok(
        &s.g,
        "owner",
        "import.preview",
        json!({"batch": batch}),
        &format!("{key}-pv"),
    )
    .await;
    ok(
        &s.g,
        "owner",
        "import.apply",
        json!({"batch": batch}),
        &format!("{key}-ap"),
    )
    .await;
    batch
}

async fn rule(s: &Shop, inputs: Value) {
    let key = format!("rule-{}", inputs["code"].as_str().unwrap());
    ok(&s.g, "owner", "rule.set", inputs, &key).await;
}

fn note(party: &str, body: &str) -> Value {
    json!({"party": party, "body": body})
}

async fn erase(s: &Shop, code: &str) -> Value {
    let reply = run_because(
        &s.g,
        "owner",
        "party.redact",
        json!({"code": code}),
        &format!("erase-{code}"),
        Some("their request of 23 December"),
    )
    .await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

/// The search finds a word in a text, in a json, in an array, in any schema; and a phone however it is written.
#[tokio::test]
async fn the_search_finds_a_word_wherever_it_stands() {
    let db = support::fresh().await;
    for sql in [
        "create schema mod_later",
        "create table mod_later.one (id uuid default uuidv7(), a text, b jsonb, c text[], d varchar(40), n integer)",
        "insert into mod_later.one (a) values ('call Zoe Koh Mei Ling')",
        "insert into mod_later.one (b) values ('{\"x\": [{\"to\": \"zoe.koh@example.com\"}]}')",
        "insert into mod_later.one (c, n) values (array['no', '(8111) 22-33'], 81112233)",
        "insert into mod_later.one (d) values ('zoeXkoh@example.com')",
        "create materialized view mod_later.seen as select a as again from mod_later.one",
    ] {
        sqlx::query(sql).execute(&db.owner).await.unwrap();
    }
    let left = left_of(&db, &[NAME, DIGITS, EMAIL]).await;
    let places: Vec<&str> = left.keys().map(String::as_str).collect();
    assert_eq!(
        places,
        [
            "mod_later.one.a",
            "mod_later.one.b",
            "mod_later.one.c",
            "mod_later.seen.again"
        ],
        "{left:?}"
    );
}

/// A person goes through everything, by the shop's people and by an agent, and is erased: no column of any table holds
/// anything they were known by.
#[tokio::test]
async fn nothing_of_an_erased_person_is_left() {
    let s = shop().await;
    // a file with their row, and a row of theirs that fails, so that the file is not finished
    file(
        &s,
        "Zoe Koh Mei Ling.csv",
        &[
            ["P-0001", NAME, "person", PHONE, EMAIL, HANDLE],
            ["P-0009", NAME, "alien", "8111-2233", EMAIL, HANDLE],
        ],
        "f1",
    )
    .await;
    // the same person entered twice, and merged
    ok(&s.g, "owner", "customer.add",
       json!({"code": "P-0002", "kind": "person", "name": NAME, "phone": PHONE,
              "consent": [{"channel": "sms", "status": "given", "source": "form", "evidence": PROOF}]}), "p2").await;
    ok(
        &s.g,
        "owner",
        "party.merge",
        json!({"survivor": "P-0001", "duplicate": "P-0002"}),
        "merge",
    )
    .await;
    ok(&s.g, "owner", "note.add", note("P-0001", NOTE), "n1").await;
    ok(&s.g, "owner", "contact.plan",
       json!({"party": "P-0001", "channel": "sms", "reason": "order_ready", "due_on": "2086-01-05"}), "c1").await;
    // a sale and an invoice, each for a reason that names them
    let sale = json!({"location": "LOC-BUGIS", "party": "P-0001",
                      "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "59.00", "tax_code": "SR"}]});
    let mut paid = sale.clone();
    paid["payments"] = json!([{"method": "cash", "amount": "59.00"}]);
    for (command, inputs, key) in [("sale.record", paid, "s1"), ("invoice.issue", sale, "i1")] {
        let reply = run_because(
            &s.g,
            "owner",
            command,
            inputs,
            key,
            Some("for Zoe Koh Mei Ling, 8111 2233"),
        )
        .await;
        assert!(reply.is_ok(), "{command}: {reply:?}");
    }
    // follow-ups that carry what the command said: one done, one refused with its task, one that waits
    rule(&s, json!({"code": "ask-again", "applies_to": "command:party.update", "effect": "follow-up", "condition": "true",
                    "follow_command": "note.add", "follow_inputs": {"party": "{code}", "body": "{email}"}})).await;
    rule(&s, json!({"code": "ask-nobody", "applies_to": "command:party.update", "effect": "follow-up", "condition": "true",
                    "follow_command": "note.add", "follow_inputs": {"party": "P-NOBODY", "body": "{phone}"}})).await;
    let update = json!({"code": "P-0001", "email": EMAIL, "phone": PHONE});
    ok(&s.g, "owner", "party.update", update.clone(), "u1").await;
    s.g.run_job("follow-up", "w").await.unwrap();
    ok(&s.g, "owner", "party.update", update, "u2").await;
    // an agent's requests: one approved, one said no to for a reason that names them, one that waits
    rule(&s, json!({"code": "agents-ask", "applies_to": "command:note.add", "effect": "approval", "condition": "true",
                    "roles": ["back-office-agent"]})).await;
    let words = "Zoe Koh Mei Ling asks to be called on +65 81112233, mornings only (paper slip 77)";
    let approved = held(&s.g, AGENT, "note.add", note("P-0001", words), "h1").await;
    ok(
        &s.g,
        "owner",
        "approval.approve",
        json!({"request": approved}),
        "h1-yes",
    )
    .await;
    let said_no = held(&s.g, AGENT, "note.add", note("P-0001", words), "h2").await;
    let no = run_because(
        &s.g,
        "owner",
        "approval.reject",
        json!({"request": said_no}),
        "h2-no",
        Some("zoe.koh@example.com asked not to"),
    )
    .await;
    assert!(no.is_ok(), "{no:?}");
    let waits = held(&s.g, AGENT, "note.add", note("P-0001", words), "h3").await;
    // a refusal whose words and facts quote what was given
    rule(&s, json!({"code": "no-notes", "applies_to": "command:note.add", "effect": "refuse", "condition": "body != \"\"",
                    "roles": ["staff"]})).await;
    let refused = run(&s.g, "sam", "note.add", note("P-0001", words), "r1").await;
    assert_eq!(refused.exit_code(), 2, "{refused:?}");

    // they stand in every place this test is about, or it shows nothing there
    let before = left_of(&s.db, &HERS).await;
    for place in [
        "control.import_row.cells",
        "control.import_batch.file_name",
        "control.pending_command.inputs",
        "control.follow_up.inputs",
        "control.refused_key.refusal",
        "control.task.subject",
        "kernel.event.reason",
        "kernel.party_version.name",
        "kernel.record_custom_personal.custom",
        "mod_customers.note.body",
        "mod_customers.consent.evidence",
    ] {
        assert!(
            before.contains_key(place),
            "{place} never held them: {before:?}"
        );
    }

    erase(&s, "P-0001").await;
    let left = left_of(&s.db, &HERS).await;
    // what the chain covers can't be blanked: name the commands that wrote it there
    let written: Vec<(i64, String, Value, Value)> = sqlx::query_as(
        "select seq, command, inputs, result from kernel.event where inputs::text || result::text ~* $1 order by seq",
    )
    .bind(format!("{NAME}|8111.?2233|{EMAIL}|{HANDLE}|{NOTE}|{PROOF}"))
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert!(
        left.is_empty(),
        "still there: {left:#?}\nin the chain: {written:#?}"
    );
    let status: String =
        sqlx::query_scalar("select status from control.pending_command where number = $1")
            .bind(&waits)
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(
        status, "refused",
        "a request that names them does not wait on"
    );
    assert_eq!(
        number(
            &s.db,
            "select count(*) from control.follow_up where status = 'waiting'"
        )
        .await,
        0
    );
    let chain: Value =
        sqlx::query_scalar("select kernel.verify_chain(id) from foundation.business")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(chain["ok"], true, "{chain}");
}

/// A command refused is kept under its key with the words of its refusal: do they quote what was given?
#[tokio::test]
async fn a_refusal_keeps_what_it_quotes() {
    let s = shop().await;
    let zoe = json!({"code": "P-0001", "kind": "person", "name": NAME, "phone": PHONE, "email": EMAIL, "instagram": HANDLE,
                     "roles": ["customer"]});
    ok(&s.g, "owner", "party.add", zoe.clone(), "p1").await;
    let with = |field: &str, value: &str| {
        let mut inputs = zoe.clone();
        inputs[field] = json!(value);
        inputs
    };
    for command in ["party.add", "customer.add"] {
        for (what, inputs) in [
            ("a code taken", zoe.clone()),
            ("a phone already known", with("code", "P-0002")),
            ("an e-mail that is none", {
                let mut inputs = with("email", "zoe.koh at example.com");
                inputs["code"] = json!("P-0003");
                inputs
            }),
        ] {
            let reply = run(&s.g, "owner", command, inputs, &format!("{command} {what}")).await;
            assert!(
                [0, 2].contains(&reply.exit_code()),
                "{command}, {what}: {reply:?}"
            );
        }
    }
    let kept: Vec<(String, Value)> =
        sqlx::query_as("select key, refusal from control.refused_key order by key")
            .fetch_all(&s.db.owner)
            .await
            .unwrap();
    // the core refuses a code that is taken and quotes the code; a phone already known and an e-mail that is none are taken
    let keys: Vec<&str> = kept.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys.iter()
            .filter(|key| key.ends_with("a code taken"))
            .count(),
        2,
        "{keys:?}"
    );
    for (key, refusal) in &kept {
        let words = refusal.to_string();
        assert!(
            words.contains("is already used by a party"),
            "{key}: {words}"
        );
        assert!(
            !words.contains(NAME) && !words.contains("8111") && !words.contains("zoe"),
            "{key}: {words}"
        );
    }
    for code in ["P-0001", "P-0002", "P-0003"] {
        run_because(
            &s.g,
            "owner",
            "party.redact",
            json!({"code": code}),
            &format!("erase {code}"),
            Some("asked"),
        )
        .await;
    }
    let left = left_of(&s.db, &[NAME, DIGITS, EMAIL, HANDLE, "zoe.koh"]).await;
    assert!(left.is_empty(), "still there: {left:#?}");
}

/// Who is erased stays erased: no command and no file gives an erased party a name, a phone, an e-mail or a personal
/// field again. Who comes back is a new party.
#[tokio::test]
async fn an_erased_party_stays_erased() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "customer.add",
        json!({"code": "P-0001", "kind": "person", "name": NAME, "phone": PHONE}),
        "p1",
    )
    .await;
    erase(&s, "P-0001").await;
    let mut wrong = Vec::new();
    for (n, inputs) in [
        json!({"name": NAME}),
        json!({"phone": PHONE}),
        json!({"email": EMAIL}),
        json!({"instagram": HANDLE}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut inputs = inputs;
        inputs["code"] = json!("P-0001");
        let reply = run(
            &s.g,
            "owner",
            "party.update",
            inputs.clone(),
            &format!("u{n}"),
        )
        .await;
        let rule = reply
            .error_body()
            .and_then(|e| e.rule.as_ref())
            .map(|r| r.id.clone());
        if rule.as_deref() != Some("party.redacted") {
            wrong.push(format!("{inputs}: {reply:?}"));
        }
    }
    let left = left_of(&s.db, &[NAME, DIGITS, EMAIL, HANDLE]).await;
    assert!(
        wrong.is_empty() && left.is_empty(),
        "taken: {wrong:#?}\nthere again: {left:#?}"
    );
}

async fn number(db: &TestDb, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&db.owner).await.unwrap()
}

/// Two people have the same name. One is erased: the other keeps everything, and so does a number that only holds the same
/// digits, an amount and an order's.
#[tokio::test]
async fn another_person_of_the_same_name_keeps_everything() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "customer.add",
        json!({"code": "P-0001", "kind": "person", "name": NAME, "phone": PHONE}),
        "p1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "customer.add",
        json!({"code": "P-0002", "kind": "person", "name": NAME, "phone": "+65 8999 0000"}),
        "p2",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "note.add",
        note("P-0002", "of the other"),
        "n2",
    )
    .await;
    rule(&s, json!({"code": "agents-ask", "applies_to": "command:note.add", "effect": "approval", "condition": "true",
                    "roles": ["back-office-agent"]})).await;
    let theirs = held(
        &s.g,
        AGENT,
        "note.add",
        note(
            "P-0002",
            "Zoe Koh Mei Ling, order 1811122330, S$81112233.00, 8999 0000",
        ),
        "h1",
    )
    .await;
    // each way a file may write the erased one's phone, a row that fails each, and a last row of the other's
    let ways = [
        "8111 2233",
        "+6581112233",
        "0065 8111-2233",
        "6581112233",
        "(65) 8111.2233",
        "81112233",
    ];
    let mut rows: Vec<[&str; 6]> = ways
        .iter()
        .map(|way| ["P-0005", "S1811122330", "alien", way, "", ""])
        .collect();
    rows.push([
        "P-0006",
        NAME,
        "alien",
        "1811122330",
        "x81112233.4@example.com",
        "",
    ]);
    // a column none of whose values fits is not mapped: one row is good
    rows.push(["P-0007", "Someone Else", "person", "", "", ""]);
    file(&s, "a file.csv", &rows, "f").await;

    erase(&s, "P-0001").await;
    let cells: Vec<Value> = sqlx::query_scalar(
        "select cells from control.import_row where cells is not null order by row_no",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    for (way, cells) in ways.iter().zip(&cells) {
        assert_eq!(cells[1], "S1811122330", "the order's number is another's");
        assert!(
            !cells[3].as_str().unwrap().contains("2233"),
            "{way}: {cells}"
        );
    }
    assert_eq!(
        cells[ways.len()],
        json!([
            "P-0006",
            NAME,
            "alien",
            "1811122330",
            "x81112233.4@example.com",
            ""
        ])
    );
    let (status, inputs): (String, Value) =
        sqlx::query_as("select status, inputs from control.pending_command where number = $1")
            .bind(&theirs)
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(
        (status.as_str(), inputs["body"].as_str().unwrap()),
        (
            "pending",
            "Zoe Koh Mei Ling, order 1811122330, S$81112233.00, 8999 0000"
        )
    );
    let name: String = sqlx::query_scalar("select v.name from kernel.party p join kernel.party_version v on v.party_id = p.id where p.code = 'P-0002'")
        .fetch_one(&s.db.owner).await.unwrap();
    assert_eq!(name, NAME);
    assert_eq!(
        number(
            &s.db,
            "select count(*) from mod_customers.note where body = 'of the other'"
        )
        .await,
        1
    );
}

/// What the chain covers can't be blanked: the answer says where it is, and to who holds `personal`, in which events. The
/// erasure's own reason and key must not name them, and nothing is blanked when they do.
#[tokio::test]
async fn what_must_stay_is_said() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "customer.add",
        json!({"code": "P-ZOE", "kind": "person", "name": NAME, "phone": PHONE}),
        "add-81112233",
    )
    .await;
    let sale = json!({"location": "LOC-BUGIS", "party": "P-ZOE", "payments": [{"method": "cash", "amount": "59.00"}],
                      "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "59.00", "tax_code": "SR"}]});
    let warned = run_because(
        &s.g,
        "owner",
        "sale.record",
        sale,
        "s1",
        Some("for 8111 2233"),
    )
    .await;
    assert!(
        warned
            .warnings()
            .iter()
            .any(|w| w["rule"] == "history.no-contacts"),
        "{warned:?}"
    );
    for (key, reason) in [
        ("e1", "Zoe Koh Mei Ling asked"),
        ("e2", "81112233 asked"),
        ("e-81112233", "asked"),
    ] {
        let refused = run_because(
            &s.g,
            "owner",
            "party.redact",
            json!({"code": "P-ZOE"}),
            key,
            Some(reason),
        )
        .await;
        let e = refused
            .error_body()
            .unwrap_or_else(|| panic!("{key} {reason}: {refused:?}"));
        assert_eq!(e.rule.as_ref().unwrap().id, "party.erasure-names-them");
        assert!(
            !format!("{e:?}").contains("8111") && !format!("{e:?}").contains("Zoe"),
            "{e:?}"
        );
    }
    assert!(
        left_of(&s.db, &[NAME])
            .await
            .contains_key("kernel.party_version.name"),
        "a refused erasure blanks nothing"
    );

    let reply = run_because(
        &s.g,
        "owner",
        "party.redact",
        json!({"code": "P-ZOE"}),
        "e3",
        Some("their request"),
    )
    .await;
    let result = reply.result_value().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(result["blanked"]["reasons"], 1, "{result}");
    let sold: i64 = number(
        &s.db,
        "select seq from kernel.event where command = 'sale.record'",
    )
    .await;
    assert_eq!(result["reasons_blanked"], json!([sold]));
    let stays = result["stays"].as_array().unwrap();
    let places: Vec<&str> = stays
        .iter()
        .filter_map(|one| one["place"].as_str())
        .collect();
    assert_eq!(places, ["an event's key", "the party's code"], "{result}");
    let added: i64 = number(
        &s.db,
        "select seq from kernel.event where idempotency_key = 'add-81112233'",
    )
    .await;
    let said = serde_json::to_string(&reply.warnings()).unwrap();
    assert!(
        said.contains(&format!("(events {added})")) && said.contains("backups made before now"),
        "{said}"
    );
    let left = left_of(&s.db, &[NAME, DIGITS]).await;
    assert_eq!(
        left.keys().collect::<Vec<_>>(),
        ["kernel.event.idempotency_key"],
        "{left:?}"
    );
}

/// Applied again with `update`, a file whose first row is done and gone does not write the row that repeats it over the
/// record; ended, it says what was left undone, and answers without its rows.
#[tokio::test]
async fn a_file_partly_applied_is_answered_without_its_rows() {
    let s = shop().await;
    let rows = [
        ["P-0001", "Zoe One", "person", "", "", ""],
        ["P-0001", "Zoe Two", "person", "", "", ""],
        ["P-0002", "Bad", "alien", "", "", ""],
    ];
    let rows: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(n, cells)| json!({"n": n + 1, "cells": cells}))
        .collect();
    let up = json!({"kind": "parties", "file_name": "two.csv", "file_digest": "c".repeat(128), "total_rows": 3,
                    "headers": ["code", "name", "kind", "phone", "email", "instagram"], "rows": rows});
    let batch = ok(&s.g, "owner", "import.upload", up, "up").await["batch"].clone();
    let map = json!({"batch": batch, "columns": {"1": "code", "2": "name", "3": "kind"}, "fixed": {"roles": "customer"}, "on_duplicate": "update"});
    ok(&s.g, "owner", "import.map", map, "map").await;
    ok(
        &s.g,
        "owner",
        "import.preview",
        json!({"batch": batch}),
        "pv",
    )
    .await;
    ok(&s.g, "owner", "import.apply", json!({"batch": batch}), "ap").await;
    let gone = "select count(*) from control.import_row where cells is null";
    assert_eq!(
        number(&s.db, gone).await,
        1,
        "the row that is done is gone, the others stay"
    );
    let again = ok(
        &s.g,
        "owner",
        "import.apply",
        json!({"batch": batch}),
        "ap2",
    )
    .await;
    assert_eq!(
        (
            &again["counts"]["done"],
            &again["counts"]["skipped"],
            &again["counts"]["failed"]
        ),
        (&json!(1), &json!(1), &json!(1)),
        "{again}"
    );
    let name: String = sqlx::query_scalar("select name from kernel.party_version where superseded_by_event_id is null and name like 'Zoe%'")
        .fetch_one(&s.db.owner).await.unwrap();
    assert_eq!(name, "Zoe One");
    let closed = ok(&s.g, "owner", "import.close", json!({"batch": batch}), "cl").await;
    assert_eq!(
        (&closed["state"], &closed["left_undone"]),
        (&json!("closed"), &json!({"failed": 1, "waiting": 0})),
        "{closed}"
    );
    assert_eq!(number(&s.db, gone).await, 3);
    let after = run(
        &s.g,
        "owner",
        "import.apply",
        json!({"batch": batch}),
        "ap3",
    )
    .await;
    assert_eq!(after.exit_code(), 4, "{after:?}");
    let said =
        s.g.read_as(
            &who("owner"),
            "import.describe",
            json!({"batch": batch}).as_object().unwrap(),
        )
        .await;
    let said = said.result_value().unwrap()["note"].to_string();
    assert!(said.contains("rows are deleted"), "{said}");
    // a file applied whole keeps no row, not even the one that repeated another; nor does one that is cancelled
    let whole = file(
        &s,
        "w.csv",
        &[
            ["P-0003", "A", "person", "", "", ""],
            ["P-0003", "B", "person", "", "", ""],
        ],
        "w",
    )
    .await;
    assert_eq!(
        number(
            &s.db,
            "select count(*) from control.import_row where cells is not null"
        )
        .await,
        0
    );
    let again = ok(
        &s.g,
        "owner",
        "import.apply",
        json!({"batch": whole}),
        "w-ap2",
    )
    .await;
    assert_eq!(
        (&again["counts"]["done"], &again["counts"]["skipped"]),
        (&json!(1), &json!(1)),
        "{again}"
    );
    let up = json!({"kind": "parties", "file_name": "c.csv", "file_digest": "e".repeat(128), "total_rows": 1,
                    "headers": ["code"], "rows": [{"n": 1, "cells": ["P-0004"]}]});
    let cancelled = ok(&s.g, "owner", "import.upload", up, "c-up").await["batch"].clone();
    ok(
        &s.g,
        "owner",
        "import.cancel",
        json!({"batch": cancelled}),
        "c-no",
    )
    .await;
    assert_eq!(
        number(
            &s.db,
            "select count(*) from control.import_row where cells is not null"
        )
        .await,
        0
    );
}

/// A file nobody finished is ended on the thirtieth day by the nightly job, by a command of its own, and its rows go.
#[tokio::test]
async fn a_file_nobody_finished_goes_after_thirty_days() {
    let s = shop().await;
    let partly = file(
        &s,
        "one.csv",
        &[
            ["P-0001", NAME, "person", PHONE, "", ""],
            ["P-0002", NAME, "alien", PHONE, "", ""],
        ],
        "f1",
    )
    .await;
    let up = json!({"kind": "parties", "file_name": "b.csv", "file_digest": "d".repeat(128), "total_rows": 1,
                    "headers": ["code"], "rows": [{"n": 1, "cells": ["Zoe Koh Mei Ling"]}]});
    let only_up = ok(&s.g, "owner", "import.upload", up, "f2").await["batch"]
        .as_str()
        .unwrap()
        .to_string();
    for (days, ended) in [(29, 0), (30, 2)] {
        // the clock is the database's: the last step is put back instead
        let mut tx = s.db.owner.begin().await.unwrap();
        sqlx::query("select set_config('ledger.redacting', 'yes', true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("update control.import_batch set last_step_at = clock_timestamp() - make_interval(days => $1)")
            .bind(days).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
        let run = s.g.run_job("clear-imports", "w").await.unwrap();
        let ledger_gate::jobs::JobRun::Ran {
            status, outcome, ..
        } = &run
        else {
            panic!("{run:?}")
        };
        assert_eq!(
            (status.as_str(), &outcome["count"]),
            ("done", &json!(ended)),
            "day {days}: {outcome}"
        );
    }
    let states: Vec<(String, String)> =
        sqlx::query_as("select code, state from control.import_batch order by code")
            .fetch_all(&s.db.owner)
            .await
            .unwrap();
    assert_eq!(
        states,
        [(partly, "closed".into()), (only_up, "cancelled".into())]
    );
    assert_eq!(
        number(
            &s.db,
            "select count(*) from control.import_row where cells is not null"
        )
        .await,
        0
    );
    assert_eq!(number(&s.db, "select count(*) from kernel.event e join foundation.actor a on a.id = e.actor_id \
                              where a.code = 'job' and e.command in ('import.close', 'import.cancel')").await, 2);
}

/// The files of before: an upgrade deletes the rows of those that are over, and of a file partly applied those that are
/// done; one nobody finished is left to the job, so that its end is an event.
#[tokio::test]
async fn the_files_of_before_lose_their_rows_too() {
    let db = TestDb::at(79).await;
    let b: String = sqlx::query_scalar("insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text")
        .fetch_one(&db.owner).await.unwrap();
    let mut tx = db.owner.begin().await.unwrap();
    // one event stands for every event the rows point to
    let (actor, event): (String, String) = sqlx::query_as(
        "with a as (insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person') returning id), \
              e as (insert into kernel.event (business_id, seq, command, inputs, result, actor_id, idempotency_key, correlation_id, hash, hash_alg) \
                    select $1::uuid, 1, 'import.upload', '{}', '{}', a.id, 'k', 'c', '\\x00', 'sha512' from a returning id) \
         select a.id::text, e.id::text from a, e",
    )
    .bind(&b)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    for (n, state) in ["applied", "cancelled", "partly_applied", "previewed"]
        .into_iter()
        .enumerate()
    {
        let code = format!("IMP-00000{}", n + 1);
        sqlx::query("insert into control.import_batch (business_id, code, kind, file_name, file_digest, headers, total_rows, state, uploaded_by, \
                         created_event_id, mapping, mapping_digest, mapping_alg) \
                     values ($1::uuid, $2, 'parties', 'a.csv', repeat('a', 128), '[\"code\", \"name\"]', 2, $3, $4::uuid, $5::uuid, \
                             '{\"columns\": {\"1\": \"code\", \"2\": \"name\"}, \"fixed\": {}}', repeat('b', 128), 'sha512')")
            .bind(&b).bind(&code).bind(state)
.bind(&actor)
.bind(&event).execute(&mut *tx).await.unwrap();
        for (row, outcome) in [(1, "applied"), (2, "failed")] {
            sqlx::query("insert into control.import_row (business_id, batch_code, row_no, cells, outcome, event_id) \
                         values ($1::uuid, $2, $3, jsonb_build_array(' p-000' || $3, 'Zoe Koh Mei Ling'), $4, case when $4 = 'applied' then $5::uuid end)")
                .bind(&b).bind(&code).bind(row).bind(outcome)
.bind(&event).execute(&mut *tx).await.unwrap();
        }
    }
    tx.commit().await.unwrap();
    ledger_kernel::migrate(&db.owner).await.unwrap();
    let left: Vec<(String, i32)> = sqlx::query_as(
        "select batch_code, row_no from control.import_row where cells is not null order by 1, 2",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        left,
        [
            ("IMP-000003".to_string(), 2),
            ("IMP-000004".to_string(), 1),
            ("IMP-000004".to_string(), 2)
        ]
    );
    let keys: Vec<String> = sqlx::query_scalar(
        "select distinct key from control.import_row where cells is null order by 1",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(keys, ["P-0001", "P-0002"]);
}

/// A measurement, run by hand (`--ignored --nocapture`): how long an erasure holds the business up in a shop with 100,000
/// rows of files that are not finished, 50,000 requests, 100,000 events and 50,000 customers.
#[tokio::test]
#[ignore = "a measurement of about a minute"]
async fn how_long_an_erasure_takes() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "customer.add",
        json!({"code": "P-0001", "kind": "person", "name": NAME, "phone": PHONE, "email": EMAIL}),
        "p1",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "customer.add",
        json!({"code": "P-0002", "kind": "person", "name": NAME, "phone": PHONE, "email": EMAIL}),
        "p2",
    )
    .await;
    for sql in [
        "insert into control.import_batch (business_id, code, kind, file_name, file_digest, headers, total_rows, state, uploaded_by, created_event_id) \
         select e.business_id, 'IMP-000001', 'parties', 'big.csv', repeat('a', 128), '[\"a\"]', 100000, 'uploaded', e.actor_id, e.id from kernel.event e where seq = 1",
        "insert into control.import_row (business_id, batch_code, row_no, cells) \
         select b.id, 'IMP-000001', n, jsonb_build_array('C-' || n, 'Person Number ' || n, 'person', '+65 9' || lpad(n::text, 7, '0'), \
                'c' || n || '@example.com', 'Blk ' || n || ' Bugis Street, #04-' || n) from foundation.business b, generate_series(1, 100000) n",
        "insert into control.pending_command (business_id, number, command, inputs, proposed_by, rule_code, rules, status, request_event_id, expires_at) \
         select e.business_id, 'APR-' || lpad(n::text, 6, '0'), 'note.add', jsonb_build_object('party', 'C-' || n, 'body', 'asked for size ' || n || ', call 9' || lpad(n::text, 7, '0')), \
                e.actor_id, 'r', '{r}', 'rejected', e.id, now() + interval '7 days' from kernel.event e, generate_series(1, 50000) n where e.seq = 1",
        "insert into kernel.event (business_id, seq, command, inputs, result, actor_id, reason, idempotency_key, correlation_id, prev_hash, hash, hash_alg) \
         select e.business_id, 1000000 + n, 'sale.record', jsonb_build_object('location', 'LOC-BUGIS', 'party', 'C-' || n, 'lines', jsonb_build_array(jsonb_build_object( \
                'sku', 'SHOE-38', 'quantity', '1', 'unit_price', '59.00', 'tax_code', 'SR'))), jsonb_build_object('document', 'S-' || n, 'total_minor', 5900), e.actor_id, \
                'counter sale ' || n, 'sale-' || n, 'c', e.hash, e.hash, 'sha512' from kernel.event e, generate_series(1, 100000) n where e.seq = 1",
        "insert into kernel.party (business_id, code, kind, created_event_id) \
         select e.business_id, 'C-' || n, 'person', e.id from kernel.event e, generate_series(1, 50000) n where e.seq = 1",
        "insert into kernel.party_version (business_id, party_id, version, name, phone, email, valid_from, created_event_id) \
         select p.business_id, p.id, 1, 'Person ' || p.code, '+65 9' || lpad(substr(p.code, 3), 7, '0'), p.code || '@example.com', now(), p.created_event_id \
           from kernel.party p where p.code like 'C-%'",
        "analyze",
    ] {
        sqlx::query(sql).execute(&s.db.owner).await.unwrap();
    }
    for code in ["P-0001", "P-0002"] {
        let began = std::time::Instant::now();
        erase(&s, code).await;
        println!("{code}: {:.2} s", began.elapsed().as_secs_f64());
    }
}

/// What an erasure may change of what is over is as narrow as this: an event's reason, whole, and a decided request's inputs
/// and reason; and only during an erasure.
#[tokio::test]
async fn an_erasure_opens_nothing_else() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "party.add",
        json!({"code": "P-0001", "kind": "person", "name": NAME, "roles": ["customer"]}),
        "p1",
    )
    .await;
    let because = run_because(
        &s.g,
        "owner",
        "note.add",
        note("P-0001", "a"),
        "n1",
        Some("a reason"),
    )
    .await;
    assert!(because.is_ok(), "{because:?}");
    rule(&s, json!({"code": "agents-ask", "applies_to": "command:note.add", "effect": "approval", "condition": "true",
                    "roles": ["back-office-agent"]})).await;
    let request = held(&s.g, AGENT, "note.add", note("P-0001", "b"), "h1").await;
    ok(
        &s.g,
        "owner",
        "approval.reject",
        json!({"request": request}),
        "h1-no",
    )
    .await;
    for (erasing, sql, taken) in [
        (
            false,
            "update kernel.event set reason = null where idempotency_key = 'n1'",
            false,
        ),
        (
            true,
            "update kernel.event set reason = 'another' where idempotency_key = 'n1'",
            false,
        ),
        (
            true,
            "update kernel.event set reason = null, result = '{}' where idempotency_key = 'n1'",
            false,
        ),
        (
            true,
            "update kernel.event set recorded_at = now() where idempotency_key = 'n1'",
            false,
        ),
        (
            true,
            "update kernel.event set reason = null where idempotency_key = 'n1'",
            true,
        ),
        (
            true,
            "delete from kernel.event where idempotency_key = 'n1'",
            false,
        ),
        (
            false,
            "update control.pending_command set inputs = '{}'",
            false,
        ),
        (
            true,
            "update control.pending_command set inputs = '{}', command = 'sale.record'",
            false,
        ),
        (
            true,
            "update control.pending_command set inputs = '{}'",
            true,
        ),
    ] {
        let mut tx = s.db.owner.begin().await.unwrap();
        if erasing {
            sqlx::query("select set_config('ledger.redacting', 'yes', true)")
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        let done = sqlx::query(sql).execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        assert_eq!(done.is_ok(), taken, "erasing {erasing}: {sql}: {done:?}");
    }
}

/// Who may erase but doesn't hold the class `personal` is told that something stays, not in which events.
#[tokio::test]
async fn the_events_are_named_to_who_holds_personal() {
    let s = shop().await;
    ok(
        &s.g,
        "owner",
        "customer.add",
        json!({"code": "P-0001", "kind": "person", "name": NAME, "phone": PHONE}),
        "add-81112233",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "role.add",
        json!({"code": "eraser", "name": "Eraser", "for_kind": "person"}),
        "r",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "permission.set",
        json!({"role": "eraser", "resource": "command:party.redact", "scope": "all"}),
        "rp",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "kim", "kind": "person"}),
        "kim",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "role.grant",
        json!({"actor": "kim", "role": "eraser", "units": ["ROOT"]}),
        "g-kim",
    )
    .await;
    let reply = run_because(
        &s.g,
        "kim",
        "party.redact",
        json!({"code": "P-0001"}),
        "e",
        Some("their request"),
    )
    .await;
    assert!(reply.is_ok(), "{reply:?}");
    let said = serde_json::to_string(&reply.warnings()).unwrap();
    assert!(
        said.contains("an event's key still names them") && !said.contains("(events"),
        "{said}"
    );
}

/// A shop whose customers have personal fields of its own: `city` and `member_no` as text, `member_since` a day, `points` a
/// number, `size` a choice.
async fn shop_with_fields() -> Shop {
    let s = shop().await;
    for (name, kind) in [
        ("city", "text"),
        ("member_no", "text"),
        ("member_since", "date"),
        ("points", "whole"),
        ("size", "choice"),
    ] {
        let mut field = json!({"record_type": "party", "name": name, "data_type": kind, "field_class": "personal"});
        if kind == "choice" {
            field["allowed_values"] = json!(["Size-10038", "Size-10039"]);
        }
        ok(&s.g, "owner", "field.add", field, &format!("f-{name}")).await;
    }
    rule(&s, json!({"code": "agents-ask", "applies_to": "group:customers", "effect": "approval", "condition": "true",
                    "roles": ["back-office-agent"]})).await;
    s
}

async fn customer(s: &Shop, code: &str, name: &str, more: Value) {
    let mut inputs = json!({"code": code, "kind": "person", "name": name});
    for (field, value) in more.as_object().unwrap() {
        inputs[field] = value.clone();
    }
    ok(
        &s.g,
        "owner",
        "customer.add",
        inputs,
        &format!("add-{code}"),
    )
    .await;
}

/// A journal of one dollar for a reason.
async fn journal(s: &Shop, reason: &str) {
    // a key of its own that says nothing
    let key = format!(
        "j{}",
        number(&s.db, "select count(*) from kernel.event").await
    );
    let inputs = json!({"kind": "money", "lines": [{"account": "CASH", "amount_minor": 100, "currency": "SGD"},
                                                   {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]});
    let reply = run_because(&s.g, "owner", "journal.post", inputs, &key, Some(reason)).await;
    assert!(reply.is_ok(), "{reason}: {reply:?}");
}

async fn reasons(s: &Shop) -> Vec<Option<String>> {
    sqlx::query_scalar(
        "select reason from kernel.event where command = 'journal.post' order by seq",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap()
}

async fn request(s: &Shop, number: &str) -> (String, Value) {
    sqlx::query_as("select status, inputs from control.pending_command where number = $1")
        .bind(number)
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

/// What many people share names nobody: a city, a day, a number, a choice. Erasing one who lives in Singapore leaves every
/// reason that says Singapore, and the request of another who lives there.
#[tokio::test]
async fn a_personal_field_names_nobody_by_itself() {
    let s = shop_with_fields().await;
    let common = json!({"city": "Singapore", "member_since": "2026-12-01", "points": 120500, "size": "Size-10038"});
    customer(&s, "P-0001", "Eve Koh", common.clone()).await;
    customer(&s, "P-0002", "Dan Lim", common.clone()).await;
    let said = [
        "courier to Singapore office",
        "stock count of 2026-12-01",
        "120500 boxes counted",
        "Size-10038 is sold out",
    ];
    for reason in said {
        journal(&s, reason).await;
    }
    let mut fay = common.clone();
    fay["code"] = json!("P-0003");
    fay["kind"] = json!("person");
    fay["name"] = json!("Fay Ong");
    let waits = held(&s.g, AGENT, "customer.add", fay.clone(), "h-fay").await;
    // three requests that name a day, each in its own way
    for (n, day) in ["as_of", "due_on", "paid_on"].into_iter().enumerate() {
        sqlx::query("insert into control.pending_command (business_id, number, command, inputs, proposed_by, rule_code, rules, request_event_id, expires_at) \
                     select business_id, $1, 'x.y', jsonb_build_object($2::text, '2026-12-01'), proposed_by, rule_code, rules, request_event_id, expires_at \
                       from control.pending_command where number = $3")
            .bind(format!("APR-90000{n}")).bind(day).bind(&waits).execute(&s.db.owner).await.unwrap();
    }
    file(
        &s,
        "more.csv",
        &[
            ["P-0007", "Gus Tan", "person", "", "", ""],
            ["P-0008", "Hal Tan", "alien", "", "", "Singapore"],
        ],
        "f",
    )
    .await;

    // one after the other: the second is the only one left who isn't waiting
    for code in ["P-0001", "P-0002"] {
        erase(&s, code).await;
        assert_eq!(
            reasons(&s).await,
            said.map(|reason| Some(reason.to_string())),
            "after {code}"
        );
        assert_eq!(
            request(&s, &waits).await,
            ("pending".to_string(), fay.clone()),
            "after {code}"
        );
        assert_eq!(
            number(
                &s.db,
                "select count(*) from control.pending_command where status = 'pending'"
            )
            .await,
            4,
            "after {code}"
        );
        let cells: Value =
            sqlx::query_scalar("select cells from control.import_row where cells is not null")
                .fetch_one(&s.db.owner)
                .await
                .unwrap();
        assert_eq!(cells[5], "Singapore", "after {code}");
    }
}

/// A number that is a person's alone is found wherever it stands; one that another has too, a day or an amount written as
/// text is not.
#[tokio::test]
async fn a_member_s_number_is_found_everywhere() {
    let s = shop_with_fields().await;
    customer(
        &s,
        "P-0001",
        "Eve Koh",
        json!({"member_no": "M-1002345", "city": "eve@home"}),
    )
    .await;
    customer(&s, "P-0002", "Dan Lim", json!({"member_no": "M-7000001"})).await;
    customer(&s, "P-0003", "Fay Ong", json!({"member_no": "m-7000001"})).await;
    customer(
        &s,
        "P-0004",
        "Gus Tan",
        json!({"member_no": "1/12/2026", "city": "S$12,500.00"}),
    )
    .await;
    customer(
        &s,
        "P-0005",
        "Hal Tan",
        json!({"member_no": "1 December 2026", "city": "12500.00"}),
    )
    .await;
    let said = [
        "points of M-1002345 paid",
        "asked eve@home",
        "member M-7000001 came by",
        "stock count of 1/12/2026",
        "count of 1 December 2026 done",
        "float of S$12,500.00",
        "till has 12500.00 in it",
        "M-10023456 is another",
    ];
    for reason in said {
        journal(&s, reason).await;
    }
    let mut left: Vec<Option<String>> = said.map(|reason| Some(reason.to_string())).into();
    erase(&s, "P-0001").await;
    (left[0], left[1]) = (None, None);
    assert_eq!(reasons(&s).await, left, "Eve's own number and address");
    for code in ["P-0002", "P-0004", "P-0005"] {
        erase(&s, code).await;
        assert_eq!(reasons(&s).await, left, "after {code}");
    }
    // the last who has the number: now it is theirs alone
    erase(&s, "P-0003").await;
    left[2] = None;
    assert_eq!(reasons(&s).await, left);
}

/// A couple with one phone and one e-mail: one is erased, and what names the phone alone still belongs to the other. Where the
/// erased one's code stands too, it goes.
#[tokio::test]
async fn a_shared_phone_still_belongs_to_the_other() {
    let s = shop_with_fields().await;
    customer(
        &s,
        "P-0001",
        "Eve Koh",
        json!({"phone": "+65 8111 2233", "email": "home@example.com"}),
    )
    .await;
    customer(
        &s,
        "P-0002",
        "Dan Koh",
        json!({"phone": "81112233", "email": "Home@example.com"}),
    )
    .await;
    // Dan had it once and has another now: in any version it is his too
    ok(
        &s.g,
        "owner",
        "party.update",
        json!({"code": "P-0002", "phone": "+65 9000 0001"}),
        "u",
    )
    .await;
    // the same person entered twice is not another
    customer(&s, "P-0003", "Eve Koh", json!({"phone": "8111 2233"})).await;
    ok(
        &s.g,
        "owner",
        "party.merge",
        json!({"survivor": "P-0001", "duplicate": "P-0003"}),
        "m",
    )
    .await;
    let his = held(
        &s.g,
        AGENT,
        "note.add",
        note("P-0002", "call 8111 2233 or home@example.com"),
        "h1",
    )
    .await;
    let hers = held(
        &s.g,
        AGENT,
        "note.add",
        note("P-0001", "call 8111 2233 or home@example.com"),
        "h2",
    )
    .await;
    file(
        &s,
        "a.csv",
        &[
            ["P-0007", "A", "person", "", "", ""],
            [
                "P-0008",
                "Dan Koh",
                "alien",
                "+6581112233",
                "home@example.com",
                "",
            ],
            [
                "P-0001",
                "Eve Koh",
                "alien",
                "+6581112233",
                "home@example.com",
                "",
            ],
        ],
        "f",
    )
    .await;
    journal(&s, "delivery, call 8111 2233").await;
    journal(&s, "P-0001, call 8111 2233 first").await;

    let own = run_because(
        &s.g,
        "owner",
        "party.redact",
        json!({"code": "P-0001"}),
        "e0",
        Some("8111 2233 asked"),
    )
    .await;
    assert_eq!(
        own.error_body()
            .map(|e| e.rule.as_ref().unwrap().id.as_str()),
        Some("party.erasure-names-them"),
        "{own:?}"
    );
    erase(&s, "P-0001").await;
    assert_eq!(
        request(&s, &his).await,
        (
            "pending".to_string(),
            note("P-0002", "call 8111 2233 or home@example.com")
        )
    );
    assert_eq!(
        request(&s, &hers).await,
        (
            "refused".to_string(),
            note("P-0001", "call [redacted] or [redacted]")
        )
    );
    let cells: Vec<Value> = sqlx::query_scalar(
        "select cells from control.import_row where cells is not null order by row_no",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(
        cells,
        [
            json!([
                "P-0008",
                "Dan Koh",
                "alien",
                "+6581112233",
                "home@example.com",
                ""
            ]),
            json!([
                "P-0001",
                "[redacted]",
                "alien",
                "[redacted]",
                "[redacted]",
                ""
            ])
        ]
    );
    assert_eq!(
        reasons(&s).await,
        [Some("delivery, call 8111 2233".to_string()), None]
    );
}

/// A shop has the same person twice, from a file and from the counter. Erasing one leaves the other, and what both have stays
/// where it stands: the dry run and the answer say who has the same phone or e-mail. Who may not see personal data learns only
/// how many. Erasing the other too takes the rest.
#[tokio::test]
async fn the_same_person_recorded_twice_is_said() {
    let s = shop_with_fields().await;
    let address = "7 Marina Boulevard 018956";
    customer(
        &s,
        "C-EVE",
        "Eve Koh",
        json!({"phone": "+65 8111 2233", "email": "eve@example.com", "city": address}),
    )
    .await;
    customer(
        &s,
        "C-EVE2",
        "E. Koh",
        json!({"phone": "81112233", "email": "Eve@example.com", "city": address}),
    )
    .await;
    // one that had the e-mail once, one merged into a third that has the phone, one with nothing of theirs
    customer(&s, "C-HAD", "Dan", json!({"email": "eve@example.com"})).await;
    let other = json!({"code": "C-HAD", "email": "dan@example.com"});
    ok(&s.g, "owner", "party.update", other, "u").await;
    customer(&s, "C-KEPT", "Fay", json!({"phone": "9000 0001"})).await;
    customer(&s, "C-GONE", "Fay", json!({"phone": "8111-2233"})).await;
    let merge = json!({"survivor": "C-KEPT", "duplicate": "C-GONE"});
    ok(&s.g, "owner", "party.merge", merge, "m1").await;
    customer(&s, "C-NONE", "Gil", json!({"phone": "9000 0002"})).await;
    // one of their own that was merged is not another
    customer(&s, "C-OWN", "Eve", json!({"phone": "8111 2233"})).await;
    let merge = json!({"survivor": "C-EVE", "duplicate": "C-OWN"});
    ok(&s.g, "owner", "party.merge", merge, "m2").await;
    let about = format!("deliver to {address}");
    journal(&s, &about).await;

    let ask = async |actor: &str, code: &str, key: &str, dry: bool| {
        let request = CommandRequest {
            inputs: json!({"code": code}).as_object().unwrap().clone(),
            reason: Some("their request".to_string()),
            source: None,
            state_token: None,
        };
        s.g.run_as(&who(actor), "party.redact", &request, Some(key), dry)
            .await
    };
    for (command, inputs, key) in [
        (
            "role.add",
            json!({"code": "eraser", "name": "Eraser", "for_kind": "person"}),
            "r",
        ),
        (
            "permission.set",
            json!({"role": "eraser", "resource": "command:party.redact", "scope": "all"}),
            "rp",
        ),
        ("actor.add", json!({"code": "kim", "kind": "person"}), "kim"),
        (
            "role.grant",
            json!({"actor": "kim", "role": "eraser", "units": ["ROOT"]}),
            "g-kim",
        ),
    ] {
        ok(&s.g, "owner", command, inputs, key).await;
    }
    let blind = ask("kim", "C-EVE", "e0", true).await;
    let said = serde_json::to_string(&blind.warnings()).unwrap();
    assert!(
        said.contains("3 other parties have the same phone or e-mail") && !said.contains("C-"),
        "{said}"
    );

    let shown = ask("owner", "C-EVE", "e1", true).await;
    let done = ask("owner", "C-EVE", "e1", false).await;
    assert_eq!(shown.result_value().unwrap(), done.result_value().unwrap());
    assert_eq!(shown.warnings(), done.warnings());
    let real = done.result_value().unwrap();
    assert_eq!(real["same_contact"], 3, "{real}");
    assert!(
        !real.to_string().contains("C-EVE2"),
        "the event does not tie the two together for ever: {real}"
    );
    let said = serde_json::to_string(&done.warnings()).unwrap();
    for one in [
        "C-EVE2 has the same phone and e-mail",
        "C-HAD has the same e-mail",
        "C-KEPT has the same phone",
        "erase that one too",
        "party merge",
    ] {
        assert!(said.contains(one), "{one}: {said}");
    }
    for none in ["C-GONE", "C-NONE", "C-OWN"] {
        assert!(!said.contains(none), "{none}: {said}");
    }
    assert_eq!(
        reasons(&s).await,
        vec![Some(about)],
        "the other's too: it stays"
    );
    let rest = ask("owner", "C-EVE2", "e2", false).await;
    let real = rest.result_value().unwrap();
    assert_eq!(real["same_contact"], 2, "who is erased has none: {real}");
    assert_eq!(reasons(&s).await, vec![None], "nobody else has it now");
}

/// Nothing of an erasure comes back, so it is seen before it is done: a dry run answers as the commit does, counts, event
/// numbers and what stays included, is refused where the commit is, and changes nothing.
#[tokio::test]
async fn a_dry_run_shows_what_an_erasure_will_do() {
    let s = shop_with_fields().await;
    customer(&s, "P-0001", NAME, json!({"phone": PHONE, "email": EMAIL})).await;
    held(
        &s.g,
        AGENT,
        "note.add",
        note("P-0001", "call 8111 2233"),
        "h1",
    )
    .await;
    journal(&s, "for 8111 2233").await;
    ok(
        &s.g,
        "owner",
        "party.add",
        json!({"code": "P-0009", "kind": "person", "name": "Other", "roles": ["customer"]}),
        "key-81112233",
    )
    .await;
    let before = left_of(&s.db, &[NAME, DIGITS, EMAIL]).await;
    let ask = async |reason: &str, key: &str, dry: bool| {
        let request = CommandRequest {
            inputs: json!({"code": "P-0001"}).as_object().unwrap().clone(),
            reason: Some(reason.to_string()),
            source: None,
            state_token: None,
        };
        s.g.run_as(&who("owner"), "party.redact", &request, Some(key), dry)
            .await
    };
    let named = ask("Zoe Koh Mei Ling asked", "e0", true).await;
    assert_eq!(
        named
            .error_body()
            .map(|e| e.rule.as_ref().unwrap().id.as_str()),
        Some("party.erasure-names-them"),
        "{named:?}"
    );
    let shown = ask("their request", "e1", true).await;
    assert_eq!(
        left_of(&s.db, &[NAME, DIGITS, EMAIL]).await,
        before,
        "a dry run changes nothing"
    );
    let done = ask("their request", "e1", false).await;
    let (dry, real) = (shown.result_value().unwrap(), done.result_value().unwrap());
    assert_eq!(dry, real);
    assert_eq!(shown.warnings(), done.warnings());
    assert_eq!(
        (
            &real["blanked"]["requests_closed"],
            &real["blanked"]["reasons"]
        ),
        (&json!(1), &json!(1)),
        "{real}"
    );
    assert_eq!(real["reasons_blanked"].as_array().unwrap().len(), 1);
    assert!(
        serde_json::to_string(&shown.warnings())
            .unwrap()
            .contains("(events "),
        "{shown:?}"
    );
}

/// A name is found whatever stands between its words: two blanks, a line break, a blank that doesn't break.
#[tokio::test]
async fn a_name_is_found_with_any_blanks_between_its_words() {
    let s = shop_with_fields().await;
    customer(&s, "P-0001", "Eve Koh", json!({"phone": PHONE})).await;
    let ways = ["Eve  Koh", "Eve\nKoh", "Eve\u{a0}Koh", "eve\r\n koh"];
    let mut rows: Vec<[&str; 6]> = ways
        .iter()
        .map(|way| ["P-0008", way, "alien", "8111 2233", "", ""])
        .collect();
    rows.push(["P-0007", "Someone", "person", "", "", ""]);
    file(&s, "a.csv", &rows, "f").await;
    erase(&s, "P-0001").await;
    let names: Vec<String> = sqlx::query_scalar(
        "select cells ->> 1 from control.import_row where cells is not null order by row_no",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(names, vec!["[redacted]"; ways.len()]);
}

/// Which texts of a personal field may name a person by themselves: not what is written as a day or an amount.
#[tokio::test]
async fn a_day_or_an_amount_names_nobody() {
    let db = support::fresh().await;
    for (value, may) in [
        ("M-1002345", true),
        ("@zoekicks", true),
        ("zoe@home", true),
        ("S1234567D", true),
        ("+65 9888 7777", true),
        ("98887777", true),
        ("Blk 12 Bugis Street #04-567", true),
        ("Singapore", false),
        ("Size 42", false),
        ("2026-12-01", false),
        ("2026-12-01T10:00:00+08:00", false),
        ("1/12/2026", false),
        ("01.12.26", false),
        ("20261201", false),
        ("01122026", false),
        ("1 December 2026", false),
        ("Dec 1, 2026", false),
        ("Sept 2026, the 1st", false),
        ("Jan. 5, 2026", false),
        ("2026 May 14", false),
        ("2026-Dec-01", false),
        ("7 Marina Boulevard 018956", true),
        ("12 Mayflower Avenue 568888", true),
        // four digits near it, and no month; a month, and no year
        ("Marina 1200 Tower, 018956", true),
        ("12 May Road 568888", true),
        ("Blk 3 Novena Rise 307501", true),
        ("may.2001@example.com", true),
        ("12500", false),
        ("12,500", false),
        ("12,500.00", false),
        ("S$12500", false),
        ("SGD 12,500.00", false),
        ("12500.00", false),
        ("12500.00 SGD", false),
        ("-12500", false),
    ] {
        let said: bool = sqlx::query_scalar("select control.may_name_alone($1)")
            .bind(value)
            .fetch_one(&db.owner)
            .await
            .unwrap();
        assert_eq!(said, may, "{value}");
    }
}
