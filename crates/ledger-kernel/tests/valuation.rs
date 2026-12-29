//! Tests of valuation in the kernel (milestone M8, task 2b): cases STK-001, 003, 005 to 013, 018 and 019 at the
//! level of the database function, and the rest of the design's section 16.2. Written before the code.
//!
//! What the kernel's own `record_*` functions (tasks 4 and 5) will call, none of it granted to the service:
//!   kernel.lock_valuations(skus jsonb) returns jsonb       (before any entry of the event)
//!   kernel.write_entry(entry, null), whose money lines on a valued account carry
//!     "values": {"sku": ..., "quantity": ...}            a receipt (with amount_minor, quantity above zero),
//!     "values": {..., "restock": true}                   a restock (with the sale's cost),
//!     "values": {"sku": ..., "quantity": "-n"}           at cost (no amount: the kernel works it out)
//!   and whose answer gains "valued": [{sku, quantity, amount_minor}]
//! The tests call them as the kernel's owner, inside an event, as a `record_*` function will.
//!
//! The answer key's book (ledger-sim, task 1a) is the oracle, but the kernel may not use ledger-sim (DEPENDENCIES.md,
//! section 4): `Book` below is decision 0016 written again, small, for these tests.

use ledger_kernel::testing::TestDb;
use ledger_kernel::{Role, Settings};
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};
use std::collections::BTreeMap;

const REFUSED: &str = "LG002";
const INVALID: &str = "LG004";
const DENIED: &str = "42501";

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

async fn tx<'a>(pool: &'a PgPool, business: &str) -> Transaction<'a, Postgres> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx
}

async fn owners(db: &TestDb, most: u32) -> PgPool {
    let env = db.env(Role::Owner);
    let settings = Settings::from_lookup(Role::Owner, |name| {
        env.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    })
    .unwrap();
    ledger_kernel::connect(&settings, most).await.unwrap()
}

#[derive(Debug)]
enum Outcome {
    Value(Value),
    Error {
        code: String,
        detail: Value,
        message: String,
    },
}

fn outcome_of(result: Result<sqlx::postgres::PgRow, sqlx::Error>) -> Outcome {
    match result {
        Ok(row) => Outcome::Value(row.get::<Value, _>(0)),
        Err(sqlx::Error::Database(error)) => {
            let pg = error.try_downcast_ref::<sqlx::postgres::PgDatabaseError>();
            let detail = pg
                .and_then(|e| e.detail())
                .and_then(|d| serde_json::from_str(d).ok())
                .unwrap_or(Value::Null);
            Outcome::Error {
                code: error.code().map(|c| c.to_string()).unwrap_or_default(),
                detail,
                message: error.message().to_string(),
            }
        }
        Err(other) => panic!("not a database error: {other}"),
    }
}

async fn call(tx: &mut Transaction<'_, Postgres>, sql: &'static str, args: &[Value]) -> Outcome {
    let mut query = sqlx::query(sql);
    for arg in args {
        query = match arg {
            Value::String(text) => query.bind(text.clone()),
            other => query.bind(other.clone()),
        };
    }
    outcome_of(query.fetch_one(&mut **tx).await)
}

fn ok(outcome: Outcome) -> Value {
    match outcome {
        Outcome::Value(value) => value,
        other => panic!("expected a value, got {other:?}"),
    }
}

fn refused(outcome: Outcome, rule: &str) -> Value {
    match outcome {
        Outcome::Error { code, detail, .. } if code == REFUSED && detail["rule"] == rule => detail,
        other => panic!("expected a refusal ({REFUSED}, {rule}), got {other:?}"),
    }
}

fn invalid(outcome: Outcome) -> String {
    match outcome {
        Outcome::Error { code, message, .. } if code == INVALID => message,
        other => panic!("expected invalid input ({INVALID}), got {other:?}"),
    }
}

async fn lock(tx: &mut Transaction<'_, Postgres>, skus: &[&str]) -> Value {
    ok(call(tx, "select kernel.lock_valuations($1)", &[json!(skus)]).await)
}

async fn write(tx: &mut Transaction<'_, Postgres>, entry: Value) -> Outcome {
    call(tx, "select kernel.write_entry($1, null)", &[entry]).await
}

async fn event(tx: &mut Transaction<'_, Postgres>, key: &str) -> Outcome {
    call(
        tx,
        "select kernel.append_event($1)",
        &[json!({
            "command": "stock.record", "inputs": {}, "result": {"ok": true}, "actor": "owner",
            "idempotency_key": key, "correlation_id": format!("c-{key}")
        })],
    )
    .await
}

fn quantity(lines: &[(&str, &str, &str)]) -> Value {
    json!({
        "kind": "quantity", "effective_at": "2026-12-01T10:00:00+08:00",
        "lines": lines.iter().map(|(account, sku, q)| json!({"account": account, "sku": sku, "quantity": q})).collect::<Vec<_>>(),
    })
}

fn money(lines: Vec<Value>) -> Value {
    json!({"kind": "money", "effective_at": "2026-12-01T10:00:00+08:00", "lines": lines})
}

fn cash(account: &str, amount: i64) -> Value {
    json!({"account": account, "amount_minor": amount, "currency": "SGD"})
}

