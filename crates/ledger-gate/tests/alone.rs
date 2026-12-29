//! Tests of a business of one person (milestone M8, task T11; `docs/design/m8-shop-track.md`, section 34). A rule asks for another
//! person's approval, and there is none.
//!
//! As these tests use them:
//!   - What an agent asks, its person decides themselves where nobody else could: nobody who may approve where it lands and may run
//!     it within their own limits. As soon as there is somebody, it is theirs. Asked when it is decided, not when it was asked.
//!   - A person's own command goes through where nobody else may approve: the answer warns, naming the rule, and the event keeps
//!     `nobody_to_ask`. A rule that refuses goes on refusing.

use ledger_api::{CommandRequest, Reply};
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

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn person(code: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

fn agent(code: &str, person: &str) -> Principal {
    Principal {
        actor: code.into(),
        kind: "agent".into(),
        on_behalf_of: Some(person.into()),
    }
}

/// The owner and their agent, a money journal over SGD 500.00 waits for approval whoever posts it.
async fn alone(g: &Gate) {
    for code in ["CASH", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    with_an_agent(g, "owner").await;
    rule(g, "approval").await;
}

async fn rule(g: &Gate, effect: &str) {
    let set = json!({"code": "journal.limit", "applies_to": "group:journal", "effect": effect,
                     "fact": "amount_minor", "currency": "SGD", "over": "50000"});
    ok(g, "rule.set", set, &format!("rule-{effect}")).await;
}

async fn with_an_agent(g: &Gate, whose: &str) {
    let code = format!("{whose}-agent");
    ok(
        g,
        "actor.add",
        json!({"code": code, "kind": "agent", "for": whose}),
        &format!("add-{code}"),
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": code, "role": "back-office-agent", "units": ["ROOT"]}),
        &format!("grant-{code}"),
    )
    .await;
}

async fn with_a_manager(g: &Gate, code: &str) {
    ok(
        g,
        "actor.add",
        json!({"code": code, "kind": "person"}),
        &format!("add-{code}"),
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": code, "role": "manager", "units": ["ROOT"]}),
        &format!("grant-{code}"),
    )
    .await;
}

fn cash(minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

/// What the agent of `whose` asks for and a rule holds: the request, and who the answer says may approve it.
async fn held(g: &Gate, whose: &str, minor: i64, key: &str) -> (String, Value) {
    let asker = agent(&format!("{whose}-agent"), whose);
    let reply = g
        .run_as(
            &asker,
            "journal.post",
            &request(cash(minor)),
            Some(key),
            false,
        )
        .await;
    assert_eq!(reply.exit_code(), 3, "{reply:?}");
    let facts = &reply.error_body().unwrap().facts;
    (
        facts["request"].as_str().unwrap().to_string(),
        facts["approvers"].clone(),
    )
}

async fn approve(g: &Gate, who: &str, number: &str, key: &str) -> Reply {
    g.run_as(
        &person(who),
        "approval.approve",
        &request(json!({"request": number})),
        Some(key),
        false,
    )
    .await
}

/// The journals recorded: by whom, for whom, approved by whom, and the rules nobody was there to answer.
async fn journals(db: &TestDb) -> Vec<(String, Option<String>, Option<String>, Value)> {
    sqlx::query(
        "select a.code, p.code, x.code, coalesce(e.result -> 'nobody_to_ask', 'null') from kernel.event e \
           join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
           left join foundation.actor p on p.business_id = e.business_id and p.id = e.on_behalf_of \
           left join foundation.actor x on x.business_id = e.business_id and x.id = e.approved_by \
          where e.command = 'journal.post' order by e.seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1), row.get(2), row.get(3)))
    .collect()
}

fn warned(reply: &Reply) -> Vec<String> {
    reply
        .warnings()
        .iter()
        .map(|one| {
            format!(
                "{}: {}",
                one["rule"].as_str().unwrap_or_default(),
                one["message"].as_str().unwrap_or_default()
            )
        })
        .collect()
}

#[tokio::test]
async fn the_owner_decides_what_their_own_agent_asks() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    let (number, approvers) = held(&g, "owner", 60_000, "j1").await;
    assert_eq!(approvers, json!(["owner"]), "the agent is told who decides");
    // never the agent itself, whatever its person may
    let itself = g
        .run_as(
            &agent("owner-agent", "owner"),
            "approval.approve",
            &request(json!({"request": number})),
            Some("d0"),
            false,
        )
        .await;
    assert!(!itself.is_ok(), "{itself:?}");
    let done = approve(&g, "owner", &number, "d1").await;
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(
        journals(&db).await,
        [(
            "owner-agent".to_string(),
            Some("owner".to_string()),
            Some("owner".to_string()),
            Value::Null
        )],
        "the history says whose word it was"
    );
}

