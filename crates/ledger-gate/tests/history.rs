//! Tests of history (milestone M2, task 6: cases KER-016, EVT-010, EVT-011, EVT-013, EVT-014, EVT-017, EVT-018),
//! through the gate and in SQL. Written before the code.
//!
//! As these tests use them:
//!   no role, not even the owner of the tables, may update, delete or truncate event, entry, entry_line, document_line
//!   audit.verify             (a read) recomputes the hash chain: {ok, events, latest_hash} or {ok: false, at, problem}
//!   event.reverse {event}    reverses the journal recorded under that key: a new posted entry with every line negated,
//!                            a new event that points to the first, the document moved to `reversed`; once

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::Gate;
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

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> ledger_api::Reply {
    g.run(command, &request(inputs), Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The shop: four shoes received (key `receive`), and a day of a few more events.
async fn shop(g: &Gate) {
    for (code, kind) in [
        ("LOC-BUGIS", "quantity"),
        ("BND-CUSTOMERS", "boundary"),
        ("BND-SUPPLIERS", "boundary"),
    ] {
        ok(
            g,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "SHOE",
    )
    .await;
    ok(
        g,
        "journal.post",
        shoes("BND-SUPPLIERS", "LOC-BUGIS", 4),
        "receive",
    )
    .await;
}

fn shoes(from: &str, to: &str, n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": from, "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
        {"account": to, "sku": "SHOE-38-BLK", "quantity": n.to_string()}
    ]})
}

async fn verify(g: &Gate) -> Value {
    let reply = g.read("audit.verify", &Map::new()).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

async fn on_floor(g: &Gate) -> String {
    let mut inputs = Map::new();
    inputs.insert("account".into(), json!("LOC-BUGIS"));
    let reply = g.read("balance.list", &inputs).await;
    reply.result_value().unwrap()["balances"][0]["quantity"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn ker_016_no_role_may_change_or_remove_history() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    for table in ["event", "entry", "entry_line", "document_line"] {
        for sql in [
            format!("update kernel.{table} set business_id = business_id"),
            // refused as an attempt, whatever the table holds
            format!("update kernel.{table} set business_id = business_id where false"),
            format!("delete from kernel.{table}"),
            format!("truncate kernel.{table} cascade"),
        ] {
            for (who, pool) in [("the owner", &db.owner), ("the service role", &db.app)] {
                let tried = sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
                    .execute(pool)
                    .await;
                // by the rule, and by what the role may do at all: not because some other row happens to point there
                let refused = if who == "the owner" { "LG002" } else { "42501" };
                let code = tried.err().and_then(|error| {
                    let code = error.as_database_error()?.code()?;
                    Some(code.into_owned())
                });
                assert_eq!(code.as_deref(), Some(refused), "{who} ran: {sql}");
            }
        }
    }
    let events: i64 = sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(events, 5, "nothing was removed");
}

#[tokio::test]
async fn evt_018_the_chain_verifies_and_gives_the_latest_hash() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mut first = verify(&g).await;
    let mut second = verify(&g).await;
    // how long it took is the one thing that may differ
    for said in [&mut first, &mut second] {
        assert!(
            said.as_object_mut().unwrap().remove("took_ms").is_some(),
            "{said}"
        );
    }
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["events"], 5, "three accounts, the item, the receipt");
    assert_eq!(first, second, "verifying twice gives the same answer");
    let last: String = sqlx::query_scalar(
        "select encode(hash, 'hex') from kernel.event order by seq desc limit 1",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(first["latest_hash"], last);
}

/// What someone with every key could do anyway: sign in as the database's administrator, switch every trigger and
/// every check off for the session (`session_replication_role = replica`), and change history.
async fn tamper(db: &TestDb, sql: &'static str) {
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
    sqlx::query(sql).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    admin.close().await;
}

#[tokio::test]
async fn evt_010_a_changed_event_breaks_the_chain_at_that_event() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    assert_eq!(verify(&g).await["ok"], true);
    tamper(
        &db,
        "update kernel.event set inputs = '{\"code\": \"LOC-ELSEWHERE\"}' where seq = 3",
    )
    .await;
    let broken = verify(&g).await;
    assert_eq!(broken["ok"], false, "{broken}");
    assert_eq!(broken["at"], 3, "it says where: {broken}");
}

#[tokio::test]
async fn evt_017_a_removed_or_moved_event_is_found_and_named() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    tamper(&db, "delete from kernel.event where seq = 2").await;
    let removed = verify(&g).await;
    assert_eq!(removed["ok"], false, "{removed}");
    assert_eq!(removed["at"], 2, "{removed}");

    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    tamper(&db, "update kernel.event set seq = 1000 where seq = 3").await;
    tamper(&db, "update kernel.event set seq = 3 where seq = 4").await;
    tamper(&db, "update kernel.event set seq = 4 where seq = 1000").await;
    let swapped = verify(&g).await;
    assert_eq!(swapped["ok"], false, "{swapped}");
    assert_eq!(swapped["at"], 3, "{swapped}");
}