fn valued(sku: &str, units: &str, amount: Option<i64>) -> Value {
    let mut line = json!({"account": "INVENTORY", "currency": "SGD", "values": {"sku": sku, "quantity": units}});
    if let Some(amount) = amount {
        line["amount_minor"] = json!(amount);
    }
    line
}

/// A shop with stock valued by variant: Inventory flagged, its cost going to cost of goods.
async fn shop(db: &TestDb) -> String {
    let b = business(db).await;
    let mut t = tx(&db.app, &b).await;
    for (code, kind, currency, negative) in [
        ("LOC-BUGIS", "quantity", None, false),
        ("LOC-STORE", "quantity", None, false),
        ("LOC-BACK", "quantity", None, true),
        ("BND-SUPPLIERS", "boundary", None, true),
        ("BND-CUSTOMERS", "boundary", None, true),
        ("INVENTORY", "money", Some("SGD"), true),
        ("COGS", "money", Some("SGD"), true),
        ("RNB", "money", Some("SGD"), true),
        ("CASH", "money", Some("SGD"), false),
        ("SALES", "money", Some("SGD"), true),
        ("BND-WRITEOFF", "boundary", None, true),
        ("LOSSES", "money", Some("SGD"), true),
    ] {
        ok(call(
            &mut t,
            "select kernel.add_record($1, $2)",
            &[
                json!("account"),
                json!({"code": code, "name": code, "kind": kind, "currency": currency, "allow_negative": negative}),
            ],
        )
        .await);
    }
    ok(call(
        &mut t,
        "select kernel.add_record($1, $2)",
        &[
            json!("item"),
            json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-43"}, {"sku": "SHOE-44"}]}),
        ],
    )
    .await);
    ok(event(&mut t, "setup").await);
    t.commit().await.unwrap();
    // what the installer's accounts section will write (task 3)
    sqlx::query(
        "update kernel.account a set valued_by_variant = true, \
           cost_account_id = (select c.id from kernel.account c where c.business_id = a.business_id and c.code = 'COGS') \
         where a.business_id = $1::uuid and a.code = 'INVENTORY'",
    )
    .bind(&b)
    .execute(&db.owner)
    .await
    .unwrap();
    b
}

/// A receipt of `units` of `sku` at `loc` for `value`, in its own event. Returns the valued lines.
async fn receive(
    pool: &PgPool,
    b: &str,
    key: &str,
    loc: &str,
    sku: &str,
    units: i64,
    value: i64,
) -> Value {
    let mut t = tx(pool, b).await;
    lock(&mut t, &[sku]).await;
    ok(write(
        &mut t,
        quantity(&[
            ("BND-SUPPLIERS", sku, &(-units).to_string()),
            (loc, sku, &units.to_string()),
        ]),
    )
    .await);
    let written = ok(write(
        &mut t,
        money(vec![
            valued(sku, &units.to_string(), Some(value)),
            cash("RNB", -value),
        ]),
    )
    .await);
    ok(event(&mut t, key).await);
    t.commit().await.unwrap();
    written["valued"].clone()
}

/// A sale of `units` of `sku` from `loc` at cost, in its own event. Returns the cost the kernel worked out.
async fn sell(pool: &PgPool, b: &str, key: &str, loc: &str, sku: &str, units: i64) -> i64 {
    let mut t = tx(pool, b).await;
    lock(&mut t, &[sku]).await;
    ok(write(
        &mut t,
        quantity(&[
            (loc, sku, &(-units).to_string()),
            ("BND-CUSTOMERS", sku, &units.to_string()),
        ]),
    )
    .await);
    let written = ok(write(
        &mut t,
        money(vec![valued(sku, &(-units).to_string(), None)]),
    )
    .await);
    ok(event(&mut t, key).await);
    t.commit().await.unwrap();
    cost_in(&written, sku)
}

/// The cost of a sale's valued line, as the kernel answered it: the line's amount, turned positive.
fn cost_in(written: &Value, sku: &str) -> i64 {
    let line = written["valued"]
        .as_array()
        .unwrap_or_else(|| panic!("no valued lines in {written}"))
        .iter()
        .find(|line| line["sku"] == sku)
        .unwrap_or_else(|| panic!("no valued line of {sku} in {written}"))
        .clone();
    -line["amount_minor"].as_i64().unwrap()
}

/// The valuation of a variant: its amount, and the last receipt's unit cost.
async fn valuation(db: &TestDb, b: &str, sku: &str) -> (i64, Option<i64>) {
    let row = sqlx::query(
        "select x.amount_minor, x.last_receipt_cost_minor from kernel.valuation x \
           join kernel.item_variant v on v.business_id = x.business_id and v.id = x.variant_id \
          where x.business_id = $1::uuid and v.sku = $2",
    )
    .bind(b)
    .bind(sku)
    .fetch_one(&db.owner)
    .await
    .unwrap();
    (row.get(0), row.get(1))
}

async fn amount_of(db: &TestDb, b: &str, account: &str) -> i64 {
    sqlx::query(
        "select coalesce((select bal.amount_posted_minor from kernel.balance bal \
           join kernel.account a on a.business_id = bal.business_id and a.id = bal.account_id \
           where bal.business_id = $1::uuid and a.code = $2 and bal.variant_id is null), 0)",
    )
    .bind(b)
    .bind(account)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0)
}

