//! Tests of a record's fields as groupings at the gate (milestone M7, task 5c: case RPT-002 as far as the gate shows it,
//! and RPT-006 for a grouping). Written before the code, from `docs/design/m7-shared-services.md`, "Task 5c in detail".
//!
//! As these tests use it:
//!   report.query  group_by / where may name a field of the dictionary on a party or an item: party.grade, item.brand.
//!     The record's fields are read as they stand on the last day of the period (today when it has no end): an
//!     effective field from the version in force by the end of that day, a fact from the latest. The answer says the
//!     day in `fields_as_of`. A field of a class the asker does not hold is refused, exit 5, naming it.
//!   control.record_fields_on(kind, day)  what the statement joins: one row for each party or item, its fields by
//!     name, only those of the classes the session holds.

use ledger_api::{CommandRequest, Reply};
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

async fn business(db: &TestDb) {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Office Tiny', 'Asia/Singapore') returning id::text",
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

fn owed(party: &str, amount: i64, at: &str) -> Value {
    json!({"kind": "money", "effective_at": at, "lines": [
        {"account": "RECEIVABLE", "amount_minor": amount, "currency": "SGD", "party": party},
        {"account": "SALES", "amount_minor": -amount, "currency": "SGD"}
    ]})
}

fn sold(sku: &str, n: i64, at: &str) -> Value {
    json!({"kind": "quantity", "effective_at": at, "lines": [
        {"account": "LOC", "sku": sku, "quantity": (-n).to_string()},
        {"account": "BND", "sku": sku, "quantity": n.to_string()}
    ]})
}

/// The office: the fields grade (takes effect on a day), joined (a fact), rating (class cost) and an identity number
/// (personal) on parties; brand on items. P-MEI is G2 and becomes G3 from 1 July 2083; P-RAJ is G3. What each owes:
/// P-MEI 7.00 (1 May 2026, before the party was added), 100.00 (10 March 2083), 30.00 (5 August 2083); P-RAJ 50.00
/// (11 March 2083). Sold: two of the Acme shoe, one of the Zed boot. A clerk reads the journal and holds no class.
async fn office(g: &Gate) {
    for (n, field) in [
        json!({"record_type": "party", "name": "grade", "data_type": "choice", "allowed_values": ["G1", "G2", "G3"]}),
        json!({"record_type": "party", "name": "joined", "data_type": "date", "time_kind": "fact"}),
        json!({"record_type": "party", "name": "rating", "data_type": "text", "field_class": "cost"}),
        json!({"record_type": "party", "name": "nric_last4", "data_type": "text", "field_class": "personal"}),
        json!({"record_type": "item", "name": "brand", "data_type": "text"}),
    ]
    .into_iter()
    .enumerate()
    {
        ok(g, "field.add", field, &format!("f{n}")).await;
    }
    for code in ["RECEIVABLE", "SALES"] {
        ok(g, "account.add", json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true}), code).await;
    }
    ok(
        g,
        "account.add",
        json!({"code": "LOC", "name": "Shelf", "kind": "quantity", "allow_negative": true}),
        "LOC",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "BND", "name": "Customers", "kind": "boundary"}),
        "BND",
    )
    .await;
    ok(g, "party.add", json!({"code": "P-MEI", "kind": "person", "name": "Mei Lin", "roles": ["customer"],
                              "grade": "G2", "joined": "2081-03-15", "rating": "A", "nric_last4": "123A"}), "p1").await;
    ok(
        g,
        "party.add",
        json!({"code": "P-RAJ", "kind": "person", "name": "Raj", "roles": ["customer"],
                              "grade": "G3", "joined": "2020-06-01", "rating": "B"}),
        "p2",
    )
    .await;
    ok(
        g,
        "party.update",
        json!({"code": "P-MEI", "grade": "G3", "effective_at": "2083-07-01T00:00:00+08:00"}),
        "promote",
    )
    .await;
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "brand": "Acme", "variants": [{"sku": "SHOE-38"}]}),
        "i1",
    )
    .await;
    ok(
        g,
        "item.add",
        json!({"code": "BOOT", "name": "Boot", "brand": "Zed", "variants": [{"sku": "BOOT-40"}]}),
        "i2",
    )
    .await;
    ok(
        g,
        "journal.post",
        owed("P-MEI", 700, "2026-05-01T10:00:00+08:00"),
        "o0",
    )
    .await;
    ok(
        g,
        "journal.post",
        owed("P-MEI", 10000, "2083-03-10T10:00:00+08:00"),
        "o1",
    )
    .await;
    ok(
        g,
        "journal.post",
        owed("P-RAJ", 5000, "2083-03-11T10:00:00+08:00"),
        "o2",
    )
    .await;
    ok(
        g,
        "journal.post",
        owed("P-MEI", 3000, "2083-08-05T10:00:00+08:00"),
        "o3",
    )
    .await;
    ok(
        g,
        "journal.post",
        sold("SHOE-38", 2, "2083-03-10T11:00:00+08:00"),
        "s1",
    )
    .await;
    ok(
        g,
        "journal.post",
        sold("BOOT-40", 1, "2083-03-12T11:00:00+08:00"),
        "s2",
    )
    .await;
    ok(
        g,
        "role.add",
        json!({"code": "clerk", "name": "Clerk", "for_kind": "person"}),
        "c1",
    )
    .await;
    ok(
        g,
        "permission.set",
        json!({"role": "clerk", "resource": "group:journal-read", "scope": "all"}),
        "c2",
    )
    .await;
    ok(
        g,
        "actor.add",
        json!({"code": "clerk", "kind": "person"}),
        "c3",
    )
    .await;
    ok(
        g,
        "role.grant",
        json!({"actor": "clerk", "role": "clerk"}),
        "c4",
    )
    .await;
}

