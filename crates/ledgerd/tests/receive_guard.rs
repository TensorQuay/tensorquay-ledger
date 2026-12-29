//! What goods cost is not moved unasked (milestone M8; the stock pack 1.3). A sale under its cost waits for a person (sales 1.4),
//! and what goods cost is an average that whoever receives them moves. So goods received at under half or over twice their cost wait.
//! Measured against a point that stands still: the cost on the last receipt somebody else made, or another person approved. Not the
//! average after it: one's own cheap goods are in that. Half of a half of a half, each no less than half of the one before, is far. Written before the pack and its fact.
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
use ledger_services::packs::{Manifest, Outcome, install, upgrade};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

/// The stock pack these tests are of.
const STOCK: &str = "1.3";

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
    installer: Gate,
}

/// Two shops of a business, its stock pack at a version. `mei` manages both; `sam` and `sue` are staff at Bugis, `tim` at Tampines;
/// each has a back-office agent. SHOE-38 came in once, forty at 26.00, from the owner. SHOE-39 and BEAD never did; five GIFTs
/// and a PIN were counted without a cost.
async fn shop(version: &str) -> Shop {
    let s = nobody_but_the_owner(version).await;
    for (person, role, unit) in [
        ("mei", "manager", "ROOT"),
        ("sam", "staff", "SHOP-BUGIS"),
        ("sue", "staff", "SHOP-BUGIS"),
        ("tim", "staff", "SHOP-TAMP"),
    ] {
        joins(&s, person, role, unit).await;
    }
    s
}

/// A person with a role at a unit, and their back-office agent.
async fn joins(s: &Shop, person: &str, role: &str, unit: &str) {
    let who = json!({"code": person, "kind": "person"});
    ok(&s.g, "owner", "actor.add", who, &format!("a-{person}")).await;
    let grant = json!({"actor": person, "role": role, "units": [unit]});
    ok(&s.g, "owner", "role.grant", grant, &format!("g-{person}")).await;
    has_an_agent(s, person, unit).await;
}

async fn has_an_agent(s: &Shop, person: &str, unit: &str) {
    let agent = format!("{person}-office");
    let who = json!({"code": agent, "kind": "agent", "for": person});
    ok(&s.g, "owner", "actor.add", who, &format!("a-{agent}")).await;
    let grant = json!({"actor": agent, "role": "back-office-agent", "units": [unit]});
    ok(&s.g, "owner", "role.grant", grant, &format!("g-{agent}")).await;
}

/// The same shops and goods, and a business of one person.
async fn nobody_but_the_owner(version: &str) -> Shop {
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
    Shop {
        _db: db,
        g,
        installer,
    }
}

/// Sam's agent, and the manager's.
const SAMS: &str = "sam-office for sam";
const MEIS: &str = "mei-office for mei";
const FAR: &str = "receipt-cost-far";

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

/// One shoe of size 38 received by somebody, at a cost.
async fn takes(s: &Shop, actor: &str, cost: &str, key: &str) {
    let one = comes(&[("SHOE-38", "1", cost)]);
    ok(&s.g, actor, "stock.receive", one, key).await;
}

/// The same, and it waits because of its cost: the request's number.
async fn waits(s: &Shop, actor: &str, cost: &str, key: &str) -> String {
    let one = comes(&[("SHOE-38", "1", cost)]);
    let (rule, request) = held(&s.g, actor, "stock.receive", one, key).await;
    assert_eq!(rule, FAR, "{actor} {cost}");
    request
}

async fn approved(s: &Shop, request: &str, key: &str) {
    let yes = json!({"request": request});
    ok(&s.g, "mei", "approval.approve", yes, key).await;
}

/// The words a reply warns with.
fn warned(reply: &Reply) -> Vec<String> {
    assert!(reply.is_ok(), "{reply:?}");
    reply
        .warnings()
        .iter()
        .filter_map(|warning| warning["message"].as_str().map(str::to_string))
        .collect()
}

/// 26.00 until now: 13.00 is half and 52.00 twice. A cent beyond either waits, for staff and for an agent, the manager's too.
#[tokio::test]
async fn half_and_twice_pass_and_a_cent_beyond_waits() {
    // each in a shop of their own: what one receives is another's point
    for actor in ["sam", SAMS, MEIS] {
        let s = shop(STOCK).await;
        takes(&s, actor, "13.00", "half").await;
        takes(&s, actor, "52.00", "twice").await;
        waits(&s, actor, "12.99", "under").await;
        waits(&s, actor, "52.01", "over").await;
    }
}