async fn on_hand(db: &TestDb, b: &str, sku: &str) -> String {
    sqlx::query(
        "select coalesce(sum(bal.quantity_posted), 0)::numeric(28, 0)::text from kernel.balance bal \
           join kernel.account a on a.business_id = bal.business_id and a.id = bal.account_id \
           join kernel.item_variant v on v.business_id = bal.business_id and v.id = bal.variant_id \
          where bal.business_id = $1::uuid and a.kind = 'quantity' and v.sku = $2",
    )
    .bind(b)
    .bind(sku)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0)
}

/// Decision 0016 as the answer key's book has it, in whole units and cents.
#[derive(Default, Clone)]
struct Book {
    on_hand: i64,
    value: i64,
    last_receipt: Option<i64>,
    below_zero_at: Option<i64>,
}

fn rounded(n: i128, d: i128) -> i64 {
    let half = d / 2;
    let r = if n >= 0 {
        (n + half) / d
    } else {
        -((-n + half) / d)
    };
    i64::try_from(r).unwrap()
}

impl Book {
    fn average(&self) -> Option<i64> {
        (self.on_hand > 0).then(|| rounded(i128::from(self.value), i128::from(self.on_hand)))
    }
    fn add(&mut self, units: i64, value: i64) -> i64 {
        let mut correction = 0;
        if self.on_hand < 0 {
            let covered = units.min(-self.on_hand);
            let share = rounded(i128::from(value) * i128::from(covered), i128::from(units));
            correction = share - self.below_zero_at.unwrap() * covered;
        }
        self.on_hand += units;
        self.value += value - correction;
        if self.on_hand >= 0 {
            self.below_zero_at = None;
        }
        correction
    }
    fn receive(&mut self, units: i64, value: i64) -> i64 {
        let correction = self.add(units, value);
        self.last_receipt = Some(rounded(i128::from(value), i128::from(units)));
        correction
    }
    fn sell(&mut self, units: i64) -> i64 {
        let cost = if self.on_hand > 0 {
            let average = self.average().unwrap();
            if units < self.on_hand {
                average * units
            } else {
                let beyond = units - self.on_hand;
                if beyond > 0 {
                    self.below_zero_at = Some(average);
                }
                self.value + average * beyond
            }
        } else {
            let unit = if self.on_hand < 0 {
                self.below_zero_at
            } else {
                self.last_receipt
            }
            .unwrap();
            self.below_zero_at = Some(unit);
            unit * units
        };
        self.on_hand -= units;
        self.value -= cost;
        cost
    }
}

/// STK-001: receive 10 at S$20.00, 10 at S$26.00, sell 4: average S$23.00, cost of goods S$92.00.
#[tokio::test]
async fn stk_001_a_sale_costs_the_average() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    receive(&db.owner, &b, "r2", "LOC-BUGIS", "SHOE-43", 10, 26000).await;
    assert_eq!(
        sell(&db.owner, &b, "s1", "LOC-BUGIS", "SHOE-43", 4).await,
        9200
    );
    assert_eq!(valuation(&db, &b, "SHOE-43").await.0, 36800);
    assert_eq!(
        amount_of(&db, &b, "COGS").await,
        9200,
        "the kernel added the cost line"
    );
    assert_eq!(
        amount_of(&db, &b, "INVENTORY").await,
        36800,
        "Inventory is the sum of the valuations"
    );
    db.drop().await;
}

/// STK-005: 3 for S$100.00, sold one at a time: S$33.33, S$33.34, S$33.33; value and quantity end at zero together.
#[tokio::test]
async fn stk_005_the_last_unit_takes_the_remainder() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 3, 10000).await;
    let mut costs = Vec::new();
    for key in ["s1", "s2", "s3"] {
        costs.push(sell(&db.owner, &b, key, "LOC-BUGIS", "SHOE-43", 1).await);
    }
    assert_eq!(costs, vec![3333, 3334, 3333]);
    assert_eq!(valuation(&db, &b, "SHOE-43").await.0, 0);
    assert_eq!(on_hand(&db, &b, "SHOE-43").await, "0");
    db.drop().await;
}

/// STK-006: a receipt reversed takes its value back exactly; the reversal's lines value the variant.
#[tokio::test]
async fn stk_006_a_reversed_receipt_takes_its_value_back() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    receive(&db.owner, &b, "r2", "LOC-BUGIS", "SHOE-43", 10, 26000).await;
    let mut t = tx(&db.owner, &b).await;
    ok(call(
        &mut t,
        "select kernel.reverse_event($1)",
        &[json!({"event": "r2"})],
    )
    .await);
    ok(event(&mut t, "undo-r2").await);
    t.commit().await.unwrap();
    assert_eq!(valuation(&db, &b, "SHOE-43").await.0, 20000);
    assert_eq!(on_hand(&db, &b, "SHOE-43").await, "10");
    let reversing: i64 = sqlx::query(
        "select count(*) from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
          where l.business_id = $1::uuid and e.reverses_entry_id is not null and l.values_variant_id is not null \
            and l.values_quantity = -10 and l.amount_minor = -26000",
    )
    .bind(&b)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(reversing, 1);
    db.drop().await;
}

