//! Tests of limits (milestone M3, task 6: case ACC-002), through the gate. Written before the code, from
//! `docs/design/m3-access-structure.md`, sections 5.2 and 6.1.
//!
//! As these tests use them:
//!   permission.set {role, resource, scope?, limits?}   limits: amount_minor and currency (the most one command may
//!     move, as the sum of its positive lines), quantity (the same, for things), per_day (how many commands of that
//!     permission the actor may commit in the business's day). Limits are counted from committed events, reversed
//!     ones included; an agent's commands count against its person's limit too; two commands at once cannot both be
//!     the last one allowed.
//!   Over a limit: `forbidden`, exit 5, rule access.limit-amount, access.limit-quantity or access.limit-per-day.

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn over(reply: &Reply, rule: &str) {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("over the limit: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Forbidden, "{reply:?}");
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some(rule),
        "{reply:?}"
    );
}

/// RETAIL, money accounts and things to move, `mgr` Manager at RETAIL and `agent-b` its Back-office agent; the
/// manager's journals limited to SGD 2,000.00 each and ten a day (fixtures, section 2.1).
async fn shop(g: &Gate) {
    ok(
        g,
        "unit.add",
        json!({"code": "RETAIL", "name": "Retail"}),
        "u1",
    )
    .await;
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    ok(
        g,
        "account.add",
        json!({"code": "LOC-SHOP", "name": "Shop", "kind": "quantity", "unit": "RETAIL"}),
        "loc",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "BND-SUPPLIERS", "name": "Suppliers", "kind": "boundary"}),
        "bnd",
    )
    .await;
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "SHOE",
    )
    .await;
    ok(
        g,
        "actor.add",
        json!({"code": "mgr", "kind": "person"}),
        "a1",
    )
    .await;
    ok(
        g,
        "actor.add",
        json!({"code": "agent-b", "kind": "agent", "for": "mgr"}),
        "a2",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "mgr", "role": "manager", "units": ["RETAIL"]}),
        "g1",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "agent-b", "role": "back-office-agent", "units": ["RETAIL"]}),
        "g2",
    )
    .await;
    ok(
        g,
        "permission.set",
        json!({"role": "manager", "resource": "group:journal", "scope": "unit",
               "limits": {"amount_minor": "200000", "currency": "SGD", "per_day": "10"}}),
        "limit",
    )
    .await;
}

fn cash(minor: i64) -> Value {
    json!({"kind": "money", "unit": "RETAIL", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

async fn post(g: &Gate, who: &Principal, inputs: Value, key: &str) -> Reply {
    g.run_as(who, "journal.post", &request(inputs), Some(key), false)
        .await
}

#[tokio::test]
async fn acc_002_limits_per_command_and_per_day_reversed_ones_included() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mgr = person("mgr");
    assert!(
        post(&g, &mgr, cash(200_000), "j1").await.is_ok(),
        "SGD 2,000.00 is within the limit"
    );
    over(
        &post(&g, &mgr, cash(200_001), "j-over").await,
        "access.limit-amount",
    );
    for n in 2..=10 {
        let reply = post(&g, &mgr, cash(1_000), &format!("j{n}")).await;
        assert!(reply.is_ok(), "journal {n} of the day: {reply:?}");
    }
    over(
        &post(&g, &mgr, cash(1_000), "j11").await,
        "access.limit-per-day",
    );
    // one of the ten is reversed (by the owner): it still counts
    ok(&g, "event.reverse", json!({"event": "j3"}), "rev").await;
    over(
        &post(&g, &mgr, cash(1_000), "j11-again").await,
        "access.limit-per-day",
    );
    let refused: i64 = sqlx::query_scalar(
        "select count(*) from kernel.event where idempotency_key in ('j-over', 'j11', 'j11-again')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(refused, 0, "nothing refused was written");
}

#[tokio::test]
async fn an_agents_commands_count_against_its_persons_limit() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mgr = person("mgr");
    let agent = Principal {
        actor: "agent-b".into(),
        kind: "agent".into(),
        on_behalf_of: Some("mgr".into()),
    };
    for n in 1..=9 {
        assert!(post(&g, &mgr, cash(1_000), &format!("m{n}")).await.is_ok());
    }
    let tenth = post(&g, &agent, cash(1_000), "agent-1").await;
    assert!(tenth.is_ok(), "the tenth, by the agent for mgr: {tenth:?}");
    over(
        &post(&g, &mgr, cash(1_000), "m11").await,
        "access.limit-per-day",
    );
    over(
        &post(&g, &agent, cash(1_000), "agent-2").await,
        "access.limit-per-day",
    );
    over(
        &post(&g, &agent, cash(300_000), "agent-big").await,
        "access.limit-amount",
    );
}

#[tokio::test]
async fn a_quantity_limit_and_what_a_limit_may_name() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "role.add",
        json!({"code": "receiver", "name": "Receiver", "for_kind": "person"}),
        "r1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "receiver", "resource": "command:journal.post", "limits": {"quantity": "3"}}),
        "r2",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "rcv", "kind": "person"}),
        "r3",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "rcv", "role": "receiver"}),
        "r4",
    )
    .await;
    let shoes = |n: i64| {
        json!({"kind": "quantity", "lines": [
            {"account": "BND-SUPPLIERS", "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
            {"account": "LOC-SHOP", "sku": "SHOE-38-BLK", "quantity": n.to_string()}
        ]})
    };
    assert!(post(&g, &person("rcv"), shoes(3), "q3").await.is_ok());
    over(
        &post(&g, &person("rcv"), shoes(4), "q4").await,
        "access.limit-quantity",
    );
    let odd = g
        .run("permission.set", &request(json!({"role": "receiver", "resource": "command:journal.post", "limits": {"colour": "red"}})), Some("r5"), false)
        .await;
    assert_eq!(
        odd.error_body().map(|e| e.code),
        Some(ErrorCode::Invalid),
        "{odd:?}"
    );
}

