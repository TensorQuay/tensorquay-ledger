//! Tests of erasing a person and merging parties (milestone M2, task 8: cases KER-018, KER-027), through the gate.
//! Written before the code.
//!
//! As these tests use them:
//!   party.redact {code}  with a reason: the name, phone and email are blanked in every version of the party; the event
//!                        names who asked and why; the chain still verifies (no event ever held them, EVT-005)
//!   party.merge {survivor, duplicate}: the duplicate's balances move to the survivor by entries (nothing written before
//!                        is changed); the duplicate's code leads to the survivor from then on

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::Gate;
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

fn because(inputs: Value, reason: &str) -> CommandRequest {
    let mut request = request(inputs);
    request.reason = Some(reason.into());
    request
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

async fn ok(g: &Gate, command: &str, request: CommandRequest, key: &str) -> Value {
    let reply = g.run(command, &request, Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn alice(g: &Gate) {
    ok(
        g,
        "party.add",
        request(json!({"code": "P-ALICE", "kind": "person", "name": "Alice Tan", "roles": ["customer"],
                       "phone": "+65 9000 0001", "email": "alice@example.com", "effective_at": "2026-12-01T09:00:00+08:00"})),
        "p1",
    )
    .await;
    ok(
        g,
        "party.update",
        request(json!({"code": "P-ALICE", "phone": "+65 9000 0002", "effective_at": "2026-12-02T09:00:00+08:00"})),
        "p2",
    )
    .await;
}

async fn record(g: &Gate, code: &str, as_of: Option<&str>) -> Value {
    let mut inputs = Map::new();
    inputs.insert("type".into(), json!("party"));
    inputs.insert("code".into(), json!(code));
    if let Some(at) = as_of {
        inputs.insert("as_of".into(), json!(at));
    }
    let reply = g.read("record.get", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

#[tokio::test]
async fn ker_018_erasing_a_person_blanks_every_version_and_the_chain_still_verifies() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alice(&g).await;
    ok(
        &g,
        "party.redact",
        because(
            json!({"code": "P-ALICE"}),
            "the customer asked to be forgotten",
        ),
        "erase",
    )
    .await;

    for as_of in [None, Some("2026-12-01T18:00:00+08:00")] {
        let found = record(&g, "P-ALICE", as_of).await;
        assert_eq!(found["record"]["redacted"], true, "{found}");
        assert_eq!(found["record"]["name"], "[redacted]");
        assert!(
            found["record"]["phone"].is_null() && found["record"]["email"].is_null(),
            "{found}"
        );
    }
    let left: i64 = sqlx::query(
        "select count(*) from kernel.party_version where name like '%Alice%' or phone is not null or email is not null",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(left, 0, "nothing personal is left in any version");

    let event = sqlx::query(
        "select a.code, e.reason from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
          where e.command = 'party.redact'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(event.get::<String, _>(0), "owner", "who asked");
    assert_eq!(
        event.get::<Option<String>, _>(1).as_deref(),
        Some("the customer asked to be forgotten"),
        "and why"
    );
    let verified = g.read("audit.verify", &Map::new()).await;
    assert_eq!(
        verified.result_value().unwrap()["ok"],
        true,
        "the chain still verifies: {verified:?}"
    );
}

#[tokio::test]
async fn erasing_a_person_needs_a_reason() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alice(&g).await;
    let without = g
        .run(
            "party.redact",
            &request(json!({"code": "P-ALICE"})),
            Some("erase"),
            false,
        )
        .await;
    let error = without.error_body().expect("refused");
    assert_eq!(error.code, ErrorCode::Invalid, "{without:?}");
    assert!(error.message.contains("reason"), "{}", error.message);
    assert_eq!(
        record(&g, "P-ALICE", None).await["record"]["name"],
        "Alice Tan",
        "nothing blanked"
    );
}

#[tokio::test]
async fn a_version_is_changed_only_by_the_kernel() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    alice(&g).await;
    for sql in [
        "update kernel.party_version set name = 'Someone Else'",
        "update kernel.party_version set phone = null",
        // the blanking redact_party does, done by hand: only the kernel may
        "update kernel.party_version set name = '[redacted]', phone = null, email = null",
        "delete from kernel.party_version",
    ] {
        let tried = sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .execute(&db.owner)
            .await;
        assert!(tried.is_err(), "the owner ran: {sql}");
    }
    assert_eq!(
        record(&g, "P-ALICE", None).await["record"]["phone"],
        "+65 9000 0002"
    );
}

/// Two customers who are one: each owes, and the duplicate's debt must end under the survivor.
async fn two_alices(g: &Gate) {
    for (code, kind) in [("RECEIVABLE", "money"), ("SALES", "money")] {
        ok(g, "account.add", request(json!({"code": code, "name": code, "kind": kind, "currency": "SGD", "allow_negative": true})), code).await;
    }
    for code in ["P-ALICE", "P-ALICE2"] {
        ok(
            g,
            "party.add",
            request(
                json!({"code": code, "kind": "person", "name": "Alice Tan", "roles": ["customer"]}),
            ),
            code,
        )
        .await;
    }
    for (code, minor, key) in [("P-ALICE", 12000, "s1"), ("P-ALICE2", 5000, "s2")] {
        ok(g, "journal.post", request(owed(code, minor)), key).await;
    }
}

fn owed(party: &str, minor: i64) -> Value {
    json!({"kind": "money", "lines": [
        {"account": "RECEIVABLE", "amount_minor": minor, "currency": "SGD", "party": party},
        {"account": "SALES", "amount_minor": -minor, "currency": "SGD"}
    ]})
}

async fn receivable(g: &Gate) -> Vec<Value> {
    let mut inputs = Map::new();
    inputs.insert("account".into(), json!("RECEIVABLE"));
    let reply = g.read("balance.list", &inputs).await;
    reply.result_value().unwrap()["balances"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["amount_minor"] != 0)
        .cloned()
        .collect()
}

#[tokio::test]
async fn ker_027_a_merge_keeps_history_and_both_codes_lead_to_the_survivor() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    two_alices(&g).await;
    let lines_before: i64 = sqlx::query_scalar(
        "select count(*) from kernel.entry_line l join kernel.party p on p.business_id = l.business_id and p.id = l.party_id \
          where p.code = 'P-ALICE2'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    ok(
        &g,
        "party.merge",
        request(json!({"survivor": "P-ALICE", "duplicate": "P-ALICE2"})),
        "merge",
    )
    .await;

    let owing = receivable(&g).await;
    assert_eq!(owing.len(), 1, "one debtor now: {owing:?}");
    assert_eq!(
        (
            owing[0]["party"].as_str(),
            owing[0]["amount_minor"].as_i64()
        ),
        (Some("P-ALICE"), Some(17000))
    );
    let duplicate = record(&g, "P-ALICE2", None).await;
    assert_eq!(duplicate["record"]["merged_into"], "P-ALICE", "{duplicate}");
    // a new line naming the duplicate is kept under the survivor
    ok(&g, "journal.post", request(owed("P-ALICE2", 1000)), "s3").await;
    let owing = receivable(&g).await;
    assert_eq!(
        (owing.len(), owing[0]["amount_minor"].as_i64()),
        (1, Some(18000)),
        "{owing:?}"
    );
    // nothing written before was changed
    let lines_after: i64 = sqlx::query_scalar(
        "select count(*) from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
           join kernel.event v on v.business_id = e.business_id and v.id = e.event_id \
           join kernel.party p on p.business_id = l.business_id and p.id = l.party_id \
          where p.code = 'P-ALICE2' and v.idempotency_key = 's2'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        lines_after, lines_before,
        "the old line still names the duplicate"
    );
    let merges: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where command = 'party.merge'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(merges, 1, "an event records the merge");
    assert_eq!(
        g.read("audit.verify", &Map::new())
            .await
            .result_value()
            .unwrap()["ok"],
        true
    );
}

#[tokio::test]
async fn a_party_is_merged_once_and_never_into_itself() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    two_alices(&g).await;
    let itself = g
        .run(
            "party.merge",
            &request(json!({"survivor": "P-ALICE", "duplicate": "P-ALICE"})),
            Some("m0"),
            false,
        )
        .await;
    assert_eq!(
        itself.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{itself:?}"
    );
    ok(
        &g,
        "party.merge",
        request(json!({"survivor": "P-ALICE", "duplicate": "P-ALICE2"})),
        "m1",
    )
    .await;
    let again = g
        .run(
            "party.merge",
            &request(json!({"survivor": "P-ALICE", "duplicate": "P-ALICE2"})),
            Some("m2"),
            false,
        )
        .await;
    let error = again.error_body().expect("refused");
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "party.merged-once",
        "{again:?}"
    );
    let into_merged = g
        .run(
            "party.merge",
            &request(json!({"survivor": "P-ALICE2", "duplicate": "P-ALICE"})),
            Some("m3"),
            false,
        )
        .await;
    assert_eq!(
        into_merged.error_body().unwrap().code,
        ErrorCode::Invalid,
        "a merged party survives nothing: {into_merged:?}"
    );
}

#[tokio::test]
async fn a_party_with_a_hold_is_not_merged_until_it_is_resolved() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    two_alices(&g).await;
    let mut hold = owed("P-ALICE2", -1000);
    hold["pending"] = json!(true);
    ok(&g, "journal.post", request(hold), "refund-hold").await;
    let merge = g
        .run(
            "party.merge",
            &request(json!({"survivor": "P-ALICE", "duplicate": "P-ALICE2"})),
            Some("m1"),
            false,
        )
        .await;
    let error = merge.error_body().expect("refused");
    assert_eq!(error.code, ErrorCode::Invalid, "{merge:?}");
    assert!(error.message.contains("holds"), "{}", error.message);
    ok(
        &g,
        "hold.void",
        request(json!({"hold": "refund-hold"})),
        "void",
    )
    .await;
    ok(
        &g,
        "party.merge",
        request(json!({"survivor": "P-ALICE", "duplicate": "P-ALICE2"})),
        "m2",
    )
    .await;
}