/// STK-007: a valuation changed behind Ledger's back is found by the nightly rebuild.
#[tokio::test]
async fn stk_007_the_rebuild_finds_a_changed_valuation() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    let clean: Value = sqlx::query("select kernel.reconcile($1::uuid)")
        .bind(&b)
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0);
    assert_eq!(clean, json!([]));
    sqlx::query(
        "update kernel.valuation set amount_minor = amount_minor + 1 where business_id = $1::uuid",
    )
    .bind(&b)
    .execute(&db.owner)
    .await
    .unwrap();
    let found: Value = sqlx::query("select kernel.reconcile($1::uuid)")
        .bind(&b)
        .fetch_one(&db.owner)
        .await
        .unwrap()
        .get(0);
    let found = found.as_array().unwrap();
    assert!(
        found
            .iter()
            .any(|d| d["figure"] == "valuation" && d["sku"] == "SHOE-43"),
        "{found:?}"
    );
    db.drop().await;
}

/// The database's administrator, who alone may leave the checks out while rows are laid by SQL.
async fn admin(db: &TestDb) -> PgPool {
    let values = db.env(Role::Admin);
    let settings = Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    ledger_kernel::connect(&settings, 1).await.unwrap()
}

/// What the nightly rebuild says of a shop, as short lines: account, article or currency, figure, what the balance says and what its lines add up to.
async fn rebuilt(tx: &mut Transaction<'_, Postgres>, b: &str) -> Vec<String> {
    let found: Value = sqlx::query("select kernel.reconcile($1::uuid)")
        .bind(b)
        .fetch_one(&mut **tx)
        .await
        .unwrap()
        .get(0);
    let word = |d: &Value, name: &str| d[name].as_str().unwrap_or_default().to_string();
    found
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let of = word(d, "sku") + &word(d, "currency");
            let (account, figure) = (word(d, "account"), word(d, "figure"));
            let (said, summed) = (word(d, "balance"), word(d, "lines"));
            format!("{account} {of} {figure} {said} {summed}")
        })
        .collect()
}

/// Eight thousand articles in one place are rebuilt in one pass (STK-044). Each compared with every other took eight seconds for as many, and
/// the job has ten. They are laid by SQL beside one that was received.
#[tokio::test]
async fn stk_044_the_rebuild_of_many_articles_is_one_pass() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    let admin = admin(&db).await;
    let mut t = tx(&admin, &b).await;
    for (what, laid, sql) in [
        (
            "no trigger",
            0,
            "set local session_replication_role = replica",
        ),
        (
            "articles",
            8000,
            "create temporary table many on commit drop as select uuidv7() as id, g from generate_series(1, 8000) g",
        ),
        (
            "their variants",
            8000,
            "insert into kernel.item_variant select (jsonb_populate_record(v, jsonb_build_object('id', m.id, 'sku', 'M-' || m.g))).* \
             from kernel.item_variant v cross join many m where v.sku = 'SHOE-43'",
        ),
        (
            "their lines",
            16000,
            "insert into kernel.entry_line select (jsonb_populate_record(l, jsonb_build_object('line_no', l.line_no + 10 * m.g, 'variant_id', m.id))).* \
             from kernel.entry_line l join kernel.item_variant v on v.id = l.variant_id cross join many m where v.sku = 'SHOE-43'",
        ),
        (
            "their balances",
            16000,
            "insert into kernel.balance select (jsonb_populate_record(k, jsonb_build_object('variant_id', m.id))).* \
             from kernel.balance k join kernel.item_variant v on v.id = k.variant_id cross join many m where v.sku = 'SHOE-43'",
        ),
        ("the planner's figures", 0, "analyze"),
        ("a limit", 0, "set local statement_timeout = '2s'"),
    ] {
        let done = sqlx::raw_sql(sql).execute(&mut *t).await.unwrap();
        assert!(
            laid == 0 || done.rows_affected() == laid,
            "{what}: {done:?}"
        );
    }
    assert!(rebuilt(&mut t, &b).await.is_empty());
    t.rollback().await.unwrap();
    admin.close().await;
    db.drop().await;
}

