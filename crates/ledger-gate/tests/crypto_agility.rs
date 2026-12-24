//! Tests of crypto agility (milestone M5, task 1b; decision 0009: cases EVT-019, EVT-020, EVT-021, ACC-025, GAT-027,
//! GAT-028). Written before the code.
//!
//! A database is made at version 22, the last before the switch, and written as that release wrote it: events by
//! `kernel.append_event` with a SHA-256 inputs digest, a credential with a SHA-256 secret digest. Then the rest of the
//! migrations are applied, as an upgrade applies them, and the gate of this release goes on writing.
//!
//! As these tests use them:
//!   kernel.event.hash_alg         `sha256` or `sha512`: the algorithm of the row's hash and of its inputs digest
//!   foundation.credential.hash_alg the algorithm of the credential's secret digest
//!   audit.verify                  hashes each row by its own label; a `sha256` row after a `sha512` row is a fault
//!   a state token                 its body names its algorithm ("a"); a token without one is a stale preview

use ledger_api::{CommandRequest, ErrorCode};
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect, migrate, migrate_to};
use serde_json::{Map, Value, json};
use sqlx::Row;

/// The last migration before the switch to SHA-512.
const BEFORE: i64 = 22;

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

/// The business and its owner, written straight to the tables (they exist at every version).
async fn business(db: &TestDb) -> String {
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
    id
}

/// An event as the release before the switch wrote it: by `kernel.append_event`, as the service's role, with the
/// inputs digest the gate of that release gave it (SHA-256 of the inputs' canonical JSON).
async fn old_event(
    db: &TestDb,
    business: &str,
    command: &str,
    inputs: Value,
    result: Value,
    key: &str,
) {
    let mut tx = db.app.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let digest: String =
        sqlx::query_scalar("select encode(sha256(convert_to($1::jsonb::text, 'UTF8')), 'hex')")
            .bind(&inputs)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    let event = json!({
        "command": command, "inputs": inputs, "result": result, "actor": "owner",
        "idempotency_key": key, "correlation_id": format!("c-{key}"), "inputs_digest": digest,
    });
    sqlx::query("select kernel.append_event($1)")
        .bind(&event)
        .execute(&mut *tx)
        .await
        .unwrap_or_else(|problem| panic!("an event of the release before: {problem}"));
    tx.commit().await.unwrap();
}

/// Three events of the release before: three accounts added.
async fn before_the_switch(db: &TestDb, business: &str) {
    for (code, kind) in [
        ("LOC-BUGIS", "quantity"),
        ("BND-CUSTOMERS", "boundary"),
        ("BND-SUPPLIERS", "boundary"),
    ] {
        old_event(
            db,
            business,
            "account.add",
            json!({"code": code, "name": code, "kind": kind}),
            json!({"kind": "account", "code": code}),
            code,
        )
        .await;
    }
}

async fn upgrade(db: &TestDb) {
    migrate(&db.owner)
        .await
        .unwrap_or_else(|problem| panic!("the upgrade does not apply: {problem}"));
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = g.run(command, &request(inputs), Some(key), false).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// Two events of this release: an item and an account. (The events before the switch are events only, without the
/// records their commands made, so nothing after them may lean on those records.)
async fn after_the_switch(g: &Gate) {
    ok(
        g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "variants": [{"sku": "SHOE-38-BLK"}]}),
        "SHOE",
    )
    .await;
    ok(
        g,
        "account.add",
        json!({"code": "LOC-ORCHARD", "name": "LOC-ORCHARD", "kind": "quantity"}),
        "LOC-ORCHARD",
    )
    .await;
}

async fn verify(g: &Gate) -> Value {
    let reply = g.read("audit.verify", &Map::new()).await;
    assert!(reply.is_ok(), "{reply:?}");
    reply.result_value().unwrap().clone()
}

