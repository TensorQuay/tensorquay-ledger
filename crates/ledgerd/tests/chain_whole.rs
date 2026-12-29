//! The audit chain covers the whole event and the books it wrote (milestone M8). Written before the code. Whoever changes the
//! database directly is found out by `audit verify` and by the night's verification: a line's amount or day, a row gone, one
//! put in, and every column of an event.
//!
//! As these tests use it:
//!   kernel.verify_chain(business)  {ok: true, events, latest_hash, covered_from, note?} or {ok: false, at?, problem, table?, row?}
//!   party.redact                   its event names the events it emptied, by number: `reasons_blanked`, `digests_emptied`
//!
//! A change behind the ledger's back is made as the database's administrator, with triggers and foreign keys off, in a
//! transaction that is taken back: the chain is asked inside it.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings, connect};
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use std::process::Command;
use std::sync::Arc;

const PACKS: [&str; 5] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
    "domain/stock-1.1.toml",
    "domain/sales-1.1.toml",
    "domain/customers-1.1.toml",
];

/// The tables an event writes the books in.
const BOOKS: [&str; 8] = [
    "entry",
    "entry_line",
    "line_custom",
    "document",
    "document_line",
    "document_link",
    "document_status",
    "purchase_invoice",
];

fn who(actor: &str) -> Principal {
    let (code, person) = match actor.split_once(" for ") {
        Some((agent, person)) => (agent, Some(person.to_string())),
        None => (actor, None),
    };
    Principal {
        actor: code.into(),
        kind: if person.is_some() { "agent" } else { "person" }.into(),
        on_behalf_of: person,
    }
}

async fn run_because(
    g: &Gate,
    actor: &str,
    command: &str,
    inputs: Value,
    key: &str,
    reason: Option<&str>,
) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: reason.map(str::to_string),
        source: Some(ledger_api::Source {
            kind: "till".into(),
            reference: "T-1".into(),
        }),
        state_token: None,
    };
    ledger_services::run_as(g, &who(actor), command, &request, Some(key), false).await
}

async fn ok(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run_because(g, actor, command, inputs, key, Some("the day's work")).await;
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

struct Shop {
    db: TestDb,
    g: Gate,
    admin: PgPool,
}

const AGENT: &str = "mei-office for mei";

/// A shop that has done one of everything the books hold: goods received, a journal with a field of the shop's own on its
/// line, a sale to a customer, a refund that links to it, a hold and its posting, and a customer changed by an agent.
async fn shop() -> Shop {
    let db = support::fresh().await;
    let init = Command::new(
        // the measurement below runs two builds side by side, each with its own program
        std::env::var("BENCH_LEDGERD").unwrap_or_else(|_| env!("CARGO_BIN_EXE_ledgerd").into()),
    )
    .args([
        "init",
        "--business",
        "Bugis Shoes",
        "--time-zone",
        "Asia/Singapore",
    ])
    .env_clear()
    .envs(db.env(Role::Owner))
    .output()
    .unwrap();
    assert!(init.status.success());
    let modules = Arc::new(support::all_modules());
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules.clone());
    for path in PACKS {
        let text =
            std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
                .unwrap();
        let outcome = install(&installer, &Manifest::parse(&text).unwrap(), false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules);
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.receivable_account", "RECEIVABLE"),
        ("tax.rounding", "line"),
    ] {
        ok(
            &g,
            "owner",
            "setting.set",
            json!({"code": code, "value": value}),
            &format!("set-{code}"),
        )
        .await;
    }
    for (command, inputs, key) in [
        (
            "location.add",
            json!({"code": "LOC-BUGIS", "name": "Bugis", "kind": "shop"}),
            "loc",
        ),
        (
            "item.add",
            json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38"}]}),
            "shoe",
        ),
        (
            "field.add",
            json!({"record_type": "line", "name": "channel", "data_type": "text"}),
            "f",
        ),
        ("actor.add", json!({"code": "mei", "kind": "person"}), "mei"),
        (
            "role.grant",
            json!({"actor": "mei", "role": "manager", "units": ["ROOT"]}),
            "g-mei",
        ),
        (
            "actor.add",
            json!({"code": "mei-office", "kind": "agent", "for": "mei"}),
            "mo",
        ),
        (
            "role.grant",
            json!({"actor": "mei-office", "role": "back-office-agent", "units": ["ROOT"]}),
            "g-mo",
        ),
        (
            "party.add",
            json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]}),
            "sup",
        ),
        (
            "customer.add",
            json!({"code": "P-0001", "kind": "person", "name": "Zoe Koh", "phone": "+65 8111 2233"}),
            "zoe",
        ),
        (
            "stock.receive",
            json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
            "lines": [{"sku": "SHOE-38", "quantity": "20", "unit_cost": "26.00"}]}),
            "r0",
        ),
        (
            "stock.invoice",
            json!({"receipt": "GR-000001", "invoice": "INV-412", "invoiced_on": "2024-01-05"}),
            "b0",
        ),
        (
            "journal.post",
            json!({"kind": "money", "lines": [
            {"account": "CASH", "amount_minor": 50000, "currency": "SGD", "channel": "web"},
            {"account": "SALES", "amount_minor": -50000, "currency": "SGD"}]}),
            "j1",
        ),
        (
            "sale.record",
            json!({"location": "LOC-BUGIS", "party": "P-0001",
            "lines": [{"sku": "SHOE-38", "quantity": "2", "unit_price": "59.00", "tax_code": "SR"}],
            "payments": [{"method": "cash", "amount": "118.00"}]}),
            "s1",
        ),
        (
            "refund.record",
            json!({"of": "S-000001", "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
            "payments": [{"method": "cash", "amount": "59.00"}]}),
            "rf1",
        ),
        (
            "journal.post",
            json!({"kind": "money", "pending": true, "expires_at": "2083-01-01T00:00:00+08:00", "lines": [
            {"account": "CASH", "amount_minor": -100, "currency": "SGD"},
            {"account": "SALES", "amount_minor": 100, "currency": "SGD"}]}),
            "h1",
        ),
        ("hold.post", json!({"hold": "h1"}), "h1p"),
    ] {
        ok(&g, "owner", command, inputs, key).await;
    }
    ok(
        &g,
        AGENT,
        "party.update",
        json!({"code": "P-0001", "email": "zoe@example.com"}),
        "by-agent",
    )
    .await;
    let values = db.env(Role::Admin);
    let settings = Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    let admin = connect(&settings, 2).await.unwrap();
    Shop { db, g, admin }
}

