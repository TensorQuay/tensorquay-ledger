//! The same thing asked twice (milestone M8): whoever is asked to approve hears of what is like it, and so does who asks. It is told and never
//! refused. Written before the code, from `docs/design/m8-shop-track.md`, section 37.
//!
//! As these tests use it:
//!   approval.get, approval.list: `like: [{request?, document?, status, by, at, words}]`, and `like_more` past three; not there when
//!   nothing is like it
//!   the answer to a held command: the same, with `take_back`, the command that ends the request again
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

const COUNTRY: [&str; 2] = [
    "reference/ref-stock-country-1.0.toml",
    "reference/ref-sales-country-1.0.toml",
];
const SALES: &str = "1.4";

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

/// Held for a person: the whole answer.
async fn held(g: &Gate, actor: &str, command: &str, inputs: Value, key: &str) -> ErrorBody {
    let reply = run(g, actor, command, inputs, key).await;
    let e = reply
        .error_body()
        .unwrap_or_else(|| panic!("{actor} {command} {key}: not held: {reply:?}"));
    assert_eq!(e.code, ErrorCode::NeedsApproval, "{actor} {command}: {e:?}");
    e.clone()
}

fn number(held: &ErrorBody) -> String {
    held.facts["request"].as_str().unwrap().to_string()
}

struct Shop {
    db: TestDb,
    g: Gate,
}