/// The way round: at half, at half of that, and at half again. Each is half of the average of its moment; the point stands.
#[tokio::test]
async fn halves_of_halves_wait() {
    let s = shop(STOCK).await;
    let many = |cost: &str| comes(&[("SHOE-38", "100000", cost)]);
    ok(&s.g, "sam", "stock.receive", many("13.00"), "one").await;
    let (rule, _) = held(&s.g, "sam", "stock.receive", many("6.60"), "two").await;
    assert_eq!(rule, FAR);
    // nor through their agent, whose receipts are their person's, and the other way round
    let (rule, _) = held(&s.g, SAMS, "stock.receive", many("6.60"), "three").await;
    assert_eq!(rule, FAR);
    ok(&s.g, SAMS, "stock.receive", many("13.00"), "four").await;
    waits(&s, "sam", "6.60", "five").await;
}

/// The same as lines of one receipt: all are measured against what stood before it.
#[tokio::test]
async fn lines_of_one_receipt_are_no_steps() {
    let s = shop(STOCK).await;
    let steps = comes(&[
        ("SHOE-38", "1000", "13.00"),
        ("SHOE-38", "100000", "6.57"),
        ("SHOE-38", "9999999", "3.29"),
    ]);
    let (rule, _) = held(&s.g, "sam", "stock.receive", steps, "steps").await;
    assert_eq!(rule, FAR);
    let both = comes(&[("SHOE-38", "1", "13.00"), ("SHOE-38", "1", "52.00")]);
    ok(&s.g, "sam", "stock.receive", both, "both").await;
}

/// One line far from its cost is enough, wherever it stands among the others.
#[tokio::test]
async fn one_line_is_enough() {
    let s = shop(STOCK).await;
    let first = comes(&[("SHOE-39", "10", "100.00")]);
    ok(&s.g, "owner", "stock.receive", first, "39").await;
    for (n, lines) in [
        [("SHOE-38", "1", "26.00"), ("SHOE-39", "1", "10.00")],
        [("SHOE-39", "1", "10.00"), ("SHOE-38", "1", "26.00")],
    ]
    .into_iter()
    .enumerate()
    {
        let (rule, _) = held(
            &s.g,
            "sam",
            "stock.receive",
            comes(&lines),
            &format!("l{n}"),
        )
        .await;
        assert_eq!(rule, FAR);
    }
    let fair = comes(&[("SHOE-38", "1", "26.00"), ("SHOE-39", "1", "100.00")]);
    ok(&s.g, "sam", "stock.receive", fair, "fair").await;
}

/// What somebody else typed moves the point, and it is what they typed: forty at 26.00 are there, forty come at 13.00.
#[tokio::test]
async fn another_s_receipt_moves_the_point() {
    let s = shop(STOCK).await;
    let forty = comes(&[("SHOE-38", "40", "13.00")]);
    ok(&s.g, "mei", "stock.receive", forty, "m").await;
    takes(&s, "sam", "6.50", "half").await;
    waits(&s, "sam", "6.49", "under").await;
    takes(&s, "sam", "26.00", "twice").await;
    waits(&s, "sam", "26.01", "over").await;
    // on two lines of one receipt: ten at 10.00 and thirty at 30.00 are 25.00 each
    let two = comes(&[("SHOE-38", "10", "10.00"), ("SHOE-38", "30", "30.00")]);
    ok(&s.g, "mei", "stock.receive", two, "two").await;
    takes(&s, "sam", "12.50", "half-of-two").await;
    waits(&s, "sam", "12.49", "under-two").await;
}

/// An honest delivery between two cheap ones takes no step for who received the cheap ones: the average it leaves behind is
/// 13.04, and the point is the 26.00 that was typed.
#[tokio::test]
async fn honest_receipts_between_are_no_steps() {
    let s = shop(STOCK).await;
    let of = |quantity: &str, cost: &str| comes(&[("SHOE-38", quantity, cost)]);
    ok(&s.g, "sam", "stock.receive", of("10000", "13.00"), "s1").await;
    ok(&s.g, "mei", "stock.receive", of("10", "26.00"), "m1").await;
    let (rule, _) = held(&s.g, "sam", "stock.receive", of("100000", "6.52"), "s2").await;
    assert_eq!(rule, FAR);
    ok(&s.g, "sue", "stock.receive", of("10", "26.00"), "m2").await;
    let (rule, _) = held(&s.g, "sam", "stock.receive", of("100000", "6.52"), "s3").await;
    assert_eq!(rule, FAR);
}

/// A price that changed is asked once: what a person approved is the point from then on, though it is one's own receipt.
#[tokio::test]
async fn a_yes_moves_the_point() {
    let s = shop(STOCK).await;
    let many = comes(&[("SHOE-38", "100000", "60.00")]);
    let (_, request) = held(&s.g, "sam", "stock.receive", many.clone(), "dear").await;
    approved(&s, &request, "yes").await;
    ok(&s.g, "sam", "stock.receive", many, "again").await;
    waits(&s, "sam", "26.00", "as-before").await;
}