impl Shop {
    async fn done(self) {
        self.admin.close().await;
        self.db.drop().await;
    }

    /// What `verify` says after these changes made straight to the tables, which are then taken back.
    async fn after(&self, changes: &[String]) -> Value {
        let mut tx = behind(&self.admin).await;
        for sql in changes {
            sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
                .execute(&mut *tx)
                .await
                .unwrap_or_else(|problem| panic!("{sql}: {problem}"));
        }
        let said = asked(&mut tx).await;
        tx.rollback().await.unwrap();
        said
    }

    /// The number of the event under a key.
    async fn seq(&self, key: &str) -> i64 {
        sqlx::query_scalar("select seq from kernel.event where idempotency_key = $1")
            .bind(key)
            .fetch_one(&self.db.owner)
            .await
            .unwrap()
    }
}

/// A transaction of somebody who has the database: triggers and foreign keys are off.
async fn behind(admin: &PgPool) -> Transaction<'static, Postgres> {
    let mut tx = admin.begin().await.unwrap();
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

async fn asked(tx: &mut Transaction<'static, Postgres>) -> Value {
    sqlx::query_scalar(
        "select kernel.verify_chain(id) from foundation.business order by created_at limit 1",
    )
    .fetch_one(&mut **tx)
    .await
    .unwrap()
}

fn of(key: &str) -> String {
    format!("(select id from kernel.event where idempotency_key = '{key}')")
}

fn entry_of(key: &str) -> String {
    format!(
        "(select id from kernel.entry where event_id = {} order by id limit 1)",
        of(key)
    )
}

/// Somebody with the database turns S$500.00 into S$400.00, in the entry and in the balances alike: the sums agree, and the
/// chain says which event is not what it was.
#[tokio::test]
async fn an_amount_changed_in_the_books_and_the_balances_is_found() {
    let s = shop().await;
    let sound = s.after(&[]).await;
    assert_eq!(sound["ok"], true, "{sound}");
    let changes = [
        format!("update kernel.entry_line set amount_minor = amount_minor * 4 / 5 where entry_id = {}", entry_of("j1")),
        "update kernel.balance b set amount_posted_minor = amount_posted_minor + case a.code when 'CASH' then -10000 else 10000 end \
           from kernel.account a where a.id = b.account_id and a.code in ('CASH', 'SALES') and b.currency is not null"
            .to_string(),
    ];
    let mut tx = behind(&s.admin).await;
    for sql in &changes {
        sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    let differences: Value =
        sqlx::query_scalar("select kernel.reconcile(id) from foundation.business limit 1")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    let said = asked(&mut tx).await;
    tx.rollback().await.unwrap();
    assert!(
        !differences.to_string().contains("CASH"),
        "the sums agree: {differences}"
    );
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["at"], s.seq("j1").await, "{said}");
    assert!(
        said["problem"].as_str().unwrap().contains("what it wrote"),
        "{said}"
    );
    s.done().await;
}

/// Somebody with the database moves the day of a supplier's tax invoice, and its tax into another quarter: the chain names the event.
#[tokio::test]
async fn the_day_of_a_tax_invoice_moved_is_found() {
    let s = shop().await;
    let sound = s.after(&[]).await;
    assert_eq!(sound["ok"], true, "{sound}");
    let said = s
        .after(&["update kernel.purchase_invoice set day = day + 90".to_string()])
        .await;
    assert_eq!(said["ok"], false, "{said}");
    assert_eq!(said["at"], s.seq("b0").await, "{said}");
    s.done().await;
}