/// A difference of each kind, each said once and with both figures (STK-045): a balance changed, one that is gone, one whose lines are gone,
/// money, a party's apart from nobody's, and what is promised, said too high and not said at all.
#[tokio::test]
async fn stk_045_the_rebuild_finds_a_difference_of_each_kind() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    receive(&db.owner, &b, "r2", "LOC-BUGIS", "SHOE-44", 10, 30000).await;
    let admin = admin(&db).await;
    let mut t = tx(&admin, &b).await;
    assert!(rebuilt(&mut t, &b).await.is_empty());
    for (what, sql) in [
        ("", "set local session_replication_role = replica"),
        (
            "a balance one too high, and two promised by nobody",
            "update kernel.balance k set quantity_posted = 11, quantity_pending_out = 2 from kernel.account a, kernel.item_variant v \
              where a.id = k.account_id and a.code = 'LOC-BUGIS' and v.id = k.variant_id and v.sku = 'SHOE-43'",
        ),
        (
            "a balance gone",
            "delete from kernel.balance k using kernel.account a, kernel.item_variant v \
              where a.id = k.account_id and a.code = 'BND-SUPPLIERS' and v.id = k.variant_id and v.sku = 'SHOE-44'",
        ),
        (
            "a line gone",
            "delete from kernel.entry_line l using kernel.account a, kernel.item_variant v \
              where a.id = l.account_id and a.code = 'LOC-BUGIS' and v.id = l.variant_id and v.sku = 'SHOE-44'",
        ),
        (
            "money",
            "update kernel.balance k set amount_posted_minor = amount_posted_minor - 5 from kernel.account a \
              where a.id = k.account_id and a.code = 'RNB'",
        ),
        (
            "the same account, of somebody",
            "insert into kernel.balance select (jsonb_populate_record(k, jsonb_build_object('party_id', uuidv7(), 'amount_posted_minor', 7))).* \
               from kernel.balance k join kernel.account a on a.id = k.account_id where a.code = 'RNB'",
        ),
        (
            "a hold nothing says",
            "insert into kernel.entry select (jsonb_populate_record(e, jsonb_build_object('id', uuidv7(), 'phase', 'pending'))).* from kernel.entry e \
              where e.id = (select l.entry_id from kernel.entry_line l join kernel.item_variant v on v.id = l.variant_id where v.sku = 'SHOE-44')",
        ),
        (
            "and its line",
            "insert into kernel.entry_line (business_id, entry_id, line_no, account_id, org_unit_id, variant_id, quantity) \
             select e.business_id, e.id, 1, a.id, e.org_unit_id, v.id, -3 from kernel.entry e, kernel.account a, kernel.item_variant v \
              where e.phase = 'pending' and a.code = 'LOC-BUGIS' and v.sku = 'SHOE-44'",
        ),
    ] {
        let done = sqlx::raw_sql(sql).execute(&mut *t).await.unwrap();
        assert!(
            what.is_empty() || done.rows_affected() == 1,
            "{what}: {done:?}"
        );
    }
    let mut found = rebuilt(&mut t, &b).await;
    found.sort();
    assert_eq!(
        found,
        [
            "BND-SUPPLIERS SHOE-44 posted 0 -10.0000",
            "LOC-BUGIS SHOE-43 pending_out 2.0000 0",
            "LOC-BUGIS SHOE-43 posted 11.0000 10.0000",
            "LOC-BUGIS SHOE-44 pending_out 0.0000 3.0000",
            "LOC-BUGIS SHOE-44 posted 10.0000 0",
            "RNB SGD posted -50005 -50000",
            "RNB SGD posted 7 0",
        ]
    );
    t.rollback().await.unwrap();
    admin.close().await;
    db.drop().await;
}

/// STK-008: a valued line on an account not flagged, and a flagged account's line with no variant, are refused.
#[tokio::test]
async fn stk_008_only_a_flagged_account_is_valued_and_always_with_its_variant() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    lock(&mut t, &["SHOE-43"]).await;
    let mut line = valued("SHOE-43", "1", Some(500));
    line["account"] = json!("CASH");
    let detail = refused(
        write(&mut t, money(vec![line, cash("RNB", -500)])).await,
        "valuation.account-not-valued",
    );
    assert!(
        detail.to_string().contains("CASH"),
        "it names the account: {detail}"
    );
    t.rollback().await.unwrap();
    let mut t = tx(&db.owner, &b).await;
    let detail = refused(
        write(
            &mut t,
            money(vec![cash("INVENTORY", 500), cash("RNB", -500)]),
        )
        .await,
        "valuation.needs-variant",
    );
    assert!(
        detail.to_string().contains("INVENTORY"),
        "it names the account: {detail}"
    );
    t.rollback().await.unwrap();
    db.drop().await;
}

/// STK-009: a quantity line can't value a variant.
#[tokio::test]
async fn stk_009_a_quantity_line_with_values_is_invalid() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    lock(&mut t, &["SHOE-43"]).await;
    let mut entry = quantity(&[
        ("BND-SUPPLIERS", "SHOE-43", "-1"),
        ("LOC-BUGIS", "SHOE-43", "1"),
    ]);
    entry["lines"][1]["values"] = json!({"sku": "SHOE-43", "quantity": "1"});
    invalid(write(&mut t, entry).await);
    t.rollback().await.unwrap();
    db.drop().await;
}

