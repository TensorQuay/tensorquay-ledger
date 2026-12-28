//! Goods that came, or were lost, on an earlier day (milestone M8; the stock pack 1.5). A delivery of 31 January entered on 1 February
//! stands on 31 January, in goods and in money, so that the month's end is right. What was sold in between keeps the cost it was sold
//! at. By staff it waits. The shop is `receive_guard.rs`'s. Written before the code.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

/// The stock pack these tests are of.
const STOCK: &str = "1.5";

fn manifest(path: &str) -> Manifest {
    let text =
        std::fs::read_to_string(format!("{}/../../packs/{path}", env!("CARGO_MANIFEST_DIR")))
            .unwrap();
    Manifest::parse(&text).unwrap()
}

fn modules() -> Arc<Modules> {
    Arc::new(
        Modules::new(vec![
            Box::new(ledger_mod_stock::Stock),
            Box::new(ledger_mod_sales::Sales),
            Box::new(ledger_mod_customers::Customers),
        ])
        .unwrap(),
    )
}

fn who(actor: &str) -> Principal {
    let (kind, person) = match actor.split_once(" for ") {
        Some((_, person)) => ("agent", Some(person.to_string())),
        None => ("person", None),
    };
    Principal {
        actor: actor.split(" for ").next().unwrap().into(),
        kind: kind.into(),
        on_behalf_of: person,
    }
}

async fn run(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run_as(&who(actor), command, &request, Some(key), false)
        .await
}

async fn ok(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, actor, command, inputs, key).await;
    assert!(reply.is_ok(), "{actor} {command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// Held for a person: the rule that held it, and the request's number.
async fn held(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> (String, String) {
    let reply = run(g, actor, command, inputs, key).await;
    let e = reply
        .error_body()
        .unwrap_or_else(|| panic!("{actor} {command} {key}: not held: {reply:?}"));
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{actor} {command}: {e:?}");
    (
        e.rule.as_ref().unwrap().id.clone(),
        e.facts["request"].as_str().unwrap().to_string(),
    )
}

struct Shop {
    /// Dropped with the shop, and its database with it.
    _db: TestDb,
    g: Gate,
}

/// Two shops of a business, its stock pack at a version. `mei` manages both; `sam` and `sue` are staff at Bugis, `tim` at Tampines;
/// each has a back-office agent. SHOE-38 came in once, forty at 26.00, from the owner. SHOE-39 and BEAD never did; five GIFTs
/// and a PIN were counted without a cost.
async fn shop(version: &str) -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["init", "--business", "Bugis Shoes"])
        .args(["--time-zone", "Asia/Singapore"])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(init.status.success());
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    // gifts counted before the packs came: there, and without a cost. No journal moves goods after them
    for (code, kind) in [("LOC-GIFTS", "quantity"), ("BND-COUNTED", "boundary")] {
        let made =
            json!({"code": code, "name": code, "kind": kind, "allow_negative": kind == "boundary"});
        ok(&g, "owner", "account.add", made, code).await;
    }
    let gifts = json!({"code": "GIFT", "name": "Gift", "kind": "good", "variants": [{"sku": "GIFT"}, {"sku": "PIN"}]});
    ok(&g, "owner", "item.add", gifts, "gifts").await;
    let counted = json!({"kind": "quantity", "lines": [
        {"account": "BND-COUNTED", "sku": "GIFT", "quantity": "-5"},
        {"account": "LOC-GIFTS", "sku": "GIFT", "quantity": "5"},
        {"account": "BND-COUNTED", "sku": "PIN", "quantity": "-1"},
        {"account": "LOC-GIFTS", "sku": "PIN", "quantity": "1"}]});
    ok(&g, "owner", "journal.post", counted, "gifts-counted").await;
    for path in [
        "reference/ref-stock-country-1.0.toml".to_string(),
        "reference/ref-sales-country-1.0.toml".to_string(),
        format!("domain/stock-{version}.toml"),
        "domain/sales-1.5.toml".to_string(),
    ] {
        let outcome = install(&installer, &manifest(&path), false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    let own = async |command: &str, inputs: Value, key: &str| {
        ok(&g, "owner", command, inputs, key).await;
    };
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("tax.rounding", "line"),
    ] {
        let set = json!({"code": code, "value": value});
        own("setting.set", set, &format!("set-{code}")).await;
    }
    for (code, kind) in [("BND-OPENING", "boundary"), ("OPENING", "money")] {
        let mut account = json!({"code": code, "name": code, "kind": kind, "allow_negative": true});
        if kind != "boundary" {
            account["currency"] = json!("SGD");
        }
        own("account.add", account, code).await;
    }
    for shop in ["BUGIS", "TAMP"] {
        let unit = json!({"code": format!("SHOP-{shop}"), "name": shop, "under": "ROOT"});
        own("unit.add", unit, &format!("u-{shop}")).await;
        let place = json!({"code": format!("LOC-{shop}"), "name": shop, "kind": "shop", "unit": format!("SHOP-{shop}")});
        own("location.add", place, &format!("l-{shop}")).await;
    }
    let goods = json!({"code": "SHOE", "name": "Shoe", "kind": "good",
                       "variants": [{"sku": "SHOE-38"}, {"sku": "SHOE-39"}, {"sku": "BEAD"}]});
    own("item.add", goods, "shoe").await;
    let supplier = json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]});
    own("party.add", supplier, "supply").await;
    own(
        "stock.receive",
        comes(&[("SHOE-38", "40", "26.00")]),
        "first",
    )
    .await;
    for (person, role, unit) in [
        ("mei", "manager", "ROOT"),
        ("sam", "staff", "SHOP-BUGIS"),
        ("sue", "staff", "SHOP-BUGIS"),
        ("tim", "staff", "SHOP-TAMP"),
    ] {
        let agent = format!("{person}-office");
        let actors = [
            (json!({"code": person, "kind": "person"}), person, role),
            (
                json!({"code": agent, "kind": "agent", "for": person}),
                agent.as_str(),
                "back-office-agent",
            ),
        ];
        for (actor, code, role) in actors {
            own("actor.add", actor, &format!("a-{code}")).await;
            let grant = json!({"actor": code, "role": role, "units": [unit]});
            own("role.grant", grant, &format!("g-{code}")).await;
        }
    }
    Shop { _db: db, g }
}