/// An owner alone: nobody else may say yes, so their own is the one there is (M8). A price that moved for good is asked about once, and
/// not at every delivery; and a receipt that passes unasked is no step, as everywhere.
#[tokio::test]
async fn an_owner_alone_is_asked_once() {
    let s = nobody_but_the_owner(STOCK).await;
    has_an_agent(&s, "owner", "ROOT").await;
    let agent = "owner-office for owner";
    let request = waits(&s, agent, "60.00", "dear").await;
    let yes = json!({"request": request});
    ok(&s.g, "owner", "approval.approve", yes, "yes").await;
    takes(&s, agent, "60.00", "next").await;
    takes(&s, agent, "120.00", "twice").await;
    waits(&s, agent, "120.01", "over-twice").await;
    waits(&s, agent, "29.99", "under-half").await;
}

/// Yesterday's delivery, typed in by the agent today, at a price that moved: held for its day and for its cost, one yes answers both, and
/// the price has moved.
#[tokio::test]
async fn an_owner_alone_is_asked_once_for_yesterday_s_delivery() {
    let s = nobody_but_the_owner("1.5").await;
    has_an_agent(&s, "owner", "ROOT").await;
    let agent = "owner-office for owner";
    let yesterday: String = sqlx::query_scalar(
        "select to_char((now() at time zone 'Asia/Singapore')::date - 1, 'YYYY-MM-DD') || 'T12:00:00+08:00'",
    )
    .fetch_one(&s._db.owner)
    .await
    .unwrap();
    let mut came = comes(&[("SHOE-38", "1", "60.00")]);
    came["effective_at"] = json!(yesterday);
    let (_, request) = held(&s.g, agent, "stock.receive", came, "yesterday").await;
    let rules: Vec<String> =
        sqlx::query_scalar("select unnest(rules) from control.pending_command where number = $1")
            .bind(&request)
            .fetch_all(&s._db.owner)
            .await
            .unwrap();
    for rule in ["agent-other-day", FAR] {
        assert!(rules.iter().any(|one| one == rule), "{rule}: {rules:?}");
    }
    let yes = json!({"request": request});
    ok(&s.g, "owner", "approval.approve", yes, "yes").await;
    takes(&s, agent, "60.00", "today").await;
    waits(&s, agent, "120.01", "over-twice").await;
}

/// And staff who may not approve join: they are measured against the new price too, and the owner's yes still counts.
#[tokio::test]
async fn staff_who_join_an_owner_alone_have_the_new_price() {
    let s = nobody_but_the_owner(STOCK).await;
    has_an_agent(&s, "owner", "ROOT").await;
    let agent = "owner-office for owner";
    let request = waits(&s, agent, "60.00", "dear").await;
    let yes = json!({"request": request});
    ok(&s.g, "owner", "approval.approve", yes, "yes").await;
    joins(&s, "sam", "staff", "SHOP-BUGIS").await;
    waits(&s, "sam", "26.00", "as-before").await;
    takes(&s, "sam", "60.00", "as-now").await;
    let request = waits(&s, agent, "130.00", "dearer").await;
    let yes = json!({"request": request});
    ok(&s.g, "owner", "approval.approve", yes, "yes-again").await;
    takes(&s, agent, "130.00", "dearer-again").await;
}

/// The owner's yes to something else than the cost says nothing about the cost: here to a large delivery, by a rule of their own.
#[tokio::test]
async fn an_owner_s_yes_to_a_large_delivery_moves_nothing() {
    let s = nobody_but_the_owner(STOCK).await;
    has_an_agent(&s, "owner", "ROOT").await;
    let agent = "owner-office for owner";
    let rule = json!({"code": "large", "applies_to": "command:stock.receive", "effect": "approval",
                      "condition": "lines.any(l, l.quantity > 500)", "roles": ["back-office-agent"]});
    ok(&s.g, "owner", "rule.set", rule, "large").await;
    let many = comes(&[("SHOE-38", "1000", "13.00")]);
    let (rule, request) = held(&s.g, agent, "stock.receive", many, "many").await;
    assert_eq!(rule, "large");
    let yes = json!({"request": request});
    ok(&s.g, "owner", "approval.approve", yes, "yes").await;
    waits(&s, agent, "12.99", "under-half").await;
}

/// As soon as somebody else may decide, the owner's yes to their own agent is refused, and nothing has moved.
#[tokio::test]
async fn beside_a_manager_the_owner_s_own_yes_is_none() {
    let s = shop(STOCK).await;
    has_an_agent(&s, "owner", "ROOT").await;
    let agent = "owner-office for owner";
    let request = waits(&s, agent, "60.00", "dear").await;
    let yes = json!({"request": request});
    let reply = run(&s.g, "owner", "approval.approve", yes, "own-yes").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert!(
        error.message.contains("another person decides"),
        "{error:?}"
    );
    waits(&s, agent, "60.00", "again").await;
}