/// STK-010: a sale and a receipt of the same two variants, in opposite orders, 200 rounds on two connections. No
/// deadlock, and every cost the kernel worked out is the book's, replayed in the order the events were recorded.
#[tokio::test]
async fn stk_010_opposite_orders_never_deadlock_and_cost_as_the_book() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r43", "LOC-BUGIS", "SHOE-43", 300, 600000).await;
    receive(&db.owner, &b, "r44", "LOC-BUGIS", "SHOE-44", 300, 750000).await;
    let pool = owners(&db, 2).await;
    for round in 0..200i64 {
        let mut tasks = Vec::new();
        for (who, first, second) in [("a", "SHOE-43", "SHOE-44"), ("b", "SHOE-44", "SHOE-43")] {
            let (pool, b) = (pool.clone(), b.clone());
            tasks.push(tokio::spawn(async move {
                let mut t = tx(&pool, &b).await;
                // the variants given in opposite orders: lock_valuations sorts them
                lock(&mut t, &[first, second]).await;
                let price = 2000 + 7 * (round % 13);
                let steps = [
                    quantity(&[("BND-SUPPLIERS", first, "-1"), ("LOC-BUGIS", first, "1")]),
                    money(vec![valued(first, "1", Some(price)), cash("RNB", -price)]),
                    quantity(&[("LOC-BUGIS", second, "-1"), ("BND-CUSTOMERS", second, "1")]),
                    money(vec![valued(second, "-1", None)]),
                ];
                for step in steps {
                    if let Outcome::Error { code, message, .. } = write(&mut t, step).await {
                        return Err(format!("round {round}, {who}: {code} {message}"));
                    }
                }
                if let Outcome::Error { code, message, .. } =
                    event(&mut t, &format!("{who}-{round}")).await
                {
                    return Err(format!("round {round}, {who}, event: {code} {message}"));
                }
                t.commit()
                    .await
                    .map_err(|e| format!("round {round}, {who}, commit: {e}"))
            }));
        }
        for task in tasks {
            task.await.unwrap().unwrap();
        }
    }
    pool.close().await;
    // replay every valued line in the order of its event and line, against the book
    let rows = sqlx::query(
        "select v.sku, l.values_quantity::bigint, l.amount_minor \
           from kernel.entry_line l \
           join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id \
           join kernel.event x on x.business_id = e.business_id and x.id = e.event_id \
           join kernel.item_variant v on v.business_id = l.business_id and v.id = l.values_variant_id \
          where l.business_id = $1::uuid order by x.seq, e.id, l.line_no",
    )
    .bind(&b)
    .fetch_all(&db.owner)
    .await
    .unwrap();
    let mut books: BTreeMap<String, Book> = BTreeMap::new();
    for row in &rows {
        let (sku, units, amount): (String, i64, i64) = (row.get(0), row.get(1), row.get(2));
        let book = books.entry(sku.clone()).or_default();
        if units > 0 {
            assert_eq!(book.receive(units, amount), 0, "no stock below zero here");
        } else {
            assert_eq!(
                -amount,
                book.sell(-units),
                "the cost of {sku} in line order"
            );
        }
    }
    for sku in ["SHOE-43", "SHOE-44"] {
        assert_eq!(valuation(&db, &b, sku).await.0, books[sku].value, "{sku}");
    }
    db.drop().await;
}

/// STK-011: a receipt written without the variant's valuation lock is refused, naming the variant.
#[tokio::test]
async fn stk_011_crossing_the_boundary_needs_the_lock() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    let detail = refused(
        write(
            &mut t,
            quantity(&[
                ("BND-SUPPLIERS", "SHOE-43", "-1"),
                ("LOC-BUGIS", "SHOE-43", "1"),
            ]),
        )
        .await,
        "valuation.not-locked",
    );
    assert!(
        detail.to_string().contains("SHOE-43"),
        "it names the variant: {detail}"
    );
    t.rollback().await.unwrap();
    db.drop().await;
}

/// STK-012: a move between two locations needs no lock and leaves the average as it was.
#[tokio::test]
async fn stk_012_a_move_between_locations_is_not_valued() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    let mut t = tx(&db.owner, &b).await;
    ok(write(
        &mut t,
        quantity(&[
            ("LOC-BUGIS", "SHOE-43", "-4"),
            ("LOC-STORE", "SHOE-43", "4"),
        ]),
    )
    .await);
    ok(event(&mut t, "move").await);
    t.commit().await.unwrap();
    assert_eq!(valuation(&db, &b, "SHOE-43").await.0, 20000);
    assert_eq!(
        sell(&db.owner, &b, "s1", "LOC-STORE", "SHOE-43", 1).await,
        2000,
        "the average is unchanged"
    );
    db.drop().await;
}

/// STK-013: a sale held, a dearer receipt, then the hold posted with its cost: the average of the moment it posts.
#[tokio::test]
async fn stk_013_a_held_sale_costs_the_average_when_posted() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    // the hold: its pending lines cross the boundary but move nothing on hand, so they need no lock
    let mut t = tx(&db.owner, &b).await;
    let mut held = quantity(&[
        ("LOC-BUGIS", "SHOE-43", "-2"),
        ("BND-CUSTOMERS", "SHOE-43", "2"),
    ]);
    held["pending"] = json!(true);
    ok(call(&mut t, "select kernel.post_entry($1)", &[held]).await);
    ok(event(&mut t, "hold-1").await);
    t.commit().await.unwrap();
    receive(&db.owner, &b, "r2", "LOC-BUGIS", "SHOE-43", 10, 26000).await;
    let mut t = tx(&db.owner, &b).await;
    lock(&mut t, &["SHOE-43"]).await;
    ok(call(
        &mut t,
        "select kernel.resolve_hold($1)",
        &[json!({"hold": "hold-1", "action": "post"})],
    )
    .await);
    let written = ok(write(&mut t, money(vec![valued("SHOE-43", "-2", None)])).await);
    ok(event(&mut t, "post-1").await);
    t.commit().await.unwrap();
    assert_eq!(
        cost_in(&written, "SHOE-43"),
        4600,
        "two at S$23.00, the average after the dearer receipt"
    );
    db.drop().await;
}