/// The digest took a table more. An event that wrote nothing in it has the digest it had: a shop of before is as sound as it was.
#[tokio::test]
async fn an_event_without_a_tax_invoice_keeps_its_digest() {
    let s = shop().await;
    let before = std::fs::read_to_string(format!(
        "{}/../../migrations/0082_the_chain_whole.sql",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let from = before.find("create function kernel.wrote(").unwrap();
    let to = from + before[from..].find("\n$$;").unwrap() + 4;
    let before = before[from..to].replacen("kernel.wrote(", "kernel.wrote_before(", 1);
    sqlx::query(sqlx::AssertSqlSafe(before))
        .execute(&s.db.owner)
        .await
        .unwrap();
    let other: Vec<String> = sqlx::query_scalar(
        "select idempotency_key from kernel.event where kernel.wrote(business_id, id) <> kernel.wrote_before(business_id, id)",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(other, ["b0"]);
    s.done().await;
}

/// A row that is gone, or put in under an event that is long written, is found at that event.
#[tokio::test]
async fn a_row_gone_or_put_in_is_found_at_its_event() {
    let s = shop().await;
    let j1 = entry_of("j1");
    for (what, sql, key) in [
        (
            "a line gone",
            format!("delete from kernel.entry_line where entry_id = {j1} and line_no = 2"),
            "j1",
        ),
        (
            "a line put in",
            format!(
                "insert into kernel.entry_line select business_id, entry_id, 3, account_id, variant_id, quantity, \
            amount_minor, currency, party_id, org_unit_id, dims, values_variant_id, values_quantity from kernel.entry_line \
            where entry_id = {j1} and line_no = 1"
            ),
            "j1",
        ),
        (
            "a line's own field gone",
            format!("delete from kernel.line_custom where entry_id = {j1}"),
            "j1",
        ),
        (
            "an entry put in",
            format!(
                "insert into kernel.entry (business_id, event_id, kind, phase, effective_at, org_unit_id) \
            select business_id, event_id, kind, phase, effective_at, org_unit_id from kernel.entry where id = {j1}"
            ),
            "j1",
        ),
        (
            "a sale's line gone",
            format!(
                "delete from kernel.document_line where document_id in \
            (select id from kernel.document where created_event_id = {})",
                of("s1")
            ),
            "s1",
        ),
        (
            "a refund's link gone",
            "delete from kernel.document_link".to_string(),
            "rf1",
        ),
        (
            "a status gone",
            format!(
                "delete from kernel.document_status where event_id = {}",
                of("s1")
            ),
            "s1",
        ),
        (
            // the document's own status goes with it, so that the two agree
            "a status changed, and the document's alike",
            format!(
                "with changed as (update kernel.document_status set status = 'draft' where event_id = {0} returning document_id) \
                 update kernel.document set status = 'draft' where id in (select document_id from changed)",
                of("s1")
            ),
            "s1",
        ),
        (
            // under the receipt's own event, which wrote none
            "a tax invoice put in",
            format!(
                "insert into kernel.purchase_invoice (business_id, document_id, nth, number, day, event_id) \
            select business_id, document_id, 2, number, day + 90, {} from kernel.purchase_invoice",
                of("r0")
            ),
            "r0",
        ),
        (
            "a document put in",
            format!(
                "insert into kernel.document (business_id, doc_type, number, status, effective_at, \
            created_event_id, org_unit_id) select business_id, 'journal', 'J-999999', 'posted', effective_at, created_event_id, \
            org_unit_id from kernel.document where created_event_id = {}",
                of("s1")
            ),
            "s1",
        ),
    ] {
        let said = s.after(&[sql]).await;
        assert_eq!(said["ok"], false, "{what}: {said}");
        assert_eq!(said["at"], s.seq(key).await, "{what}: {said}");
    }
    s.done().await;
}

/// The value another value of the same type has, whatever it is now.
fn another(data_type: &str, column: &str) -> String {
    match data_type {
        "uuid" => "gen_random_uuid()".to_string(),
        "text" => format!("coalesce({column}, '') || 'x'"),
        // far off: a number next to it may be taken
        "bigint" | "integer" => format!("coalesce({column}, 0) + 100000"),
        "smallint" => format!("coalesce({column}, 0) + 1"),
        "numeric" => format!("coalesce({column}, 0) + 0.0001"),
        "jsonb" => format!("coalesce({column}, '{{}}') || '{{\"x\": 1}}'"),
        "date" => format!("coalesce({column}, '2026-01-01') + 1"),
        "bytea" => format!("sha512(coalesce({column}, ''))"),
        "timestamp with time zone" => {
            format!("coalesce({column}, '2026-01-01') + interval '1 microsecond'")
        }
        "boolean" => format!("not coalesce({column}, false)"),
        other => panic!("{column}: a type this test does not know, {other}"),
    }
}

/// Every column but the business of a table, from the catalogue: a column that comes later is asked too.
async fn columns(db: &TestDb, table: &str) -> Vec<(String, String)> {
    sqlx::query_as(
        "select column_name::text, data_type::text from information_schema.columns \
          where table_schema = 'kernel' and table_name = $1 and column_name <> 'business_id' order by ordinal_position",
    )
    .bind(table)
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// What stands in the way of a wrong value: the checks and the rules of nullness of a table. Its owner lifts them.
async fn without_checks(db: &TestDb, table: &str) -> Vec<String> {
    sqlx::query_scalar(
        "select format('alter table kernel.%I drop constraint %I', $1, conname) from pg_constraint \
          where conrelid = ('kernel.' || $1)::regclass and contype = 'c'",
    )
    .bind(table)
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// Every column of every table of the books, one after the other, in one row: each change is found. The columns are read from
/// the catalogue, so one that is added later fails here until somebody decides about it.
#[tokio::test]
async fn every_column_an_event_wrote_is_covered() {
    let s = shop().await;
    let mut unseen = Vec::new();
    for table in BOOKS {
        let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "select count(*) from kernel.{table}"
        )))
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
        assert!(rows > 0, "the shop has a row in {table}");
        let lifted = without_checks(&s.db, table).await;
        for (column, kind) in columns(&s.db, table).await {
            let mut changes = lifted.clone();
            changes.push(format!(
                "update kernel.{table} set {column} = {} where ctid = (select max(ctid) from kernel.{table})",
                another(&kind, &column)
            ));
            let said = s.after(&changes).await;
            if said["ok"] != false {
                unseen.push(format!("{table}.{column}"));
            }
        }
    }
    assert!(unseen.is_empty(), "changed, and nobody noticed: {unseen:?}");
    s.done().await;
}

/// The same for the event itself, in an event that has a value in each: the reason, the source and the time too.
#[tokio::test]
async fn every_column_of_an_event_is_covered() {
    let s = shop().await;
    let lifted = without_checks(&s.db, "event").await;
    let mut unseen = Vec::new();
    for (column, kind) in columns(&s.db, "event").await {
        // the plain digest this salt belongs to is kept nowhere, so nothing can tell a changed one. It books nothing and hides
        // nothing: the same request sent again would be answered as a conflict
        if column == "inputs_salt" {
            continue;
        }
        for key in ["s1", "by-agent"] {
            let mut changes = lifted.clone();
            changes.push(format!(
                "update kernel.event set {column} = {} where idempotency_key = '{key}'",
                another(&kind, &column)
            ));
            let said = s.after(&changes).await;
            if said["ok"] != false {
                unseen.push(format!("{column} of {key}"));
            }
        }
    }
    for column in ["reason", "source"] {
        let gone = format!("update kernel.event set {column} = null where idempotency_key = 's1'");
        if s.after(&[gone]).await["ok"] != false {
            unseen.push(format!("{column} gone"));
        }
    }
    assert!(unseen.is_empty(), "changed, and nobody noticed: {unseen:?}");
    s.done().await;
}

/// What an agent did for a person can't be made its own by moving the person into the key: each part of an event is hashed
/// with its name and its length.
#[tokio::test]
async fn nothing_moves_from_one_part_of_an_event_into_the_next() {
    let s = shop().await;
    let moved = "update kernel.event set idempotency_key = idempotency_key || '|' || on_behalf_of, on_behalf_of = null \
                  where idempotency_key = 'by-agent'";
    let said = s.after(&[moved.to_string()]).await;
    assert_eq!(said["ok"], false, "{said}");
    s.done().await;
}

/// The books of one business can't be shown as another's.
#[tokio::test]
async fn a_chain_belongs_to_its_business() {
    let s = shop().await;
    let mut tx = behind(&s.admin).await;
    let other: String = sqlx::query_scalar(
        "insert into foundation.business (name, time_zone) values ('Other', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    // the events with all their books, so that only the business itself is another
    for table in BOOKS.into_iter().chain(["event"]) {
        let moved = sqlx::query(sqlx::AssertSqlSafe(format!(
            "update kernel.{table} set business_id = '{other}'"
        )))
        .execute(&mut *tx)
        .await
        .unwrap();
        assert!(moved.rows_affected() > 0, "{table}");
    }
    let said: Value = sqlx::query_scalar("select kernel.verify_chain($1::uuid)")
        .bind(&other)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(said["ok"], false, "{said}");
    s.done().await;
}

/// Rows that belong to no event are looked for from the other side: whoever goes from the events to their rows never sees them.
#[tokio::test]
async fn a_row_that_belongs_to_no_event_is_found() {
    let s = shop().await;
    let ghost = "'00000000-0000-7000-8000-00000000dead'::uuid";
    let j1 = entry_of("j1");
    // an entry with its two lines under an event that is none, and the balances changed to fit
    let whole = vec![
        format!("insert into kernel.entry (business_id, id, event_id, kind, phase, effective_at, org_unit_id) \
            select business_id, {ghost}, {ghost}, kind, phase, effective_at, org_unit_id from kernel.entry where id = {j1}"),
        format!("insert into kernel.entry_line select business_id, {ghost}, line_no, account_id, variant_id, quantity, amount_minor, \
            currency, party_id, org_unit_id, dims, values_variant_id, values_quantity from kernel.entry_line where entry_id = {j1}"),
        "update kernel.balance b set amount_posted_minor = amount_posted_minor + case a.code when 'CASH' then 50000 else -50000 end \
           from kernel.account a where a.id = b.account_id and a.code in ('CASH', 'SALES') and b.currency is not null"
            .to_string(),
    ];
    let said = s.after(&whole).await;
    assert_eq!(
        (&said["ok"], &said["table"]),
        (&json!(false), &json!("entry")),
        "{said}"
    );
    assert!(
        said["problem"]
            .as_str()
            .unwrap()
            .contains("belongs to no event"),
        "{said}"
    );
    for (table, sql) in [
        (
            "entry_line",
            format!(
                "insert into kernel.entry_line select business_id, {ghost}, line_no, account_id, variant_id, quantity, \
            amount_minor, currency, party_id, org_unit_id, dims, values_variant_id, values_quantity from kernel.entry_line \
            where entry_id = {j1}"
            ),
        ),
        (
            "line_custom",
            format!(
                "insert into kernel.line_custom select business_id, {ghost}, line_no, custom, {ghost} \
            from kernel.line_custom"
            ),
        ),
        (
            // on a line that is there
            "line_custom",
            format!(
                "insert into kernel.line_custom select business_id, entry_id, 2, custom, {ghost} from kernel.line_custom \
            where entry_id = {j1}"
            ),
        ),
        (
            "document",
            format!(
                "insert into kernel.document (business_id, doc_type, number, status, effective_at, created_event_id, \
            org_unit_id) select business_id, 'journal', 'J-999999', 'posted', effective_at, {ghost}, org_unit_id \
            from kernel.document where created_event_id = {}",
                of("s1")
            ),
        ),
        (
            "document_line",
            format!(
                "insert into kernel.document_line (business_id, document_id, line_no) \
            select id, {ghost}, 1 from foundation.business"
            ),
        ),
        (
            "document_link",
            format!(
                "insert into kernel.document_link (business_id, from_document_id, to_document_id, kind, event_id) \
            select business_id, to_document_id, from_document_id, kind, {ghost} from kernel.document_link"
            ),
        ),
        (
            "purchase_invoice",
            format!(
                "insert into kernel.purchase_invoice (business_id, document_id, nth, number, day, event_id) \
            select business_id, document_id, 2, number, day, {ghost} from kernel.purchase_invoice"
            ),
        ),
        (
            "document_status",
            format!(
                "insert into kernel.document_status (business_id, document_id, seq, status, event_id) \
            select business_id, document_id, 9, status, {ghost} from kernel.document_status where event_id = {}",
                of("s1")
            ),
        ),
    ] {
        let said = s.after(&[sql]).await;
        assert_eq!(
            (&said["ok"], &said["table"]),
            (&json!(false), &json!(table)),
            "{table}: {said}"
        );
        // in the words of what it is: a document without an event has no status either, which is another thing to say
        assert!(
            said["problem"].as_str().unwrap().contains("belong"),
            "{table}: {said}"
        );
    }
    s.done().await;
}

/// The event is the last thing its transaction writes: a row after it would stand outside what the event says it wrote.
#[tokio::test]
async fn nothing_is_written_after_the_event() {
    let s = shop().await;
    let mut tx = s.db.app.begin().await.unwrap();
    let business: String = sqlx::query_scalar("select id::text from foundation.business")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(&business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let entry = json!({"kind": "money", "lines": [{"account": "CASH", "amount_minor": 1, "currency": "SGD"},
                                                  {"account": "SALES", "amount_minor": -1, "currency": "SGD"}]});
    let event = json!({"command": "journal.post", "inputs": {}, "result": {}, "actor": "owner", "idempotency_key": "late",
                       "correlation_id": "c-late"});
    for (sql, given) in [
        ("select kernel.post_entry($1)", &entry),
        ("select kernel.append_event($1)", &event),
    ] {
        sqlx::query(sql)
            .bind(given)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    let late = sqlx::query("select kernel.post_entry($1)")
        .bind(&entry)
        .execute(&mut *tx)
        .await;
    assert!(late.is_err(), "an entry after the event");
    assert!(late.unwrap_err().to_string().contains("already written"));
    tx.rollback().await.unwrap();
    s.done().await;
}

/// Whether a digest of these texts stands in any column of any table: what somebody with the database can try a guess against.
async fn kept_digests(db: &TestDb, guesses: &[Value]) -> Vec<String> {
    let mut wanted = Vec::new();
    for guess in guesses {
        for algorithm in ["sha256", "sha512"] {
            let digest: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "select encode({algorithm}(convert_to($1::jsonb::text, 'UTF8')), 'hex')"
            )))
            .bind(guess)
            .fetch_one(&db.owner)
            .await
            .unwrap();
            wanted.push(digest);
        }
    }
    let wanted: Vec<&str> = wanted.iter().map(String::as_str).collect();
    support::left_of(db, &wanted)
        .await
        .into_iter()
        .map(|place| format!("{place:?}"))
        .collect()
}

/// After an erasure nobody can try out who it was: no digest of what was sent about her is kept in the plain, and the salts of
/// the others are gone. The chain still verifies, a key sent again is still answered, and nobody else's events are touched.
#[tokio::test]
async fn an_erasure_leaves_no_digest_to_try_a_guess_against() {
    let s = shop().await;
    let sent =
        json!({"code": "P-0001", "kind": "person", "name": "Zoe Koh", "phone": "+65 8111 2233"});
    let twice_sent = sent.clone();
    let mail = json!({"code": "P-0001", "email": "zoe@example.com"});
    // a refusal kept under its key, and a request an agent made about her, which waits
    let twice = run_because(&s.g, "owner", "customer.add", sent.clone(), "again", None).await;
    assert!(!twice.is_ok(), "{twice:?}");
    ok(
        &s.g,
        "owner",
        "rule.set",
        json!({"code": "agents-ask", "applies_to": "group:customers", "effect": "approval",
        "condition": "true", "roles": ["back-office-agent"]}),
        "rule",
    )
    .await;
    // and one for a customer nobody made, with her phone in it
    let never = json!({"code": "P-0009", "kind": "person", "name": "Z", "phone": "81112233"});
    let held = run_because(&s.g, AGENT, "customer.add", never.clone(), "never", None).await;
    assert_eq!(
        held.error_body().map(|e| e.code),
        Some(ErrorCode::NeedsApproval),
        "{held:?}"
    );
    let waits = json!({"party": "P-0001", "body": "call 8111 2233"});
    let held = run_because(&s.g, AGENT, "note.add", waits.clone(), "held", None).await;
    assert_eq!(
        held.error_body().map(|e| e.code),
        Some(ErrorCode::NeedsApproval),
        "{held:?}"
    );

    let reply = run_because(
        &s.g,
        "owner",
        "party.redact",
        json!({"code": "P-0001"}),
        "erase",
        Some("their request"),
    )
    .await;
    assert!(reply.is_ok(), "{reply:?}");
    let left = kept_digests(&s.db, &[sent.clone(), mail, waits, never]).await;
    assert!(left.is_empty(), "a guess can be tried against: {left:?}");

    let said = s.after(&[]).await;
    assert_eq!(said["ok"], true, "{said}");
    // the events that lost their salt are named by number, hers and nobody else's
    let result = reply.result_value().unwrap();
    let emptied: Vec<i64> = serde_json::from_value(result["digests_emptied"].clone())
        .unwrap_or_else(|_| panic!("{result}"));
    for key in ["zoe", "by-agent", "held", "never", "s1"] {
        assert!(emptied.contains(&s.seq(key).await), "{key}: {emptied:?}");
    }
    for key in ["sup", "j1", "shoe"] {
        assert!(!emptied.contains(&s.seq(key).await), "{key}: {emptied:?}");
    }
    // a key sent again is answered as recorded
    let again = run_because(&s.g, "owner", "customer.add", sent, "zoe", None).await;
    assert!(again.is_ok() && again.is_replayed(), "{again:?}");
    // and so is a refusal kept under one, by its key, its command and its actor
    let again = run_because(&s.g, "owner", "customer.add", twice_sent, "again", None).await;
    assert_eq!(
        (again.is_replayed(), again.error_body()),
        (true, twice.error_body()),
        "{again:?}"
    );
    // the salts of others stay, and a key with other inputs is still a conflict
    let other = json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Another", "roles": ["supplier"]});
    let other = run_because(&s.g, "owner", "party.add", other, "sup", None).await;
    assert_eq!(
        other.error_body().map(|e| e.code),
        Some(ErrorCode::Conflict),
        "{other:?}"
    );
    s.done().await;
}

/// A reason, or the salt of the inputs, that is gone without an erasure that names the event is found.
#[tokio::test]
async fn what_is_gone_needs_an_erasure_that_names_it() {
    let s = shop().await;
    let reply = run_because(
        &s.g,
        "owner",
        "party.redact",
        json!({"code": "P-0001"}),
        "erase",
        Some("their request"),
    )
    .await;
    assert!(reply.is_ok(), "{reply:?}");
    for gone in [
        "reason = null",
        "reason = null, reason_salt = null",
        "inputs_salt = null",
    ] {
        let said = s
            .after(&[format!(
                "update kernel.event set {gone} where idempotency_key = 'j1'"
            )])
            .await;
        assert_eq!(
            (&said["ok"], &said["at"]),
            (&json!(false), &json!(s.seq("j1").await)),
            "{gone}: {said}"
        );
        assert!(
            said["problem"].as_str().unwrap().contains("no erasure"),
            "{said}"
        );
    }
    s.done().await;
}

/// The answer doesn't hang on who asks, and where: another time zone, another style of days.
#[tokio::test]
async fn the_chain_verifies_whatever_the_session_s_settings() {
    let s = shop().await;
    for setting in [
        "timezone = 'Pacific/Kiritimati'",
        "datestyle = 'German, DMY'",
        "extra_float_digits = 0",
        "intervalstyle = 'sql_standard'",
        "lc_numeric = 'C'",
    ] {
        let said = s.after(&[format!("set local {setting}")]).await;
        assert_eq!(said["ok"], true, "{setting}: {said}");
    }
    s.done().await;
}

/// The answer says from which event on the books are covered. A new shop is covered from the first.
#[tokio::test]
async fn the_answer_says_from_where_on_the_books_are_covered() {
    let s = shop().await;
    let said = s.after(&[]).await;
    assert_eq!(said["covered_from"], 1, "{said}");
    assert!(said.get("note").is_none_or(Value::is_null), "{said}");
    s.done().await;
}

/// Each part of what is hashed says how long it is: a value can't go on into the next part, and none is not an empty one.
#[tokio::test]
async fn a_part_says_where_it_ends() {
    let db = TestDb::fresh().await;
    let part = "kernel.part";
    for (one, other) in [
        (
            format!("{part}('a', 'b;c=1:d')"),
            format!("{part}('a', 'b') || {part}('c', 'd')"),
        ),
        (format!("{part}('a', '')"), format!("{part}('a', null)")),
        (format!("{part}('a', 'é')"), format!("{part}('a', 'e')")),
    ] {
        let same: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("select {one} = {other}")))
            .fetch_one(&db.owner)
            .await
            .unwrap();
        assert!(!same, "{one} and {other} read alike");
    }
    // named, and with its length in bytes
    let said: String = sqlx::query_scalar("select kernel.part('reason', 'é')")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(said, "reason=2:é;");
    db.drop().await;
}

