//! Tests of documents (milestone M2, task 5: cases KER-011 for numbers, KER-012, KER-025), through the gate. Written
//! before the code.
//!
//! As these tests use them:
//!   journal.post   every journal is a document of type `journal`, numbered J-000001, J-000002, ... without a gap;
//!                  its reply names it (`document`); a hold's document is `pending`, then `posted` or `voided`
//!   document.move  {number, to}   only a move the workflow lists (rows of kernel.workflow_move, which are data)
//!   document.get   {number}       the document, its status and the history of its statuses

use ledger_api::{CommandRequest, ErrorCode, ReplyKind};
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

/// The shop with `n` shoes on the floor, received by the first journal (J-000001).
async fn shop(g: &Gate, n: i64) {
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
    let first = ok(
        g,
        "journal.post",
        shoes("BND-SUPPLIERS", "LOC-BUGIS", n),
        "receive",
    )
    .await;
    assert_eq!(first["document"], "J-000001", "{first}");
}

fn shoes(from: &str, to: &str, n: i64) -> Value {
    json!({"kind": "quantity", "lines": [
        {"account": from, "sku": "SHOE-38-BLK", "quantity": (-n).to_string()},
        {"account": to, "sku": "SHOE-38-BLK", "quantity": n.to_string()}
    ]})
}

fn sale(n: i64) -> Value {
    shoes("LOC-BUGIS", "BND-CUSTOMERS", n)
}

async fn document(g: &Gate, number: &str) -> Value {
    let mut inputs = Map::new();
    inputs.insert("number".into(), json!(number));
    let reply = g.read("document.get", &inputs).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

async fn numbers(db: &TestDb) -> Vec<String> {
    sqlx::query_scalar("select number from kernel.document order by number")
        .fetch_all(&db.owner)
        .await
        .unwrap()
}

#[tokio::test]
async fn every_journal_is_a_numbered_document() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    let second = ok(&g, "journal.post", sale(1), "s1").await;
    assert_eq!(second["document"], "J-000002");
    let found = document(&g, "J-000002").await;
    assert_eq!(found["found"], true);
    assert_eq!(found["document"]["doc_type"], "journal");
    assert_eq!(found["document"]["status"], "posted");
    assert_eq!(found["document"]["history"].as_array().unwrap().len(), 1);
    assert_eq!(document(&g, "J-000099").await["found"], false);
}

#[tokio::test]
async fn ker_011_numbers_have_no_gap_whatever_is_refused_or_previewed() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 10).await;
    // a preview takes no number
    let preview = g.run("journal.post", &request(sale(1)), None, true).await;
    assert_eq!(preview.kind(), ReplyKind::Preview);
    // twenty callers at once for ten shoes: ten are sold, ten refused, and the refused take no number
    let g = std::sync::Arc::new(g);
    let mut callers = tokio::task::JoinSet::new();
    for n in 0..20 {
        let g = std::sync::Arc::clone(&g);
        callers.spawn(async move {
            g.run(
                "journal.post",
                &request(sale(1)),
                Some(&format!("sale-{n}")),
                false,
            )
            .await
        });
    }
    let replies = callers.join_all().await;
    let sold = replies.iter().filter(|reply| reply.is_ok()).count();
    assert_eq!(sold, 10, "ten shoes, ten sales");
    assert!(
        replies
            .iter()
            .filter(|reply| !reply.is_ok())
            .all(|reply| reply.exit_code() == 2)
    );
    let expected: Vec<String> = (1..=11).map(|n| format!("J-{n:06}")).collect();
    assert_eq!(
        numbers(&db).await,
        expected,
        "J-000001 to J-000011, no gap and no repeat"
    );
}

