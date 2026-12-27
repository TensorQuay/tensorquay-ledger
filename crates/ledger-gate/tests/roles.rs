//! Tests of roles, permissions and grants (milestone M3, task 4: cases ACC-006, ACC-016, ACC-017, ACC-020, GAT-021),
//! through the gate. Written before the code, from `docs/design/m3-access-structure.md`, sections 6.1 and 10.
//!
//! As these tests use them:
//!   Six starter roles and `job` ship with every business; the built-in owner holds `owner` at the root.
//!   role.add       {code, name, for_kind?}              for_kind: person, agent or any (any when not given)
//!   permission.set {role, resource, scope?, allowed_inputs?, remove?}
//!                  resource: command:<name>, group:<name>, group:*, read:<name>
//!   role.grant     {actor, role, units?, valid_from?, valid_to?}   gives the grant's id
//!   role.revoke    {grant}
//!   grant.list     (read)   who holds which role and where, each with the id that role.revoke takes (M8)
//!   actor.me       (read)   who signed in, for whom, which roles where
//!   Gate::run_as / read_as refuse what the principal may not do: `forbidden`, exit 5, rule `access.not-permitted`,
//!   and say nothing of the inputs. An agent may do only what it and its person may both do. The event names the
//!   agent and, in `on_behalf_of`, its person; the hash chain covers both.

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect};
use serde_json::{Map, Value, json};
use sqlx::Row;

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn gate(db: &TestDb) -> Gate {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
        .bind(&id)
        .execute(&db.owner)
        .await
        .unwrap();
    Gate::open(db.app.clone()).await.unwrap()
}

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

fn agent(code: &str, for_person: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "agent".into(),
        on_behalf_of: Some(for_person.into()),
    }
}

async fn run_as(g: &Gate, who: &Principal, command: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(who, command, &request(inputs), Some(key), false)
        .await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn not_permitted(reply: &Reply) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("refused: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Forbidden, "{reply:?}");
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some("access.not-permitted"),
        "{reply:?}"
    );
    assert_eq!(reply.exit_code(), 5);
}

/// The shop's people and their grants (fixtures, section 2.1): `mgr` Manager at RETAIL, `staff` Staff at SHOP-BUGIS,
/// `acct` Accountant, `agent-a` the Assistant agent of `staff`, `agent-b` the Back-office agent of `mgr`.
async fn shop(g: &Gate) {
    ok(
        g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u1",
    )
    .await;
    ok(
        g,
        "unit.add",
        json!({"code": "SHOP-BUGIS", "name": "Bugis", "under": "RETAIL"}),
        "u2",
    )
    .await;
    for (code, kind, for_person) in [
        ("mgr", "person", None),
        ("staff", "person", None),
        ("acct", "person", None),
        ("agent-a", "agent", Some("staff")),
        ("agent-b", "agent", Some("mgr")),
    ] {
        let mut inputs = json!({"code": code, "kind": kind});
        if let Some(for_person) = for_person {
            inputs["for"] = json!(for_person);
        }
        ok(g, "actor.add", inputs, &format!("actor-{code}")).await;
    }
    for (actor, role, units) in [
        ("mgr", "manager", json!(["RETAIL"])),
        ("staff", "staff", json!(["SHOP-BUGIS"])),
        ("acct", "accountant", json!(null)),
        ("agent-a", "assistant-agent", json!(["SHOP-BUGIS"])),
        ("agent-b", "back-office-agent", json!(["RETAIL"])),
    ] {
        ok(
            g,
            "role.grant",
            {
                let mut inputs = json!({"actor": actor, "role": role});
                if !units.is_null() {
                    inputs["units"] = units;
                }
                inputs
            },
            &format!("grant-{actor}"),
        )
        .await;
    }
    for (code, kind) in [("CASH", "money"), ("SALES", "money")] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": kind, "currency": "SGD", "allow_negative": true}), code).await;
    }
}