#[tokio::test]
async fn as_soon_as_there_is_somebody_it_is_theirs() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    let (number, _) = held(&g, "owner", 60_000, "j1").await;
    with_a_manager(&g, "mei").await;
    let by_owner = approve(&g, "owner", &number, "d1").await;
    assert_eq!(by_owner.exit_code(), 5, "{by_owner:?}");
    let why = &by_owner.error_body().unwrap().message;
    assert!(why.contains("another person decides, mei"), "{why}");
    let listed = g
        .read_as(
            &person("owner"),
            "approval.list",
            json!({}).as_object().unwrap(),
        )
        .await;
    assert_eq!(
        listed.result_value().unwrap()["requests"][0]["yours"],
        false,
        "{listed:?}"
    );
    let by_mei = approve(&g, "mei", &number, "d2").await;
    assert!(by_mei.is_ok(), "{by_mei:?}");
    // and what is asked from now on names mei at once
    assert_eq!(held(&g, "owner", 70_000, "j2").await.1, json!(["mei"]));
}

#[tokio::test]
async fn who_may_approve_but_not_run_it_is_nobody() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    ok(
        &g,
        "permission.set",
        json!({"role": "manager", "resource": "group:journal", "scope": "unit", "limits": {"amount_minor": "55000", "currency": "SGD"}}),
        "s1",
    )
    .await;
    with_a_manager(&g, "mei").await;
    let (over, _) = held(&g, "owner", 60_000, "j1").await;
    let (within, _) = held(&g, "owner", 52_000, "j2").await;
    assert_eq!(
        approve(&g, "mei", &over, "d1").await.exit_code(),
        5,
        "over mei's own limit"
    );
    let done = approve(&g, "owner", &over, "d2").await;
    assert!(done.is_ok(), "nobody else could: {done:?}");
    assert_eq!(
        approve(&g, "owner", &within, "d3").await.exit_code(),
        5,
        "mei could"
    );
    assert!(approve(&g, "mei", &within, "d4").await.is_ok());
}

#[tokio::test]
async fn an_agent_of_a_manager_waits_for_the_owner() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    with_a_manager(&g, "mei").await;
    with_an_agent(&g, "mei").await;
    let (number, approvers) = held(&g, "mei", 60_000, "j1").await;
    assert_eq!(approvers, json!(["owner"]));
    assert_eq!(approve(&g, "mei", &number, "d1").await.exit_code(), 5);
    assert!(approve(&g, "owner", &number, "d2").await.is_ok());
}

#[tokio::test]
async fn a_person_s_own_word_counts_where_there_is_nobody_else() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    let post = |minor: i64, key: &'static str, dry: bool| {
        let (g, owner) = (&g, person("owner"));
        async move {
            g.run_as(
                &owner,
                "journal.post",
                &request(cash(minor)),
                Some(key),
                dry,
            )
            .await
        }
    };
    let looked = post(60_000, "j0", true).await;
    assert!(
        looked.is_ok(),
        "a dry run answers as the command would: {looked:?}"
    );
    let done = post(60_000, "j1", false).await;
    assert!(done.is_ok(), "{done:?}");
    for reply in [&looked, &done] {
        let said = warned(reply);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("journal.limit: "), "{said:?}");
        assert!(
            said[0].contains("Nobody else may approve it here"),
            "{said:?}"
        );
    }
    let small = post(100, "j2", false).await;
    assert!(warned(&small).is_empty(), "no rule, no word: {small:?}");
    with_a_manager(&g, "mei").await;
    let waits = post(60_000, "j3", false).await;
    assert_eq!(waits.exit_code(), 3, "{waits:?}");
    assert_eq!(
        waits.error_body().unwrap().facts["approvers"],
        json!(["mei"])
    );
    assert_eq!(
        journals(&db).await,
        [
            ("owner".to_string(), None, None, json!(["journal.limit"])),
            ("owner".to_string(), None, None, Value::Null),
        ]
    );
}