async fn asked(g: &Gate, who: &str, inputs: Value) -> Reply {
    let inputs: Map<String, Value> = inputs.as_object().unwrap().clone();
    g.read_as(&person(who), "report.query", &inputs).await
}

async fn answer(g: &Gate, who: &str, inputs: Value) -> Value {
    let reply = asked(g, who, inputs.clone()).await;
    assert!(reply.is_ok(), "{who} asks {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A field is read as of the last day there is: while the period is running that is today, not a day still to come. A grade
/// that begins in ten days groups nothing of now. Every day here is counted from today.
#[tokio::test]
async fn a_field_is_read_as_of_today_while_the_period_is_running() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    office(&g).await;
    let days: Vec<String> = sqlx::query_scalar(
        "select to_char((now() at time zone 'Asia/Singapore')::date + n, 'YYYY-MM-DD') from unnest(array[0, 1, 10, 40]) n",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    let [today, tomorrow, begins, late] = &days[..] else {
        panic!("{days:?}")
    };
    ok(
        &g,
        "party.update",
        json!({"code": "P-RAJ", "grade": "G2", "effective_at": format!("{begins}T00:00:00+08:00")}),
        "raj",
    )
    .await;
    for (day, key) in [(today, "now"), (tomorrow, "ahead")] {
        ok(
            &g,
            "journal.post",
            owed("P-RAJ", 900, &format!("{day}T00:00:00+08:00")),
            key,
        )
        .await;
    }
    for (period, grade, amount, as_of) in [
        (format!("{today}..{late}"), "G3", 1800, today),
        (format!("{today}.."), "G3", 0, today),
        (format!("{today}..{today}"), "G3", 900, today),
        // wholly to come: as it will stand on its last day
        (format!("{tomorrow}..{late}"), "G2", 900, late),
    ] {
        let got = answer(
            &g,
            "owner",
            json!({"measures": ["amount_in"], "group_by": ["party.grade"], "period": period,
                   "where": "account = RECEIVABLE; party = P-RAJ"}),
        )
        .await;
        assert_eq!(got["fields_as_of"], json!(as_of), "{period}: {got}");
        assert_eq!(got["rows"][0]["party.grade"], grade, "{period}: {got}");
        // the period without an end also holds what the office owes in 2083
        if amount > 0 {
            assert_eq!(got["rows"][0]["amount_in"], amount, "{period}: {got}");
        }
    }
}

#[tokio::test]
async fn rpt_002_a_party_s_field_groups_as_it_stands_on_the_period_s_last_day() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    office(&g).await;
    let owed_by_grade = |period: Option<&str>| {
        let mut inputs = json!({"measures": ["amount_in"], "group_by": ["party.grade"], "where": "account = RECEIVABLE"});
        if let Some(period) = period {
            inputs["period"] = json!(period);
        }
        inputs
    };
    // up to June 2083: P-MEI is G2 by 30 June
    let june = answer(&g, "owner", owed_by_grade(Some("2083-01..2083-06"))).await;
    assert_eq!(
        june["columns"],
        json!(["party.grade", "currency", "amount_in"])
    );
    assert_eq!(
        june["rows"],
        json!([{"party.grade": "G2", "currency": "SGD", "amount_in": 10000},
               {"party.grade": "G3", "currency": "SGD", "amount_in": 5000}])
    );
    assert_eq!(june["fields_as_of"], "2083-06-30");
    // the whole of 2083: by 31 December she is G3, and all she owes counts under G3
    let year = answer(&g, "owner", owed_by_grade(Some("2083"))).await;
    assert_eq!(
        year["rows"],
        json!([{"party.grade": "G3", "currency": "SGD", "amount_in": 18000}])
    );
    assert_eq!(year["fields_as_of"], "2083-12-31");
    // the promotion takes effect on 1 July: on 30 June she is G2, on 1 July G3
    let last_of_june = answer(&g, "owner", owed_by_grade(Some("2083-01..2083-06-30"))).await;
    assert_eq!(
        last_of_june["rows"][0],
        json!({"party.grade": "G2", "currency": "SGD", "amount_in": 10000})
    );
    let first_of_july = answer(&g, "owner", owed_by_grade(Some("2083-01..2083-07-01"))).await;
    assert_eq!(
        first_of_july["rows"],
        json!([{"party.grade": "G3", "currency": "SGD", "amount_in": 15000}])
    );
    // no end: the business's today, when she is still G2; the answer says which day that is
    let today: String =
        sqlx::query_scalar("select (now() at time zone 'Asia/Singapore')::date::text")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    let now = answer(&g, "owner", owed_by_grade(None)).await;
    assert_eq!(now["fields_as_of"], today.as_str());
    assert_eq!(
        now["rows"],
        json!([{"party.grade": "G2", "currency": "SGD", "amount_in": 13700},
               {"party.grade": "G3", "currency": "SGD", "amount_in": 5000}])
    );
    // a day before the parties were added: they did not exist yet, and have no grade then
    let before = answer(&g, "owner", owed_by_grade(Some("..2026-06-30"))).await;
    assert_eq!(
        before["rows"],
        json!([{"party.grade": null, "currency": "SGD", "amount_in": 700}])
    );
    // a line with no party is in the row with no value; a question without a field says nothing of fields
    let lines = answer(&g, "owner", json!({"measures": ["line_count"], "group_by": ["party.grade"], "where": "account_kind = money", "period": "2083"})).await;
    assert_eq!(
        lines["rows"],
        json!([{"party.grade": "G3", "line_count": 3}, {"party.grade": null, "line_count": 3}])
    );
    let plain = answer(&g, "owner", json!({"measures": ["line_count"]})).await;
    assert!(
        plain.get("fields_as_of").is_none_or(Value::is_null),
        "{plain}"
    );
    db.drop().await;
}

#[tokio::test]
async fn a_fact_is_the_latest_known_a_filter_reads_a_field_and_an_item_s_field_groups() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    office(&g).await;
    // the day of joining is corrected, in a version that takes effect in September 2083: a fact is the latest known,
    // so it is the corrected day as of June too
    ok(&g, "party.update", json!({"code": "P-MEI", "joined": "2080-03-15", "effective_at": "2083-09-01T00:00:00+08:00"}), "fix").await;
    let joined = answer(&g, "owner", json!({"measures": ["amount_in"], "group_by": ["party.joined", "party.grade"],
                                           "where": "account = RECEIVABLE", "period": "2083-01..2083-06"})).await;
    assert_eq!(
        joined["rows"],
        json!([{"party.joined": "2020-06-01", "party.grade": "G3", "currency": "SGD", "amount_in": 5000},
               {"party.joined": "2080-03-15", "party.grade": "G2", "currency": "SGD", "amount_in": 10000}])
    );
    // a day before the party was added: it did not exist yet, and has no fact either
    let before = answer(&g, "owner", json!({"measures": ["amount_in"], "group_by": ["party.joined"],
                                           "where": "account = RECEIVABLE", "period": "..2026-06-30"})).await;
    assert_eq!(
        before["rows"],
        json!([{"party.joined": null, "currency": "SGD", "amount_in": 700}])
    );
    // a filter on a field, with or without grouping by it
    let g3 = answer(&g, "owner", json!({"measures": ["amount_in"], "group_by": ["party"],
                                       "where": "account = RECEIVABLE; party.grade = G3", "period": "2083-01..2083-06-30"})).await;
    assert_eq!(
        g3["rows"],
        json!([{"party": "P-RAJ", "currency": "SGD", "amount_in": 5000}])
    );
    assert_eq!(g3["fields_as_of"], "2083-06-30");
    let either = answer(&g, "owner", json!({"measures": ["amount_in"], "where": "account = RECEIVABLE; party.grade in G2, G3", "period": "2083"})).await;
    assert_eq!(
        either["rows"],
        json!([{"currency": "SGD", "amount_in": 18000}])
    );
    // an item's field
    let brands = answer(
        &g,
        "owner",
        json!({"measures": ["quantity_out"], "group_by": ["item.brand"], "where": "account = LOC"}),
    )
    .await;
    assert_eq!(
        brands["rows"],
        json!([{"item.brand": "Acme", "quantity_out": "2.0000"}, {"item.brand": "Zed", "quantity_out": "1.0000"}])
    );
    // a party's field and an item's in one question: a money line has no item, a quantity line no party
    let both = answer(&g, "owner", json!({"measures": ["line_count"], "group_by": ["party.grade", "item.brand"], "period": "2083"})).await;
    assert_eq!(
        both["rows"],
        json!([
            {"party.grade": "G3", "item.brand": null, "line_count": 3},
            {"party.grade": null, "item.brand": "Acme", "line_count": 2},
            {"party.grade": null, "item.brand": "Zed", "line_count": 2},
            {"party.grade": null, "item.brand": null, "line_count": 3}
        ])
    );
    db.drop().await;
}