/// A cash sale in RETAIL, where the manager and its agent are granted: since task 5 a journal with no location
/// lands at the root unless it names its unit.
fn cash_sale(minor: i64) -> Value {
    json!({"kind": "money", "unit": "RETAIL", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

#[tokio::test]
async fn the_starter_roles_ship_with_every_business_and_the_owner_holds_owner() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let roles: Vec<String> = sqlx::query_scalar("select code from control.role order by code")
        .fetch_all(&db.owner)
        .await
        .unwrap();
    assert_eq!(
        roles,
        [
            "accountant",
            "assistant-agent",
            "back-office-agent",
            "job",
            "manager",
            "owner",
            "staff"
        ]
    );
    let me = g.read_as(&person("owner"), "actor.me", &Map::new()).await;
    assert!(me.is_ok(), "{me:?}");
    let text = me.result_value().unwrap().to_string();
    assert!(
        text.contains("\"owner\"") && text.contains("ROOT"),
        "the owner holds owner at the root: {text}"
    );
}

#[tokio::test]
async fn acc_017_who_may_change_access() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let set = json!({"role": "staff", "resource": "command:journal.post"});
    not_permitted(&run_as(&g, &person("mgr"), "permission.set", set.clone(), "p1").await);
    let done = run_as(&g, &person("owner"), "permission.set", set, "p2").await;
    assert!(done.is_ok(), "{done:?}");
    let events: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where command = 'permission.set'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(
        events, 1,
        "the owner's change is an event; the manager's attempt is none"
    );
}

#[tokio::test]
async fn acc_016_a_role_of_the_business_own_is_granted_used_revoked() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "role.add",
        json!({"code": "stock-keeper", "name": "Stock keeper", "for_kind": "person"}),
        "r1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "stock-keeper", "resource": "command:account.add"}),
        "r2",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "keeper", "kind": "person"}),
        "r3",
    )
    .await;
    let granted = ok(
        &g,
        "role.grant",
        json!({"actor": "keeper", "role": "stock-keeper"}),
        "r4",
    )
    .await;
    let keeper = person("keeper");
    let used = run_as(
        &g,
        &keeper,
        "account.add",
        json!({"code": "LOC-A", "name": "A", "kind": "quantity"}),
        "k1",
    )
    .await;
    assert!(used.is_ok(), "{used:?}");
    not_permitted(
        &run_as(
            &g,
            &keeper,
            "item.add",
            json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "S-1"}]}),
            "k2",
        )
        .await,
    );
    ok(&g, "role.revoke", json!({"grant": granted["grant"]}), "r5").await;
    not_permitted(
        &run_as(
            &g,
            &keeper,
            "account.add",
            json!({"code": "LOC-B", "name": "B", "kind": "quantity"}),
            "k3",
        )
        .await,
    );
}