/// A person merged from duplicates is one person: erasing the survivor erases the duplicates merged into it, directly
/// or through a chain, so no version of any of them keeps a name, phone or email (found 20 December 2026, when the
/// customers module asked what a redaction of a survivor does to a duplicate's own records).
#[tokio::test]
async fn erasing_a_survivor_erases_every_party_merged_into_it() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    for (code, name, phone, email) in [
        ("P-ALICE", "Alice Tan", "+65 9000 0001", "alice@example.com"),
        (
            "P-ALICE2",
            "Alice Tan",
            "+65 9000 0003",
            "alice.tan@example.com",
        ),
        (
            "P-ALICE3",
            "Alice Tan",
            "+65 9000 0004",
            "a.tan@example.com",
        ),
        ("P-BOB", "Bob Lim", "+65 9000 0009", "bob@example.com"),
    ] {
        ok(
            &g,
            "party.add",
            request(
                json!({"code": code, "kind": "person", "name": name, "roles": ["customer"],
                           "phone": phone, "email": email}),
            ),
            code,
        )
        .await;
    }
    // P-ALICE into P-ALICE2, then P-ALICE2 into P-ALICE3: a chain whose last survivor is P-ALICE3
    ok(
        &g,
        "party.merge",
        request(json!({"survivor": "P-ALICE2", "duplicate": "P-ALICE"})),
        "m1",
    )
    .await;
    ok(
        &g,
        "party.merge",
        request(json!({"survivor": "P-ALICE3", "duplicate": "P-ALICE2"})),
        "m2",
    )
    .await;

    let erased = ok(
        &g,
        "party.redact",
        because(
            json!({"code": "P-ALICE3"}),
            "the customer asked to be forgotten",
        ),
        "erase",
    )
    .await;
    assert_eq!(erased["code"], "P-ALICE3", "{erased}");
    let mut merged: Vec<String> = erased["merged"]
        .as_array()
        .unwrap_or_else(|| panic!("the answer names the duplicates erased with it: {erased}"))
        .iter()
        .map(|code| code.as_str().unwrap().to_string())
        .collect();
    merged.sort();
    assert_eq!(merged, ["P-ALICE", "P-ALICE2"], "{erased}");

    let rows = sqlx::query(
        "select p.code, p.redacted_at is not null, count(*) filter (where v.name <> '[redacted]' or v.phone is not null or v.email is not null) \
           from kernel.party p join kernel.party_version v on v.business_id = p.business_id and v.party_id = p.id \
          group by p.code, p.redacted_at order by p.code",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    for row in rows {
        let (code, redacted, left): (String, bool, i64) = (row.get(0), row.get(1), row.get(2));
        if code == "P-BOB" {
            assert!(!redacted && left > 0, "another person is untouched");
        } else {
            assert!(redacted, "{code} is marked redacted");
            assert_eq!(left, 0, "{code} keeps nothing personal in any version");
        }
    }
    let verified = g.read("audit.verify", &Map::new()).await;
    assert_eq!(
        verified.result_value().unwrap()["ok"],
        true,
        "the chain still verifies: {verified:?}"
    );
}