#[tokio::test]
async fn ker_011_callers_on_separate_accounts_get_numbers_without_gaps() {
    // Found in M5, task 1c: the callers of ker_011 share their accounts, so they wait for one another on the balance
    // rows before a number is taken, and the lock on the counter was never needed by any test. Here each caller has
    // accounts of its own: only the counter's lock keeps two of them from taking the same number.
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "SHOE",
    )
    .await;
    const CALLERS: usize = 16;
    for n in 0..CALLERS {
        for (code, kind) in [
            (format!("LOC-{n}"), "quantity"),
            (format!("BND-{n}"), "boundary"),
        ] {
            ok(
                &g,
                "account.add",
                json!({"code": code, "name": code, "kind": kind}),
                &code,
            )
            .await;
        }
    }
    let g = std::sync::Arc::new(g);
    let mut callers = tokio::task::JoinSet::new();
    for n in 0..CALLERS {
        let g = std::sync::Arc::clone(&g);
        callers.spawn(async move {
            g.run(
                "journal.post",
                &request(shoes(&format!("BND-{n}"), &format!("LOC-{n}"), 1)),
                Some(&format!("receive-{n}")),
                false,
            )
            .await
        });
    }
    let replies = callers.join_all().await;
    for reply in &replies {
        assert!(reply.is_ok(), "every caller is served: {reply:?}");
    }
    let expected: Vec<String> = (1..=CALLERS).map(|n| format!("J-{n:06}")).collect();
    assert_eq!(
        numbers(&db).await,
        expected,
        "one number each, no gap and no repeat"
    );
}

#[tokio::test]
async fn ker_012_only_a_move_the_workflow_lists() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    let refused = run(
        &g,
        "document.move",
        json!({"number": "J-000001", "to": "draft"}),
        "m1",
    )
    .await;
    let error = refused.error_body().expect("refused");
    assert_eq!(error.code, ErrorCode::Refused, "{refused:?}");
    assert_eq!(refused.exit_code(), 2);
    assert_eq!(error.rule.as_ref().unwrap().id, "document.move-listed");
    assert_eq!(
        (error.facts["from"].as_str(), error.facts["to"].as_str()),
        (Some("posted"), Some("draft"))
    );
    assert_eq!(
        document(&g, "J-000001").await["document"]["status"],
        "posted",
        "unchanged"
    );

    // the core's moves are the kernel's: a person cannot mark a journal reversed without the reversing entry
    let by_hand = run(
        &g,
        "document.move",
        json!({"number": "J-000001", "to": "reversed"}),
        "m-rev",
    )
    .await;
    let error = by_hand.error_body().expect("refused");
    assert_eq!(
        error.rule.as_ref().unwrap().id,
        "document.move-listed",
        "{by_hand:?}"
    );
    assert_eq!(
        document(&g, "J-000001").await["document"]["status"],
        "posted",
        "still posted"
    );

    // the workflow is data: a business lists a move, and it is allowed
    sqlx::query(
        "insert into kernel.workflow_move (business_id, doc_type, from_status, to_status) \
         select id, 'journal', 'posted', 'checked' from foundation.business",
    )
    .execute(&db.owner)
    .await
    .unwrap();
    ok(
        &g,
        "document.move",
        json!({"number": "J-000001", "to": "checked"}),
        "m2",
    )
    .await;
    let moved = document(&g, "J-000001").await;
    assert_eq!(moved["document"]["status"], "checked");
    let history: Vec<&str> = moved["document"]["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["status"].as_str().unwrap())
        .collect();
    assert_eq!(history, ["posted", "checked"]);
    let nowhere = run(
        &g,
        "document.move",
        json!({"number": "J-000777", "to": "checked"}),
        "m3",
    )
    .await;
    assert_eq!(
        nowhere.error_body().unwrap().code,
        ErrorCode::Invalid,
        "{nowhere:?}"
    );
    assert!(nowhere.error_body().unwrap().message.contains("J-000777"));
}

#[tokio::test]
async fn a_hold_is_a_pending_document_until_it_is_resolved() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    let mut hold = sale(2);
    hold["pending"] = json!(true);
    let placed = ok(&g, "journal.post", hold.clone(), "h1").await;
    assert_eq!(placed["document"], "J-000002");
    assert_eq!(
        document(&g, "J-000002").await["document"]["status"],
        "pending"
    );
    ok(&g, "hold.post", json!({"hold": "h1"}), "post-h1").await;
    assert_eq!(
        document(&g, "J-000002").await["document"]["status"],
        "posted",
        "the post is the same document"
    );
    let placed = ok(&g, "journal.post", hold, "h2").await;
    assert_eq!(
        placed["document"], "J-000003",
        "a resolution takes no number of its own"
    );
    ok(&g, "hold.void", json!({"hold": "h2"}), "void-h2").await;
    let voided = document(&g, "J-000003").await;
    assert_eq!(voided["document"]["status"], "voided");
    let entries: i64 = sqlx::query(
        "select count(*) from kernel.entry e join kernel.document d on d.business_id = e.business_id and d.id = e.document_id \
          where d.number = 'J-000003'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(entries, 2, "the hold and its void, under one document");
}