/// Somebody leaves, or got the wrong role: the owner finds what they hold and takes it away (M8). The id was shown only once, in
/// the answer of role.grant, and whoever had not kept it could not take a role back.
#[tokio::test]
async fn the_owner_sees_who_holds_which_role_and_takes_one_away() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for (key, command, inputs) in [
        (
            "u1",
            "unit.add",
            json!({"code": "BUGIS", "name": "Bugis", "under": "ROOT"}),
        ),
        (
            "u2",
            "unit.add",
            json!({"code": "TAMP", "name": "Tampines", "under": "ROOT"}),
        ),
        (
            "a1",
            "actor.add",
            json!({"code": "mei", "kind": "person", "display_name": "Mei Lin"}),
        ),
        ("a2", "actor.add", json!({"code": "mgr", "kind": "person"})),
        (
            "g1",
            "role.grant",
            json!({"actor": "mei", "role": "staff", "units": ["TAMP", "BUGIS"]}),
        ),
        (
            "g2",
            "role.grant",
            json!({"actor": "mei", "role": "accountant"}),
        ),
        (
            "g3",
            "role.grant",
            json!({"actor": "mgr", "role": "manager"}),
        ),
        (
            "g4",
            "role.grant",
            json!({"actor": "mgr", "role": "accountant", "valid_from": "2099-01-01T00:00:00Z"}),
        ),
    ] {
        ok(&g, command, inputs, key).await;
    }
    let owner = person("owner");
    let list = |inputs: Value| {
        let (g, owner) = (&g, &owner);
        async move {
            let reply = g
                .read_as(owner, "grant.list", inputs.as_object().unwrap())
                .await;
            assert!(reply.is_ok(), "{reply:?}");
            reply.result_value().unwrap()["grants"]
                .as_array()
                .unwrap()
                .clone()
        }
    };
    let short = |rows: &[Value]| -> Vec<(String, String, Value)> {
        rows.iter()
            .map(|row| {
                (
                    row["actor"].as_str().unwrap().to_string(),
                    row["role"].as_str().unwrap().to_string(),
                    row["units"].clone(),
                )
            })
            .collect()
    };
    let is = |actor: &str, role: &str, units: Value| (actor.to_string(), role.to_string(), units);
    // everyone's, the job's own not left out: what stands in the books is shown
    let all = short(&list(json!({})).await);
    for row in [
        is("mei", "accountant", json!([])),
        is("mei", "staff", json!(["BUGIS", "TAMP"])),
        is("mgr", "manager", json!([])),
        is("owner", "owner", json!([])),
    ] {
        assert!(
            all.iter().any(|seen| seen.0 == row.0 && seen.1 == row.1),
            "{row:?} in {all:?}"
        );
    }
    assert!(
        all.contains(&is("mei", "staff", json!(["BUGIS", "TAMP"]))),
        "{all:?}"
    );
    assert!(
        !all.iter()
            .any(|(actor, role, _)| actor == "mgr" && role == "accountant"),
        "not begun: {all:?}"
    );
    let meis = list(json!({"actor": "mei"})).await;
    assert_eq!(meis.len(), 2, "{meis:?}");
    assert_eq!(meis[0]["name"], "Mei Lin");
    assert_eq!(meis[1]["role_name"], "Staff");
    // what the list shows is what role.revoke takes
    ok(&g, "role.revoke", json!({"grant": meis[1]["grant"]}), "r1").await;
    let left = list(json!({"actor": "mei"})).await;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0]["role"], "accountant");
    let ended = list(json!({"actor": "mei", "ended": true})).await;
    assert_eq!(ended.len(), 2, "{ended:?}");
    assert_eq!(ended[1]["live"], false);
    assert!(ended[1]["revoked_at"].is_string(), "{ended:?}");
    let begins = list(json!({"role": "accountant", "ended": true})).await;
    assert_eq!(begins.len(), 2, "{begins:?}");
    // a slip of the pen is no empty list
    for (inputs, words) in [
        (json!({"actor": "mey"}), "there is no actor mey"),
        (json!({"role": "cashier"}), "there is no role cashier"),
    ] {
        let reply = g
            .read_as(&owner, "grant.list", inputs.as_object().unwrap())
            .await;
        assert_eq!(reply.error_body().unwrap().message, words);
    }
    // who gives roles at one shop sees that shop's, their own and their agents', and nobody else's
    for (key, command, inputs) in [
        (
            "p1",
            "permission.set",
            json!({"role": "manager", "resource": "group:access", "scope": "unit"}),
        ),
        ("b1", "actor.add", json!({"code": "ben", "kind": "person"})),
        (
            "b2",
            "role.grant",
            json!({"actor": "ben", "role": "manager", "units": ["BUGIS"]}),
        ),
        (
            "b3",
            "actor.add",
            json!({"code": "bot", "kind": "agent", "for": "ben"}),
        ),
        (
            "b4",
            "role.grant",
            json!({"actor": "bot", "role": "assistant-agent"}),
        ),
        ("t1", "actor.add", json!({"code": "tia", "kind": "person"})),
        (
            "t2",
            "role.grant",
            json!({"actor": "tia", "role": "staff", "units": ["BUGIS"]}),
        ),
        ("o1", "actor.add", json!({"code": "omar", "kind": "person"})),
        (
            "o2",
            "role.grant",
            json!({"actor": "omar", "role": "staff", "units": ["TAMP"]}),
        ),
        (
            "m1",
            "role.grant",
            json!({"actor": "mei", "role": "staff", "units": ["BUGIS", "TAMP"]}),
        ),
    ] {
        ok(&g, command, inputs, key).await;
    }
    let ben = person("ben");
    let seen = g.read_as(&ben, "grant.list", &Map::new()).await;
    let seen = short(seen.result_value().unwrap()["grants"].as_array().unwrap());
    let who: Vec<&str> = seen.iter().map(|row| row.0.as_str()).collect();
    assert_eq!(who, ["ben", "bot", "tia"], "{seen:?}");
    let hidden = |code: &str| json!({"actor": code}).as_object().unwrap().clone();
    for code in ["omar", "mei", "owner", "nobody-at-all"] {
        let reply = g.read_as(&ben, "grant.list", &hidden(code)).await;
        assert_eq!(
            reply.error_body().unwrap().message,
            format!("there is no actor {code}"),
            "as one that isn't there"
        );
    }
    // who may not give roles doesn't see who holds them
    for who in [person("mei"), person("tia")] {
        not_permitted(&g.read_as(&who, "grant.list", &Map::new()).await);
    }
}

#[tokio::test]
async fn acc_020_a_grant_has_dates() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "role.add",
        json!({"code": "temp", "name": "Temporary"}),
        "t1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "temp", "resource": "command:account.add"}),
        "t2",
    )
    .await;
    let days: (String, String, String) = sqlx::query_as(
        "select to_char((now() + interval '1 day') at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                to_char((now() - interval '2 days') at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                to_char((now() - interval '1 day') at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    for code in ["later", "earlier"] {
        ok(
            &g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
    }
    ok(
        &g,
        "role.grant",
        json!({"actor": "later", "role": "temp", "valid_from": days.0}),
        "g1",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "earlier", "role": "temp", "valid_from": days.1, "valid_to": days.2}),
        "g2",
    )
    .await;
    for code in ["later", "earlier"] {
        let reply = run_as(
            &g,
            &person(code),
            "account.add",
            json!({"code": format!("LOC-{code}"), "name": "x", "kind": "quantity"}),
            &format!("x-{code}"),
        )
        .await;
        not_permitted(&reply);
    }
}