/// A survivor merged in its turn takes its duplicates with it: every code leads to the last survivor, and a new line
/// naming the first duplicate lands there, never on a party that was merged (found with the test above).
#[tokio::test]
async fn a_code_merged_twice_leads_to_the_last_survivor() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    two_alices(&g).await;
    ok(
        &g,
        "party.add",
        request(json!({"code": "P-ALICE3", "kind": "person", "name": "Alice Tan", "roles": ["customer"]})),
        "P-ALICE3",
    )
    .await;
    ok(
        &g,
        "party.merge",
        request(json!({"survivor": "P-ALICE", "duplicate": "P-ALICE2"})),
        "m1",
    )
    .await;
    ok(
        &g,
        "party.merge",
        request(json!({"survivor": "P-ALICE3", "duplicate": "P-ALICE"})),
        "m2",
    )
    .await;

    for code in ["P-ALICE", "P-ALICE2"] {
        let found = record(&g, code, None).await;
        assert_eq!(
            found["record"]["merged_into"], "P-ALICE3",
            "{code}: {found}"
        );
    }
    ok(&g, "journal.post", request(owed("P-ALICE2", 1000)), "s3").await;
    let owing = receivable(&g).await;
    assert_eq!(owing.len(), 1, "one debtor: {owing:?}");
    assert_eq!(
        (
            owing[0]["party"].as_str(),
            owing[0]["amount_minor"].as_i64()
        ),
        (Some("P-ALICE3"), Some(18000)),
        "{owing:?}"
    );
}

/// Erasing a person by a duplicate's code erases the person too: the survivor it was merged into, and the others.
#[tokio::test]
async fn erasing_a_duplicate_erases_the_party_it_was_merged_into() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    two_alices(&g).await;
    ok(
        &g,
        "party.merge",
        request(json!({"survivor": "P-ALICE", "duplicate": "P-ALICE2"})),
        "m1",
    )
    .await;
    let erased = ok(
        &g,
        "party.redact",
        because(
            json!({"code": "P-ALICE2"}),
            "the customer asked to be forgotten",
        ),
        "erase",
    )
    .await;
    assert_eq!(
        (erased["code"].as_str(), erased["merged"].clone()),
        (Some("P-ALICE2"), json!(["P-ALICE"])),
        "{erased}"
    );
    let found = record(&g, "P-ALICE", None).await;
    assert_eq!(
        (
            found["record"]["redacted"].clone(),
            found["record"]["name"].clone()
        ),
        (json!(true), json!("[redacted]")),
        "{found}"
    );
}