/// Sam's agent, and the manager's.
const MEIS: &str = "mei-office for mei";

/// Goods that arrive at Bugis: each its SKU, its pieces and the cost of one.
fn comes(lines: &[(&str, &str, &str)]) -> Value {
    comes_to("LOC-BUGIS", lines)
}

fn comes_to(location: &str, lines: &[(&str, &str, &str)]) -> Value {
    let lines: Vec<Value> = lines
        .iter()
        .map(|(sku, quantity, cost)| json!({"sku": sku, "quantity": quantity, "unit_cost": cost}))
        .collect();
    json!({"location": location, "supplier": "P-SUPPLY", "lines": lines})
}

/// The moment `days` ago, at noon by the shop's clock, and its day.
async fn ago(s: &Shop, days: i32) -> (String, String) {
    sqlx::query_as(
        "select to_char(d, 'YYYY-MM-DD') || 'T12:00:00+08:00', to_char(d, 'YYYY-MM-DD') \
           from (select (now() at time zone 'Asia/Singapore')::date - $1 as d) x",
    )
    .bind(days)
    .fetch_one(&s._db.owner)
    .await
    .unwrap()
}

fn on(mut inputs: Value, at: &str) -> Value {
    inputs["effective_at"] = json!(at);
    inputs
}

/// What lies at Bugis of a size at a day's end, and what two accounts hold: goods in stock, and what is owed for them.
async fn as_of(s: &Shop, sku: &str, day: &str) -> (i64, i64, i64) {
    sqlx::query_as(
        "with l as (select a.code, v.sku, l.quantity, l.amount_minor from kernel.entry e \
                      join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id \
                      join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
                      left join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id \
                     where e.phase = 'posted' and (e.effective_at at time zone 'Asia/Singapore')::date <= $2::date) \
         select coalesce(sum(quantity) filter (where code = 'LOC-BUGIS' and sku = $1), 0)::bigint, \
                coalesce(sum(amount_minor) filter (where code = 'INVENTORY'), 0)::bigint, \
                coalesce(sum(amount_minor) filter (where code = 'RECEIVED-NOT-BILLED'), 0)::bigint from l",
    )
    .bind(sku)
    .bind(day)
    .fetch_one(&s._db.owner)
    .await
    .unwrap()
}