#[tokio::test]
async fn acc_006_an_agent_has_no_more_than_its_person() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let agent_a = agent("agent-a", "staff");
    not_permitted(&run_as(&g, &agent_a, "journal.post", cash_sale(6000), "j1").await);
    let customer =
        json!({"code": "P-ALICE", "kind": "person", "name": "Alice", "roles": ["customer"]});
    let added = run_as(&g, &agent_a, "party.add", customer, "c1").await;
    assert!(added.is_ok(), "{added:?}");
    let row = sqlx::query(
        "select a.code, o.code from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           left join foundation.actor o on o.business_id = e.business_id and o.id = e.on_behalf_of where e.idempotency_key = 'c1'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        (row.get::<String, _>(0), row.get::<Option<String>, _>(1)),
        ("agent-a".into(), Some("staff".into()))
    );
    // a supplier is not a customer: staff may add customers only
    let supplier = json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]});
    not_permitted(&run_as(&g, &agent_a, "party.add", supplier, "c2").await);
    // more for the agent is still no more than its person: give agent-a the back-office role, which posts journals
    ok(
        &g,
        "role.grant",
        json!({"actor": "agent-a", "role": "back-office-agent", "units": ["SHOP-BUGIS"]}),
        "more",
    )
    .await;
    // in SHOP-BUGIS, where the agent's own grant reaches, so that only its person can refuse it (a break of 30
    // November found that a journal in RETAIL was refused for where it landed, whatever the person may do)
    let mut in_bugis = cash_sale(6000);
    in_bugis["unit"] = json!("SHOP-BUGIS");
    not_permitted(&run_as(&g, &agent_a, "journal.post", in_bugis, "j2").await);
    // and the person's own role works through its agent where both may: agent-b for mgr posts a journal
    let posted = run_as(
        &g,
        &agent("agent-b", "mgr"),
        "journal.post",
        cash_sale(6000),
        "j3",
    )
    .await;
    assert!(posted.is_ok(), "{posted:?}");
}

#[tokio::test]
async fn a_role_for_people_is_not_granted_to_an_agent_nor_the_reverse_and_the_owner_keeps_owner() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let refused = |reply: Reply| {
        assert_eq!(
            reply.error_body().map(|e| e.code),
            Some(ErrorCode::Invalid),
            "{reply:?}"
        )
    };
    refused(
        g.run(
            "role.grant",
            &request(json!({"actor": "agent-a", "role": "manager"})),
            Some("x1"),
            false,
        )
        .await,
    );
    refused(
        g.run(
            "role.grant",
            &request(json!({"actor": "mgr", "role": "assistant-agent"})),
            Some("x2"),
            false,
        )
        .await,
    );
    let owners_grant: String = sqlx::query_scalar(
        "select replace(g.id::text, '-', '') from control.role_grant g join foundation.actor a on a.business_id = g.business_id \
            and a.id = g.actor_id where a.code = 'owner' and g.role_code = 'owner'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    let kept = g
        .run(
            "role.revoke",
            &request(json!({"grant": owners_grant})),
            Some("x3"),
            false,
        )
        .await;
    assert_eq!(
        kept.error_body().unwrap().rule.as_ref().unwrap().id,
        "grant.built-in",
        "{kept:?}"
    );
    // and the built-in roles keep their permissions
    let fixed = g
        .run(
            "permission.set",
            &request(json!({"role": "owner", "resource": "group:audit", "remove": true})),
            Some("x4"),
            false,
        )
        .await;
    assert_eq!(
        fixed.error_body().unwrap().rule.as_ref().unwrap().id,
        "role.built-in",
        "{fixed:?}"
    );
}

#[tokio::test]
async fn reads_are_permitted_too() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let refused = g.read_as(&person("staff"), "event.list", &Map::new()).await;
    not_permitted(&refused);
    assert!(
        g.read_as(&person("acct"), "event.list", &Map::new())
            .await
            .is_ok(),
        "the accountant reads the audit trail"
    );
    assert!(
        g.read_as(&person("staff"), "actor.me", &Map::new())
            .await
            .is_ok(),
        "everyone may ask who they are"
    );
}

#[tokio::test]
async fn gat_021_a_key_belongs_to_its_actor() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let first = run_as(
        &g,
        &person("mgr"),
        "journal.post",
        cash_sale(1000),
        "same-key",
    )
    .await;
    assert!(first.is_ok(), "{first:?}");
    let again = run_as(
        &g,
        &person("mgr"),
        "journal.post",
        cash_sale(1000),
        "same-key",
    )
    .await;
    assert!(
        again.is_replayed(),
        "the same actor gets its answer again: {again:?}"
    );
    let other = run_as(
        &g,
        &person("owner"),
        "journal.post",
        cash_sale(1000),
        "same-key",
    )
    .await;
    assert_eq!(
        other.error_body().map(|e| e.code),
        Some(ErrorCode::Conflict),
        "{other:?}"
    );
    assert_eq!(other.exit_code(), 6);
}

async fn verified(g: &Gate) -> Value {
    g.read("audit.verify", &Map::new())
        .await
        .result_value()
        .unwrap()["ok"]
        .clone()
}