#[tokio::test]
async fn ker_025_a_document_does_not_change_behind_the_kernel() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    for sql in [
        "update kernel.document set status = 'draft'",
        "update kernel.document set number = 'J-999999'",
        "delete from kernel.document_status",
        "insert into kernel.workflow_move (business_id, doc_type, from_status, to_status) select id, 'journal', 'posted', 'gone' from foundation.business",
        "update kernel.numbering set next_no = 1",
    ] {
        let tried = sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .execute(&db.app)
            .await;
        assert!(tried.is_err(), "the service role ran: {sql}");
    }
    let status: String =
        sqlx::query_scalar("select status from kernel.document where number = 'J-000001'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(status, "posted");
}

/// What a voucher needs of a document (M7, task 8c: EXD-006, EXD-012): each line's account by its name as well as its
/// code, and the reasons the document was written with, one for each event that made one of its entries, in order.
#[tokio::test]
async fn exd_006_a_document_names_its_accounts_and_gives_its_reasons() {
    let db = TestDb::fresh().await;
    let g = gate(&db).await;
    shop(&g, 5).await;
    ok(
        &g,
        "account.add",
        json!({"code": "DEP", "name": "订金", "kind": "boundary"}),
        "dep",
    )
    .await;
    let first = document(&g, "J-000001").await;
    let lines = first["document"]["lines"].as_array().unwrap();
    assert_eq!(
        lines
            .iter()
            .map(|l| (
                l["account"].as_str().unwrap(),
                l["account_name"].as_str().unwrap()
            ))
            .collect::<Vec<_>>(),
        vec![
            ("BND-SUPPLIERS", "BND-SUPPLIERS"),
            ("LOC-BUGIS", "LOC-BUGIS")
        ],
        "{first}"
    );
    let today: String =
        sqlx::query_scalar("select (now() at time zone 'Asia/Singapore')::date::text")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(
        first["document"]["day"],
        json!(today),
        "the business's day, in its time zone: {first}"
    );
    assert_eq!(
        first["document"]["reasons"],
        json!([]),
        "written without a reason: none"
    );

    let mut held = shoes("LOC-BUGIS", "DEP", 2);
    held["pending"] = json!(true);
    let mut asked = request(held);
    asked.reason = Some("陈大文的订金".into());
    let placed = g.run("journal.post", &asked, Some("h1"), false).await;
    assert!(placed.is_ok(), "{placed:?}");
    let mut posted = request(json!({"hold": "h1"}));
    posted.reason = Some("Collected at the counter".into());
    assert!(
        g.run("hold.post", &posted, Some("post-h1"), false)
            .await
            .is_ok()
    );
    let second = document(&g, "J-000002").await;
    assert_eq!(
        second["document"]["reasons"],
        json!(["陈大文的订金", "Collected at the counter"]),
        "the hold's reason, then its posting's: {second}"
    );
    let names: Vec<&str> = second["document"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["account_name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"订金") && names.contains(&"LOC-BUGIS"),
        "{names:?}"
    );

    // a posting dated early in the morning, Singapore's day before the day in UTC: the business's day, not UTC's
    let yesterday: String =
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date - 1)::text")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    let mut early = sale(1);
    early["effective_at"] = json!(format!("{yesterday}T07:00:00+08:00"));
    let placed = ok(&g, "journal.post", early, "early").await;
    let dated = document(&g, placed["document"].as_str().unwrap()).await;
    assert_eq!(
        dated["document"]["day"],
        json!(yesterday),
        "07:00 in Singapore is the day before in UTC: {dated}"
    );
}