/// Every salt is its own: with one for all, a guess tried once would answer for everybody.
#[tokio::test]
async fn every_salt_is_its_own() {
    let s = shop().await;
    let (salts, own, short): (i64, i64, i64) = sqlx::query_as(
        "select count(x), count(distinct x), count(*) filter (where length(x) <> 32) \
           from (select reason_salt as x from kernel.event union all select inputs_salt from kernel.event) t where x is not null",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert!(salts > 40, "{salts}");
    assert_eq!((own, short), (salts, 0));
    s.done().await;
}

/// Under an erasure an event gives up its reason and its salts and nothing else, whoever writes the statement.
#[tokio::test]
async fn an_erasure_takes_only_reasons_and_salts() {
    let s = shop().await;
    for (change, allowed) in [
        ("reason = null", true),
        ("inputs_salt = null", true),
        ("inputs_digest = null", false),
        ("reason = 'another'", false),
        ("reason_salt = null", false),
        ("reason_salt = sha256('x')", false),
        ("reason_digest = null", false),
        ("wrote_digest = repeat('0', 128)", false),
        ("inputs_salt = sha256('x')", false),
        ("source = null", false),
    ] {
        for redacting in [true, false] {
            let mut tx = s.db.owner.begin().await.unwrap();
            if redacting {
                sqlx::query("set local ledger.redacting = 'yes'")
                    .execute(&mut *tx)
                    .await
                    .unwrap();
            }
            let done = sqlx::query(sqlx::AssertSqlSafe(format!(
                "update kernel.event set {change} where idempotency_key = 's1'"
            )))
            .execute(&mut *tx)
            .await;
            assert_eq!(
                done.is_ok(),
                allowed && redacting,
                "{change}, redacting {redacting}: {done:?}"
            );
            tx.rollback().await.unwrap();
        }
    }
    s.done().await;
}

/// The night finds a row that belongs to no event too, and raises it as a task; a sound chain is recorded with what it covers.
#[tokio::test]
async fn the_night_looks_for_rows_without_an_event_too() {
    let s = shop().await;
    let night = async |key: &str| match s.g.run_job("verify", key).await.unwrap() {
        ledger_gate::jobs::JobRun::Ran { outcome, .. } => outcome,
        ledger_gate::jobs::JobRun::Busy => panic!("busy"),
    };
    let sound = night("n1").await;
    assert_eq!(
        (&sound["ok"], &sound["covered_from"]),
        (&json!(true), &json!(1)),
        "{sound}"
    );
    let mut tx = behind(&s.admin).await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "insert into kernel.entry (business_id, event_id, kind, phase, effective_at, org_unit_id) \
         select business_id, gen_random_uuid(), kind, phase, effective_at, org_unit_id from kernel.entry where id = {}",
        entry_of("j1")
    )))
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let found = night("n2").await;
    assert_eq!(
        (&found["ok"], &found["table"]),
        (&json!(false), &json!("entry")),
        "{found}"
    );
    let task: String = sqlx::query_scalar("select sentence from control.task where kind = 'chain'")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert!(task.contains("belongs to no event"), "{task}");
    s.done().await;
}