/// The day a paper stands on.
async fn day_of(s: &Shop, number: &str) -> String {
    sqlx::query_scalar(
        "select (effective_at at time zone 'Asia/Singapore')::date::text from kernel.document where number = $1",
    )
    .bind(number)
    .fetch_one(&s._db.owner)
    .await
    .unwrap()
}

async fn sells(
    s: &Shop,
    sku: &str,
    quantity: &str,
    paid: &str,
    at: Option<&str>,
    key: &str,
) -> Value {
    let mut sale = json!({"location": "LOC-BUGIS", "payments": [{"method": "cash", "amount": paid}],
        "lines": [{"sku": sku, "quantity": quantity, "unit_price": "109.00", "tax_code": "SR"}]});
    if let Some(at) = at {
        sale["effective_at"] = json!(at);
    }
    ok(&s.g, "owner", "sale.record", sale, key).await
}

/// The delivery stands on its day: that day's end has it, in goods, in what they are worth and in what is owed; the day before not.
#[tokio::test]
async fn a_delivery_stands_on_the_day_it_came() {
    let s = shop(STOCK).await;
    let ((at, day), (_, before)) = (ago(&s, 31).await, ago(&s, 32).await);
    let came = on(comes(&[("SHOE-39", "5", "20.00")]), &at);
    let done = ok(&s.g, "mei", "stock.receive", came.clone(), "came").await;
    assert_eq!(day_of(&s, done["document"].as_str().unwrap()).await, day);
    assert_eq!(as_of(&s, "SHOE-39", &before).await, (0, 0, 0));
    assert_eq!(as_of(&s, "SHOE-39", &day).await, (5, 10_000, -10_000));
    // sent again under its key, it is answered and not done twice
    ok(&s.g, "mei", "stock.receive", came, "came").await;
    assert_eq!(as_of(&s, "SHOE-39", &day).await, (5, 10_000, -10_000));
    // the report says it too
    let asked = json!({"code": "stock-on-hand", "period": format!("{before}..{day}")});
    let reply =
        s.g.read_as(&who("owner"), "report.run", asked.as_object().unwrap())
            .await;
    let rows = reply.result_value().unwrap_or_else(|| panic!("{reply:?}"))["rows"].to_string();
    assert!(
        rows.contains("SHOE-39") && !rows.contains("SHOE-38"),
        "{rows}"
    );
}

/// Neither goods nor a loss is recorded before it is there.
#[tokio::test]
async fn what_is_still_to_come_is_refused() {
    let s = shop(STOCK).await;
    let (tomorrow, _) = ago(&s, -1).await;
    let lost = json!({"location": "LOC-BUGIS", "reason": "lost", "lines": [{"sku": "SHOE-38", "quantity": "1"}]});
    for (n, (command, inputs)) in [
        ("stock.receive", comes(&[("SHOE-39", "5", "20.00")])),
        ("stock.adjust", lost),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = run(
            &s.g,
            "owner",
            command,
            on(inputs, &tomorrow),
            &format!("t{n}"),
        )
        .await;
        let error = reply
            .error_body()
            .unwrap_or_else(|| panic!("{command}: {reply:?}"));
        assert_eq!(error.code, ErrorCode::Invalid);
        assert!(
            error.message.contains(&tomorrow) && error.message.contains("in the future"),
            "{}",
            error.message
        );
    }
}

/// By staff it waits, by the pack's rule; an agent's by the gate, with no rule. Approved, each stands on its own day. Today's passes.
#[tokio::test]
async fn an_earlier_day_by_staff_waits_and_stands_on_its_day() {
    let s = shop(STOCK).await;
    let (at, day) = ago(&s, 3).await;
    for (n, (actor, rule)) in [("sam", "receipt-back-dated"), (MEIS, "agent-other-day")]
        .into_iter()
        .enumerate()
    {
        let came = on(comes(&[("SHOE-39", "1", "20.00")]), &at);
        let (held_by, request) = held(&s.g, actor, "stock.receive", came, &format!("w{n}")).await;
        assert_eq!(held_by, rule, "{actor}");
        assert_eq!(
            as_of(&s, "SHOE-39", &day).await.0,
            i64::try_from(n).unwrap()
        );
        let yes = json!({"request": request});
        ok(&s.g, "owner", "approval.approve", yes, &format!("y{n}")).await;
        assert_eq!(
            as_of(&s, "SHOE-39", &day).await.0,
            i64::try_from(n).unwrap() + 1,
            "{actor}"
        );
    }
    ok(
        &s.g,
        "sam",
        "stock.receive",
        comes(&[("SHOE-39", "1", "20.00")]),
        "now",
    )
    .await;
}