#[tokio::test]
async fn the_chain_covers_the_person_an_agent_acted_for() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let customer =
        json!({"code": "P-ALICE", "kind": "person", "name": "Alice", "roles": ["customer"]});
    assert!(
        run_as(&g, &agent("agent-a", "staff"), "party.add", customer, "c1")
            .await
            .is_ok()
    );
    assert_eq!(verified(&g).await, json!(true));
    // someone with every key says another person asked: the chain finds it
    let values = db.env(Role::Admin);
    let settings = Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    let admin = connect(&settings, 1).await.unwrap();
    let mut tx = admin.begin().await.unwrap();
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "update kernel.event set on_behalf_of = (select id from foundation.actor where code = 'mgr') where idempotency_key = 'c1'",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    admin.close().await;
    assert_eq!(
        verified(&g).await,
        json!(false),
        "a changed on_behalf_of breaks the chain"
    );
}

#[tokio::test]
async fn every_change_to_roles_and_grants_raises_the_access_epoch() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let epoch = || async {
        sqlx::query_scalar::<_, i64>("select value from foundation.access_epoch")
            .fetch_one(&db.owner)
            .await
            .unwrap()
    };
    ok(
        &g,
        "actor.add",
        json!({"code": "keeper", "kind": "person"}),
        "e0",
    )
    .await;
    let mut seen = vec![epoch().await];
    ok(
        &g,
        "role.add",
        json!({"code": "keeper-role", "name": "Keeper"}),
        "e1",
    )
    .await;
    seen.push(epoch().await);
    ok(
        &g,
        "permission.set",
        json!({"role": "keeper-role", "resource": "group:master-data"}),
        "e2",
    )
    .await;
    seen.push(epoch().await);
    let granted = ok(
        &g,
        "role.grant",
        json!({"actor": "keeper", "role": "keeper-role"}),
        "e3",
    )
    .await;
    seen.push(epoch().await);
    ok(&g, "role.revoke", json!({"grant": granted["grant"]}), "e4").await;
    seen.push(epoch().await);
    assert!(seen.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
}

/// A wide read of items beside a narrow permission on documents lets the role see every unit's documents (M8): the
/// permission is set, and the reply says so, whichever of the two is set last; at the same scope it says nothing.
#[tokio::test]
async fn a_permission_that_widens_what_a_role_sees_is_set_with_a_warning() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "role.add",
        json!({"code": "till", "name": "Till", "for_kind": "person"}),
        "w0",
    )
    .await;
    let set = async |resource: &str, scope: &str, key: &str| {
        let inputs = json!({"role": "till", "resource": resource, "scope": scope});
        let reply = g
            .run("permission.set", &request(inputs), Some(key), false)
            .await;
        assert!(reply.is_ok(), "{reply:?}");
        reply.to_json()
    };
    let warned = "permission.widens-sight";
    assert!(
        !set("group:master-data-read", "all", "w1")
            .await
            .contains(warned)
    );
    let said = set("group:journal-read", "location", "w2").await;
    assert!(said.contains(warned), "{said}");
    assert!(
        said.contains("group:master-data-read with the scope all"),
        "{said}"
    );
    assert!(
        !set("group:master-data-read", "location", "w3")
            .await
            .contains(warned)
    );
    assert!(
        set("group:master-data-read", "all", "w4")
            .await
            .contains(warned)
    );
}

/// An employee may be added, and the reply says what every role that serves customers can read of them (M8). A customer
/// is added without a word.
#[tokio::test]
async fn an_employee_is_added_with_a_warning() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let add = async |code: &str, roles: Value, dry_run: bool| {
        let inputs = json!({"code": code, "kind": "person", "name": code, "roles": roles});
        let key = (!dry_run).then_some(code);
        let reply = g.run("party.add", &request(inputs), key, dry_run).await;
        assert!(reply.is_ok(), "{reply:?}");
        reply.to_json()
    };
    let warned = "party.employee-is-not-private";
    assert!(
        add("P-MEI", json!(["customer", "employee"]), true)
            .await
            .contains(warned),
        "said before it is done"
    );
    assert!(
        add("P-MEI", json!(["customer", "employee"]), false)
            .await
            .contains(warned)
    );
    assert!(
        !add("P-AMY", json!(["customer"]), false)
            .await
            .contains(warned)
    );
}

/// A role of its own at the till, with these permissions.
async fn role_with(g: &Gate, permissions: &[Value]) {
    ok(
        g,
        "role.add",
        json!({"code": "till", "name": "Till", "for_kind": "person"}),
        "till",
    )
    .await;
    for (n, permission) in permissions.iter().enumerate() {
        ok(
            g,
            "permission.set",
            permission.clone(),
            &format!("till-{n}"),
        )
        .await;
    }
}

async fn taken(g: &Gate, resource: &str, key: &str) -> Reply {
    let inputs = json!({"role": "till", "resource": resource, "remove": true});
    g.run("permission.set", &request(inputs), Some(key), false)
        .await
}