/// What a chain alone can't show, and what does, as OPERATING.md says it: whoever has the database can work out every hash anew,
/// and the verification is content. The hash of a verification, noted somewhere else, shows it: the list gives the hash of the
/// event of that number, and it is another.
#[tokio::test]
async fn a_chain_worked_out_anew_passes_and_a_noted_hash_shows_it() {
    let s = shop().await;
    let owner = who("owner");
    let read = async |name: &str, inputs: Value| {
        let reply = s.g.read_as(&owner, name, inputs.as_object().unwrap()).await;
        assert!(reply.is_ok(), "{name}: {reply:?}");
        reply.result_value().unwrap().clone()
    };
    let noted = read("audit.verify", json!({})).await;
    let number = noted["events"].as_i64().unwrap();
    // the shop goes on: the event of that number still has the hash that was noted
    ok(
        &s.g,
        "owner",
        "party.add",
        json!({"code": "P-LATER", "kind": "person", "name": "Later", "roles": ["customer"]}),
        "later",
    )
    .await;
    let hash = async || {
        let page = read(
            "event.list",
            json!({"after": number - 1, "limit": 1, "fields": ["seq", "hash"]}),
        )
        .await;
        assert_eq!(page["events"][0]["seq"], number, "{page}");
        page["events"][0]["hash"].clone()
    };
    assert_eq!(hash().await, noted["latest_hash"]);
    // somebody turns S$500.00 into S$400.00, and works out every hash from there on
    let mut tx = behind(&s.admin).await;
    for sql in [
        format!(
            "update kernel.entry_line set amount_minor = amount_minor * 4 / 5 where entry_id = {}",
            entry_of("j1")
        ),
        "do $$ declare e kernel.event; before bytea; begin \
           for e in select * from kernel.event order by seq loop \
             e.prev_hash := before; e.wrote_digest := kernel.wrote(e.business_id, e.id); \
             before := kernel.event_hash(e, e.wrote_digest); \
             update kernel.event set prev_hash = e.prev_hash, wrote_digest = e.wrote_digest, hash = before where id = e.id; \
           end loop; end $$"
            .to_string(),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    assert_eq!(
        read("audit.verify", json!({})).await["ok"],
        true,
        "the chain alone can't show it"
    );
    assert_ne!(hash().await, noted["latest_hash"], "the noted hash does");
    s.done().await;
}

/// The other thing a chain alone can't show: its end cut off, the last event gone with every row it wrote. What is left is whole,
/// and nothing is left over. The noted number shows it: there is no event of that number any more.
#[tokio::test]
async fn an_end_cut_off_passes_and_a_noted_number_shows_it() {
    let s = shop().await;
    let owner = who("owner");
    let read = async |name: &str, inputs: Value| {
        let reply = s.g.read_as(&owner, name, inputs.as_object().unwrap()).await;
        assert!(reply.is_ok(), "{name}: {reply:?}");
        reply.result_value().unwrap().clone()
    };
    ok(
        &s.g,
        "owner",
        "journal.post",
        json!({"kind": "money", "lines": [
            {"account": "CASH", "amount_minor": 70000, "currency": "SGD", "channel": "web"},
            {"account": "SALES", "amount_minor": -70000, "currency": "SGD"}]}),
        "the-last",
    )
    .await;
    let noted = read("audit.verify", json!({})).await;
    assert_eq!(noted["ok"], true, "{noted}");
    let number = noted["events"].as_i64().unwrap();
    assert_eq!(s.seq("the-last").await, number, "it is the last one");
    let of_that_number = json!({"after": number - 1, "limit": 1, "fields": ["seq", "hash"]});
    let page = read("event.list", of_that_number.clone()).await;
    assert_eq!(page["events"][0]["hash"], noted["latest_hash"], "{page}");
    let event = of("the-last");
    let entries = format!("(select id from kernel.entry where event_id = {event})");
    let documents = format!("(select id from kernel.document where created_event_id = {event})");
    let mut tx = behind(&s.admin).await;
    let mut gone = 0;
    for sql in [
        format!("delete from kernel.line_custom where created_event_id = {event}"),
        format!("delete from kernel.entry_line where entry_id in {entries}"),
        format!("delete from kernel.entry where event_id = {event}"),
        format!("delete from kernel.document_status where event_id = {event}"),
        format!("delete from kernel.document_link where event_id = {event}"),
        format!("delete from kernel.document_line where document_id in {documents}"),
        format!("delete from kernel.document where created_event_id = {event}"),
        "delete from kernel.event where idempotency_key = 'the-last'".to_string(),
    ] {
        gone += sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&mut *tx)
            .await
            .unwrap()
            .rows_affected();
    }
    tx.commit().await.unwrap();
    assert!(
        gone >= 4,
        "the event, its entry and two lines at least: {gone}"
    );
    let left = read("audit.verify", json!({})).await;
    assert_eq!(left["ok"], true, "the chain alone can't show it: {left}");
    assert_eq!(left["events"], number - 1, "{left}");
    let page = read("event.list", of_that_number).await;
    assert_eq!(page["events"], json!([]), "the noted number does: {page}");
    s.done().await;
}