/// A role of the shop's own may receive goods and read no cost: it is told how many were sold since, and not what they cost.
#[tokio::test]
async fn who_reads_no_cost_is_told_how_many_only() {
    let s = shop(STOCK).await;
    sells(&s, "SHOE-38", "3", "327.00", None, "sold").await;
    for (command, inputs, key) in [
        (
            "role.add",
            json!({"code": "receiver", "name": "Receives goods"}),
            "r1",
        ),
        (
            "permission.set",
            json!({"role": "receiver", "resource": "command:stock.receive", "scope": "all"}),
            "r2",
        ),
        (
            "permission.set",
            json!({"role": "receiver", "resource": "read:event.list", "scope": "all"}),
            "r3",
        ),
        ("actor.add", json!({"code": "rae", "kind": "person"}), "r4"),
        (
            "role.grant",
            json!({"actor": "rae", "role": "receiver", "units": ["ROOT"]}),
            "r5",
        ),
    ] {
        ok(&s.g, "owner", command, inputs, key).await;
    }
    let (at, _) = ago(&s, 3).await;
    let came = on(comes(&[("SHOE-38", "1", "20.00")]), &at);
    let done = ok(&s.g, "rae", "stock.receive", came, "rae").await;
    assert_eq!(
        done["sold_since"],
        json!([{"sku": "SHOE-38", "quantity": "3"}]),
        "{done}"
    );
}

/// Sold since that day at the average of their moment: none of it is worked out anew, and the answer says how many. What they cost
/// is told to who may read it.
#[tokio::test]
async fn what_was_sold_since_keeps_its_cost_and_is_said() {
    let s = shop(STOCK).await;
    sells(&s, "SHOE-38", "3", "327.00", None, "sold").await;
    let cost = async || -> i64 {
        sqlx::query_scalar(
            "select coalesce(sum(l.amount_minor), 0)::bigint from kernel.entry_line l \
               join kernel.account a on a.business_id = l.business_id and a.id = l.account_id where a.code = 'COGS'",
        )
        .fetch_one(&s._db.owner)
        .await
        .unwrap()
    };
    assert_eq!(cost().await, 3 * 2_600);
    let (at, _) = ago(&s, 3).await;
    let done = ok(
        &s.g,
        "mei",
        "stock.receive",
        on(
            comes(&[("SHOE-38", "10", "20.00"), ("SHOE-39", "1", "20.00")]),
            &at,
        ),
        "late",
    )
    .await;
    assert_eq!(cost().await, 3 * 2_600, "nothing sold is changed");
    assert_eq!(
        done["sold_since"],
        json!([{"sku": "SHOE-38", "quantity": "3", "cost_minor": 7_800}]),
        "none of the other size: {done}"
    );
    assert_eq!(
        done["note"],
        "sold since then: 3 of SHOE-38. They keep the cost they were sold at"
    );
    assert!(done.get("settled").is_none(), "{done}");
    // staff read how many, and not what they cost
    let came = on(comes(&[("SHOE-38", "1", "20.00")]), &at);
    let (_, request) = held(&s.g, "sam", "stock.receive", came.clone(), "sams").await;
    ok(
        &s.g,
        "owner",
        "approval.approve",
        json!({"request": request}),
        "yes",
    )
    .await;
    let again = run(&s.g, "sam", "stock.receive", came, "sams").await;
    let told = again.to_json();
    assert!(
        !told.contains("7800") && !told.contains("cost_minor"),
        "{told}"
    );
    // one of today has nothing to say
    let today = ok(
        &s.g,
        "mei",
        "stock.receive",
        comes(&[("SHOE-38", "1", "20.00")]),
        "today",
    )
    .await;
    assert!(today.get("note").is_none(), "{today}");
}