/// The shop at LOC-BUGIS, forty shoes of two sizes at 26.00 in it since three days ago; `mei` manages it, `sam` is staff, `acct` keeps
/// its books; each has an assistant agent (`<person>-assistant`) and a back-office agent (`<person>-office`).
/// Whatever staff or an agent sells or receives waits for a person; what the owner does is booked at once.
async fn shop() -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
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
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    let g = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules());
    // gifts counted before the packs came: on the shelf, and without a cost
    for (code, kind) in [("LOC-GIFTS", "quantity"), ("BND-COUNTED", "boundary")] {
        let made =
            json!({"code": code, "name": code, "kind": kind, "allow_negative": kind == "boundary"});
        ok(&g, "owner", "account.add", made, code).await;
    }
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "GIFT", "name": "Gift", "kind": "good", "variants": [{"sku": "GIFT"}]}),
        "gift",
    )
    .await;
    ok(
        &g,
        "owner",
        "journal.post",
        json!({"kind": "quantity", "lines": [
            {"account": "BND-COUNTED", "sku": "GIFT", "quantity": "-5"},
            {"account": "LOC-GIFTS", "sku": "GIFT", "quantity": "5"}]}),
        "gifts-counted",
    )
    .await;
    let domain = [
        "domain/stock-1.2.toml".to_string(),
        format!("domain/sales-{SALES}.toml"),
        "domain/customers-1.1.toml".to_string(),
    ];
    for path in COUNTRY.iter().map(|p| p.to_string()).chain(domain) {
        let outcome = install(&installer, &manifest(&path), false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("sales.method.bank", "BANK"),
        ("sales.method.card", "CARD-CLEARING"),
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
    for (code, kind) in [("LOC-BUGIS", "shop"), ("LOC-BACK", "stockroom")] {
        ok(
            &g,
            "owner",
            "location.add",
            json!({"code": code, "name": code, "kind": kind}),
            code,
        )
        .await;
    }
    ok(
        &g,
        "owner",
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": [{"sku": "SHOE-38"}, {"sku": "SHOE-39"}]}),
        "shoe",
    )
    .await;
    for (code, role) in [
        ("P-SUPPLY", "supplier"),
        ("P-AMY", "customer"),
        ("P-BEN", "customer"),
    ] {
        ok(
            &g,
            "owner",
            "party.add",
            json!({"code": code, "kind": "organisation", "name": code, "roles": [role]}),
            code,
        )
        .await;
    }
    let earlier = at(&db, -3, "10:00:00").await;
    for sku in ["SHOE-38", "SHOE-39"] {
        let mut goods = received(sku, "26.00");
        goods["lines"][0]["quantity"] = json!("40");
        goods["effective_at"] = json!(earlier);
        ok(&g, "owner", "stock.receive", goods, &format!("in-{sku}")).await;
    }
    for (person, role) in [("mei", "manager"), ("sam", "staff"), ("acct", "accountant")] {
        ok(
            &g,
            "owner",
            "actor.add",
            json!({"code": person, "kind": "person"}),
            &format!("a-{person}"),
        )
        .await;
        ok(
            &g,
            "owner",
            "role.grant",
            json!({"actor": person, "role": role, "units": ["ROOT"]}),
            &format!("g-{person}"),
        )
        .await;
        for (agent, role) in [
            ("assistant", "assistant-agent"),
            ("office", "back-office-agent"),
        ] {
            let code = format!("{person}-{agent}");
            ok(
                &g,
                "owner",
                "actor.add",
                json!({"code": code, "kind": "agent", "for": person}),
                &format!("a-{code}"),
            )
            .await;
            ok(
                &g,
                "owner",
                "role.grant",
                json!({"actor": code, "role": role, "units": ["ROOT"]}),
                &format!("g-{code}"),
            )
            .await;
        }
    }
    for command in ["sale.record", "stock.receive"] {
        ok(
            &g,
            "owner",
            "rule.set",
            json!({"code": format!("asks.{command}"), "applies_to": format!("command:{command}"), "effect": "approval",
                   "condition": "true", "roles": ["staff", "back-office-agent"]}),
            command,
        )
        .await;
    }
    Shop { db, g }
}

const OFFICE: &str = "mei-office for mei";

/// A moment some days from now, at this time by the shop's clock.
async fn at(db: &TestDb, days: i32, clock: &str) -> String {
    let day: String =
        sqlx::query_scalar("select ((now() at time zone 'Asia/Singapore')::date + $1::int)::text")
            .bind(days)
            .fetch_one(&db.owner)
            .await
            .unwrap();
    format!("{day}T{clock}+08:00")
}

fn received(sku: &str, cost: &str) -> Value {
    json!({"location": "LOC-BUGIS", "supplier": "P-SUPPLY",
           "lines": [{"sku": sku, "quantity": "10", "unit_cost": cost}]})
}

/// One shoe sold at 59.00, with these inputs beside it or in their place.
fn sold(other: Value) -> Value {
    let mut sale = json!({"location": "LOC-BUGIS", "payments": [{"method": "cash", "amount": "59.00"}],
        "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "59.00", "tax_code": "SR"}]});
    for (name, value) in other.as_object().unwrap() {
        sale[name] = value.clone();
    }
    sale
}

async fn asks(s: &Shop, inputs: Value, key: &str) -> ErrorBody {
    held(&s.g, OFFICE, "sale.record", inputs, key).await
}

/// What a read says to somebody.
async fn read(s: &Shop, actor: &str, name: &str, inputs: Value) -> Value {
    let reply =
        s.g.read_as(&who(actor), name, inputs.as_object().unwrap())
            .await;
    assert!(reply.is_ok(), "{actor} {name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// The sentences somebody reads with a request, in their order.
async fn told(s: &Shop, actor: &str, number: &str) -> Vec<String> {
    let request = read(s, actor, "approval.get", json!({"request": number})).await;
    words(&request["like"])
}

fn words(like: &Value) -> Vec<String> {
    let each = like.as_array().into_iter().flatten();
    each.map(|one| one["words"].as_str().unwrap().to_string())
        .collect()
}

/// A request as it would stand had it been asked, and decided, a day earlier: the database keeps a request's moments, so its guard is off
/// for this.
async fn a_day_ago(s: &Shop, number: &str) {
    let sql = format!(
        "alter table control.pending_command disable trigger user; \
         update control.pending_command set created_at = created_at - interval '1 day', decided_at = decided_at - interval '1 day' \
          where number = '{number}'; \
         alter table control.pending_command enable trigger user"
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&s.db.owner)
        .await
        .unwrap();
}

/// The brief's case: an agent sends one sale under two keys. It hears so with the way back; who approves reads it after the first
/// was approved; and what the agent takes back is gone.
#[tokio::test]
async fn one_sale_under_two_keys_is_told_to_both() {
    let s = shop().await;
    let first = asks(&s, sold(json!({})), "k1").await;
    assert!(first.facts.get("like").is_none(), "{first:?}");
    assert!(first.facts.get("take_back").is_none(), "{first:?}");
    // the second time it is written otherwise
    let again = json!({"lines": [{"sku": "shoe-38", "quantity": "1.0", "unit_price": "60.00", "discount": "1.00", "tax_code": "SR"}],
                       "payments": [{"method": "card", "amount": "59.00"}]});
    let second = asks(&s, sold(again), "k2").await;
    let (one, two) = (number(&first), number(&second));
    let waits = words(&second.facts["like"]);
    assert!(
        waits.len() == 1
            && waits[0].starts_with(&format!("Like {one}, asked by mei-office today at "))
            && waits[0].ends_with(": it waits too"),
        "{waits:?}"
    );
    let back = format!("tql approval reject --request {two}");
    assert!(
        second.message.contains(&waits[0]) && second.message.ends_with(&back),
        "{second:?}"
    );
    assert_eq!(second.facts["take_back"], json!(back));
    let booked = ok(
        &s.g,
        "owner",
        "approval.approve",
        json!({"request": one}),
        "yes",
    )
    .await;
    let paper = booked["document"].as_str().unwrap();
    for actor in ["owner", OFFICE] {
        let list = read(&s, actor, "approval.list", json!({})).await;
        assert_eq!(
            words(&list["requests"][0]["like"]),
            told(&s, actor, &two).await,
            "{actor}"
        );
    }
    let approved = told(&s, "owner", &two).await;
    assert!(
        approved.len() == 1
            && approved[0].starts_with(&format!("Like {one}, approved by owner today at "))
            && approved[0].ends_with(&format!(" ({paper})")),
        "one line for the request and its paper: {approved:?}"
    );
    // decided, it is told no more: nothing is left to decide
    ok(
        &s.g,
        OFFICE,
        "approval.reject",
        json!({"request": two}),
        "back",
    )
    .await;
    assert!(told(&s, "owner", &two).await.is_empty());
    // and what was taken back is no answer to the next
    let third = asks(&s, sold(json!({})), "k3").await;
    assert!(
        words(&third.facts["like"])
            .iter()
            .all(|one| !one.contains(&two)),
        "{third:?}"
    );
}

/// Booked without anybody asked, then asked for: the paper is named.
#[tokio::test]
async fn one_booked_without_a_question_is_named_by_its_paper() {
    let s = shop().await;
    let paper = ok(&s.g, "owner", "sale.record", sold(json!({})), "till").await;
    let request = number(&asks(&s, sold(json!({})), "k1").await);
    let like = told(&s, "owner", &request).await;
    let begins = format!(
        "Like {}, recorded by owner today at ",
        paper["document"].as_str().unwrap()
    );
    assert!(like.len() == 1 && like[0].starts_with(&begins), "{like:?}");
}

/// Undone, and sold again: that is how it is put right, and no mistake.
#[tokio::test]
async fn one_undone_is_not_like_it() {
    let s = shop().await;
    ok(&s.g, "owner", "sale.record", sold(json!({})), "wrong").await;
    ok(
        &s.g,
        "owner",
        "event.reverse",
        json!({"event": "wrong"}),
        "undo",
    )
    .await;
    let request = number(&asks(&s, sold(json!({})), "right").await);
    assert_eq!(told(&s, "owner", &request).await, Vec::<String>::new());
}

/// The same sum is no sign: most sales of a day have one with their sum. Nor is another customer's, or another order's shirt.
#[tokio::test]
async fn the_sum_alone_is_not_like_it() {
    let s = shop().await;
    let shoe =
        |sku: &str| json!([{"sku": sku, "quantity": "1", "unit_price": "59.00", "tax_code": "SR"}]);
    let order =
        |id: &str| json!({"source": "web", "outside_ref": id, "order_name": format!("#{id}")});
    ok(
        &s.g,
        "owner",
        "sale.record",
        sold(json!({"lines": shoe("SHOE-39")})),
        "other-size",
    )
    .await;
    ok(
        &s.g,
        "owner",
        "sale.record",
        sold(json!({"party": "P-AMY"})),
        "amy",
    )
    .await;
    ok(&s.g, "owner", "sale.record", sold(order("1001")), "order").await;
    let of_ben = number(
        &asks(
            &s,
            sold(json!({"party": "P-BEN", "source": "web", "outside_ref": "1002"})),
            "ben",
        )
        .await,
    );
    assert_eq!(told(&s, "owner", &of_ben).await, Vec::<String>::new());
    // the same goods at another sum are another sale
    let cheaper = json!({"lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "49.00", "tax_code": "SR"}],
                         "payments": [{"method": "cash", "amount": "49.00"}]});
    let cheaper = number(&asks(&s, sold(cheaper), "cheaper").await);
    assert_eq!(told(&s, "owner", &cheaper).await, Vec::<String>::new());
    // nobody named: Amy's and the order's may be this one
    let unnamed = number(&asks(&s, sold(json!({})), "unnamed").await);
    assert_eq!(
        told(&s, "owner", &unnamed).await.len(),
        3,
        "and Ben's, which waits"
    );
}

/// Yesterday's sale is another, by the shop's midnight and not by Greenwich's: 23:59 and 00:00 here are one day there.
#[tokio::test]
async fn a_day_is_the_shop_s() {
    let s = shop().await;
    let (late, early) = (
        at(&s.db, -1, "23:59:59").await,
        at(&s.db, 0, "00:00:00").await,
    );
    ok(
        &s.g,
        "owner",
        "sale.record",
        sold(json!({"effective_at": late})),
        "late",
    )
    .await;
    let request = number(&asks(&s, sold(json!({})), "k1").await);
    assert_eq!(told(&s, "owner", &request).await, Vec::<String>::new());
    let first = ok(
        &s.g,
        "owner",
        "sale.record",
        sold(json!({"effective_at": early})),
        "early",
    )
    .await;
    let like = told(&s, "owner", &request).await;
    assert!(
        like.len() == 1 && like[0].contains(first["document"].as_str().unwrap()),
        "{like:?}"
    );
    // and one asked for yesterday is like yesterday's
    let dated = asks(
        &s,
        sold(json!({"effective_at": at(&s.db, -1, "09:00:00").await})),
        "k2",
    )
    .await;
    let like = told(&s, "owner", &number(&dated)).await;
    assert_eq!(
        like.iter()
            .filter(|one| one.contains(", recorded by "))
            .count(),
        1,
        "{like:?}"
    );
}

/// What waits since yesterday is like it all the same, as both can still be booked; what was rejected yesterday isn't.
#[tokio::test]
async fn what_waits_since_yesterday_counts_and_what_was_rejected_then_does_not() {
    let s = shop().await;
    let first = number(&asks(&s, sold(json!({})), "k1").await);
    a_day_ago(&s, &first).await;
    let second = number(&asks(&s, sold(json!({})), "k2").await);
    let like = told(&s, "owner", &second).await;
    assert!(
        like.len() == 1 && like[0].starts_with(&format!("Like {first}, asked by mei-office on ")),
        "{like:?}"
    );
    ok(
        &s.g,
        "owner",
        "approval.reject",
        json!({"request": first}),
        "no",
    )
    .await;
    // rejected a moment ago, of a request of yesterday: its day is yesterday
    assert_eq!(told(&s, "owner", &second).await, Vec::<String>::new());
}

/// An order somebody rejected stands in the next file again. The new request says so, on whatever day.
#[tokio::test]
async fn an_order_rejected_before_says_so() {
    let s = shop().await;
    let order = |id: &str| {
        sold(json!({"source": "web", "outside_ref": id, "order_name": format!("#{id}")}))
    };
    let first = number(&asks(&s, order("1001"), "file-1").await);
    ok(
        &s.g,
        "owner",
        "approval.reject",
        json!({"request": first, "reason": "a test order"}),
        "no",
    )
    .await;
    a_day_ago(&s, &first).await;
    let again = number(&asks(&s, order("1001"), "file-2").await);
    let like = told(&s, "owner", &again).await;
    assert!(
        like.len() == 1
            && like[0].starts_with("This order was rejected by owner on ")
            && like[0].ends_with(&format!(" ({first})")),
        "{like:?}"
    );
    // the person whose agent brings the files in says no as well: of the two the last one stands on top
    ok(
        &s.g,
        "mei",
        "approval.reject",
        json!({"request": again}),
        "no-2",
    )
    .await;
    let third = number(&asks(&s, order("1001"), "file-4").await);
    let like = told(&s, "owner", &third).await;
    assert!(
        like.len() == 2
            && like[0].starts_with("This order was rejected by mei today at ")
            && like[0].ends_with(&format!(" ({again})")),
        "{like:?}"
    );
    // a file's own row is told by its number alone: nobody would read the rest, and whoever decides does
    let digest = "a".repeat(32);
    let row = asks(&s, order("1001"), &format!("import:{digest}:{digest}:1")).await;
    assert!(row.facts.get("like").is_none(), "{row:?}");
    assert_eq!(told(&s, "owner", &number(&row)).await.len(), 3);
    let next = number(&asks(&s, order("1002"), "file-3").await);
    assert_eq!(told(&s, "owner", &next).await, Vec::<String>::new());
}

/// What goods cost isn't everybody's: the goods alone decide, for every reader the same, or the difference would tell the cost.
#[tokio::test]
async fn a_delivery_at_another_cost_is_like_it_for_every_reader() {
    let s = shop().await;
    let first = held(
        &s.g,
        "sam",
        "stock.receive",
        received("SHOE-38", "26.00"),
        "d1",
    )
    .await;
    let second = held(
        &s.g,
        "sam",
        "stock.receive",
        received("SHOE-38", "27.50"),
        "d2",
    )
    .await;
    let third = held(
        &s.g,
        "sam",
        "stock.receive",
        received("SHOE-39", "26.00"),
        "d3",
    )
    .await;
    let clerk = told(&s, "sam", &number(&second)).await;
    assert!(
        clerk.len() == 1 && clerk[0].contains(&number(&first)),
        "{clerk:?}"
    );
    assert_eq!(told(&s, "owner", &number(&second)).await, clerk);
    for reader in ["sam", "owner"] {
        assert_eq!(
            told(&s, reader, &number(&third)).await,
            Vec::<String>::new()
        );
    }
}