async fn holds(db: &TestDb) -> Vec<String> {
    sqlx::query_scalar(
        "select resource from control.permission where role_code = 'till' order by resource",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// Mei, at the till: what she may run and read, and the classes she sees.
async fn may(db: &TestDb, g: &Gate) -> std::collections::BTreeSet<String> {
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    let (mei, registry) = (person("mei"), g.catalogue().registry());
    let mut found = std::collections::BTreeSet::new();
    for one in registry.commands.iter().chain(&registry.reads) {
        let group = g.catalogue().group(&one.name);
        if ledger_control::authorize(&db.app, &business, &mei, &one.name, group, &Map::new())
            .await
            .is_ok()
        {
            found.insert(one.name.clone());
        }
    }
    let sight = ledger_control::sight(&db.app, &business, &mei).await;
    found.extend(
        sight
            .unwrap()
            .classes
            .iter()
            .map(|one| format!("class {one}")),
    );
    found
}

async fn mei_at_the_till(g: &Gate) {
    ok(
        g,
        "actor.add",
        json!({"code": "mei", "kind": "person"}),
        "mei",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "mei", "role": "till", "units": ["ROOT"]}),
        "mei-till",
    )
    .await;
}

/// The way an answer prints, run as it stands: each command is taken, and none has a warning about what isn't there.
async fn run_the_way(g: &Gate, instead: &Value) {
    let pairs = |text: &str| -> Value {
        let one = |pair: &str| {
            pair.split_once(':')
                .map(|(name, value)| (name.to_string(), json!(value)))
        };
        Value::Object(text.split(';').filter_map(one).collect())
    };
    for (n, line) in instead.as_array().unwrap().iter().enumerate() {
        let line = line.as_str().unwrap();
        let words: Vec<&str> = line
            .strip_prefix("tql permission set ")
            .unwrap()
            .split(' ')
            .collect();
        let mut inputs = Map::new();
        for option in words.chunks(2) {
            let (name, value) = (
                option[0].trim_start_matches("--"),
                option[1].trim_matches('\''),
            );
            let value = match name {
                "limits" | "allowed-inputs" => pairs(value),
                "remove" | "propose" => json!(value == "true"),
                _ => json!(value),
            };
            inputs.insert(name.replace('-', "_"), value);
        }
        let reply = g
            .run(
                "permission.set",
                &request(Value::Object(inputs)),
                Some(&format!("way-{n}")),
                false,
            )
            .await;
        assert!(reply.is_ok(), "{line}: {reply:?}");
        for warning in reply.warnings() {
            assert_eq!(
                warning["warning"], "permission.widens-sight",
                "{line}: {warning}"
            );
        }
    }
}

/// A command taken away from a role that holds its whole group would still be the role's: refused, with the group and the way. The
/// way, run as it is printed, leaves the role everything but that command.
#[tokio::test]
async fn a_command_held_by_its_group_is_not_taken_away_in_silence() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let group = json!({"role": "till", "resource": "group:journal", "scope": "unit", "limits": {"per_day": "20"}});
    role_with(&g, &[group]).await;
    mei_at_the_till(&g).await;
    let mut before = may(&db, &g).await;
    let refused = taken(&g, "command:hold.void", "t1").await;
    let error = refused
        .error_body()
        .unwrap_or_else(|| panic!("{refused:?}"));
    assert_eq!(error.rule.as_ref().unwrap().id, "permission.by-group");
    for said in [
        "till would still have hold.void: it holds group:journal",
        "What a later version adds to the group, till won't get by itself",
    ] {
        assert!(error.message.contains(said), "{}", error.message);
    }
    assert_eq!(error.facts["group"], "group:journal");
    assert_eq!(holds(&db).await, ["group:journal"], "nothing changed");
    // what stays is given first, as the group was; then the group goes, and last the command, by its name
    let instead: Vec<String> = serde_json::from_value(error.facts["instead"].clone()).unwrap();
    let post = "tql permission set --role till --resource command:hold.post --scope unit --limits per_day:20";
    assert!(instead.iter().any(|line| line == post), "{instead:#?}");
    assert_eq!(
        instead[instead.len() - 2..],
        [
            "tql permission set --role till --resource group:journal --remove true",
            "tql permission set --role till --resource command:hold.void --remove true"
        ]
    );
    let named = instead.iter().filter(|line| line.contains("hold.void"));
    assert_eq!(named.count(), 1, "not given first: {instead:#?}");
    run_the_way(&g, &error.facts["instead"]).await;
    assert!(before.remove("hold.void"), "{before:?}");
    assert_eq!(may(&db, &g).await, before);
}