/// Two deliveries entered in the wrong order: the guard measures by the last one entered, whatever its day.
#[tokio::test]
async fn the_guard_goes_by_the_order_of_entry() {
    let s = shop(STOCK).await;
    let (at, _) = ago(&s, 10).await;
    // forty at 26.00 are there; an older delivery at 13.00 is entered after them
    ok(
        &s.g,
        "owner",
        "stock.receive",
        on(comes(&[("SHOE-38", "5", "13.00")]), &at),
        "older",
    )
    .await;
    ok(
        &s.g,
        "sam",
        "stock.receive",
        comes(&[("SHOE-38", "1", "13.00")]),
        "same",
    )
    .await;
    let (rule, _) = held(
        &s.g,
        "sam",
        "stock.receive",
        comes(&[("SHOE-38", "1", "26.01")]),
        "far",
    )
    .await;
    assert_eq!(
        rule, "receipt-cost-far",
        "over twice the 13.00 entered last"
    );
}

/// A loss of an earlier day stands on it, in goods and in money.
#[tokio::test]
async fn a_loss_stands_on_the_day_it_happened() {
    let s = shop(STOCK).await;
    let ((early, _), (at, day), (_, before)) =
        (ago(&s, 9).await, ago(&s, 2).await, ago(&s, 3).await);
    ok(
        &s.g,
        "owner",
        "stock.receive",
        on(comes(&[("SHOE-39", "5", "20.00")]), &early),
        "came",
    )
    .await;
    let lost = json!({"location": "LOC-BUGIS", "reason": "damaged", "lines": [{"sku": "SHOE-39", "quantity": "2"}]});
    ok(&s.g, "mei", "stock.adjust", on(lost, &at), "lost").await;
    assert_eq!(as_of(&s, "SHOE-39", &before).await.0, 5);
    let (left, worth, _) = as_of(&s, "SHOE-39", &day).await;
    assert_eq!((left, worth), (3, 6_000));
}

/// Lost on the way: not before it was sent. One that waited without a day still goes through, on the day it was asked.
#[tokio::test]
async fn a_loss_on_the_way_is_not_before_the_sending() {
    let s = shop(STOCK).await;
    let way = json!({"code": "LOC-TRANSIT", "name": "On the way", "kind": "in-transit"});
    ok(&s.g, "owner", "location.add", way, "way").await;
    let sent = json!({"from": "LOC-BUGIS", "to": "LOC-TAMP", "by_transit": true, "lines": [{"sku": "SHOE-38", "quantity": "5"}]});
    let sent = ok(&s.g, "mei", "stock.move", sent, "sent").await;
    let loss = json!({"of": sent["document"], "location": "LOC-TRANSIT", "reason": "lost",
                      "lines": [{"sku": "SHOE-38", "quantity": "1"}]});
    let (yesterday, _) = ago(&s, 1).await;
    let reply = run(
        &s.g,
        "owner",
        "stock.adjust",
        on(loss.clone(), &yesterday),
        "before",
    )
    .await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert!(error.message.contains("was sent"), "{}", error.message);
    let (_, request) = held(&s.g, "sam", "stock.adjust", loss, "waited").await;
    ok(
        &s.g,
        "owner",
        "approval.approve",
        json!({"request": request}),
        "yes",
    )
    .await;
}

/// What came back to the shelf wasn't sold, and nothing is said where none is left; a sale of before that day doesn't count.
#[tokio::test]
async fn what_came_back_was_not_sold() {
    let s = shop(STOCK).await;
    let ((long_ago, _), (at, _)) = (ago(&s, 9).await, ago(&s, 3).await);
    sells(&s, "SHOE-38", "2", "218.00", Some(&long_ago), "before").await;
    let sold = sells(&s, "SHOE-38", "1", "109.00", None, "sold").await;
    let back = json!({"of": sold["document"], "lines": [{"sku": "SHOE-38", "quantity": "1"}], "restock": true,
                      "payments": [{"method": "cash", "amount": "109.00"}]});
    ok(&s.g, "owner", "refund.record", back, "back").await;
    let came = on(comes(&[("SHOE-38", "10", "20.00")]), &at);
    let done = ok(&s.g, "mei", "stock.receive", came, "late").await;
    assert!(
        done.get("sold_since").is_none() && done.get("note").is_none(),
        "{done}"
    );
}

/// The place may go below zero, and the forty that were there are sold: what goes out next is below, at the 26.00 known then.
async fn below_zero(s: &Shop) {
    let below = json!({"location": "LOC-BUGIS", "back_orders": true});
    ok(&s.g, "owner", "location.set", below, "below").await;
    let (at, _) = ago(s, 9).await;
    sells(s, "SHOE-38", "40", "4360.00", Some(&at), "all").await;
}