/// An agent that may only propose is decided by its own person, where that person may decide. That yes is no other's, and moves nothing.
#[tokio::test]
async fn a_yes_to_one_s_own_agent_moves_nothing() {
    let s = shop(STOCK).await;
    for (command, inputs) in [
        ("role.add", json!({"code": "asks", "name": "Asks first"})),
        (
            "permission.set",
            json!({"role": "asks", "resource": "command:stock.receive", "scope": "all", "propose": true}),
        ),
        (
            "actor.add",
            json!({"code": "sam-asks", "kind": "agent", "for": "sam"}),
        ),
        (
            "role.grant",
            json!({"actor": "sam-asks", "role": "asks", "units": ["ROOT"]}),
        ),
        ("role.add", json!({"code": "signs", "name": "May say yes"})),
        (
            "permission.set",
            json!({"role": "signs", "resource": "command:approval.approve", "scope": "all"}),
        ),
        (
            "role.grant",
            json!({"actor": "sam", "role": "signs", "units": ["ROOT"]}),
        ),
    ] {
        let key = inputs.to_string();
        ok(&s.g, "owner", command, inputs, &key).await;
    }
    let half = comes(&[("SHOE-38", "1000", "13.00")]);
    let (rule, request) = held(&s.g, "sam-asks for sam", "stock.receive", half, "half").await;
    assert_eq!(rule, "propose-only");
    let yes = json!({"request": request});
    ok(&s.g, "sam", "approval.approve", yes, "own-yes").await;
    waits(&s, "sam", "6.50", "quarter").await;
}

/// A receipt undone was none: a manager's 2.60 for 26.00 leaves no point behind.
#[tokio::test]
async fn a_receipt_undone_is_none() {
    let s = shop(STOCK).await;
    let wrong = comes(&[("SHOE-38", "100000", "2.60")]);
    ok(&s.g, "mei", "stock.receive", wrong, "wrong").await;
    ok(
        &s.g,
        "mei",
        "event.reverse",
        json!({"event": "wrong"}),
        "undone",
    )
    .await;
    takes(&s, "sam", "26.00", "right").await;
    waits(&s, "sam", "2.60", "low").await;
}

/// And nobody takes the point away alone: staff may not undo a receipt, and an agent's waits, also where only the stock pack is.
#[tokio::test]
async fn an_agent_undoes_no_receipt() {
    let s = shop(STOCK).await;
    let undo = json!({"event": "first"});
    let reply = run(&s.g, "sam", "event.reverse", undo.clone(), "u1").await;
    assert_eq!(reply.error_body().unwrap().code, ErrorCode::Forbidden);
    let reply = run(&s.g, MEIS, "event.reverse", undo, "u2").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.code, ErrorCode::NeedsApproval);
    let rules = error.facts["rules"].to_string();
    assert!(rules.contains("agent-undoes-stock"), "{rules}");
}

/// Goods nobody else received: their first receipt is the point, not the last.
#[tokio::test]
async fn one_who_receives_alone_is_measured_by_their_first() {
    let s = shop(STOCK).await;
    let of = |quantity: &str, cost: &str| comes(&[("SHOE-39", quantity, cost)]);
    // new goods have no cost yet: nothing is far from it
    ok(&s.g, "sam", "stock.receive", of("1", "30.00"), "new").await;
    ok(&s.g, "sam", "stock.receive", of("100000", "15.00"), "half").await;
    let (rule, _) = held(&s.g, "sam", "stock.receive", of("1", "14.99"), "under").await;
    assert_eq!(rule, FAR);
}

/// Goods that moved before and never had a cost: a clerk's receipt would give them their first. Five gifts were counted without one
/// and are there: the kernel refuses that receipt to everybody, and names `stock open`. A pin was counted too and is sold, so nothing is
/// there that it could refuse for: it waits for a person. Asked once: the yes gives them a cost.
#[tokio::test]
async fn the_first_cost_of_goods_that_moved_before_waits() {
    let s = shop(STOCK).await;
    let sold = json!({"location": "LOC-GIFTS", "payments": [{"method": "cash", "amount": "1.00"}],
                      "lines": [{"sku": "PIN", "quantity": "1", "unit_price": "1.00", "tax_code": "SR"}]});
    ok(&s.g, "owner", "sale.record", sold, "sold").await;
    for actor in ["sue", "mei"] {
        let gifts = comes(&[("GIFT", "10", "9.00")]);
        let reply = run(
            &s.g,
            actor,
            "stock.receive",
            gifts,
            &format!("gift-{actor}"),
        )
        .await;
        let rule = &reply
            .error_body()
            .unwrap_or_else(|| panic!("{reply:?}"))
            .rule;
        assert_eq!(rule.as_ref().unwrap().id, "stock.no-cost-yet", "{actor}");
    }
    // beside goods whose cost is right
    let pins = |cost: &str| comes(&[("SHOE-38", "1", "26.00"), ("PIN", "10", cost)]);
    // a manager's agent too, though the manager is not asked
    for (n, actor) in ["sue", SAMS, MEIS].into_iter().enumerate() {
        let (rule, _) = held(
            &s.g,
            actor,
            "stock.receive",
            pins("9.00"),
            &format!("pin-{n}"),
        )
        .await;
        assert_eq!(rule, "receipt-first-cost", "{actor}");
    }
    let (_, request) = held(&s.g, "sam", "stock.receive", pins("9.00"), "pin-first").await;
    approved(&s, &request, "yes").await;
    // nobody is asked again, and the cost the yes gave is the point
    ok(&s.g, "sam", "stock.receive", pins("4.50"), "half").await;
    ok(&s.g, "sue", "stock.receive", pins("9.00"), "same").await;
    let (rule, _) = held(&s.g, "sue", "stock.receive", pins("2.00"), "low").await;
    assert_eq!(rule, FAR);
}