/// What each event holds of its digests: seq, label, hash, previous hash, inputs digest.
async fn digests(
    db: &TestDb,
) -> Vec<(i64, Option<String>, String, Option<String>, Option<String>)> {
    let labelled: bool = sqlx::query_scalar(
        "select exists (select 1 from information_schema.columns \
          where table_schema = 'kernel' and table_name = 'event' and column_name = 'hash_alg')",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    let label = if labelled { "e.hash_alg" } else { "null::text" };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "select e.seq, {label}, encode(e.hash, 'hex'), encode(e.prev_hash, 'hex'), e.inputs_digest \
           from kernel.event e order by e.seq"
    )))
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1), row.get(2), row.get(3), row.get(4)))
    .collect()
}

/// A change made straight to the tables by the database's administrator, past every trigger: the tampering a
/// verify must find.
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

/// The database of EVT-019: three events before the switch, the upgrade, two after.
async fn across_the_switch() -> (TestDb, Gate) {
    let db = TestDb::at(BEFORE).await;
    let b = business(&db).await;
    before_the_switch(&db, &b).await;
    upgrade(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    after_the_switch(&g).await;
    (db, g)
}

#[tokio::test]
async fn evt_021_the_switch_changes_nothing_already_written() {
    let db = TestDb::at(BEFORE).await;
    let b = business(&db).await;
    before_the_switch(&db, &b).await;
    let before = digests(&db).await;
    assert_eq!(before.len(), 3);
    upgrade(&db).await;
    let after = digests(&db).await;
    assert_eq!(after.len(), 3);
    for (old, new) in before.iter().zip(after.iter()) {
        assert_eq!(
            (old.0, &old.2, &old.3, &old.4),
            (new.0, &new.2, &new.3, &new.4),
            "row {} is as it was",
            old.0
        );
        assert_eq!(
            new.1.as_deref(),
            Some("sha256"),
            "row {} is labelled with what made it",
            new.0
        );
    }
}

#[tokio::test]
async fn evt_019_the_chain_verifies_across_the_switch() {
    let (db, g) = across_the_switch().await;
    let verified = verify(&g).await;
    assert_eq!(verified["ok"], true, "{verified}");
    assert_eq!(verified["events"], 5, "{verified}");
    assert_eq!(
        verified["latest_hash"].as_str().unwrap().len(),
        128,
        "the latest hash is a SHA-512: {verified}"
    );
    let rows = digests(&db).await;
    for (seq, label, hash, _, inputs) in &rows {
        let (want, hex) = if *seq <= 3 {
            ("sha256", 64)
        } else {
            ("sha512", 128)
        };
        assert_eq!(label.as_deref(), Some(want), "event {seq}");
        assert_eq!(hash.len(), hex, "event {seq}'s hash");
        assert_eq!(
            inputs.as_deref().map(str::len),
            Some(hex),
            "event {seq}'s inputs digest"
        );
    }
}

#[tokio::test]
async fn evt_020_a_relabelled_row_breaks_the_chain_there() {
    let (db, g) = across_the_switch().await;
    tamper(
        &db,
        "update kernel.event set hash_alg = 'sha256', inputs_digest = left(inputs_digest, 64), form = null, \
                reason_salt = null, reason_digest = null, inputs_salt = null, wrote_digest = null where seq = 4",
    )
    .await;
    let broken = verify(&g).await;
    assert_eq!(broken["ok"], false, "{broken}");
    assert_eq!(broken["at"], 4, "it says where: {broken}");
}

#[tokio::test]
async fn evt_020_a_step_back_to_the_older_algorithm_is_a_fault() {
    let (db, g) = across_the_switch().await;
    // the last row rewritten whole as the release before would have written it: label, hash and inputs digest agree,
    // so only the step back itself can be found
    tamper(
        &db,
        "update kernel.event e set hash_alg = 'sha256', inputs_digest = left(e.inputs_digest, 64), form = null, \
                reason_salt = null, reason_digest = null, inputs_salt = null, wrote_digest = null, \
                hash = sha256(convert_to(encode(e.prev_hash, 'hex') || '|' || e.seq || '|' || e.id || '|' || e.command \
                       || '|' || e.inputs::text || '|' || e.result::text || '|' || e.actor_id || '|' || e.idempotency_key \
                       || coalesce('|' || e.on_behalf_of, '') || coalesce('|approved:' || e.approved_by, ''), 'UTF8')) \
          where e.seq = 5",
    )
    .await;
    let broken = verify(&g).await;
    assert_eq!(broken["ok"], false, "{broken}");
    assert_eq!(broken["at"], 5, "{broken}");
    let problem = broken["problem"].as_str().unwrap_or_default();
    assert!(
        problem.contains("older algorithm"),
        "it names the step back: {broken}"
    );
}

#[tokio::test]
async fn acc_025_credentials_from_before_and_after_the_switch_both_sign_in() {
    let db = TestDb::at(BEFORE).await;
    business(&db).await;
    let old = db.credential("owner").await;
    upgrade(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();

    assert!(
        g.authenticate(Some(&old)).await.is_ok(),
        "a credential from before the switch still signs in"
    );
    let issued = ok(
        &g,
        "credential.issue",
        json!({"actor": "owner", "label": "after"}),
        "c-after",
    )
    .await;
    let new = issued["credential"].as_str().unwrap().to_string();
    let row = sqlx::query(
        "select length(secret_digest), hash_alg from foundation.credential where label = 'after'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(row.get::<i32, _>(0), 64, "stored as a SHA-512");
    assert_eq!(row.get::<String, _>(1), "sha512");
    let old_row: String =
        sqlx::query_scalar("select hash_alg from foundation.credential where label = 'test'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(old_row, "sha256", "the old one keeps its label");
    assert!(
        g.authenticate(Some(&new)).await.is_ok(),
        "a credential from after the switch signs in"
    );

    for good in [&old, &new] {
        let last = good.chars().last().unwrap();
        let wrong = format!(
            "{}{}",
            &good[..good.len() - 1],
            if last == '0' { '1' } else { '0' }
        );
        let refused = g.authenticate(Some(&wrong)).await;
        assert_eq!(
            refused.err().map(|e| e.code),
            Some(ErrorCode::Forbidden),
            "a wrong secret is refused"
        );
    }
}

#[tokio::test]
async fn gat_027_a_request_first_sent_before_the_switch_is_recognised_after_it() {
    let db = TestDb::at(BEFORE).await;
    let b = business(&db).await;
    before_the_switch(&db, &b).await;
    upgrade(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();

    let again = g
        .run(
            "account.add",
            &request(json!({"code": "LOC-BUGIS", "name": "LOC-BUGIS", "kind": "quantity"})),
            Some("LOC-BUGIS"),
            false,
        )
        .await;
    assert!(again.is_ok(), "{again:?}");
    assert!(
        again.is_replayed(),
        "the stored answer, marked as replayed: {again:?}"
    );
    assert_eq!(digests(&db).await.len(), 3, "nothing written");

    let other = g
        .run(
            "account.add",
            &request(json!({"code": "LOC-BUGIS", "name": "Somewhere else", "kind": "quantity"})),
            Some("LOC-BUGIS"),
            false,
        )
        .await;
    assert_eq!(
        other.error_body().map(|e| e.code),
        Some(ErrorCode::Conflict),
        "the same key with other inputs: {other:?}"
    );
}

fn token_body(token: &str) -> Value {
    let hex = token.strip_prefix("tqs1.").expect("a state token");
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    serde_json::from_slice(&bytes).unwrap()
}

fn token_of(body: &Value) -> String {
    let bytes = serde_json::to_vec(body).unwrap();
    format!(
        "tqs1.{}",
        bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )
}

#[tokio::test]
async fn gat_028_a_token_without_its_algorithm_is_a_stale_preview() {
    let db = TestDb::fresh().await;
    business(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    let inputs = json!({"code": "LOC-BUGIS", "name": "LOC-BUGIS", "kind": "quantity"});
    let preview = g
        .run("account.add", &request(inputs.clone()), None, true)
        .await;
    assert!(preview.is_ok(), "{preview:?}");
    let token = preview
        .state_token()
        .expect("a preview has a token")
        .to_string();
    let mut body = token_body(&token);
    assert_eq!(body["a"], "sha512", "the token names its algorithm: {body}");

    body.as_object_mut().unwrap().remove("a");
    let mut old = request(inputs);
    old.state_token = Some(token_of(&body));
    let commit = g.run("account.add", &old, Some("k-old-token"), false).await;
    assert_eq!(
        commit.error_body().map(|e| e.code),
        Some(ErrorCode::Conflict),
        "a token without its algorithm is a stale preview: {commit:?}"
    );
}

/// The last migration before an event's hash covered all of it and what it wrote (form 3, M8).
const BEFORE_FORM_3: i64 = 81;

/// A chain with every form there has been: two events of SHA-256, two of SHA-512 as the releases until M8 wrote them, two of
/// this release.
async fn every_form() -> (TestDb, Gate) {
    let db = TestDb::at(BEFORE).await;
    let b = business(&db).await;
    for code in ["LOC-A", "LOC-B"] {
        old_event(
            &db,
            &b,
            "account.add",
            json!({"code": code}),
            json!({}),
            code,
        )
        .await;
    }
    migrate_to(&db.owner, BEFORE_FORM_3).await.unwrap();
    for code in ["LOC-C", "LOC-D"] {
        old_event_of_sha512(&db, &b, code).await;
    }
    upgrade(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    after_the_switch(&g).await;
    (db, g)
}

/// An event as the releases between the switch to SHA-512 and form 3 wrote it, with a reason, a source and a digest in the plain.
async fn old_event_of_sha512(db: &TestDb, business: &str, key: &str) {
    let mut tx = db.app.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let inputs = json!({"code": key, "name": key, "kind": "quantity"});
    let digest: String =
        sqlx::query_scalar("select encode(sha512(convert_to($1::jsonb::text, 'UTF8')), 'hex')")
            .bind(&inputs)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    let event = json!({
        "command": "account.add", "inputs": inputs, "result": {}, "actor": "owner", "reason": "a new shelf",
        "source": {"kind": "till", "ref": "T-1"}, "idempotency_key": key, "correlation_id": format!("c-{key}"),
        "inputs_digest": digest,
    });
    sqlx::query("select kernel.append_event($1)")
        .bind(&event)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// One chain through three forms: it verifies, each event keeps the hash it was given, and the answer says in words that the
/// books of the first four are not covered. A key of each age is still known.
#[tokio::test]
async fn a_chain_of_every_form_verifies_and_says_what_it_covers() {
    let (db, g) = every_form().await;
    let forms: Vec<(i64, String, Option<i16>)> =
        sqlx::query_as("select seq, hash_alg, form from kernel.event order by seq")
            .fetch_all(&db.owner)
            .await
            .unwrap();
    let expected = [
        ("sha256", None),
        ("sha256", None),
        ("sha512", None),
        ("sha512", None),
        ("sha512", Some(3)),
        ("sha512", Some(3)),
    ];
    for ((seq, alg, form), wanted) in forms.iter().zip(expected) {
        assert_eq!((alg.as_str(), *form), wanted, "event {seq}");
    }
    let said = verify(&g).await;
    assert_eq!(
        (&said["ok"], &said["events"], &said["covered_from"]),
        (&json!(true), &json!(6), &json!(5)),
        "{said}"
    );
    let note = said["note"].as_str().unwrap();
    assert!(
        note.contains("events 1 to 4") && note.contains("is not found"),
        "{note}"
    );
    // a reason of before may be changed unseen, as the note says; one of now may not
    tamper(
        &db,
        "update kernel.event set reason = 'something else' where seq = 3",
    )
    .await;
    assert_eq!(verify(&g).await["ok"], true);
    for (key, name, code) in [
        ("LOC-C", "LOC-C", None),
        ("LOC-C", "Another", Some(ErrorCode::Conflict)),
    ] {
        let inputs = json!({"code": key, "name": name, "kind": "quantity"});
        let reply = g
            .run("account.add", &request(inputs), Some(key), false)
            .await;
        assert_eq!(
            reply.error_body().map(|e| e.code),
            code,
            "{name}: {reply:?}"
        );
    }
}

/// A form is never taken back: each older one after a newer is a fault, though its hash fits.
#[tokio::test]
async fn a_form_is_never_taken_back() {
    // the last event of a database of its own, rewritten whole as an older release would have written it
    let body = "encode(e.prev_hash, 'hex') || '|' || e.seq || '|' || e.id || '|' || e.command || '|' || e.inputs::text || '|' \
                || e.result::text || '|' || e.actor_id || '|' || e.idempotency_key || coalesce('|' || e.on_behalf_of, '') \
                || coalesce('|approved:' || e.approved_by, '')";
    let bare = "form = null, reason_salt = null, reason_digest = null, inputs_salt = null, wrote_digest = null, inputs_digest = null";
    for (label, seq, hash) in [
        (
            "sha512",
            6,
            format!("sha512(convert_to({body} || '|alg:sha512', 'UTF8'))"),
        ),
        ("sha256", 6, format!("sha256(convert_to({body}, 'UTF8'))")),
    ] {
        let (db, g) = every_form().await;
        let sql = format!(
            "update kernel.event e set {bare}, hash_alg = '{label}', hash = {hash} where e.seq = {seq}"
        );
        tamper(&db, Box::leak(sql.into_boxed_str())).await;
        let said = verify(&g).await;
        assert_eq!(
            (&said["ok"], &said["at"]),
            (&json!(false), &json!(seq)),
            "{label}: {said}"
        );
        assert!(
            said["problem"]
                .as_str()
                .unwrap()
                .contains("older algorithm or form"),
            "{said}"
        );
    }
}

/// A customer as an earlier release recorded one: the party by the kernel's function of that time, then its event, with the
/// digest of the inputs in the plain and, when there was one, a reason.
async fn old_customer(
    db: &TestDb,
    business: &str,
    alg: &str,
    code: &str,
    phone: &str,
    reason: Option<&str>,
) {
    let mut tx = db.app.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let inputs = json!({"code": code, "kind": "person", "name": format!("Zoe {code}"), "phone": phone, "roles": ["customer"]});
    sqlx::query("select kernel.add_record('party', $1)")
        .bind(&inputs)
        .execute(&mut *tx)
        .await
        .unwrap();
    let digest: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "select encode({alg}(convert_to($1::jsonb::text, 'UTF8')), 'hex')"
    )))
    .bind(&inputs)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let event = json!({
        "command": "party.add", "inputs": {"code": code}, "result": {}, "actor": "owner", "reason": reason,
        "idempotency_key": code, "correlation_id": format!("c-{code}"), "inputs_digest": digest,
    });
    sqlx::query("select kernel.append_event($1)")
        .bind(&event)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

/// Whoever was recorded by an earlier release can be erased by this one, whatever reason their event was given: one that says
/// nothing of them stays, one that names them goes, and the plain digest goes in each case. The chain still verifies.
#[tokio::test]
async fn a_customer_of_an_earlier_release_can_be_erased() {
    let db = TestDb::at(BEFORE).await;
    let b = business(&db).await;
    let reasons = [
        Some("moved here from Penang"),
        Some("call 8111 2230 first"),
        None,
    ];
    let mut customers = Vec::new();
    for (alg, letter) in [("sha256", "A"), ("sha512", "B")] {
        if alg == "sha512" {
            migrate_to(&db.owner, BEFORE_FORM_3).await.unwrap();
        }
        for (n, reason) in reasons.iter().enumerate() {
            let code = format!("P-{letter}{n}");
            // the reason that names them holds the phone of that one
            let phone = if n == 1 {
                format!("8111 22{letter_no}0", letter_no = 3 + customers.len() / 3)
            } else {
                format!("9000 00{letter}{n}")
                    .replace('A', "1")
                    .replace('B', "2")
            };
            let reason = reason.map(|text| text.replace("8111 2230", &phone));
            old_customer(&db, &b, alg, &code, &phone, reason.as_deref()).await;
            customers.push((code, reason, n));
        }
    }
    upgrade(&db).await;
    let g = Gate::open(db.app.clone()).await.unwrap();
    for (code, reason, n) in &customers {
        let mut erasure = request(json!({"code": code}));
        erasure.reason = Some("their request".into());
        let reply = g
            .run(
                "party.redact",
                &erasure,
                Some(&format!("erase-{code}")),
                false,
            )
            .await;
        assert!(reply.is_ok(), "{code}, reason {reason:?}: {reply:?}");
        let (digest, left): (Option<String>, Option<String>) = sqlx::query_as(
            "select inputs_digest, reason from kernel.event where idempotency_key = $1",
        )
        .bind(code)
        .fetch_one(&db.owner)
        .await
        .unwrap();
        assert_eq!(digest, None, "{code}: a guess can be tried against it");
        let stays = if *n == 1 { None } else { reason.clone() };
        assert_eq!(left, stays, "{code}");
    }
    let said = verify(&g).await;
    assert_eq!(said["ok"], true, "{said}");
}

/// The first migration that has documents.
const FIRST_DOCUMENTS: i64 = 8;

/// The books of the first release that had documents pass the look from their own side: every way of making a document wrote its
/// first status from then on, and each move since. A sound shop gets no alarm in the night after its upgrade.
#[tokio::test]
async fn documents_from_the_first_release_that_had_them_verify() {
    let db = TestDb::at(FIRST_DOCUMENTS).await;
    let b = business(&db).await;
    let step = async |command: &str, sql: &'static str, given: Value, key: &str| {
        let mut tx = db.app.begin().await.unwrap();
        sqlx::query("select set_config('ledger.business_id', $1, true)")
            .bind(&b)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query(sql)
            .bind(&given)
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|problem| panic!("{key}: {problem}"));
        let event = json!({"command": command, "inputs": given, "result": {}, "actor": "owner", "idempotency_key": key,
                           "correlation_id": format!("c-{key}")});
        sqlx::query("select kernel.append_event($1)")
            .bind(&event)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    };
    for code in ["CASH", "SALES"] {
        let account = json!({"code": code, "name": code, "kind": "money", "currency": "SGD", "allow_negative": true});
        step(
            "account.add",
            "select kernel.add_record('account', $1)",
            account,
            code,
        )
        .await;
    }
    let lines = json!([{"account": "CASH", "amount_minor": 100, "currency": "SGD"},
                       {"account": "SALES", "amount_minor": -100, "currency": "SGD"}]);
    let post = "select kernel.post_entry($1)";
    step(
        "journal.post",
        post,
        json!({"kind": "money", "lines": lines}),
        "j1",
    )
    .await;
    let hold = json!({"kind": "money", "pending": true, "lines": lines});
    for key in ["h1", "h2"] {
        step("journal.post", post, hold.clone(), key).await;
    }
    step(
        "hold.post",
        "select kernel.resolve_hold($1)",
        json!({"hold": "h1", "action": "post"}),
        "h1p",
    )
    .await;
    step(
        "hold.void",
        "select kernel.resolve_hold($1)",
        json!({"hold": "h2", "action": "void"}),
        "h2v",
    )
    .await;
    upgrade(&db).await;
    let documents: i64 = sqlx::query_scalar("select count(*) from kernel.document")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(documents, 3);
    let g = Gate::open(db.app.clone()).await.unwrap();
    let said = verify(&g).await;
    assert_eq!(said["ok"], true, "{said}");
    assert!(
        said["note"].as_str().unwrap().contains("events 1 to 7"),
        "{said}"
    );
}