#[tokio::test]
async fn two_at_once_cannot_both_be_the_last_one_allowed() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mgr = person("mgr");
    for n in 1..=9 {
        assert!(post(&g, &mgr, cash(1_000), &format!("n{n}")).await.is_ok());
    }
    let (a, b) = tokio::join!(
        post(&g, &mgr, cash(1_000), "race-a"),
        post(&g, &mgr, cash(1_000), "race-b")
    );
    assert_eq!(
        [a.is_ok(), b.is_ok()].iter().filter(|done| **done).count(),
        1,
        "one is the tenth: {a:?} {b:?}"
    );
}

#[tokio::test]
async fn an_input_narrowed_by_command_is_a_word_or_words() {
    // found while writing these tests: permission.set takes allowed_inputs as pairs of texts, so a narrowing set by a
    // command is a word ("customer") or words separated by commas, where the starter roles' are lists
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "role.add",
        json!({"code": "greeter", "name": "Greeter", "for_kind": "person"}),
        "r1",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "greeter", "resource": "command:party.add", "allowed_inputs": {"roles": "customer"}}),
        "r2",
    )
    .await;
    ok(
        &g,
        "actor.add",
        json!({"code": "greet", "kind": "person"}),
        "r3",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "greet", "role": "greeter"}),
        "r4",
    )
    .await;
    let add = |code: &str, role: &str| json!({"code": code, "kind": "person", "name": code, "roles": [role]});
    let customer = g
        .run_as(
            &person("greet"),
            "party.add",
            &request(add("P-ALICE", "customer")),
            Some("p1"),
            false,
        )
        .await;
    assert!(customer.is_ok(), "{customer:?}");
    let supplier = g
        .run_as(
            &person("greet"),
            "party.add",
            &request(add("P-SUPPLY", "supplier")),
            Some("p2"),
            false,
        )
        .await;
    assert_eq!(supplier.exit_code(), 5, "{supplier:?}");
}

/// A limit in one currency is no leave in another: red on main, where any amount of dollars passes a limit in Singapore
/// dollars.
#[tokio::test]
async fn a_limit_in_one_currency_does_not_pass_another() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for code in ["USD-1", "USD-2"] {
        ok(
            &g,
            "account.add",
            json!({"code": code, "name": code, "kind": "money", "currency": "USD", "allow_negative": true}),
            code,
        )
        .await;
    }
    let dollars = json!({"kind": "money", "unit": "RETAIL", "lines": [
        {"account": "USD-1", "amount_minor": 100, "currency": "USD"},
        {"account": "USD-2", "amount_minor": -100, "currency": "USD"}
    ]});
    let reply = post(&g, &person("mgr"), dollars.clone(), "usd").await;
    over(&reply, "access.limit-amount");
    assert!(
        reply
            .error_body()
            .unwrap()
            .message
            .contains("nothing in USD"),
        "{reply:?}"
    );
    ok(&g, "journal.post", dollars, "usd-owner").await;
}

// ---------------------------------------------------------------- which limit counts, shop by shop (M8)