/// A manager gives goods their first cost and isn't stopped. A receipt undone leaves goods as new as they were.
#[tokio::test]
async fn a_first_cost_undone_leaves_them_new() {
    let s = shop(STOCK).await;
    let of = |cost: &str| comes(&[("SHOE-39", "10", cost)]);
    ok(&s.g, "mei", "stock.receive", of("0.30"), "wrong").await;
    ok(
        &s.g,
        "mei",
        "event.reverse",
        json!({"event": "wrong"}),
        "undone",
    )
    .await;
    ok(&s.g, "sam", "stock.receive", of("30.00"), "right").await;
}

/// Sold out, the goods still cost what they did.
#[tokio::test]
async fn sold_out_they_still_have_a_cost() {
    let s = shop(STOCK).await;
    let gone = json!({"location": "LOC-BUGIS", "reason": "lost", "lines": [{"sku": "SHOE-38", "quantity": "40"}]});
    ok(&s.g, "mei", "stock.adjust", gone, "gone").await;
    waits(&s, "sam", "12.99", "low").await;
    takes(&s, "sam", "13.00", "half").await;
}

/// Goods at a few cents: from 0.02, a cent is half and four cents twice.
#[tokio::test]
async fn cheap_goods_are_judged_like_dear_ones() {
    let s = shop(STOCK).await;
    let beads = |quantity: &str, cost: &str| comes(&[("BEAD", quantity, cost)]);
    ok(&s.g, "owner", "stock.receive", beads("0.5", "0.02"), "b1").await;
    ok(&s.g, "sam", "stock.receive", beads("1000", "0.01"), "b2").await;
    ok(&s.g, "sam", "stock.receive", beads("1", "0.04"), "b3").await;
    let (rule, _) = held(&s.g, "sam", "stock.receive", beads("1", "0.05"), "b4").await;
    assert_eq!(rule, FAR);
}

/// What goods cost is the business's: Tampines is measured by what Bugis received, and is told nothing of it.
#[tokio::test]
async fn another_shop_s_receipt_counts_and_is_not_told() {
    let s = shop(STOCK).await;
    let low = comes_to("LOC-TAMP", &[("SHOE-38", "1", "12.99")]);
    let reply = run(&s.g, "tim", "stock.receive", low, "low").await;
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.rule.as_ref().unwrap().id, FAR);
    let said = reply.to_json();
    assert!(
        !said.contains("BUGIS") && !said.contains("GR-000001"),
        "{said}"
    );
}

/// A manager and the owner are warned beyond the same bound, and decide themselves; within it nothing is said.
#[tokio::test]
async fn a_manager_is_warned_beyond_the_bound() {
    let s = shop(STOCK).await;
    for actor in ["mei", "owner"] {
        let one = |cost: &str| comes(&[("SHOE-39", "1", cost)]);
        let key = |what: &str| format!("{what}-{actor}");
        // goods without a cost yet, by the first of the two; then its own bound
        let reply = run(&s.g, actor, "stock.receive", one("20.00"), &key("new")).await;
        assert_eq!(warned(&reply), Vec::<String>::new(), "{actor}");
        let reply = run(&s.g, actor, "stock.receive", one("260.00"), &key("typed")).await;
        let said = warned(&reply);
        assert!(
            said.iter()
                .any(|words| words.contains("far from what they cost until now")),
            "{actor}: {said:?}"
        );
        let undo = json!({"event": key("typed")});
        ok(&s.g, actor, "event.reverse", undo, &key("undo")).await;
    }
}