/// What a command wrote to the cost of goods: how many days ago, and how much, the oldest first.
async fn costs_of(s: &Shop, key: &str) -> Vec<(i32, i64)> {
    sqlx::query_as(
        "select (now() at time zone 'Asia/Singapore')::date - (e.effective_at at time zone 'Asia/Singapore')::date, \
                sum(l.amount_minor)::bigint \
           from kernel.event w join kernel.entry e on e.business_id = w.business_id and e.event_id = w.id \
           join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id \
           join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
          where w.idempotency_key = $1 and a.code = 'COGS' group by 1 order by 1 desc",
    )
    .bind(key)
    .fetch_all(&s._db.owner)
    .await
    .unwrap()
}

/// What the books hold as goods and as cost of goods, and what the night's check finds.
async fn books(s: &Shop) -> (i64, i64, Value) {
    sqlx::query_as(
        "select (select coalesce(sum(k.amount_posted_minor), 0)::bigint from kernel.balance k join kernel.account a \
                   on a.business_id = k.business_id and a.id = k.account_id where a.code = 'INVENTORY'), \
                (select coalesce(sum(k.amount_posted_minor), 0)::bigint from kernel.balance k join kernel.account a \
                   on a.business_id = k.business_id and a.id = k.account_id where a.code = 'COGS'), \
                (select kernel.reconcile(id) from foundation.business limit 1)",
    )
    .fetch_one(&s._db.owner)
    .await
    .unwrap()
}

/// Ten came five days ago at 20.00 and are entered now; four were sold two days ago, beyond what the books had, at the 26.00 known then.
/// The delivery's day has all of it, 200.00, and no cost of goods; the 6.00 a piece too much go back on the day of the sale.
#[tokio::test]
async fn what_was_sold_before_it_was_entered_is_settled_on_the_day_it_was_sold() {
    let s = shop(STOCK).await;
    below_zero(&s).await;
    let ((sold_at, sold_on), (at, day)) = (ago(&s, 2).await, ago(&s, 5).await);
    sells(&s, "SHOE-38", "4", "436.00", Some(&sold_at), "sold").await;
    let before = as_of(&s, "SHOE-38", &day).await;
    let came = on(comes(&[("SHOE-38", "10", "20.00")]), &at);
    let done = ok(&s.g, "mei", "stock.receive", came.clone(), "late").await;
    let after = as_of(&s, "SHOE-38", &day).await;
    assert_eq!(
        (after.0 - before.0, after.1 - before.1, after.2 - before.2),
        (10, 20_000, -20_000),
        "the whole of it on its day"
    );
    assert_eq!(costs_of(&s, "late").await, [(2, -2_400)]);
    assert_eq!(done["lines"][0]["value_minor"], 20_000, "{done}");
    assert_eq!(done["settled_minor"], -2_400, "{done}");
    assert_eq!(
        done["settled"],
        format!("4 were sold before this delivery was entered, at the cost known then: the difference stands on {sold_on}").as_str()
    );
    assert!(
        done["note"]
            .as_str()
            .unwrap()
            .ends_with("but for those settled now"),
        "{done}"
    );
    // six are left, at 20.00 each; and the same key does nothing twice
    let now = books(&s).await;
    assert_eq!(now, (12_000, 4_400 * 26 - 2_400, json!([])));
    ok(&s.g, "mei", "stock.receive", came, "late").await;
    assert_eq!(books(&s).await, now);
    // undone, all of it goes back
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "late"}),
        "undone",
    )
    .await;
    assert_eq!(books(&s).await, (-10_400, 4_400 * 26, json!([])));
    // the entry of that day, and what took it back: of the shop, and without a paper. A paper with two money entries has its tax twice
    // in what a return is made of
    let bare: Vec<(String, bool)> = sqlx::query_as(
        "select u.code, e.reverses_entry_id is not null from kernel.entry e \
           join foundation.org_unit u on u.business_id = e.business_id and u.id = e.org_unit_id \
          where e.document_id is null order by e.id",
    )
    .fetch_all(&s._db.owner)
    .await
    .unwrap();
    assert_eq!(
        bare,
        [
            ("SHOP-BUGIS".to_string(), false),
            ("SHOP-BUGIS".to_string(), true)
        ]
    );
    let papers: i64 = sqlx::query_scalar(
        "select max(n) from (select count(*) as n from kernel.entry e \
          where e.kind = 'money' and e.document_id is not null and e.reverses_entry_id is null group by e.document_id) x",
    )
    .fetch_one(&s._db.owner)
    .await
    .unwrap();
    assert_eq!(papers, 1);
}