#[tokio::test]
async fn a_rule_that_refuses_refuses_the_owner_too() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    rule(&g, "refuse").await;
    let reply = g
        .run_as(
            &person("owner"),
            "journal.post",
            &request(cash(60_000)),
            Some("j1"),
            false,
        )
        .await;
    assert_eq!(reply.exit_code(), 2, "{reply:?}");
    assert!(journals(&db).await.is_empty());
}

/// Nobody below the owner is ever alone: there is always the owner, whom nothing puts away. The whole of it stands on these two refusals.
#[tokio::test]
async fn nobody_below_the_owner_is_ever_alone() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    let grant: String = sqlx::query_scalar(
        "select g.id::text from control.role_grant g join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id \
          where a.code = 'owner' and g.role_code = 'owner'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    for (n, (command, inputs, rule)) in [
        ("actor.disable", json!({"actor": "owner"}), "actor.built-in"),
        ("role.revoke", json!({"grant": grant}), "grant.built-in"),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = g
            .run(command, &request(inputs), Some(&format!("n{n}")), false)
            .await;
        let error = reply
            .error_body()
            .unwrap_or_else(|| panic!("{command}: {reply:?}"));
        assert_eq!(error.rule.as_ref().unwrap().id, rule);
    }
    with_a_manager(&g, "mei").await;
    let own = g
        .run_as(
            &person("mei"),
            "journal.post",
            &request(cash(60_000)),
            Some("j1"),
            false,
        )
        .await;
    assert_eq!(own.exit_code(), 3, "{own:?}");
    assert_eq!(
        own.error_body().unwrap().facts["approvers"],
        json!(["owner"])
    );
    let number = own.error_body().unwrap().facts["request"].as_str().unwrap();
    assert_eq!(approve(&g, "mei", number, "d1").await.exit_code(), 5);
}

/// The owner's own journal, with a manager who may approve but not that much: it waits, and the owner decides it themselves. With one who
/// could, it is theirs.
#[tokio::test]
async fn the_owner_s_own_waits_only_for_who_could() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    let limit = json!({"role": "manager", "resource": "group:journal", "scope": "unit", "limits": {"amount_minor": "55000", "currency": "SGD"}});
    ok(&g, "permission.set", limit, "s1").await;
    with_a_manager(&g, "mei").await;
    let mut numbers = Vec::new();
    for (minor, key) in [(60_000, "j1"), (52_000, "j2")] {
        let waits = g
            .run_as(
                &person("owner"),
                "journal.post",
                &request(cash(minor)),
                Some(key),
                false,
            )
            .await;
        assert_eq!(waits.exit_code(), 3, "{waits:?}");
        numbers.push(
            waits.error_body().unwrap().facts["request"]
                .as_str()
                .unwrap()
                .to_string(),
        );
    }
    assert_eq!(approve(&g, "owner", &numbers[1], "d1").await.exit_code(), 5);
    let done = approve(&g, "owner", &numbers[0], "d2").await;
    assert!(done.is_ok(), "nobody else could: {done:?}");
    // no approval page here: the key decided, and the answer says so
    assert_eq!(
        done.warnings()[0]["warning"],
        "approval.by-a-key",
        "{done:?}"
    );
    let kept: Vec<Value> = sqlx::query_scalar(
        "select coalesce(e.result -> 'nobody_else', 'null') from kernel.event e where e.command = 'journal.post' order by e.seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(kept, [json!(true)], "the history says why");
    let by_mei = approve(&g, "mei", &numbers[1], "d3").await;
    assert!(by_mei.is_ok() && by_mei.warnings().is_empty(), "{by_mei:?}");
}