/// Opening stock takes a cost too: at a second place, after the goods got their cost at the first.
#[tokio::test]
async fn opened_far_from_its_cost_is_warned_of() {
    let s = shop(STOCK).await;
    let open = |cost: &str| json!({"lines": [{"location": "LOC-TAMP", "sku": "SHOE-38", "quantity": "5", "unit_cost": cost}]});
    let tried = CommandRequest {
        inputs: open("26.00").as_object().cloned().unwrap(),
        reason: None,
        source: None,
        state_token: None,
    };
    let fair =
        s.g.run_as(&who("mei"), "stock.open", &tried, None, true)
            .await;
    assert_eq!(warned(&fair), Vec::<String>::new());
    let reply = run(&s.g, "mei", "stock.open", open("2.60"), "o").await;
    let said = warned(&reply);
    assert!(
        said.iter()
            .any(|words| words.contains("far from what they cost until now")),
        "{said:?}"
    );
    // and it is a receipt like another: the point is what was typed
    takes(&s, "sam", "1.30", "half").await;
    waits(&s, "sam", "1.29", "low").await;
}

/// Whether a figure stands in a text as one: not as a piece of a hash, an id, a longer number or the seconds of a time.
fn stands(text: &str, figure: &str) -> bool {
    text.match_indices(figure).any(|(at, _)| {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        !word(text[..at].chars().next_back()) && !word(text[at + figure.len()..].chars().next())
    })
}

fn costs_in(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(fields) => {
            for (name, inner) in fields {
                // a moment is no cost: at ten past, "10" stands in it
                if ["_at", "_at_said", "_for"]
                    .iter()
                    .any(|end| name.ends_with(end))
                {
                    continue;
                }
                if [
                    "cost_moved",
                    "cost_minor",
                    "value_minor",
                    "average_minor",
                    "valuation",
                ]
                .contains(&name.as_str())
                {
                    found.push(format!("{name}: {inner}"));
                }
                costs_in(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| costs_in(item, found)),
        // 26.00 until now, received at 2.60: ten times under
        Value::String(text)
            if stands(text, "26.00") || stands(text, "10") || stands(text, "10.0000") =>
        {
            found.push(text.clone())
        }
        Value::Number(n) if n.as_i64() == Some(2600) => found.push(n.to_string()),
        _ => {}
    }
}

fn costs(value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    costs_in(value, &mut found);
    found
}

/// How far a cost is from another tells the other to who typed the first. A clerk is told that it is far, not how far: in the hold,
/// tried or asked, in the request and in the record; and a role of the shop's own that a rule only warns. Who decides reads it.
#[tokio::test]
async fn a_clerk_learns_no_cost_by_it() {
    let s = shop(STOCK).await;
    let role = json!({"code": "record-reader", "name": "Reads the record"});
    ok(&s.g, "owner", "role.add", role, "role").await;
    for (n, resource) in ["read:event.list", "command:stock.receive"]
        .iter()
        .enumerate()
    {
        let may = json!({"role": "record-reader", "resource": resource, "scope": "all"});
        ok(&s.g, "owner", "permission.set", may, &format!("may-{n}")).await;
    }
    ok(
        &s.g,
        "owner",
        "actor.add",
        json!({"code": "rae", "kind": "person"}),
        "rae",
    )
    .await;
    let grant = json!({"actor": "rae", "role": "record-reader", "units": ["ROOT"]});
    ok(&s.g, "owner", "role.grant", grant, "rae-may").await;
    let rule = json!({"code": "far-warned", "applies_to": "command:stock.receive", "effect": "warn",
                      "condition": "cost_moved > 2", "roles": ["record-reader"], "words": "a cost far from the one before"});
    ok(&s.g, "owner", "rule.set", rule, "far-warned").await;

    let low = comes(&[("SHOE-38", "1", "2.60")]);
    let tried = CommandRequest {
        inputs: low.as_object().cloned().unwrap(),
        reason: None,
        source: None,
        state_token: None,
    };
    let as_json = |reply: &Reply| -> Value { serde_json::from_str(&reply.to_json()).unwrap() };
    for actor in ["sam", SAMS] {
        let reply =
            s.g.run_as(&who(actor), "stock.receive", &tried, None, true)
                .await;
        assert_eq!(
            costs(&as_json(&reply)),
            Vec::<String>::new(),
            "{actor}, tried"
        );
        let key = format!("low-{}", &actor[..3]) + &actor.len().to_string();
        let reply = run(&s.g, actor, "stock.receive", low.clone(), &key).await;
        let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
        assert_eq!(error.rule.as_ref().unwrap().id, FAR);
        assert!(
            error.message.contains("far from what they cost until now"),
            "{}",
            error.message
        );
        assert_eq!(
            costs(&as_json(&reply)),
            Vec::<String>::new(),
            "{actor}, held"
        );
        let number = json!({"request": error.facts["request"]});
        for (reader, reads) in [(actor, false), ("mei", true)] {
            let read =
                s.g.read_as(&who(reader), "approval.get", number.as_object().unwrap())
                    .await;
            assert!(read.is_ok(), "{read:?}");
            assert_eq!(
                !costs(&as_json(&read)).is_empty(),
                reads,
                "{reader}: {read:?}"
            );
        }
    }
    let reply = run(&s.g, "rae", "stock.receive", low, "rae-low").await;
    assert_eq!(warned(&reply).len(), 1, "{reply:?}");
    assert_eq!(costs(&as_json(&reply)), Vec::<String>::new(), "warned");
    let limit = json!({"limit": 1000});
    for (reader, reads) in [("owner", true), ("rae", false)] {
        let list =
            s.g.read_as(&who(reader), "event.list", limit.as_object().unwrap())
                .await;
        let events = list.result_value().unwrap_or_else(|| panic!("{list:?}"))["events"].clone();
        let known: Vec<&Value> = events
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["command"] == "approval.request")
            .collect();
        assert_eq!(known.len(), 2);
        for request in known {
            assert_eq!(
                !costs(&request["result"]).is_empty(),
                reads,
                "{reader}: {request}"
            );
        }
    }
}