/// The shop with a second unit, ONLINE, and Kim: `free` (journals without a limit) and `capped` (so many a day) at the units given.
async fn kim(g: &Gate, free: &[&str], capped: &[&str], a_day: &str) -> Principal {
    shop(g).await;
    ok(
        g,
        "unit.add",
        json!({"code": "ONLINE", "name": "Online"}),
        "u2",
    )
    .await;
    ok(
        g,
        "actor.add",
        json!({"code": "kim", "kind": "person"}),
        "kim",
    )
    .await;
    for (role, limits, units) in [
        ("free", None, free),
        ("capped", Some(json!({"per_day": a_day})), capped),
    ] {
        ok(
            g,
            "role.add",
            json!({"code": role, "name": role, "for_kind": "person"}),
            role,
        )
        .await;
        let mut right = json!({"role": role, "resource": "group:journal", "scope": "unit"});
        if let Some(limits) = limits {
            right["limits"] = limits;
        }
        ok(g, "permission.set", right, &format!("{role}-journal")).await;
        if !units.is_empty() {
            ok(
                g,
                "role.grant",
                json!({"actor": "kim", "role": role, "units": units}),
                &format!("{role}-kim"),
            )
            .await;
        }
    }
    person("kim")
}

fn cash_at(unit: &str, minor: i64) -> Value {
    let mut inputs = cash(minor);
    inputs["unit"] = json!(unit);
    inputs
}

/// No limit in one shop, two a day in the other, both ways round. What was done where there is no limit doesn't count in the other.
#[tokio::test]
async fn each_shop_asks_its_own_limit() {
    for (free, capped) in [("RETAIL", "ONLINE"), ("ONLINE", "RETAIL")] {
        let db = TestDb::fresh().await;
        let g = gate(&db).await;
        let kim = kim(&g, &[free], &[capped], "2").await;
        for n in 0..4 {
            let reply = post(&g, &kim, cash_at(free, 1_000), &format!("free-{n}")).await;
            assert!(reply.is_ok(), "{free}, {n}: {reply:?}");
        }
        for n in 0..2 {
            let reply = post(&g, &kim, cash_at(capped, 1_000), &format!("capped-{n}")).await;
            assert!(
                reply.is_ok(),
                "{capped}, {n}, after four elsewhere: {reply:?}"
            );
        }
        let last = post(&g, &kim, cash_at(capped, 1_000), "capped-2").await;
        over(&last, "access.limit-per-day");
        let error = last.error_body().unwrap();
        let whose = format!("at {capped}: over the limit of kim as capped: 2 of journal today");
        assert!(error.message.starts_with(&whose), "{}", error.message);
        assert_eq!(
            (&error.facts["role"], &error.facts["unit"]),
            (&json!("capped"), &json!(capped))
        );
        assert!(
            post(&g, &kim, cash_at(free, 1_000), "free-4").await.is_ok(),
            "{free} goes on"
        );
        let kept: i64 = sqlx::query_scalar(
            "select count(*) from kernel.event where idempotency_key = 'capped-2'",
        )
        .fetch_one(&db.owner)
        .await
        .unwrap();
        assert_eq!(kept, 0, "what is refused after it ran leaves nothing");
    }
}

/// One role in two shops has one number a day for both, by one grant or by two.
#[tokio::test]
async fn one_role_in_two_shops_has_one_number_a_day() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let kim = kim(&g, &[], &["RETAIL"], "2").await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "kim", "role": "capped", "units": ["ONLINE"]}),
        "again",
    )
    .await;
    assert!(
        post(&g, &kim, cash_at("RETAIL", 1_000), "one")
            .await
            .is_ok()
    );
    assert!(
        post(&g, &kim, cash_at("ONLINE", 1_000), "two")
            .await
            .is_ok()
    );
    for unit in ["RETAIL", "ONLINE"] {
        over(
            &post(&g, &kim, cash_at(unit, 1_000), &format!("three-{unit}")).await,
            "access.limit-per-day",
        );
    }
}

/// A limit in money in one shop only: an amount over it goes in the other.
#[tokio::test]
async fn an_amount_is_asked_where_it_lands() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let kim = kim(&g, &["RETAIL"], &["ONLINE"], "9").await;
    let money = json!({"role": "capped", "resource": "group:journal", "scope": "unit", "limits": {"amount_minor": "1000", "currency": "SGD"}});
    ok(&g, "permission.set", money, "money").await;
    assert!(
        post(&g, &kim, cash_at("RETAIL", 90_000), "big")
            .await
            .is_ok()
    );
    over(
        &post(&g, &kim, cash_at("ONLINE", 90_000), "big-online").await,
        "access.limit-amount",
    );
    assert!(
        post(&g, &kim, cash_at("ONLINE", 1_000), "small")
            .await
            .is_ok()
    );
}