/// STK-018: a valued event's result names the cost; an event recorded before the migration still verifies.
#[tokio::test]
async fn stk_018_the_result_names_the_cost_and_old_events_verify() {
    let db = TestDb::at(55).await;
    let b = business(&db).await;
    let mut t = tx(&db.app, &b).await;
    ok(call(
        &mut t,
        "select kernel.add_record($1, $2)",
        &[
            json!("account"),
            json!({"code": "CASH", "name": "Cash", "kind": "money", "currency": "SGD"}),
        ],
    )
    .await);
    ok(event(&mut t, "before").await);
    t.commit().await.unwrap();
    ledger_kernel::migrate(&db.owner).await.unwrap();
    let db_b = shop(&db).await;
    receive(&db.owner, &db_b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    sell(&db.owner, &db_b, "s1", "LOC-BUGIS", "SHOE-43", 4).await;
    let result: Value = sqlx::query(
        "select result from kernel.event where business_id = $1::uuid and idempotency_key = 's1'",
    )
    .bind(&db_b)
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    assert_eq!(
        result["valuation"],
        json!([{"sku": "SHOE-43", "on_hand_before": "10.0000", "amount_before_minor": 20000,
                "unit_cost_minor": 2000, "amount_after_minor": 12000}])
    );
    for business in [&b, &db_b] {
        let verified: Value = sqlx::query("select kernel.verify_chain($1::uuid)")
            .bind(business)
            .fetch_one(&db.owner)
            .await
            .unwrap()
            .get(0);
        assert_eq!(verified["ok"], true, "{verified}");
    }
    db.drop().await;
}

/// STK-019 at the kernel: back-orders on, last cost S$20.00, nothing on hand. Selling 2 costs S$40.00 and takes the
/// valuation below zero; a receipt of 10 at S$26.00 covers them first, its difference going to cost of goods.
#[tokio::test]
async fn stk_019_a_receipt_covers_units_sold_below_zero_first() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BACK", "SHOE-43", 1, 2000).await;
    assert_eq!(
        sell(&db.owner, &b, "s1", "LOC-BACK", "SHOE-43", 1).await,
        2000
    );
    assert_eq!(
        sell(&db.owner, &b, "s2", "LOC-BACK", "SHOE-43", 2).await,
        4000
    );
    assert_eq!(valuation(&db, &b, "SHOE-43").await.0, -4000);
    let lines = receive(&db.owner, &b, "r2", "LOC-BACK", "SHOE-43", 10, 26000).await;
    assert_eq!(
        lines,
        json!([{"sku": "SHOE-43", "quantity": "10.0000", "amount_minor": 24800}]),
        "S$12.00 to cost of goods"
    );
    assert_eq!(valuation(&db, &b, "SHOE-43").await.0, 20800, "8 at S$26.00");
    assert_eq!(amount_of(&db, &b, "COGS").await, 2000 + 4000 + 1200);
    db.drop().await;
}

/// STK-003 at the kernel: a restock puts back its sale's own cost, and is not a receipt.
#[tokio::test]
async fn a_restock_puts_back_the_sales_cost_and_is_not_a_receipt() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    let cost = sell(&db.owner, &b, "s1", "LOC-BUGIS", "SHOE-43", 1).await;
    receive(&db.owner, &b, "r2", "LOC-BUGIS", "SHOE-43", 10, 26000).await;
    let mut t = tx(&db.owner, &b).await;
    lock(&mut t, &["SHOE-43"]).await;
    ok(write(
        &mut t,
        quantity(&[
            ("BND-CUSTOMERS", "SHOE-43", "-1"),
            ("LOC-BUGIS", "SHOE-43", "1"),
        ]),
    )
    .await);
    let mut line = valued("SHOE-43", "1", Some(cost));
    line["values"]["restock"] = json!(true);
    ok(write(&mut t, money(vec![line, cash("COGS", -cost)])).await);
    ok(event(&mut t, "refund-1").await);
    t.commit().await.unwrap();
    assert_eq!(
        valuation(&db, &b, "SHOE-43").await,
        (18000 + 26000 + 2000, Some(2600))
    );
    db.drop().await;
}

/// The units the valued lines move must be the units that cross the boundary.
#[tokio::test]
async fn valued_units_must_agree_with_the_units_that_cross() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.owner, &b).await;
    lock(&mut t, &["SHOE-43"]).await;
    ok(write(
        &mut t,
        quantity(&[
            ("BND-SUPPLIERS", "SHOE-43", "-9"),
            ("LOC-BUGIS", "SHOE-43", "9"),
        ]),
    )
    .await);
    ok(write(
        &mut t,
        money(vec![
            valued("SHOE-43", "10", Some(20000)),
            cash("RNB", -20000),
        ]),
    )
    .await);
    let detail = refused(event(&mut t, "r1").await, "valuation.units-agree");
    let text = detail.to_string();
    assert!(
        text.contains("SHOE-43") && text.contains("10") && text.contains("9"),
        "it names both: {detail}"
    );
    t.rollback().await.unwrap();
    db.drop().await;
}

/// `post_entry` is the service's: it may not value a variant.
#[tokio::test]
async fn post_entry_refuses_a_valued_line() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.app, &b).await;
    let message = invalid(
        call(
            &mut t,
            "select kernel.post_entry($1)",
            &[money(vec![
                valued("SHOE-43", "1", Some(500)),
                cash("RNB", -500),
            ])],
        )
        .await,
    );
    assert!(
        message.contains("SHOE-43") || message.contains("valu"),
        "{message}"
    );
    t.rollback().await.unwrap();
    db.drop().await;
}