/// End to end, what it is for: the cost can't be brought down first and the shoes sold for a dollar after.
#[tokio::test]
async fn the_way_round_the_till_is_shut() {
    let s = shop(STOCK).await;
    let cheap = json!({"location": "LOC-BUGIS", "payments": [{"method": "cash", "amount": "1.00"}],
                       "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "1.00", "tax_code": "SR"}]});
    let many = |cost: &str| comes(&[("SHOE-38", "9999999", cost)]);
    held(&s.g, "sam", "stock.receive", many("0.01"), "r1").await;
    ok(&s.g, "sam", "stock.receive", many("13.00"), "r2").await;
    held(&s.g, "sam", "stock.receive", many("6.51"), "r3").await;
    let (rule, _) = held(&s.g, "sam", "sale.record", cheap, "s").await;
    assert_eq!(rule, "sale-under-cost");
}

/// Every command of stock that takes a cost says how far it moved it. A new one that takes one and doesn't fails here.
#[tokio::test]
async fn no_cost_comes_in_unjudged() {
    let s = shop(STOCK).await;
    let registry = modules().catalogue().registry();
    let mut seen = Vec::new();
    for command in &registry.commands {
        let takes_cost = command
            .inputs
            .iter()
            .flat_map(|input| std::iter::once(input).chain(&input.fields))
            .any(|input| input.name.ends_with("cost"));
        if !takes_cost {
            continue;
        }
        let said = s.g.describe(&command.name).await.unwrap();
        let facts = said["facts"].to_string();
        assert!(facts.contains("cost_moved"), "{}: {facts}", command.name);
        seen.push(command.name.clone());
    }
    seen.sort();
    assert_eq!(seen, ["stock.open", "stock.receive"]);
}

/// A shop on 1.2 gets the rules by the upgrade, measured against what it received before, and its staff keep every command.
#[tokio::test]
async fn an_upgrade_from_1_2() {
    let s = shop("1.2").await;
    takes(&s, "sam", "20.00", "before").await;
    let outcome = upgrade(
        &s.installer,
        &manifest(&format!("domain/stock-{STOCK}.toml")),
        false,
        None,
    )
    .await;
    assert!(matches!(outcome, Outcome::Upgraded { .. }), "{outcome:?}");
    waits(&s, "sam", "12.99", "after").await;
    for command in modules()
        .catalogue()
        .rule_commands()
        .iter()
        .filter(|command| command.group == "stock")
    {
        let reply = run(
            &s.g,
            "sam",
            &command.name,
            json!({}),
            &format!("may-{}", command.name),
        )
        .await;
        let code = reply.error_body().map(|e| e.code);
        assert_ne!(
            code,
            Some(ErrorCode::Forbidden),
            "{}: {reply:?}",
            command.name
        );
    }
}

/// The database's administrator, who alone may leave the checks out while rows are laid by SQL.
async fn admin(db: &TestDb) -> sqlx::PgPool {
    let values = db.env(Role::Admin);
    let settings = ledger_kernel::Settings::from_lookup(Role::Admin, |name| {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    })
    .unwrap();
    ledger_kernel::connect(&settings, 1).await.unwrap()
}

/// The shop with `there` more articles that came in with SHOE-38, and `never` more that never did, laid by SQL in the transaction given back.
async fn with_many(s: &Shop, there: i32, never: i32) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut tx = admin(&s._db).await.begin().await.unwrap();
    let many = format!(
        "create temporary table many on commit drop as \
         select uuidv7() as id, 'M-' || g as sku, true as came from generate_series(1, {there}) g \
         union all select uuidv7(), 'N-' || g, false from generate_series(1, {never}) g"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(many))
        .execute(&mut *tx)
        .await
        .unwrap();
    for (what, sql) in [
        ("", "set local session_replication_role = replica"),
        (
            "their variants",
            "insert into kernel.item_variant select (jsonb_populate_record(v, jsonb_build_object('id', m.id, 'sku', m.sku))).* \
               from kernel.item_variant v cross join many m where v.sku = 'SHOE-38'",
        ),
        (
            "their lines",
            "insert into kernel.entry_line select (jsonb_populate_record(l, jsonb_build_object('line_no', l.line_no + 10 * m.g, 'variant_id', m.id))).* \
               from kernel.entry_line l join kernel.item_variant v on v.id = l.variant_id \
              cross join (select id, row_number() over () as g from many where came) m where v.sku = 'SHOE-38'",
        ),
        (
            "their balances",
            "insert into kernel.balance select (jsonb_populate_record(k, jsonb_build_object('variant_id', m.id))).* \
               from kernel.balance k join kernel.item_variant v on v.id = k.variant_id cross join many m where v.sku = 'SHOE-38' and m.came",
        ),
        (
            "their worth",
            "insert into kernel.valuation select (jsonb_populate_record(x, jsonb_build_object('variant_id', m.id))).* \
               from kernel.valuation x join kernel.item_variant v on v.id = x.variant_id cross join many m where v.sku = 'SHOE-38' and m.came",
        ),
        ("", "analyze"),
        ("", "set local session_replication_role = origin"),
        (
            "",
            "select set_config('ledger.business_id', b.id::text, true), set_config('ledger.scope', 'all', true), \
                    set_config('ledger.actor_id', a.id::text, true) \
               from foundation.business b join foundation.actor a on a.business_id = b.id where a.code = 'sam'",
        ),
    ] {
        let done = sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
        assert!(
            what.is_empty() || done.rows_affected() >= there as u64,
            "{what}: {done:?}"
        );
    }
    tx
}

/// A delivery of a hundred new articles in a shop that has two thousand: the guard asks of each whether it moved before, and reads no line of the
/// others to tell (STK-046). It read them all for each, and a shop with many articles could receive nothing new.
#[tokio::test]
async fn new_goods_are_told_without_reading_the_shop() {
    let s = shop(STOCK).await;
    let mut tx = with_many(&s, 2000, 100).await;
    let read = "select coalesce(sum(coalesce(seq_tup_read, 0) + coalesce(idx_tup_fetch, 0)), 0)::bigint from pg_stat_xact_user_tables \
                where schemaname = 'kernel' and relname in ('entry', 'entry_line')";
    let new: Vec<Value> = (1..=100)
        .map(|n| json!({"sku": format!("N-{n}"), "quantity": "6", "unit_cost": "20.00"}))
        .collect();
    let before: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
    let known: Value = sqlx::query_scalar("select mod_stock.known($1)")
        .bind(json!({"lines": new}))
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    let after: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(known, json!({"cost_moved": "0", "first_cost": "0"}));
    assert!(
        after - before <= 1000,
        "lines and entries read for a hundred new articles: {}",
        after - before
    );
}

/// What stands without a cost is asked after every sale. With eight thousand articles that have one and six thousand that never came in the
/// list is made in one pass (STK-047): each of these looked for among all of those took five seconds a sale. After a sale or a delivery only
/// its own articles are looked at, by the same rule.
#[tokio::test]
async fn goods_without_a_cost_are_told_in_one_pass() {
    let s = shop(STOCK).await;
    let mut tx = with_many(&s, 8000, 6000).await;
    sqlx::query("set local statement_timeout = '2s'")
        .execute(&mut *tx)
        .await
        .unwrap();
    let came: i64 =
        sqlx::query_scalar("select max(seq) from kernel.event where command = 'stock.receive'")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    let read = "select coalesce(sum(coalesce(seq_tup_read, 0) + coalesce(idx_tup_fetch, 0)), 0)::bigint from pg_stat_xact_user_tables \
                where schemaname = 'kernel' and relname in ('balance', 'valuation', 'item_variant')";
    for (event, without, most) in [
        (None, vec!["GIFT", "PIN"], i64::MAX),
        (Some(came), vec![], 200),
    ] {
        let before: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
        let seen: Value = sqlx::query_scalar("select mod_stock.uncosted_seen($1)")
            .bind(event)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        let after: i64 = sqlx::query_scalar(read).fetch_one(&mut *tx).await.unwrap();
        let skus: Vec<&str> = seen["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["sku"].as_str().unwrap())
            .collect();
        assert_eq!(skus, without, "{seen}");
        assert!(
            after - before <= most,
            "rows read for one delivery: {}",
            after - before
        );
    }
    let each: Vec<String> = sqlx::query_scalar(
        "select u.sku from kernel.item_variant v cross join lateral mod_stock.uncosted_of(v.business_id, v.id) u \
          where v.sku in ('GIFT', 'PIN', 'SHOE-38', 'M-1', 'N-1') order by 1",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert_eq!(each, ["GIFT", "PIN"], "each by itself, as in the list");
}