/// The manager's own limit on one command, beside the group's: the lower one holds, and a higher one too, whichever row was written last.
#[tokio::test]
async fn a_limit_on_a_command_holds_beside_its_group_s() {
    for (most, group_last) in [("1", false), ("1", true), ("12", false), ("12", true)] {
        let db = TestDb::fresh().await;
        let g = gate(&db).await;
        shop(&g).await; // the group's limit is set here
        let own = json!({"role": "manager", "resource": "command:journal.post", "scope": "unit", "limits": {"per_day": most}});
        ok(&g, "permission.set", own, "own").await;
        if group_last {
            ok(
                &g,
                "permission.set",
                json!({"role": "manager", "resource": "group:journal", "remove": true}),
                "away",
            )
            .await;
            let group = json!({"role": "manager", "resource": "group:journal", "scope": "unit", "limits": {"per_day": "10"}});
            ok(&g, "permission.set", group, "again").await;
        }
        let (mgr, most) = (person("mgr"), most.parse::<u32>().unwrap());
        for n in 1..=most {
            let reply = post(&g, &mgr, cash(1_000), &format!("j{n}")).await;
            assert!(reply.is_ok(), "{n} of {most}: {reply:?}");
        }
        over(
            &post(&g, &mgr, cash(1_000), "last").await,
            "access.limit-per-day",
        );
    }
}

/// Two roles in one shop, each with a limit: one lets one a day through of any amount, the other any number of SGD 10.00. The day of the one
/// and the money of the other don't add up to a right that nobody gave.
#[tokio::test]
async fn the_day_of_one_role_and_the_money_of_another_do_not_add_up() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let kim = kim(&g, &["RETAIL"], &["RETAIL"], "1").await;
    let small = json!({"role": "free", "resource": "group:journal", "scope": "unit", "limits": {"amount_minor": "1000", "currency": "SGD"}});
    ok(&g, "permission.set", small, "small").await;
    assert!(
        post(&g, &kim, cash_at("RETAIL", 900_000), "big")
            .await
            .is_ok(),
        "the first of the day, of any amount"
    );
    for key in ["s1", "s2"] {
        assert!(
            post(&g, &kim, cash_at("RETAIL", 1_000), key).await.is_ok(),
            "{key}: small sums go on"
        );
    }
    let neither = post(&g, &kim, cash_at("RETAIL", 1_001), "neither").await;
    over(&neither, "access.limit-per-day"); // `capped` comes before `free`
}

/// The agent has no limit of its own; its person has one in one shop: it holds for the agent there, and only there.
#[tokio::test]
async fn an_agent_keeps_to_its_person_s_limit_shop_by_shop() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    kim(&g, &["RETAIL"], &["ONLINE"], "1").await;
    ok(
        &g,
        "actor.add",
        json!({"code": "kim-agent", "kind": "agent", "for": "kim"}),
        "agent",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "kim-agent", "role": "back-office-agent", "units": ["RETAIL", "ONLINE"]}),
        "agent-role",
    )
    .await;
    let agent = Principal {
        actor: "kim-agent".into(),
        kind: "agent".into(),
        on_behalf_of: Some("kim".into()),
    };
    for (unit, key) in [("RETAIL", "r1"), ("RETAIL", "r2"), ("ONLINE", "o1")] {
        let reply = post(&g, &agent, cash_at(unit, 1_000), key).await;
        assert!(reply.is_ok(), "{key}: {reply:?}");
    }
    over(
        &post(&g, &agent, cash_at("ONLINE", 1_000), "o2").await,
        "access.limit-per-day",
    );
}

/// What lands in no shop, a customer added, counts for a role of one shop too: its number a day would hold nowhere else.
#[tokio::test]
async fn what_lands_in_no_shop_counts_everywhere() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    let kim = kim(&g, &[], &["RETAIL"], "9").await;
    let right = json!({"role": "capped", "resource": "command:party.add", "scope": "unit", "limits": {"per_day": "1"}});
    ok(&g, "permission.set", right, "adds").await;
    let add = async |code: &str| {
        let inputs = json!({"code": code, "kind": "person", "name": "Amy", "roles": ["customer"]});
        g.run_as(&kim, "party.add", &request(inputs), Some(code), false)
            .await
    };
    let first = add("P-1").await;
    assert!(first.is_ok(), "{first:?}");
    over(&add("P-2").await, "access.limit-per-day");
}