/// The group has a limit in money, which is refused where no money moves: the way has it only where it holds.
#[tokio::test]
async fn the_way_out_of_a_group_with_a_limit_in_money_can_be_run() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    role_with(
        &g,
        &[
            json!({"role": "till", "resource": "group:journal", "scope": "unit",
                 "limits": {"amount_minor": "20000", "currency": "SGD", "per_day": "20"}}),
        ],
    )
    .await;
    mei_at_the_till(&g).await;
    let mut before = may(&db, &g).await;
    let refused = taken(&g, "command:hold.post", "t1").await;
    let instead = refused.error_body().unwrap().facts["instead"].clone();
    run_the_way(&g, &instead).await;
    assert!(before.remove("hold.post"), "{before:?}");
    assert_eq!(may(&db, &g).await, before);
    let limits: Vec<(String, Value)> = sqlx::query_as(
        "select resource, limits from control.permission where role_code = 'till' \
          and resource in ('command:hold.void', 'command:journal.post') order by resource",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(limits[0].1, json!({"per_day": "20"}), "it moves no money");
    assert_eq!(
        limits[1].1,
        json!({"amount_minor": "20000", "currency": "SGD", "per_day": "20"})
    );
}

/// A command with a permission of its own beside its group: that one may give more than the group, so it goes. The answer says that the
/// role still has the command, by the group, and the way. What else the role has by itself stays, isn't written over, and is named.
#[tokio::test]
async fn a_permission_beside_its_group_goes_and_the_group_is_named() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let a_day = |resource: &str, most: &str| json!({"role": "till", "resource": resource, "scope": "unit", "limits": {"per_day": most}});
    role_with(
        &g,
        &[
            a_day("group:journal", "20"),
            a_day("command:hold.void", "50"),
            a_day("command:hold.post", "3"),
        ],
    )
    .await;
    mei_at_the_till(&g).await;
    let mut before = may(&db, &g).await;
    let gone = taken(&g, "command:hold.void", "t1").await;
    assert!(gone.is_ok(), "{gone:?}");
    assert_eq!(holds(&db).await, ["command:hold.post", "group:journal"]);
    assert_eq!(may(&db, &g).await, before, "by the group");
    let said = gone.warnings()[0].clone();
    assert_eq!(said["warning"], "permission.still-by-group", "{said}");
    let message = said["message"].as_str().unwrap();
    assert!(
        message.contains("till still has hold.void as group:journal gives it")
            && message.contains("What till has by itself stays as it is: command:hold.post."),
        "{message}"
    );
    assert_eq!(said["group"], "group:journal");
    assert_eq!(said["stays"], json!(["command:hold.post"]));
    run_the_way(&g, &said["instead"]).await;
    assert!(before.remove("hold.void"));
    assert_eq!(may(&db, &g).await, before);
    let own: Value = sqlx::query_scalar(
        "select limits from control.permission where role_code = 'till' and resource = 'command:hold.post'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(own, json!({"per_day": "3"}), "the owner's own");
}

/// Refused with a permission of its own there, the last command of the way takes that one too: the owner had tried a limit first.
#[tokio::test]
async fn the_way_takes_the_command_s_own_permission_too() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    role_with(
        &g,
        &[json!({"role": "till", "resource": "group:journal", "scope": "unit"})],
    )
    .await;
    mei_at_the_till(&g).await;
    let mut before = may(&db, &g).await;
    let refused = taken(&g, "command:hold.void", "t1").await;
    let instead = refused.error_body().unwrap().facts["instead"].clone();
    // between the answer and its commands somebody sets a limit on it
    let limit = json!({"role": "till", "resource": "command:hold.void", "scope": "unit", "limits": {"per_day": "2"}});
    ok(&g, "permission.set", limit, "limit").await;
    run_the_way(&g, &instead).await;
    assert!(before.remove("hold.void"));
    assert_eq!(may(&db, &g).await, before);
}

/// A group, or a command, is held by everything (`group:*`): the way gives the other groups, the classes and the rest of its group.
#[tokio::test]
async fn a_group_held_by_everything_is_not_taken_away_in_silence() {
    for (resource, named) in [
        ("group:journal", None),
        ("command:hold.void", Some("hold.void")),
    ] {
        let db = TestDb::fresh().await;
        let g = gate(&db).await;
        role_with(
            &g,
            &[json!({"role": "till", "resource": "group:*", "scope": "unit"})],
        )
        .await;
        mei_at_the_till(&g).await;
        let mut before = may(&db, &g).await;
        assert!(
            before.contains("class cost") && before.contains("class bank"),
            "{before:?}"
        );
        let refused = taken(&g, resource, "t1").await;
        let error = refused
            .error_body()
            .unwrap_or_else(|| panic!("{resource}: {refused:?}"));
        assert_eq!(error.facts["group"], "group:*");
        run_the_way(&g, &error.facts["instead"]).await;
        before.retain(|name| match named {
            Some(gone) => name != gone,
            None => name.starts_with("class ") || g.catalogue().group(name) != "journal",
        });
        assert_eq!(may(&db, &g).await, before, "{resource}");
        assert!(!holds(&db).await.contains(&"group:*".to_string()));
    }
}