/// What lands in no shop, a customer: who may approve nothing isn't asked, whoever they are.
#[tokio::test]
async fn who_may_approve_nothing_is_not_asked() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    ok(
        &g,
        "actor.add",
        json!({"code": "sam", "kind": "person"}),
        "sam",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "sam", "role": "staff", "units": ["ROOT"]}),
        "sam-staff",
    )
    .await;
    ok(&g, "rule.set", json!({"code": "customers", "applies_to": "command:party.add", "effect": "approval", "condition": "true"}), "customers").await;
    let adds =
        |code: &str| json!({"code": code, "kind": "person", "name": "Amy", "roles": ["customer"]});
    let waits = g
        .run_as(
            &agent("owner-agent", "owner"),
            "party.add",
            &request(adds("P-1")),
            Some("p1"),
            false,
        )
        .await;
    let facts = &waits
        .error_body()
        .unwrap_or_else(|| panic!("{waits:?}"))
        .facts;
    assert_eq!(facts["approvers"], json!(["owner"]), "not sam");
    let number = facts["request"].as_str().unwrap();
    assert!(!approve(&g, "sam", number, "d1").await.is_ok());
    let done = approve(&g, "owner", number, "d2").await;
    assert!(done.is_ok(), "{done:?}");
    let own = g
        .run_as(
            &person("owner"),
            "party.add",
            &request(adds("P-2")),
            Some("p2"),
            false,
        )
        .await;
    assert!(own.is_ok(), "{own:?}");
    assert!(warned(&own)[0].starts_with("customers: "), "{own:?}");
}

/// An agent never has more than it holds: its role taken back while it waits, nothing is recorded, though its person says yes.
#[tokio::test]
async fn an_agent_whose_role_has_gone_records_nothing() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    let (number, _) = held(&g, "owner", 60_000, "j1").await;
    // another agent of theirs decides as little as the first
    ok(
        &g,
        "actor.add",
        json!({"code": "second", "kind": "agent", "for": "owner"}),
        "second",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "second", "role": "back-office-agent", "units": ["ROOT"]}),
        "second-role",
    )
    .await;
    let by_agent = g
        .run_as(
            &agent("second", "owner"),
            "approval.approve",
            &request(json!({"request": number})),
            Some("d0"),
            false,
        )
        .await;
    assert!(!by_agent.is_ok(), "{by_agent:?}");
    let grant: String = sqlx::query_scalar(
        "select g.id::text from control.role_grant g join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id \
          where a.code = 'owner-agent'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    ok(&g, "role.revoke", json!({"grant": grant}), "gone").await;
    let late = approve(&g, "owner", &number, "d1").await;
    assert!(!late.is_ok(), "{late:?}");
    assert!(journals(&db).await.is_empty());
}

/// An agent that may only propose, and a rule that holds the same: a proposal alone is its person's; with the rule it is another's while
/// there is one who could.
#[tokio::test]
async fn a_proposal_that_a_rule_holds_too_is_another_s() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    for resource in ["group:journal", "command:journal.post"] {
        let only = json!({"role": "back-office-agent", "resource": resource, "scope": "unit", "propose": true});
        ok(&g, "permission.set", only, resource).await;
    }
    with_a_manager(&g, "mei").await;
    let (small, _) = held(&g, "owner", 100, "j1").await;
    let (big, _) = held(&g, "owner", 60_000, "j2").await;
    let done = approve(&g, "owner", &small, "d1").await;
    assert!(
        done.is_ok() && done.warnings().is_empty(),
        "their own agent's proposal: {done:?}"
    );
    assert_eq!(approve(&g, "owner", &big, "d2").await.exit_code(), 5);
    assert!(approve(&g, "mei", &big, "d3").await.is_ok());
}