#[tokio::test]
async fn evt_011_a_reversal_restores_the_balances_and_both_events_remain() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-CUSTOMERS", 1),
        "sale",
    )
    .await;
    assert_eq!(on_floor(&g).await, "3.0000");
    let reversed = ok(&g, "event.reverse", json!({"event": "sale"}), "undo-sale").await;
    assert_eq!(
        on_floor(&g).await,
        "4.0000",
        "exactly as before it: {reversed}"
    );
    let pointer = sqlx::query(
        "select r.command, (select idempotency_key from kernel.event o where o.business_id = r.business_id and o.id = r.reverses_event_id) \
           from kernel.event r where r.idempotency_key = 'undo-sale'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(pointer.get::<String, _>(0), "event.reverse");
    assert_eq!(
        pointer.get::<Option<String>, _>(1).as_deref(),
        Some("sale"),
        "the second points to the first"
    );
    let kept: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where idempotency_key = 'sale'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(kept, 1, "the first remains");
    let status: String = sqlx::query_scalar(
        "select d.status from kernel.document d join kernel.entry e on e.business_id = d.business_id and e.document_id = d.id \
           join kernel.event v on v.business_id = e.business_id and v.id = e.event_id where v.idempotency_key = 'sale'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(status, "reversed");
    assert_eq!(verify(&g).await["ok"], true, "the chain still verifies");
}

/// What stands on the paper is enough to undo it (M8): nobody has the key of last month's command. And the answer says on which day
/// the undoing stands, and on which the first did.
#[tokio::test]
async fn a_paper_is_undone_by_its_number() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let mut sale = shoes("LOC-BUGIS", "BND-CUSTOMERS", 1);
    sale["effective_at"] = json!("2026-11-30T12:00:00+08:00");
    let posted = ok(&g, "journal.post", sale, "a-key-nobody-wrote-down").await;
    let number = posted["document"].as_str().unwrap().to_string();
    assert_eq!(on_floor(&g).await, "3.0000");
    let undone = ok(&g, "event.reverse", json!({"event": number}), "undo").await;
    assert_eq!(on_floor(&g).await, "4.0000");
    assert_eq!(undone["document"], json!(number));
    assert_eq!(undone["reversed"], "a-key-nobody-wrote-down");
    let first = undone["first_effective_at"].as_str().unwrap();
    assert!(first.starts_with("2026-11-30T"), "{undone}");
    assert!(
        undone["effective_at"].as_str().unwrap() > first,
        "today, not in November: {undone}"
    );
    // once, by either name
    for name in [number.as_str(), "a-key-nobody-wrote-down"] {
        let again = run(
            &g,
            "event.reverse",
            json!({"event": name}),
            &format!("again-{name}"),
        )
        .await;
        assert_eq!(
            again.error_body().unwrap().rule.as_ref().unwrap().id,
            "event.reversed-once",
            "{again:?}"
        );
    }
    // written as a person writes it
    let next = ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-CUSTOMERS", 1),
        "k9",
    )
    .await;
    let as_typed = format!(" {} ", next["document"].as_str().unwrap().to_lowercase());
    ok(&g, "event.reverse", json!({"event": as_typed}), "undo-9").await;
    // a key that looks like a number is a key: what it named before, it names now
    let next = ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-CUSTOMERS", 1),
        "J-000099",
    )
    .await;
    let undone = ok(&g, "event.reverse", json!({"event": "J-000099"}), "undo-2").await;
    assert_eq!(undone["document"], next["document"]);
    // but where a paper has that number, neither is guessed: both are named by what is theirs alone
    let paper = ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-CUSTOMERS", 1),
        "k10",
    )
    .await;
    let number = paper["document"].as_str().unwrap().to_string();
    let sly = ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-CUSTOMERS", 1),
        &number,
    )
    .await;
    let other = sly["document"].as_str().unwrap().to_string();
    let both = run(&g, "event.reverse", json!({"event": number}), "undo-4").await;
    let error = both.error_body().unwrap();
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "event.two-names",
        "{both:?}"
    );
    assert_eq!(
        error.message,
        format!(
            "{number} is the number of one paper and the key of another command. To undo the paper: --event 'k10'; to undo the \
             other: --event {other}"
        )
    );
    let undone = ok(&g, "event.reverse", json!({"event": "k10"}), "undo-5").await;
    assert_eq!(undone["document"], json!(number));
    let undone = ok(&g, "event.reverse", json!({"event": other}), "undo-6").await;
    assert_eq!(undone["document"], json!(other));
    let nothing = run(&g, "event.reverse", json!({"event": "J-000098"}), "undo-3").await;
    assert_eq!(
        nothing.error_body().unwrap().message,
        "there is no event J-000098"
    );
}