/// Sold, given back and put on the shelf: the sale before it is the one that went without.
#[tokio::test]
async fn a_sale_given_back_is_not_settled() {
    let s = shop(STOCK).await;
    below_zero(&s).await;
    let mut last = Value::Null;
    for days in [3, 2] {
        let (at, _) = ago(&s, days).await;
        last = sells(
            &s,
            "SHOE-38",
            "4",
            "436.00",
            Some(&at),
            &format!("sold-{days}"),
        )
        .await;
    }
    let back = json!({"of": last["document"], "lines": [{"sku": "SHOE-38", "quantity": "4"}], "restock": true,
                      "payments": [{"method": "cash", "amount": "436.00"}]});
    ok(&s.g, "owner", "refund.record", back, "back").await;
    let (at, _) = ago(&s, 5).await;
    let came = on(comes(&[("SHOE-38", "10", "20.00")]), &at);
    ok(&s.g, "mei", "stock.receive", came, "late").await;
    assert_eq!(costs_of(&s, "late").await, [(3, -2_400)]);
}

/// Sold on the delivery's day, or before it: settled in the delivery's own entry, on its day.
#[tokio::test]
async fn what_was_sold_before_its_day_is_settled_on_its_day() {
    let s = shop(STOCK).await;
    below_zero(&s).await;
    let ((sold_at, _), (at, day)) = (ago(&s, 5).await, ago(&s, 2).await);
    sells(&s, "SHOE-38", "3", "327.00", Some(&sold_at), "sold").await;
    // the same day, after it came
    let evening = at.replace("T12:", "T18:");
    sells(&s, "SHOE-38", "1", "109.00", Some(&evening), "sold-too").await;
    let came = on(comes(&[("SHOE-38", "10", "20.00")]), &at);
    let done = ok(&s.g, "mei", "stock.receive", came, "late").await;
    assert_eq!(costs_of(&s, "late").await, [(2, -2_400)]);
    assert!(
        done["settled"]
            .as_str()
            .unwrap()
            .ends_with(&format!("stands on {day}")),
        "{done}"
    );
    let entries: i64 = sqlx::query_scalar(
        "select count(*) from kernel.entry e join kernel.event w on w.business_id = e.business_id and w.id = e.event_id \
          where w.idempotency_key = 'late' and e.kind = 'money'",
    )
    .fetch_one(&s._db.owner)
    .await
    .unwrap();
    assert_eq!(entries, 1);
}

/// Ten are below zero, of three days. Seven come and cover the first seven; the next delivery goes on where that one ended, and so does
/// a second line of the same size.
#[tokio::test]
async fn a_delivery_covers_the_first_that_went_without() {
    let s = shop(STOCK).await;
    below_zero(&s).await;
    for (days, quantity, paid) in [(4, "3", "327.00"), (3, "3", "327.00"), (2, "4", "436.00")] {
        let (at, _) = ago(&s, days).await;
        sells(
            &s,
            "SHOE-38",
            quantity,
            paid,
            Some(&at),
            &format!("sold-{days}"),
        )
        .await;
    }
    let (at, _) = ago(&s, 5).await;
    let seven = on(comes(&[("SHOE-38", "7", "20.00")]), &at);
    let done = ok(&s.g, "mei", "stock.receive", seven, "seven").await;
    assert_eq!(
        costs_of(&s, "seven").await,
        [(4, -1_800), (3, -1_800), (2, -600)]
    );
    assert!(
        done["settled"]
            .as_str()
            .unwrap()
            .contains("stands on 3 days from "),
        "{done}"
    );
    let rest = on(
        comes(&[("SHOE-38", "1", "20.00"), ("SHOE-38", "9", "21.00")]),
        &at,
    );
    ok(&s.g, "mei", "stock.receive", rest, "rest").await;
    assert_eq!(costs_of(&s, "rest").await, [(2, -600 - 2 * 500)]);
    assert_eq!(books(&s).await.2, json!([]));
}