/// The list says that nobody else could, and what the rules come to for somebody alone.
#[tokio::test]
async fn the_list_and_the_description_say_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    held(&g, "owner", 60_000, "j1").await;
    let read = async |who: &Principal, name: &str| -> Value {
        let reply = g.read_as(who, name, json!({}).as_object().unwrap()).await;
        reply
            .result_value()
            .unwrap_or_else(|| panic!("{name}: {reply:?}"))
            .clone()
    };
    let (owner, bot) = (person("owner"), agent("owner-agent", "owner"));
    let line = read(&owner, "approval.list").await["requests"][0].clone();
    assert_eq!(
        (&line["yours"], &line["nobody_else"]),
        (&json!(true), &json!(true)),
        "{line}"
    );
    assert_eq!(read(&owner, "business.describe").await["waiting"], 1);
    for who in [&owner, &bot] {
        let said = read(who, "business.describe").await;
        let note = said["held_by_note"]
            .as_str()
            .unwrap_or_else(|| panic!("{said}"));
        assert!(note.starts_with("Nobody"), "{note}");
    }
    with_a_manager(&g, "mei").await;
    let line = read(&owner, "approval.list").await["requests"][0].clone();
    assert!(
        line["yours"] == false && line["nobody_else"].is_null(),
        "{line}"
    );
    assert!(read(&owner, "business.describe").await["held_by_note"].is_null());
}

/// What is like a request, in the sentences somebody reads with it.
async fn like(g: &Gate, who: &Principal, number: &str) -> Vec<String> {
    let asked = json!({"request": number});
    let reply = g
        .read_as(who, "approval.get", asked.as_object().unwrap())
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    let found = reply.result_value().unwrap()["like"].clone();
    let each = found.as_array().into_iter().flatten();
    each.map(|one| one["words"].as_str().unwrap().to_string())
        .collect()
}

/// In a business of one the owner's no is the only no there is. The agent asks again under another key: both are told of it. What the agent
/// took back itself is told to nobody.
#[tokio::test]
async fn an_owner_s_own_no_is_told() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    let (owner, bot) = (person("owner"), agent("owner-agent", "owner"));
    let (first, _) = held(&g, "owner", 60_000, "j1").await;
    ok(&g, "approval.reject", json!({"request": first}), "no").await;
    let (second, _) = held(&g, "owner", 60_000, "j2").await;
    for who in [&owner, &bot] {
        let told = like(&g, who, &second).await;
        assert!(
            told.len() == 1
                && told[0].starts_with(&format!("Like {first}, rejected by owner today at ")),
            "{}: {told:?}",
            who.actor
        );
    }
    let back = request(json!({"request": second}));
    let back = g
        .run_as(&bot, "approval.reject", &back, Some("back"), false)
        .await;
    assert!(back.is_ok(), "{back:?}");
    let (third, _) = held(&g, "owner", 60_000, "j3").await;
    let told = like(&g, &owner, &third).await;
    assert!(told.len() == 1 && told[0].contains(&first), "{told:?}");
}

/// What is like it is a courtesy: where it can't be asked, the request is kept all the same, and its asker reads the number.
#[tokio::test]
async fn a_look_that_fails_keeps_the_request() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alone(&g).await;
    held(&g, "owner", 60_000, "j1").await;
    // only the look reads the papers here
    sqlx::query("revoke select on kernel.document from ledger_app")
        .execute(&db.owner)
        .await
        .unwrap();
    let bot = agent("owner-agent", "owner");
    let asked = request(cash(60_000));
    let reply = g
        .run_as(&bot, "journal.post", &asked, Some("j2"), false)
        .await;
    assert_eq!(reply.exit_code(), 3, "{reply:?}");
    let facts = &reply.error_body().unwrap().facts;
    assert_eq!(facts["request"], json!("APR-000002"), "{facts:?}");
    assert!(facts.get("like").is_none(), "{facts:?}");
    let waits: i64 =
        sqlx::query_scalar("select count(*) from control.pending_command where status = 'pending'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(waits, 2);
}