#[tokio::test]
async fn evt_013_an_event_is_reversed_once() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-CUSTOMERS", 1),
        "sale",
    )
    .await;
    ok(&g, "event.reverse", json!({"event": "sale"}), "undo-1").await;
    let again = run(&g, "event.reverse", json!({"event": "sale"}), "undo-2").await;
    let error = again.error_body().expect("refused");
    assert_eq!(error.code, ErrorCode::Refused, "{again:?}");
    assert_eq!(again.exit_code(), 2);
    assert_eq!(error.rule.as_ref().unwrap().id, "event.reversed-once");
    assert_eq!(error.facts["by"], "undo-1");
    assert_eq!(on_floor(&g).await, "4.0000", "not twice");
}

#[tokio::test]
async fn evt_014_a_reversal_that_would_break_an_invariant_is_refused() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    ok(
        &g,
        "journal.post",
        shoes("LOC-BUGIS", "BND-CUSTOMERS", 3),
        "sale-3",
    )
    .await;
    let undo = run(
        &g,
        "event.reverse",
        json!({"event": "receive"}),
        "undo-receive",
    )
    .await;
    let error = undo.error_body().expect("refused");
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "account.no-negative",
        "{undo:?}"
    );
    assert_eq!(error.facts["available"], "1.0000");
    assert_eq!(error.facts["asked"], "4.0000");
    assert_eq!(on_floor(&g).await, "1.0000", "nothing changed");
}

#[tokio::test]
async fn only_a_posted_journal_can_be_reversed_and_an_unknown_event_is_named() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let nowhere = run(&g, "event.reverse", json!({"event": "nope"}), "r1").await;
    assert_eq!(
        nowhere.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{nowhere:?}"
    );
    assert!(nowhere.error_body().unwrap().message.contains("nope"));
    let account = run(&g, "event.reverse", json!({"event": "LOC-BUGIS"}), "r2").await;
    assert_eq!(
        account.error_body().unwrap().code,
        ErrorCode::Invalid,
        "an account.add is not reversed in M2: {account:?}"
    );
    let mut hold = shoes("LOC-BUGIS", "BND-CUSTOMERS", 1);
    hold["pending"] = json!(true);
    ok(&g, "journal.post", hold, "h1").await;
    let pending = run(&g, "event.reverse", json!({"event": "h1"}), "r3").await;
    assert_eq!(
        pending.error_body().unwrap().code,
        ErrorCode::Invalid,
        "a hold is voided, not reversed: {pending:?}"
    );
}

#[tokio::test]
async fn evt_010_an_event_that_points_elsewhere_breaks_the_chain_there() {
    // An event's hash covers what it points to, so a changed pointer alone is found by the hash. Whoever works out that one
    // event's hash anew is found by the pointer only: its own, or the one of the event after it.
    let pointer = "update kernel.event set prev_hash = '\\x00' where seq = 3";
    let content = "update kernel.event set inputs = '{\"code\": \"LOC-ELSEWHERE\"}' where seq = 3";
    let hash_anew =
        "update kernel.event e set hash = kernel.event_hash(e, e.wrote_digest) where e.seq = 3";
    let points = "does not point to the hash of the event before it";
    for (change, anew, at) in [(pointer, false, 3), (pointer, true, 3), (content, true, 4)] {
        let db = TestDb::fresh().await;
        let g = gate(&db).await;
        shop(&g).await;
        tamper(&db, change).await;
        if anew {
            tamper(&db, hash_anew).await;
        }
        let broken = verify(&g).await;
        assert_eq!(broken["ok"], false, "{change}, anew {anew}: {broken}");
        assert_eq!(broken["at"], at, "{change}, anew {anew}: {broken}");
        let problem = broken["problem"].as_str().unwrap();
        assert!(problem.contains(points), "{change}, anew {anew}: {broken}");
    }
}

#[tokio::test]
async fn the_service_role_cannot_write_an_entry_that_reverses_another() {
    // post_entry is the service role's door; an entry that claims to reverse another is written only by reverse_event
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g).await;
    let (business, receipt): (String, String) = sqlx::query_as(
        "select e.business_id::text, e.id::text from kernel.entry e join kernel.event v on v.business_id = e.business_id \
           and v.id = e.event_id where v.idempotency_key = 'receive'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    let mut tx = db.app.begin().await.unwrap();
    // the whole business in sight: since M3, task 5 an entry is visible to the service role only within a scope, and
    // without one the count below read 0 whatever was written (found in M5, task 1c)
    sqlx::query("select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true)")
        .bind(&business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let mut entry = shoes("LOC-BUGIS", "BND-SUPPLIERS", 1);
    entry["reverses_entry_id"] = json!(receipt);
    sqlx::query("select kernel.post_entry($1)")
        .bind(&entry)
        .execute(&mut *tx)
        .await
        .unwrap();
    let claimed: i64 =
        sqlx::query_scalar("select count(*) from kernel.entry where reverses_entry_id is not null")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(claimed, 0, "the claim was dropped");
    let seen: i64 = sqlx::query_scalar("select count(*) from kernel.entry")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert!(
        seen >= 2,
        "the count sees the entries, the new one too: {seen}"
    );
    tx.rollback().await.unwrap();
}