#[tokio::test]
async fn rpt_006_a_field_of_a_class_the_asker_does_not_hold_is_refused_not_emptied() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    office(&g).await;
    // the owner holds every class
    let rated = answer(&g, "owner", json!({"measures": ["amount_in"], "group_by": ["party.rating"], "where": "account = RECEIVABLE", "period": "2083"})).await;
    assert_eq!(
        rated["rows"],
        json!([{"party.rating": "A", "currency": "SGD", "amount_in": 13000}, {"party.rating": "B", "currency": "SGD", "amount_in": 5000}])
    );
    // the clerk reads the journal and holds no class: a public field is answered; a cost field is refused, exit 5,
    // naming the field and its class, as a grouping and as a filter; nothing is returned
    let public = answer(&g, "clerk", json!({"measures": ["line_count"], "group_by": ["party.grade"], "where": "account = RECEIVABLE"})).await;
    assert_eq!(public["rows"].as_array().unwrap().len(), 2, "{public}");
    for inputs in [
        json!({"measures": ["amount_in"], "group_by": ["party.rating"]}),
        json!({"measures": ["amount_in"], "group_by": ["party.grade", "party.rating"]}),
        json!({"measures": ["amount_in"], "where": "party.rating = A"}),
    ] {
        let refused = asked(&g, "clerk", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 5, "{inputs}: {refused:?}");
        let message = &refused.error_body().unwrap().message;
        assert!(
            message.contains("party.rating") && message.contains("cost"),
            "{message}"
        );
        assert!(refused.result_value().is_none(), "{refused:?}");
    }
    // and the function that reads the fields gives the clerk's session no value of that class, whoever calls it
    let mut clerk = g.session(&person("clerk")).await.unwrap();
    let seen: Vec<Value> = sqlx::query_scalar(
        "select fields from control.record_fields_on('party', '') order by fields ->> 'grade'",
    )
    .fetch_all(&mut *clerk)
    .await
    .unwrap();
    assert_eq!(
        seen,
        vec![
            json!({"grade": "G2", "joined": "2081-03-15"}),
            json!({"grade": "G3", "joined": "2020-06-01"})
        ]
    );
    drop(clerk);
    let mut owner = g.session(&person("owner")).await.unwrap();
    let seen: Vec<Value> = sqlx::query_scalar(
        "select fields from control.record_fields_on('party', '') order by fields ->> 'grade'",
    )
    .fetch_all(&mut *owner)
    .await
    .unwrap();
    // the owner sees the cost field; a personal value is never among them, for anyone
    assert_eq!(
        seen[0],
        json!({"grade": "G2", "joined": "2081-03-15", "rating": "A"})
    );
    drop(owner);

    // a personal field is not a grouping, for anyone; a field that is not in the dictionary is unknown
    for (inputs, words) in [
        (
            json!({"measures": ["line_count"], "group_by": ["party.nric_last4"]}),
            vec!["party.nric_last4", "personal"],
        ),
        (
            json!({"measures": ["line_count"], "group_by": ["party.colour"]}),
            vec!["grouping party.colour"],
        ),
        (
            json!({"measures": ["line_count"], "where": "item.grade = G3"}),
            vec!["grouping item.grade"],
        ),
    ] {
        let refused = asked(&g, "owner", inputs.clone()).await;
        assert_eq!(refused.exit_code(), 4, "{inputs}: {refused:?}");
        let message = &refused.error_body().unwrap().message;
        assert!(words.iter().all(|word| message.contains(word)), "{message}");
    }
    // a retired field is no longer a grouping
    ok(
        &g,
        "field.retire",
        json!({"record_type": "party", "name": "rating"}),
        "retire",
    )
    .await;
    let gone = asked(
        &g,
        "owner",
        json!({"measures": ["line_count"], "group_by": ["party.rating"]}),
    )
    .await;
    assert_eq!(gone.exit_code(), 4, "{gone:?}");
    db.drop().await;
}

#[tokio::test]
async fn the_subject_names_its_party_and_item_columns_for_every_business() {
    let db = TestDb::fresh().await;
    business(&db).await;
    sqlx::query("insert into foundation.business (name, time_zone) values ('Second', 'UTC')")
        .execute(&db.owner)
        .await
        .unwrap();
    let columns: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "select party_column, item_column from control.report_subject where code = 'journal_line'",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        columns,
        vec![(Some("party_id".to_string()), Some("item_id".to_string())); 2]
    );
    // a name that is not a plain word is refused by the table
    let refused = sqlx::query("update control.report_subject set party_column = 'party_id; drop'")
        .execute(&db.owner)
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("check constraint"), "{refused}");
    // the function is for parties and items only, and needs the session's business
    let mut tx = db.app.begin().await.unwrap();
    assert!(
        sqlx::query("select * from control.record_fields_on('party', '')")
            .fetch_all(&mut *tx)
            .await
            .is_err()
    );
    tx.rollback().await.unwrap();
    db.drop().await;
}
