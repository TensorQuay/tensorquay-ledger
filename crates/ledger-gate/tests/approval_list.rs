//! `approval.list` (milestone M8): what waits, and for whom. Written before the code. A person learned of a request only from who
//! had asked for it, and after seven days it expired.
//!
//! As these tests use it:
//!   approval.list {status?, limit?, cursor?} -> {requests: [{request, status, command, summary, asked_by, asked_for,
//!     rules: [{code, words}], day?, expires_at, expires, yours, approval_url?}], next_cursor?}
//!   what is shown is what `approval.get` answers the same principal; `yours` is what `approval.approve` would say
//!   an agent's answer has `your_person` on each line (its person may decide it) and always a `note` that it may not see all
//!   a request this version can't run has `problem`, why, and is nobody's to approve; it can be rejected
//!   status.get, business.describe: `waiting`, how many are yours; `waiting_for_your_person` for an agent; not there when none is;
//!   `waiting_or_more` beside it when not all were looked at
//!   `like` on a line that waits, as in `approval.get`: what is like it, as far as the reader finds it

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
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

async fn run(g: &Gate, who: &Principal, command: &str, inputs: Value, key: &str) -> Reply {
    g.run_as(who, command, &request(inputs), Some(key), false)
        .await
}

fn cash_at(unit: &str, minor: i64) -> Value {
    json!({"kind": "money", "unit": unit, "lines": [
        {"account": "CASH", "amount_minor": minor, "currency": "SGD"},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

/// Everybody who may ask: the owner, a manager of everything and one of shop B, staff, two agents, and somebody with no role.
fn everybody() -> Vec<Principal> {
    vec![
        person("owner"),
        person("mgr"),
        person("mgr-b"),
        person("staff"),
        person("nobody"),
        agent("agent-a", "mgr"),
        agent("agent-b", "mgr-b"),
    ]
}

/// Two shops, those people, and what they asked for:
///   APR-000001 mgr's journal over the limit, at the root       APR-000002 mgr-b's, at shop B
///   APR-000003 agent-a's small journal of another day, for mgr  APR-000004 agent-b's journal over the limit, at shop B
///   APR-000005 mgr's new customer (lands in no unit)
async fn shop(db: &TestDb) -> Gate {
    let g = gate(db).await;
    for code in ["SHOP-A", "SHOP-B"] {
        ok(&g, "unit.add", json!({"code": code, "name": code}), code).await;
    }
    for code in ["CASH", "SALES"] {
        ok(&g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    for (code, role, unit) in [
        ("mgr", Some("manager"), "ROOT"),
        ("mgr-b", Some("manager"), "SHOP-B"),
        ("staff", Some("staff"), "SHOP-A"),
        ("nobody", None, ""),
    ] {
        ok(
            &g,
            "actor.add",
            json!({"code": code, "kind": "person"}),
            &format!("a-{code}"),
        )
        .await;
        if let Some(role) = role {
            ok(
                &g,
                "role.grant",
                json!({"actor": code, "role": role, "units": [unit]}),
                &format!("g-{code}"),
            )
            .await;
        }
    }
    for (code, of, unit) in [("agent-a", "mgr", "ROOT"), ("agent-b", "mgr-b", "SHOP-B")] {
        ok(
            &g,
            "actor.add",
            json!({"code": code, "kind": "agent", "for": of}),
            &format!("a-{code}"),
        )
        .await;
        ok(
            &g,
            "role.grant",
            json!({"actor": code, "role": "back-office-agent", "units": [unit]}),
            &format!("g-{code}"),
        )
        .await;
    }
    for (code, group) in [
        ("journal.limit", "group:journal"),
        ("agent.limit", "group:journal"),
    ] {
        let role = if code == "journal.limit" {
            "manager"
        } else {
            "back-office-agent"
        };
        ok(
            &g,
            "rule.set",
            json!({"code": code, "applies_to": group, "effect": "approval", "fact": "amount_minor",
                                  "currency": "SGD", "over": "50000", "roles": [role]}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "rule.set",
        json!({"code": "party.asks", "applies_to": "command:party.add", "effect": "approval",
                              "condition": "true", "roles": ["manager"]}),
        "party.asks",
    )
    .await;
    let mut other_day = cash_at("ROOT", 100);
    other_day["effective_at"] = json!("2026-12-02T10:00:00+08:00");
    for (n, (who, command, inputs)) in [
        (person("mgr"), "journal.post", cash_at("ROOT", 123_456)),
        (person("mgr-b"), "journal.post", cash_at("SHOP-B", 60_000)),
        (agent("agent-a", "mgr"), "journal.post", other_day),
        (agent("agent-b", "mgr-b"), "journal.post", cash_at("SHOP-B", 70_000)),
        (person("mgr"), "party.add", json!({"code": "P-ZOE", "kind": "person", "name": "Zoe Koh", "phone": "+65 8111 2233", "roles": ["customer"]})),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = run(&g, &who, command, inputs, &format!("held-{n}")).await;
        let error = reply.error_body().unwrap_or_else(|| panic!("{n} is not held: {reply:?}"));
        assert_eq!(error.facts["request"], json!(format!("APR-{:06}", n + 1)), "{error:?}");
    }
    g
}

async fn listed(g: &Gate, who: &Principal, inputs: Value) -> Value {
    let reply = g
        .read_as(who, "approval.list", inputs.as_object().unwrap())
        .await;
    assert!(reply.is_ok(), "{}: {reply:?}", who.actor);
    reply.result_value().unwrap().clone()
}

fn numbers(answer: &Value) -> Vec<String> {
    answer["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["request"].as_str().unwrap().to_string())
        .collect()
}

async fn yours(g: &Gate, who: &Principal) -> Vec<String> {
    listed(g, who, json!({})).await["requests"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| one["yours"] == true)
        .map(|one| one["request"].as_str().unwrap().to_string())
        .collect()
}

/// One rule for both reads: for every request and everybody, it is in the list if and only if `approval.get` answers.
#[tokio::test]
async fn the_list_holds_what_approval_get_answers() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let mut seen = 0;
    for who in everybody() {
        let shown = numbers(&listed(&g, &who, json!({})).await);
        for n in 1..=5 {
            let number = format!("APR-{n:06}");
            let got = g
                .read_as(
                    &who,
                    "approval.get",
                    json!({"request": number}).as_object().unwrap(),
                )
                .await
                .is_ok();
            assert_eq!(
                shown.contains(&number),
                got,
                "{} and {number}: {shown:?}",
                who.actor
            );
            seen += usize::from(got);
        }
    }
    assert!(
        seen > 12 && seen < 35,
        "somebody sees some, and nobody sees everything: {seen}"
    );
    assert!(
        listed(&g, &person("nobody"), json!({})).await["requests"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

/// `yours` is the gate's own answer to an approval, by a dry run of it.
#[tokio::test]
async fn yours_is_what_the_gate_would_say() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let mut any = 0;
    for who in everybody() {
        let mine = yours(&g, &who).await;
        for n in 1..=5 {
            let number = format!("APR-{n:06}");
            let may = g
                .run_as(
                    &who,
                    "approval.approve",
                    &request(json!({"request": number})),
                    Some("try"),
                    true,
                )
                .await
                .is_ok();
            assert_eq!(
                mine.contains(&number),
                may,
                "{} and {number}: {mine:?}",
                who.actor
            );
            any += usize::from(may);
        }
        if who.kind == "agent" {
            assert!(mine.is_empty(), "an agent decides nothing: {mine:?}");
        }
    }
    assert!(any >= 5, "{any}");
}

/// Roles change after a request was made, and the answer with them: somebody made a manager since may decide it, and one who lost
/// the role may not, whatever the request noted at that time.
#[tokio::test]
async fn a_role_given_or_taken_later_counts() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let late = person("staff");
    assert!(!yours(&g, &late).await.contains(&"APR-000001".to_string()));
    let granted = ok(
        &g,
        "role.grant",
        json!({"actor": "staff", "role": "owner", "units": ["ROOT"]}),
        "late",
    )
    .await;
    assert!(yours(&g, &late).await.contains(&"APR-000001".to_string()));
    ok(
        &g,
        "role.revoke",
        json!({"grant": granted["grant"]}),
        "taken",
    )
    .await;
    assert!(!yours(&g, &late).await.contains(&"APR-000001".to_string()));
}

/// No input's value is in the list, no reason and no customer's name: those are `approval.get`'s, with its classes.
#[tokio::test]
async fn the_list_gives_no_input_away() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let answer = listed(&g, &person("owner"), json!({})).await;
    assert_eq!(numbers(&answer).len(), 5, "{answer}");
    // without the times: 8111 stood in the millionths of a second once, and the test failed for nothing
    let mut text = answer.clone();
    for request in text["requests"].as_array_mut().unwrap() {
        request.as_object_mut().unwrap().remove("expires_at");
    }
    for word in [
        "123456", "1,234.56", "60000", "CASH", "SALES", "P-ZOE", "Zoe", "8111", "inputs",
    ] {
        assert!(!text.to_string().contains(word), "{word}: {answer}");
    }
    let of = |number: &str| {
        answer["requests"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["request"] == number)
            .unwrap()
            .clone()
    };
    // what it says: who, for whom, why it is held, the day when it is not today, when it expires
    let (day, plain) = (of("APR-000003"), of("APR-000001"));
    assert_eq!(
        (&day["asked_by"], &day["asked_for"], &day["day"]),
        (&json!("agent-a"), &json!("mgr"), &json!("2 December 2026")),
        "{day}"
    );
    assert!(plain.get("day").is_none(), "{plain}");
    assert_eq!(plain["rules"][0]["code"], "journal.limit", "{plain}");
    assert!(
        plain["rules"][0]["words"].as_str().unwrap().len() > 10,
        "{plain}"
    );
    assert!(plain["expires"].as_str().unwrap().contains(", "), "{plain}");
}

/// The first to expire is on top; a page is cut after the rule, and its cursor goes on where it ended; one past its time waits
/// for nobody.
#[tokio::test]
async fn the_first_to_expire_is_on_top_and_a_page_goes_on() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    for (number, hours) in [
        ("APR-000004", "1 hour"),
        ("APR-000002", "2 hours"),
        ("APR-000005", "-1 hour"),
    ] {
        sqlx::query("update control.pending_command set expires_at = clock_timestamp() + $2::interval where number = $1")
            .bind(number)
            .bind(hours)
            .execute(&db.owner)
            .await
            .unwrap();
    }
    let owner = person("owner");
    let whole = numbers(&listed(&g, &owner, json!({})).await);
    assert_eq!(
        whole,
        ["APR-000004", "APR-000002", "APR-000001", "APR-000003"]
    );
    // one who sees only some of them, too: a page that goes on is full, whatever was passed over on the way
    for who in [owner.clone(), person("mgr-b")] {
        let whole = numbers(&listed(&g, &who, json!({})).await);
        let (mut paged, mut cursor) = (Vec::new(), None);
        loop {
            let mut inputs = json!({"limit": 1});
            if let Some(cursor) = cursor.take() {
                inputs["cursor"] = cursor;
            }
            let page = listed(&g, &who, inputs).await;
            paged.extend(numbers(&page));
            assert!(paged.len() <= 4, "{paged:?}");
            match page.get("next_cursor") {
                Some(next) => {
                    assert_eq!(numbers(&page).len(), 1, "{}: {page}", who.actor);
                    cursor = Some(next.clone());
                }
                None => break,
            }
        }
        assert_eq!(paged, whole, "{}", who.actor);
    }
    // expired, though the job has not closed it; and it is nobody's to decide
    let expired = listed(&g, &owner, json!({"status": "expired"})).await;
    assert_eq!(numbers(&expired), ["APR-000005"]);
    assert_eq!(expired["requests"][0]["yours"], false);
    for wrong in [
        json!({"status": "waiting"}),
        json!({"limit": 0}),
        json!({"limit": 101}),
        json!({"cursor": "APR-000001"}),
        json!({"cursor": "tqc1.APR-999999"}), // of no request: an empty page would say that nothing waits
        json!({"cursor": "tqc1."}),
    ] {
        let reply = g
            .read_as(&owner, "approval.list", wrong.as_object().unwrap())
            .await;
        assert_eq!(
            reply.error_body().map(|e| e.code),
            Some(ErrorCode::Invalid),
            "{wrong}: {reply:?}"
        );
    }
}

/// What waits for a person is said to their agent, who asks for them: `your_person`, by the same rule, asked as the person. The
/// agent still decides nothing, and always says that it may not see everything.
#[tokio::test]
async fn an_agent_says_what_waits_for_its_person() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    for who in everybody() {
        let answer = listed(&g, &who, json!({})).await;
        let Some(person_code) = &who.on_behalf_of else {
            assert!(
                answer.get("note").is_none() && !answer.to_string().contains("your_person"),
                "{answer}"
            );
            continue;
        };
        assert!(
            answer["note"]
                .as_str()
                .unwrap()
                .contains("Only the requests this agent may see"),
            "{answer}"
        );
        let theirs = yours(&g, &person(person_code)).await;
        let mut said = 0;
        for one in answer["requests"].as_array().unwrap() {
            let number = one["request"].as_str().unwrap().to_string();
            assert_eq!(
                one["your_person"],
                json!(theirs.contains(&number)),
                "{} and {number}: {theirs:?}",
                who.actor
            );
            assert_eq!(one["yours"], false);
            said += usize::from(one["your_person"] == true);
        }
        let described = g.read_as(&who, "business.describe", &Map::new()).await;
        let described = described.result_value().unwrap();
        assert_eq!(
            described
                .get("waiting_for_your_person")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize,
            said,
            "{described}"
        );
        assert!(described.get("waiting").is_none(), "{described}");
    }
    // the agent's own journal of another day: its person decides it, and the agent can say so
    let answer = listed(&g, &agent("agent-a", "mgr"), json!({})).await;
    let own = answer["requests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["request"] == "APR-000003")
        .unwrap();
    assert_eq!(own["your_person"], true, "{answer}");
}

/// An agent whose rights don't reach a request that waits for its person says neither "nothing waits" nor that there is one.
#[tokio::test]
async fn an_agent_gives_away_no_request_it_may_not_see() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    // the owner's agent, with a role that reads no requests
    ok(
        &g,
        "actor.add",
        json!({"code": "agent-o", "kind": "agent", "for": "owner"}),
        "a-o",
    )
    .await;
    ok(
        &g,
        "role.add",
        json!({"code": "looker", "name": "Looker", "for_kind": "agent"}),
        "looker",
    )
    .await;
    ok(
        &g,
        "permission.set",
        json!({"role": "looker", "resource": "group:master-data-read", "scope": "all"}),
        "p-looker",
    )
    .await;
    ok(
        &g,
        "role.grant",
        json!({"actor": "agent-o", "role": "looker", "units": ["ROOT"]}),
        "g-o",
    )
    .await;
    assert!(
        !yours(&g, &person("owner")).await.is_empty(),
        "something waits for the owner"
    );
    let answer = listed(&g, &agent("agent-o", "owner"), json!({})).await;
    assert!(
        answer["requests"].as_array().unwrap().is_empty(),
        "{answer}"
    );
    assert!(
        answer["note"]
            .as_str()
            .unwrap()
            .contains("your person sees all of theirs"),
        "{answer}"
    );
    assert!(
        !answer.to_string().contains("APR-") && answer.get("next_cursor").is_none(),
        "{answer}"
    );
    for read in ["status.get", "business.describe"] {
        let reply = g
            .read_as(&agent("agent-o", "owner"), read, &Map::new())
            .await;
        if let Some(said) = reply.result_value() {
            assert!(
                !said.to_string().contains("waiting_for_your_person")
                    && !said.to_string().contains("APR-"),
                "{read}: {said}"
            );
        }
    }
}

/// Where people look anyway: how many wait for them. Nothing is said when none does; an agent has no `waiting` of its own.
#[tokio::test]
async fn status_and_describe_say_how_many_wait() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    for who in everybody() {
        let mine = yours(&g, &who).await.len();
        for read in ["status.get", "business.describe"] {
            let reply = g.read_as(&who, read, &Map::new()).await;
            let Some(answer) = reply.result_value() else {
                continue; // one with no role may not ask this
            };
            let said = answer.get("waiting").and_then(Value::as_u64).unwrap_or(0) as usize;
            assert_eq!(said, mine, "{read} of {}: {answer}", who.actor);
            assert_eq!(
                answer.get("waiting").is_some(),
                mine > 0,
                "{read} of {}",
                who.actor
            );
        }
    }
}

/// More requests than one answer looks at: whoever finds none of theirs among the first isn't told by silence that nothing waits.
#[tokio::test]
async fn what_was_not_looked_at_is_not_called_nothing() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let nobody = person("nobody");
    // mgr's request a thousand times more: none of them is the staff's to decide
    sqlx::query(
        "insert into control.pending_command \
         select (jsonb_populate_record(p, jsonb_build_object('id', uuidv7(), 'number', 'APR-' || (100000 + n)))).* \
           from control.pending_command p, generate_series(1, 1000) n where p.number = 'APR-000001'",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let staff = person("staff");
    let status = g.read_as(&staff, "status.get", &Map::new()).await;
    let answer = status.result_value().expect("staff may ask for the status");
    assert_eq!(answer["waiting"], 0, "{answer}");
    assert_eq!(answer["waiting_or_more"], true, "{answer}");
    // the list says it by a cursor, and the pages come to an end
    let first = listed(&g, &nobody, json!({})).await;
    assert_eq!(numbers(&first).len(), 0, "{first}");
    let rest = listed(&g, &nobody, json!({"cursor": first["next_cursor"]})).await;
    assert!(rest.get("next_cursor").is_none(), "{rest}");
    // the owner has them all to decide: ten or more
    let owner = g.read_as(&person("owner"), "status.get", &Map::new()).await;
    let answer = owner.result_value().unwrap();
    assert_eq!(answer["waiting"], 10, "{answer}");
    assert_eq!(answer["waiting_or_more"], true, "{answer}");
}

/// The status is asked every few seconds and looks at the first thirty; the description, asked once a session, at a thousand.
#[tokio::test]
async fn the_status_looks_at_the_first_and_the_description_at_all() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let mgr = person("mgr");
    let mine = yours(&g, &mgr).await.len();
    assert!(mine > 0, "something waits for the manager");
    // forty of their own before those: not theirs to decide
    sqlx::query(
        "insert into control.pending_command \
         select (jsonb_populate_record(p, jsonb_build_object('id', uuidv7(), 'number', 'APR-' || (100000 + n), \
                                                            'expires_at', clock_timestamp() + interval '1 hour'))).* \
           from control.pending_command p, generate_series(1, 40) n where p.number = 'APR-000001'",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    let status = g.read_as(&mgr, "status.get", &Map::new()).await;
    let answer = status.result_value().unwrap();
    assert_eq!(
        (&answer["waiting"], &answer["waiting_or_more"]),
        (&json!(0), &json!(true)),
        "{answer}"
    );
    let described = g.read_as(&mgr, "business.describe", &Map::new()).await;
    let answer = described.result_value().unwrap();
    assert_eq!(answer["waiting"], json!(mine), "{answer}");
    assert!(answer.get("waiting_or_more").is_none(), "{answer}");
}

/// A request as an earlier version may have left it: the database keeps what a request asks, so its guard is off for this.
async fn as_another_version_left_it(db: &TestDb, change: &str) {
    let sql = format!(
        "alter table control.pending_command disable trigger user; update control.pending_command {change}; \
         alter table control.pending_command enable trigger user"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&db.owner)
        .await
        .unwrap();
}

/// A request may outlive its command: held by another version, or by a module that is off since. It stands in the list and says
/// why nobody can approve it; the others, the status and the description are as before, and it can be rejected or taken back.
#[tokio::test]
async fn a_request_of_an_unknown_command_hides_nothing_and_can_be_ended() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let mut before = Vec::new();
    for who in everybody() {
        before.push((
            numbers(&listed(&g, &who, json!({})).await),
            yours(&g, &who).await,
        ));
    }
    as_another_version_left_it(
        &db,
        "set command = 'price.change' where number in ('APR-000002', 'APR-000004')",
    )
    .await;
    let unknown = ["APR-000002", "APR-000004"];
    for (who, (shown, mut mine)) in everybody().into_iter().zip(before) {
        let answer = listed(&g, &who, json!({})).await;
        assert_eq!(numbers(&answer), shown, "{}", who.actor);
        for one in answer["requests"].as_array().unwrap() {
            let problem = one["problem"].as_str().unwrap_or_default();
            if unknown.contains(&one["request"].as_str().unwrap()) {
                assert_eq!(one["yours"], false, "{one}");
                assert!(
                    problem.contains("doesn't know the command price.change"),
                    "{one}"
                );
            } else {
                assert!(one.get("problem").is_none(), "{one}");
            }
        }
        mine.retain(|number| !unknown.contains(&number.as_str()));
        assert_eq!(yours(&g, &who).await, mine, "{}", who.actor);
        for read in ["status.get", "business.describe"] {
            let reply = g.read_as(&who, read, &Map::new()).await;
            // one with no role may not ask this
            let code = reply.error_body().map(|error| error.code);
            assert!(
                code.is_none() || (who.actor == "nobody" && code == Some(ErrorCode::Forbidden)),
                "{read} of {}: {reply:?}",
                who.actor
            );
        }
    }
    // nobody approves it, and it waits still
    let approved = run(
        &g,
        &person("owner"),
        "approval.approve",
        json!({"request": "APR-000002"}),
        "no-1",
    )
    .await;
    let error = approved.error_body().expect("not approved");
    assert!(
        error
            .message
            .contains("the command price.change is not known"),
        "{error:?}"
    );
    // an agent whose role may reject finds it with that command, and is still no person
    ok(
        &g,
        "permission.set",
        json!({"role": "back-office-agent", "resource": "group:approval", "scope": "all"}),
        "agents-reject",
    )
    .await;
    let by_agent = run(
        &g,
        &agent("agent-a", "mgr"),
        "approval.reject",
        json!({"request": "APR-000002"}),
        "no-4",
    )
    .await;
    let error = by_agent.error_body().expect("an agent decides nothing");
    assert!(error.message.contains("a person decides"), "{error:?}");
    // rejected by a person who finds it, and by nobody else
    for (who, key) in [(person("nobody"), "no-2"), (person("staff"), "no-3")] {
        let reply = run(
            &g,
            &who,
            "approval.reject",
            json!({"request": "APR-000002"}),
            key,
        )
        .await;
        let said = reply.error_body().map(|error| error.code);
        assert!(
            matches!(said, Some(ErrorCode::Invalid | ErrorCode::Forbidden)),
            "{}: {reply:?}",
            who.actor
        );
    }
    assert!(
        numbers(&listed(&g, &person("owner"), json!({})).await).contains(&"APR-000002".to_string())
    );
    let rejected = run(
        &g,
        &person("owner"),
        "approval.reject",
        json!({"request": "APR-000002"}),
        "yes-1",
    )
    .await;
    assert_eq!(
        rejected.result_value().map(|done| &done["status"]),
        Some(&json!("rejected")),
        "{rejected:?}"
    );
    // taken back by the person it was asked for
    let back = run(
        &g,
        &person("mgr-b"),
        "approval.reject",
        json!({"request": "APR-000004"}),
        "yes-2",
    )
    .await;
    assert_eq!(
        back.result_value().map(|done| &done["withdrawn_by"]),
        Some(&json!("mgr-b")),
        "{back:?}"
    );
}

/// Somebody who may approve and post journals everywhere, within a limit of their own.
async fn one_with_a_limit(g: &Gate, limits: Value) -> Principal {
    for (command, inputs) in [
        (
            "role.add",
            json!({"code": "counter", "name": "Counter", "for_kind": "person"}),
        ),
        (
            "permission.set",
            json!({"role": "counter", "resource": "group:journal", "scope": "all", "limits": limits}),
        ),
        (
            "permission.set",
            json!({"role": "counter", "resource": "group:approval", "scope": "all"}),
        ),
        (
            "permission.set",
            json!({"role": "counter", "resource": "read:status.get", "scope": "all"}),
        ),
        ("actor.add", json!({"code": "cora", "kind": "person"})),
        (
            "role.grant",
            json!({"actor": "cora", "role": "counter", "units": ["ROOT"]}),
        ),
    ] {
        let key = format!("{command}-{}", inputs["resource"]);
        ok(g, command, inputs, &key).await;
    }
    person("cora")
}

/// Inputs an earlier version took and this one can't count: a no for who has a limit on them, not a fault of the database.
#[tokio::test]
async fn inputs_that_cannot_be_counted_are_a_no() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let cora = one_with_a_limit(&g, json!({"quantity": "3"})).await;
    let first = "APR-000001".to_string();
    assert!(yours(&g, &cora).await.contains(&first), "within the limit");
    as_another_version_left_it(
        &db,
        "set inputs = jsonb_set(inputs, '{lines,0,quantity}', '\"a dozen\"') where number = 'APR-000001'",
    )
    .await;
    let answer = listed(&g, &cora, json!({})).await;
    assert!(numbers(&answer).contains(&first), "{answer}");
    assert!(!yours(&g, &cora).await.contains(&first));
    // the approval says who may not, not that the record could not be read
    let tried = run(
        &g,
        &cora,
        "approval.approve",
        json!({"request": first}),
        "try",
    )
    .await;
    assert_eq!(
        tried.error_body().map(|error| error.code),
        Some(ErrorCode::Forbidden),
        "{tried:?}"
    );
    assert!(
        yours(&g, &person("owner")).await.contains(&first),
        "without a limit nothing is counted"
    );
}

/// A measurement, run by hand (`--ignored --nocapture`): what the status costs with nothing waiting, and with requests that wait for
/// somebody else, for one who may not decide them for their limits: the dearest answer.
#[tokio::test]
#[ignore = "a measurement"]
async fn what_the_status_costs() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    // cora finds every one, and each is over their limit: a transaction for each. The others don't get that far
    let cora = one_with_a_limit(&g, json!({"amount_minor": "50", "currency": "SGD"})).await;
    let mut there = 0;
    for more in [0, 10, 100, 1000] {
        sqlx::query(
            "insert into control.pending_command \
             select (jsonb_populate_record(p, jsonb_build_object('id', uuidv7(), 'number', 'APR-' || (100000 + n)))).* \
               from control.pending_command p, generate_series($1 + 1, $2) n where p.number = 'APR-000003'",
        )
        .bind(there)
        .bind(more)
        .execute(&db.owner)
        .await
        .unwrap();
        there = more;
        for (whom, asks) in [
            ("one with a limit", cora.clone()),
            ("mgr-b", person("mgr-b")),
            ("staff", person("staff")),
            ("owner", person("owner")),
        ] {
            let mut took = Vec::new();
            for _ in 0..50 {
                let begun = std::time::Instant::now();
                assert!(g.read_as(&asks, "status.get", &Map::new()).await.is_ok());
                took.push(begun.elapsed());
            }
            took.sort();
            println!(
                "{more:>5} more waiting, {whom}: median {:?}, 95th {:?}",
                took[25], took[47]
            );
        }
    }
}

/// The sentences and the numbers of what is like a request, as `approval.get` tells somebody.
async fn like(g: &Gate, who: &Principal, number: &str) -> Vec<Value> {
    let asked = json!({"request": number});
    let reply = g
        .read_as(who, "approval.get", asked.as_object().unwrap())
        .await;
    assert!(reply.is_ok(), "{} {number}: {reply:?}", who.actor);
    let found = reply.result_value().unwrap()["like"].clone();
    found.as_array().cloned().unwrap_or_default()
}

/// Asked twice, and each reader is named only what they find themselves: every request with `approval.get`. The list says the same.
#[tokio::test]
async fn another_s_request_is_named_to_who_finds_it() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    // what agent-b asked for already, asked by its person too; and mgr's own, a second time
    for (who, inputs, key) in [
        (person("mgr-b"), cash_at("SHOP-B", 70_000), "twice-1"),
        (person("mgr"), cash_at("ROOT", 123_456), "twice-2"),
    ] {
        let reply = run(&g, &who, "journal.post", inputs, key).await;
        assert_eq!(reply.exit_code(), 3, "{reply:?}");
    }
    let (mut named, mut kept_back) = (0, 0);
    for who in everybody() {
        let answer = listed(&g, &who, json!({})).await;
        let finds = numbers(&answer);
        for line in answer["requests"].as_array().unwrap() {
            let number = line["request"].as_str().unwrap();
            let found = like(&g, &who, number).await;
            let on_the_line = line["like"].as_array().cloned().unwrap_or_default();
            assert_eq!(on_the_line, found, "{} {number}", who.actor);
            for one in &found {
                let other = one["request"].as_str().unwrap().to_string();
                assert!(finds.contains(&other), "{} is told of {other}", who.actor);
                named += 1;
            }
            // four of the seven have their like one
            let has_one =
                ["APR-000001", "APR-000004", "APR-000006", "APR-000007"].contains(&number);
            assert!(has_one || found.is_empty(), "{number}: {found:?}");
            kept_back += usize::from(has_one && found.is_empty());
        }
    }
    assert!(named >= 4, "{named}");
    // agent-b finds its own request alone, and not that its person asked the same
    assert!(kept_back >= 1);
    assert_eq!(
        like(&g, &agent("agent-b", "mgr-b"), "APR-000004").await,
        Vec::<Value>::new()
    );
    assert_eq!(like(&g, &person("mgr-b"), "APR-000004").await.len(), 1);
}

/// A paper is named to who may read it. To anybody else the answer is as if there were none.
#[tokio::test]
async fn a_paper_is_named_to_who_may_read_it() {
    let db = TestDb::fresh().await;
    let g = shop(&db).await;
    let theirs = person("mgr-b");
    let before = like(&g, &theirs, "APR-000002").await;
    assert!(before.is_empty(), "{before:?}");
    let paper = ok(&g, "journal.post", cash_at("SHOP-B", 60_000), "booked").await;
    // at the other shop, the same sum is another entry
    ok(&g, "journal.post", cash_at("SHOP-A", 60_000), "elsewhere").await;
    let told = like(&g, &theirs, "APR-000002").await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["document"], &told[0]["status"], &told[0]["by"]),
        (&paper["document"], &json!("recorded"), &json!("owner")),
        "{told:?}"
    );
    // cora decides and sees the shops, and may not read papers: neither a paper by itself nor one beside its request is named
    let cora = one_with_a_limit(&g, json!({"amount_minor": "10000000", "currency": "SGD"})).await;
    let mut twins = Vec::new();
    for key in ["twin-1", "twin-2"] {
        let reply = run(&g, &theirs, "journal.post", cash_at("SHOP-B", 90_000), key).await;
        let held = reply.error_body().unwrap().facts["request"].clone();
        twins.push(held.as_str().unwrap().to_string());
    }
    let yes = json!({"request": twins[0]});
    let approved = ok(&g, "approval.approve", yes, "twin-yes").await;
    let read = json!({"number": paper["document"]});
    let reply = g
        .read_as(&cora, "document.get", read.as_object().unwrap())
        .await;
    assert_eq!(
        reply.error_body().unwrap().code,
        ErrorCode::Forbidden,
        "{reply:?}"
    );
    assert_eq!(like(&g, &cora, "APR-000002").await, Vec::<Value>::new());
    let told = like(&g, &cora, &twins[1]).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (&told[0]["request"], &told[0]["document"]),
        (&json!(twins[0]), &Value::Null),
        "{told:?}"
    );
    let reads = json!({"role": "counter", "resource": "read:document.get", "scope": "all"});
    ok(&g, "permission.set", reads, "reads").await;
    let told = like(&g, &cora, "APR-000002").await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0]["document"], paper["document"], "{told:?}");
    let told = like(&g, &cora, &twins[1]).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0]["document"].is_string(), "{told:?} {approved}");
    // the role goes: their own request they find still, the paper no more
    let grant: String = sqlx::query_scalar(
        "select g.id::text from control.role_grant g join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id \
          where a.code = 'mgr-b'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    ok(&g, "role.revoke", json!({"grant": grant}), "gone").await;
    assert_eq!(like(&g, &theirs, "APR-000002").await, Vec::<Value>::new());
    assert_eq!(like(&g, &person("owner"), "APR-000002").await.len(), 1);
}