/// A person's roles add up: the answer names who holds this role and still may by another one.
#[tokio::test]
async fn who_still_may_by_another_role_is_named() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    role_with(
        &g,
        &[
            json!({"role": "till", "resource": "command:hold.void", "scope": "unit"}),
            json!({"role": "till", "resource": "command:party.redact", "scope": "unit"}),
        ],
    )
    .await;
    mei_at_the_till(&g).await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "mei", "role": "manager", "units": ["ROOT"]}),
        "mei-manager",
    )
    .await;
    let gone = taken(&g, "command:hold.void", "t1").await;
    assert!(gone.is_ok(), "{gone:?}");
    let said = &gone.warnings()[0];
    assert_eq!(said["warning"], "permission.by-another-role", "{said}");
    assert_eq!(said["who"], json!([{"actor": "mei", "role": "manager"}]));
    assert!(
        said["message"].as_str().unwrap().contains("mei as manager"),
        "{said}"
    );
    // the managers may not erase anybody: nothing to say
    let other = taken(&g, "command:party.redact", "t2").await;
    assert!(other.is_ok() && other.warnings().is_empty(), "{other:?}");
}

/// Nothing was there: the answer is good, as the role hasn't got it, and says that nothing was taken away.
#[tokio::test]
async fn taking_away_what_is_not_there_says_so() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    role_with(
        &g,
        &[json!({"role": "till", "resource": "command:hold.post"})],
    )
    .await;
    let nothing = taken(&g, "command:hold.viod", "t1").await;
    assert!(nothing.is_ok(), "{nothing:?}");
    assert_eq!(
        nothing.warnings()[0]["warning"],
        "permission.not-there",
        "{nothing:?}"
    );
    assert!(
        taken(&g, "command:hold.post", "t2")
            .await
            .warnings()
            .is_empty()
    );
    // a command that went with everything is taken away by its name in the end; a name nobody knows went with nothing
    let everything = json!({"role": "till", "resource": "group:*", "scope": "unit"});
    ok(&g, "permission.set", everything, "all").await;
    assert!(taken(&g, "group:*", "t3").await.is_ok());
    let quiet = taken(&g, "command:hold.void", "t4").await;
    assert!(quiet.is_ok() && quiet.warnings().is_empty(), "{quiet:?}");
    let typed = taken(&g, "command:hold.viod", "t5").await;
    assert_eq!(
        typed.warnings()[0]["warning"],
        "permission.not-there",
        "{typed:?}"
    );
}

/// A command's own permission beside its group's, each said: inputs, and proposing only, do nothing there; a limit holds as far as it
/// reaches; and one that reaches further than its group, as without `--scope`, gives the command in every shop.
#[tokio::test]
async fn a_permission_beside_its_group_is_warned_of() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    role_with(
        &g,
        &[json!({"role": "till", "resource": "group:journal", "scope": "unit"})],
    )
    .await;
    let set = async |resource: &str, more: Value, key: &str| -> Vec<Value> {
        let mut inputs = json!({"role": "till", "resource": resource, "scope": "unit"});
        for (name, value) in more.as_object().unwrap() {
            match value {
                Value::Null => inputs.as_object_mut().unwrap().remove(name),
                value => inputs
                    .as_object_mut()
                    .unwrap()
                    .insert(name.clone(), value.clone()),
            };
        }
        let reply = g
            .run("permission.set", &request(inputs), Some(key), false)
            .await;
        assert!(reply.is_ok(), "{key}: {reply:?}");
        let ours = |one: &&Value| one["warning"] != "permission.widens-sight";
        reply.warnings().iter().filter(ours).cloned().collect()
    };
    let (void, group) = ("command:hold.void", "group:journal");
    let (lifted, less, wider) = (
        "permission.lifted-by-group",
        "permission.limit-reaches-less",
        "permission.wider-than-its-group",
    );
    let two = json!({"per_day": "2"});
    for (key, resource, more, warned) in [
        ("w1", void, json!({"propose": true}), vec![lifted]),
        ("w2", void, json!({"limits": two}), vec![]),
        ("w3", void, json!({}), vec![]),
        ("w4", "command:party.add", json!({"propose": true}), vec![]),
        (
            "w5",
            void,
            json!({"limits": two, "scope": null}),
            vec![wider],
        ),
        (
            "w6",
            void,
            json!({"limits": two, "scope": "own"}),
            vec![wider],
        ),
        ("w7", group, json!({"propose": true}), vec![]),
        ("w8", void, json!({"propose": true}), vec![]),
        ("w9", group, json!({"scope": "all"}), vec![]),
        ("w10", void, json!({"limits": two}), vec![less]),
        ("w11", void, json!({"limits": two, "scope": "all"}), vec![]),
    ] {
        let said = set(resource, more, key).await;
        let names: Vec<&str> = said
            .iter()
            .map(|one| one["warning"].as_str().unwrap())
            .collect();
        assert_eq!(names, warned, "{key}: {said:?}");
        if warned == [wider] {
            // the same, at the role's own units
            let line = "tql permission set --role till --resource command:hold.void --scope unit --limits per_day:2";
            assert_eq!(said[0]["instead"], json!([line]), "{key}");
        }
    }
}
