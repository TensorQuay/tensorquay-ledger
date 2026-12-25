//! The guided set-up's three reads at the gate (milestone M7, task 7b, part 2: SET-022). Written before the code, from
//! `docs/design/m7-shared-services.md`, "`tql setup` reaches the set-up by three reads".
//!
//! As these tests use them: `setup.questions` gives the questions in order, each with its code, words, shape, default
//! (the first day's: tomorrow by the business's clock) and how one line answers it, and the currencies known;
//! `setup.answer` (`answers`, `question`, `line`; without a line, the default; without answers, none yet) gives the
//! answers file with this answer in it and the answer as read, or refuses, naming the question and why; `setup.plan` (`answers`) gives the business's name, the digest, the profile,
//! each opening (`journal.post`'s inputs and its key) and the next steps, or refuses, naming each question at fault.
//! All three are the group `configuration`'s.

use ledger_api::Reply;
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;

// `cashier` on purpose: the word of before 25 December 2026 is read as `staff`
const ANSWERS: &str = r#"
[setup]
format = 1
currency = "SGD"
first_day = "2026-12-14"
money = ["CASH"]
roles = ["manager", "cashier"]

[[locations]]
code = "BUGIS"
name = "Bugis shop"

[opening_cash]
CASH = "200.00"
"#;

fn request(inputs: Value) -> ledger_api::CommandRequest {
    ledger_api::CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn read_as(g: &Gate, who: &str, name: &str, inputs: Value) -> Reply {
    let principal = if who == "owner" {
        Principal::built_in("owner")
    } else {
        Principal {
            actor: who.into(),
            kind: "person".into(),
            on_behalf_of: None,
        }
    };
    let inputs: Map<String, Value> = inputs.as_object().cloned().unwrap_or_default();
    g.read_as(&principal, name, &inputs).await
}

async fn read(g: &Gate, name: &str, inputs: Value) -> Value {
    let reply = read_as(g, "owner", name, inputs).await;
    assert!(reply.is_ok(), "{name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

fn said(reply: &Reply) -> String {
    reply
        .error_body()
        .map(|error| error.message.clone())
        .unwrap_or_default()
}

#[tokio::test]
async fn set_022_the_set_up_s_three_reads() {
    let db = TestDb::fresh().await;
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
    let g = Gate::open(db.app.clone()).await.unwrap();
    let tomorrow = || async {
        sqlx::query_scalar::<_, String>(
            "select (((pg_catalog.now() at time zone 'Asia/Singapore')::date) + 1)::text",
        )
        .fetch_one(&db.owner)
        .await
        .unwrap()
    };

    // the questions, in order, each with how one line answers it; the first day's default is tomorrow, by the
    // business's clock
    let before = tomorrow().await;
    let asked = read(&g, "setup.questions", json!({})).await;
    let after = tomorrow().await;
    let questions = asked["questions"].as_array().cloned().unwrap_or_default();
    let codes: Vec<&str> = questions
        .iter()
        .filter_map(|question| question["code"].as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "currency",
            "first_day",
            "locations",
            "money",
            "roles",
            "opening_cash"
        ]
    );
    let of = |code: &str| {
        questions
            .iter()
            .find(|question| question["code"] == code)
            .cloned()
            .unwrap_or(Value::Null)
    };
    let day = of("first_day")["default"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(day == before || day == after, "{day}: tomorrow, {before}");
    assert_eq!(of("currency")["default"], "SGD");
    assert_eq!(of("locations")["default"], Value::Null, "no default");
    assert_eq!(of("locations")["shape"], "places");
    assert!(
        of("locations")["form"]
            .as_str()
            .unwrap_or_default()
            .contains("BUGIS Bugis shop; "),
        "{asked}"
    );
    assert!(
        of("money")["asked"]
            .as_str()
            .unwrap_or_default()
            .contains("money")
    );
    let currencies = asked["currencies"].as_array().cloned().unwrap_or_default();
    assert!(currencies.contains(&json!("SGD")) && currencies.contains(&json!("VND")));

    // an answer: the file with it; no line takes the default; no answers yet, none given
    let answered = read(&g, "setup.answer", json!({"question": "first_day"})).await;
    assert_eq!(answered["question"], "first_day");
    let first = answered["answer"].as_str().unwrap_or_default().to_string();
    assert!(first == before || first == after, "{answered}");
    assert!(
        answered["answers"]
            .as_str()
            .unwrap_or_default()
            .contains(&format!("first_day = \"{first}\"")),
        "{answered}"
    );
    let currency = read(
        &g,
        "setup.answer",
        json!({"question": "currency", "line": "MYR"}),
    )
    .await;
    assert_eq!(currency["answer"], "MYR");
    // a bad line: refused, naming the question and why
    let bad = read_as(
        &g,
        "owner",
        "setup.answer",
        json!({"question": "currency", "line": "SG"}),
    )
    .await;
    assert_eq!(bad.exit_code(), 4, "{bad:?}");
    assert!(said(&bad).contains("currency"), "{bad:?}");
    assert!(said(&bad).contains("SG is not a currency"), "{bad:?}");

    // the plan of whole answers
    let plan = read(&g, "setup.plan", json!({"answers": ANSWERS})).await;
    assert_eq!(plan["business"], "Bugis Shoes");
    assert_eq!(plan["digest"].as_str().map(str::len), Some(128));
    assert!(
        plan["profile"]
            .as_str()
            .unwrap_or_default()
            .contains("name = \"Bugis Shoes\""),
        "{plan}"
    );
    let opening = &plan["openings"][0];
    assert_eq!(opening["command"], "journal.post");
    assert!(
        opening["key"]
            .as_str()
            .unwrap_or_default()
            .starts_with("setup:"),
        "{opening}"
    );
    assert_eq!(
        opening["inputs"]["effective_at"], "2026-12-13T00:00:00+08:00",
        "the start of the day before, at the business's offset"
    );
    assert!(
        plan["next"].as_array().map(Vec::len).unwrap_or(0) >= 3,
        "{plan}"
    );
    // answers at fault: refused, naming each question
    let at_fault = ANSWERS
        .replace("\"SGD\"", "\"SG\"")
        .replace("2026-12-14", "2026-11-31");
    let refused = read_as(&g, "owner", "setup.plan", json!({"answers": at_fault})).await;
    assert_eq!(refused.exit_code(), 4, "{refused:?}");
    for question in ["currency", "first_day"] {
        assert!(said(&refused).contains(question), "{refused:?}");
    }

    // without the group configuration: refused at each read
    for (command, inputs, key) in [
        (
            "actor.add",
            json!({"code": "staff", "kind": "person"}),
            "a-staff",
        ),
        (
            "role.grant",
            json!({"actor": "staff", "role": "staff", "units": ["ROOT"]}),
            "g-staff",
        ),
    ] {
        let reply = g.run(command, &request(inputs), Some(key), false).await;
        assert!(reply.is_ok(), "{command}: {reply:?}");
    }
    for (name, inputs) in [
        ("setup.questions", json!({})),
        (
            "setup.answer",
            json!({"question": "currency", "line": "SGD"}),
        ),
        ("setup.plan", json!({"answers": ANSWERS})),
    ] {
        let reply = read_as(&g, "staff", name, inputs).await;
        assert_eq!(reply.exit_code(), 5, "{name}: {reply:?}");
    }
    db.drop().await;
}