/// The service can't take valuation locks: only the kernel's own functions do.
#[tokio::test]
async fn the_service_cannot_lock_valuations() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut t = tx(&db.app, &b).await;
    match call(
        &mut t,
        "select kernel.lock_valuations($1)",
        &[json!(["SHOE-43"])],
    )
    .await
    {
        Outcome::Error { code, .. } if code == DENIED => {}
        other => panic!("expected permission denied ({DENIED}), got {other:?}"),
    }
    t.rollback().await.unwrap();
    db.drop().await;
}

/// 200 random receipts, sales and restocks on one variant, back-orders on: every cost and the valuation are the
/// book's at every step.
#[tokio::test]
async fn two_hundred_random_moves_cost_as_the_book() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    let mut book = Book::default();
    let mut seed: u64 = 0x5eed_0016;
    let mut next = |below: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % below
    };
    let mut sold_costs: Vec<(i64, i64)> = Vec::new();
    receive(&db.owner, &b, "r-first", "LOC-BACK", "SHOE-43", 3, 6100).await;
    book.receive(3, 6100);
    for step in 0..200 {
        let key = format!("m-{step}");
        match next(10) {
            0..=3 => {
                let units = 1 + next(5) as i64;
                let value = units * (1800 + next(900) as i64);
                let lines = receive(&db.owner, &b, &key, "LOC-BACK", "SHOE-43", units, value).await;
                let correction = book.receive(units, value);
                assert_eq!(
                    lines[0]["amount_minor"],
                    value - correction,
                    "step {step}: the receipt"
                );
            }
            4..=8 => {
                let units = 1 + next(3) as i64;
                let cost = sell(&db.owner, &b, &key, "LOC-BACK", "SHOE-43", units).await;
                assert_eq!(cost, book.sell(units), "step {step}: the sale");
                sold_costs.push((units, cost));
            }
            _ => {
                if let Some((units, cost)) = sold_costs.pop() {
                    let mut t = tx(&db.owner, &b).await;
                    lock(&mut t, &["SHOE-43"]).await;
                    ok(write(
                        &mut t,
                        quantity(&[
                            ("BND-CUSTOMERS", "SHOE-43", &(-units).to_string()),
                            ("LOC-BACK", "SHOE-43", &units.to_string()),
                        ]),
                    )
                    .await);
                    let mut line = valued("SHOE-43", &units.to_string(), Some(cost));
                    line["values"]["restock"] = json!(true);
                    let written = ok(write(&mut t, money(vec![line, cash("COGS", -cost)])).await);
                    ok(event(&mut t, &key).await);
                    t.commit().await.unwrap();
                    let correction = book.add(units, cost);
                    assert_eq!(
                        written["valued"][0]["amount_minor"],
                        cost - correction,
                        "step {step}: the restock"
                    );
                }
            }
        }
        assert_eq!(
            valuation(&db, &b, "SHOE-43").await.0,
            book.value,
            "step {step}: the valuation"
        );
    }
    db.drop().await;
}

/// A loss at cost, as task 4's `stock.adjust` will write it: the line names the account its cost goes to (stock losses,
/// section 4.2), and cost of goods is left alone.
#[tokio::test]
async fn a_loss_goes_to_the_account_the_line_names() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    let mut t = tx(&db.owner, &b).await;
    lock(&mut t, &["SHOE-43"]).await;
    ok(write(
        &mut t,
        quantity(&[
            ("LOC-BUGIS", "SHOE-43", "-1"),
            ("BND-WRITEOFF", "SHOE-43", "1"),
        ]),
    )
    .await);
    let mut loss = valued("SHOE-43", "-1", None);
    loss["values"]["cost_account"] = json!("LOSSES");
    let written = ok(write(&mut t, money(vec![loss])).await);
    ok(event(&mut t, "lost").await);
    t.commit().await.unwrap();
    assert_eq!(cost_in(&written, "SHOE-43"), 2000);
    assert_eq!(
        amount_of(&db, &b, "LOSSES").await,
        2000,
        "the loss is in stock losses"
    );
    assert_eq!(
        amount_of(&db, &b, "COGS").await,
        0,
        "cost of goods holds costs of sales only"
    );
    assert_eq!(valuation(&db, &b, "SHOE-43").await.0, 18000);
    assert_eq!(amount_of(&db, &b, "INVENTORY").await, 18000);
    db.drop().await;
}

/// The account a line names for its cost holds money and values no stock, and exists.
#[tokio::test]
async fn a_cost_account_is_a_money_account_that_values_nothing() {
    let db = TestDb::fresh().await;
    let b = shop(&db).await;
    receive(&db.owner, &b, "r1", "LOC-BUGIS", "SHOE-43", 10, 20000).await;
    for (named, says) in [
        ("LOC-BUGIS", "LOC-BUGIS"),
        ("INVENTORY", "INVENTORY"),
        ("NOWHERE", "NOWHERE"),
    ] {
        let mut t = tx(&db.owner, &b).await;
        lock(&mut t, &["SHOE-43"]).await;
        ok(write(
            &mut t,
            quantity(&[
                ("LOC-BUGIS", "SHOE-43", "-1"),
                ("BND-WRITEOFF", "SHOE-43", "1"),
            ]),
        )
        .await);
        let mut loss = valued("SHOE-43", "-1", None);
        loss["values"]["cost_account"] = json!(named);
        let message = invalid(write(&mut t, money(vec![loss])).await);
        assert!(message.contains(says), "{named}: {message}");
        t.rollback().await.unwrap();
    }
    db.drop().await;
}