/// Halves at 19.99 for 26.00: the parts are rounded together, so they add up to the cent.
#[tokio::test]
async fn the_parts_add_up_to_the_cent() {
    let s = shop(STOCK).await;
    below_zero(&s).await;
    for days in [4, 3, 2] {
        let (at, _) = ago(&s, days).await;
        sells(
            &s,
            "SHOE-38",
            "0.5",
            "54.50",
            Some(&at),
            &format!("sold-{days}"),
        )
        .await;
    }
    let (at, _) = ago(&s, 5).await;
    let came = on(comes(&[("SHOE-38", "1.5", "19.99")]), &at);
    let done = ok(&s.g, "mei", "stock.receive", came, "late").await;
    let parts = costs_of(&s, "late").await;
    assert_eq!(parts.len(), 3, "{parts:?}");
    assert_eq!(
        json!(parts.iter().map(|part| part.1).sum::<i64>()),
        done["settled_minor"]
    );
    assert!(
        parts.iter().all(|part| (-301..=-300).contains(&part.1)),
        "{parts:?}"
    );
    assert_eq!(books(&s).await, (0, 4_000 * 26 + 2_999, json!([])));
}

/// A sale that was undone went out as little as it came back: the one before it is settled.
#[tokio::test]
async fn a_sale_undone_is_not_settled() {
    let s = shop(STOCK).await;
    below_zero(&s).await;
    for days in [3, 2] {
        let (at, _) = ago(&s, days).await;
        sells(
            &s,
            "SHOE-38",
            "4",
            "436.00",
            Some(&at),
            &format!("sold-{days}"),
        )
        .await;
    }
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "sold-2"}),
        "undone",
    )
    .await;
    let (at, _) = ago(&s, 5).await;
    let came = on(comes(&[("SHOE-38", "10", "20.00")]), &at);
    ok(&s.g, "mei", "stock.receive", came, "late").await;
    assert_eq!(costs_of(&s, "late").await, [(3, -2_400)]);
}

/// What came back since, of a sale of before that day, was not sold since: the three that were are said all the same.
#[tokio::test]
async fn a_sale_of_before_that_came_back_hides_nothing() {
    let s = shop(STOCK).await;
    let ((long_ago, _), (at, _)) = (ago(&s, 9).await, ago(&s, 3).await);
    let before = sells(&s, "SHOE-38", "3", "327.00", Some(&long_ago), "before").await;
    sells(&s, "SHOE-38", "3", "327.00", None, "since").await;
    let back = json!({"of": before["document"], "lines": [{"sku": "SHOE-38", "quantity": "3"}], "restock": true,
                      "payments": [{"method": "cash", "amount": "327.00"}]});
    ok(&s.g, "owner", "refund.record", back, "back").await;
    let came = on(comes(&[("SHOE-38", "10", "20.00")]), &at);
    let done = ok(&s.g, "mei", "stock.receive", came, "late").await;
    assert_eq!(done["sold_since"][0]["quantity"], "3", "{done}");
}

/// A yes to the day is no yes to the cost: 13.00 of yesterday, approved for its day, isn't the point the next is measured against.
#[tokio::test]
async fn a_yes_to_the_day_is_no_yes_to_the_cost() {
    let s = shop(STOCK).await;
    let (at, _) = ago(&s, 1).await;
    // half of 26.00 is not far; it waits for its day alone
    let came = on(comes(&[("SHOE-38", "1", "13.00")]), &at);
    let (rule, request) = held(&s.g, "sam", "stock.receive", came, "day").await;
    assert_eq!(rule, "receipt-back-dated");
    let yes = json!({"request": request});
    ok(&s.g, "mei", "approval.approve", yes, "yes").await;
    let next = comes(&[("SHOE-38", "1", "6.50")]);
    let (rule, request) = held(&s.g, "sam", "stock.receive", next, "cost").await;
    assert_eq!(rule, "receipt-cost-far");
    // approved for its cost it is the point
    ok(
        &s.g,
        "mei",
        "approval.approve",
        json!({"request": request}),
        "yes-cost",
    )
    .await;
    ok(
        &s.g,
        "sam",
        "stock.receive",
        comes(&[("SHOE-38", "1", "6.50")]),
        "now",
    )
    .await;
}