/// A measurement, run by hand (`--ignored --nocapture`): what a sale at the counter and the night's verification take, in a shop
/// with 1,000 and with 100,000 events. Two builds take turns when both are given one folder, `BENCH_TURNS`, and a name each,
/// `BENCH_ME` and `BENCH_OTHER`; the one named first in `BENCH_FIRST` begins.
#[tokio::test]
#[ignore = "a measurement of many minutes"]
async fn how_long_a_sale_and_a_verification_take() {
    let s = shop().await;
    let me = std::env::var("BENCH_ME").unwrap_or_else(|_| "this build".into());
    let turns = std::env::var("BENCH_TURNS").ok();
    let other = std::env::var("BENCH_OTHER").unwrap_or_default();
    let path = |name: &str| format!("{}/{name}", turns.as_deref().unwrap());
    // each turn: wait for the other's word, work, give the word
    let begin = async |n: u32| {
        if turns.is_some()
            && !(n == 0 && std::env::var("BENCH_FIRST").is_ok_and(|first| first == me))
        {
            let mine = path(&format!("{me}.{n}"));
            while !std::path::Path::new(&mine).exists() {
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    };
    let end = |n: u32| {
        if turns.is_some() {
            let first = std::env::var("BENCH_FIRST").is_ok_and(|first| first == me);
            let next = if first { n } else { n + 1 };
            std::fs::write(path(&format!("{other}.{next}")), "").unwrap();
        }
    };
    let sale = json!({"location": "LOC-BUGIS", "lines": [
        {"sku": "SHOE-38", "quantity": "1", "unit_price": "59.00", "tax_code": "SR"}],
        "payments": [{"method": "cash", "amount": "59.00"}]});
    ok(
        &s.g,
        "owner",
        "stock.receive",
        json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
        "lines": [{"sku": "SHOE-38", "quantity": "900000", "unit_cost": "26.00"}]}),
        "plenty",
    )
    .await;
    let mut turn = 0;
    for size in [1_000_i64, 100_000] {
        // the shop grows: every sale is the last one again, by the ledger's own functions, each its own transaction
        begin(turn).await;
        let have: i64 = sqlx::query_scalar("select max(seq) from kernel.event")
            .fetch_one(&s.db.owner)
            .await
            .unwrap();
        ok(
            &s.g,
            "owner",
            "sale.record",
            sale.clone(),
            &format!("model-{size}"),
        )
        .await;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "do $do$ declare e record; i integer; begin \
               select v.business_id, v.inputs, v.result, v.inputs_digest into e from kernel.event v where v.idempotency_key = 'model-{size}'; \
               set synchronous_commit = off; \
               for i in 1..{} loop \
                 perform set_config('ledger.business_id', e.business_id::text, true); \
                 perform mod_sales.record(e.inputs); \
                 perform kernel.append_event(jsonb_build_object('command', 'sale.record', 'inputs', e.inputs, 'result', e.result, \
                   'actor', 'owner', 'idempotency_key', 'fill-{size}-' || i, 'correlation_id', 'fill', 'reason', 'the day''s work', \
                   'source', '{{\"kind\": \"till\", \"ref\": \"T-1\"}}'::jsonb, 'inputs_digest', e.inputs_digest)); \
                 commit; \
               end loop; end $do$",
            size - have - 1
        )))
        .execute(&s.db.owner)
        .await
        .unwrap();
        end(turn);
        turn += 1;
        // both shops are full now. Each sale made temporary tables: their traces in the database's own catalogue are cleaned away,
        // for each shop at the same time after its filling, or the one filled last would be the slower one
        begin(turn).await;
        sqlx::query("vacuum (analyze)")
            .execute(&s.admin)
            .await
            .unwrap();
        end(turn);
        turn += 1;
        for round in 0..5 {
            begin(turn).await;
            let mut took = Vec::new();
            for n in 0..220 {
                let key = format!("t-{size}-{round}-{n}");
                let from = std::time::Instant::now();
                ok(&s.g, "owner", "sale.record", sale.clone(), &key).await;
                // the first ones warm the plans up
                if n >= 20 {
                    took.push(from.elapsed().as_secs_f64() * 1000.0);
                }
            }
            took.sort_by(f64::total_cmp);
            let from = std::time::Instant::now();
            let done = s.g.run_job("verify", "bench").await.unwrap();
            let night = from.elapsed().as_secs_f64();
            println!(
                "{me} at {size}, round {round}: sale median {:.2} ms, mean {:.2}, p95 {:.2}; verify {night:.2} s {}",
                took[took.len() / 2],
                took.iter().sum::<f64>() / took.len() as f64,
                took[took.len() * 95 / 100],
                if format!("{done:?}").contains("\"ok\": Bool(true)") {
                    "ok"
                } else {
                    "NOT OK"
                }
            );
            end(turn);
            turn += 1;
        }
        begin(turn).await;
        let from = std::time::Instant::now();
        let asked =
            s.g.read_as(&who("owner"), "audit.verify", &Default::default())
                .await;
        println!(
            "{me} at {size}, asked for by a person: {:.2} s, ok {}",
            from.elapsed().as_secs_f64(),
            asked.is_ok()
        );
        end(turn);
        turn += 1;
    }
    s.done().await;
}
