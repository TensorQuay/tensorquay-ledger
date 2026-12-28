//! "Have you a 38?" (milestone M8, STK-030 to STK-034): what lies on the shelf, for whoever works in a shop and for their agent. How
//! many there are, how many are promised, what is free and what is on its way; no cost and no value, for nobody. Another shop's in
//! words alone, for an article that is named, and only where the owner said so. Written before the code.
#![cfg(all(feature = "mod-sales", feature = "mod-stock"))]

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

struct Shop {
    db: TestDb,
    g: Gate,
}

fn modules() -> Arc<Modules> {
    Arc::new(support::all_modules())
}

/// `ann`, or `ann-bot for ann`.
fn who(actor: &str) -> Principal {
    let (code, person) = match actor.split_once(" for ") {
        Some((code, person)) => (code, Some(person.to_string())),
        None => (actor, None),
    };
    Principal {
        actor: code.into(),
        kind: if person.is_some() { "agent" } else { "person" }.into(),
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

async fn ok(s: &Shop, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(&s.g, "owner", command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

async fn asked(s: &Shop, actor: &str, inputs: Value) -> Reply {
    s.g.read_as(&who(actor), "stock.list", inputs.as_object().unwrap())
        .await
}

async fn shelf(s: &Shop, actor: &str, inputs: Value) -> Value {
    let reply = asked(s, actor, inputs.clone()).await;
    assert!(reply.is_ok(), "{actor} {inputs}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// A row in short: place, article, on hand, promised, free, on its way.
fn rows(answer: &Value) -> Vec<String> {
    let number = |value: &Value| {
        let text = value.as_str().unwrap_or_else(|| panic!("{value}"));
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|row| {
            format!(
                "{} {} {} {} {} {}",
                row["location"].as_str().unwrap(),
                row["sku"].as_str().unwrap(),
                number(&row["on_hand"]),
                number(&row["promised"]),
                number(&row["free"]),
                number(&row["coming"])
            )
        })
        .collect()
}

fn invalid(reply: &Reply, says: &str) {
    let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.code, ErrorCode::Invalid, "{reply:?}");
    assert!(error.message.contains(says), "{says}: {reply:?}");
}

/// Two shops, A and B, and a stockroom at A. Shoes in three sizes: at A three of 38, none of 39, one of 40; at B five of 39 and one
/// of 38; two of 38 in the stockroom; a bag at B. `ann` is staff at A, `ann-bot` her assistant agent, `ann-back` her back-office
/// agent, `mei` manages A.
async fn shop() -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(["init", "--business", "Two Shops"])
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
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "reference/ref-sales-country-1.0.toml",
        "domain/stock-1.5.toml",
        "domain/sales-1.5.toml",
    ] {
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
        .with_modules(modules());
    let s = Shop { db, g };
    for shop in ["A", "B"] {
        let unit = json!({"code": format!("SHOP-{shop}"), "name": shop});
        ok(&s, "unit.add", unit, &format!("u-{shop}")).await;
        let place = json!({"code": format!("LOC-{shop}"), "name": format!("Shop {shop}"), "kind": "shop",
                           "unit": format!("SHOP-{shop}")});
        ok(&s, "location.add", place, &format!("l-{shop}")).await;
    }
    let back =
        json!({"code": "LOC-BACK", "name": "Back room", "kind": "stockroom", "unit": "SHOP-A"});
    ok(&s, "location.add", back, "l-back").await;
    let way = json!({"code": "LOC-TRANSIT", "name": "On the way", "kind": "in-transit"});
    ok(&s, "location.add", way, "l-way").await;
    let shoe = json!({"code": "SHOE", "name": "Court shoe", "kind": "good", "variants": [
        {"sku": "SHOE-38", "barcode": "4006381333931", "attributes": {"size": "38"}},
        {"sku": "SHOE-39", "attributes": {"size": "39"}},
        {"sku": "SHOE-40", "attributes": {"size": "40"}}]});
    ok(&s, "item.add", shoe, "i-shoe").await;
    let bag = json!({"code": "BAG", "name": "Bag", "kind": "good", "variants": [{"sku": "BAG-1"}]});
    ok(&s, "item.add", bag, "i-bag").await;
    // a hook whose barcode reads as the bag's number; and a service, which lies nowhere
    let hook = json!({"code": "HOOK", "name": "Hook", "kind": "good", "variants": [{"sku": "HOOK-1", "barcode": "BAG-1"}]});
    ok(&s, "item.add", hook, "i-hook").await;
    let service = json!({"code": "DELIVERY", "name": "Delivery", "kind": "service", "variants": [{"sku": "DELIVERY-1"}]});
    ok(&s, "item.add", service, "i-service").await;
    let supplier =
        json!({"code": "P-SUP", "kind": "organisation", "name": "Supply", "roles": ["supplier"]});
    ok(&s, "party.add", supplier, "p-sup").await;
    for (place, sku, quantity) in [
        ("LOC-A", "SHOE-38", "3"),
        ("LOC-A", "SHOE-40", "1"),
        ("LOC-BACK", "SHOE-38", "2"),
        ("LOC-B", "SHOE-39", "5"),
        ("LOC-B", "SHOE-38", "1"),
        ("LOC-B", "BAG-1", "4"),
    ] {
        let goods = json!({"location": place, "supplier": "P-SUP",
                           "lines": [{"sku": sku, "quantity": quantity, "unit_cost": "26.37"}]});
        ok(&s, "stock.receive", goods, &format!("r-{place}-{sku}")).await;
    }
    for (code, role, person) in [
        ("ann", "staff", None),
        ("mei", "manager", None),
        ("ann-bot", "assistant-agent", Some("ann")),
        ("ann-back", "back-office-agent", Some("ann")),
    ] {
        let mut add =
            json!({"code": code, "kind": if person.is_some() { "agent" } else { "person" }});
        if let Some(person) = person {
            add["for"] = json!(person);
        }
        ok(&s, "actor.add", add, &format!("a-{code}")).await;
        let grant = json!({"actor": code, "role": role, "units": ["SHOP-A"]});
        ok(&s, "role.grant", grant, &format!("g-{code}")).await;
    }
    s
}

async fn others_are_told(s: &Shop, value: &str) {
    let set = json!({"code": "stock.other_shops", "value": value});
    ok(s, "setting.set", set, &format!("others-{value}")).await;
}

/// STK-030: a named article answers with every size, none too, at every place in reach; a place answers with what lies there.
#[tokio::test]
async fn stk_030_have_you_a_38() {
    let s = shop().await;
    let answer = shelf(&s, "ann", json!({"item": "shoe"})).await;
    assert_eq!(
        rows(&answer),
        [
            "LOC-A SHOE-38 3 0 3 0",
            "LOC-A SHOE-39 0 0 0 0",
            "LOC-A SHOE-40 1 0 1 0",
            "LOC-BACK SHOE-38 2 0 2 0",
            "LOC-BACK SHOE-39 0 0 0 0",
            "LOC-BACK SHOE-40 0 0 0 0",
        ]
    );
    let first = &answer["rows"][0];
    assert_eq!(first["name"], "Court shoe");
    assert_eq!(first["item"], "SHOE");
    assert_eq!(first["attributes"], json!({"size": "38"}));
    assert_eq!(first["location_name"], "Shop A");
    // one size, by its number or by what the scanner reads
    for sku in ["shoe-38", "4006381333931"] {
        let one = shelf(&s, "ann", json!({"sku": sku, "location": "LOC-A"})).await;
        assert_eq!(rows(&one), ["LOC-A SHOE-38 3 0 3 0"], "{sku}");
    }
    // the number first: another article's barcode may read like it
    let bag = shelf(&s, "owner", json!({"sku": "BAG-1", "location": "LOC-B"})).await;
    assert_eq!(rows(&bag), ["LOC-B BAG-1 4 0 4 0"]);
    // a place: what lies there, and nothing that doesn't
    let place = shelf(&s, "ann", json!({"location": "loc-a"})).await;
    assert_eq!(
        rows(&place),
        ["LOC-A SHOE-38 3 0 3 0", "LOC-A SHOE-40 1 0 1 0"]
    );
    // neither: all that lies in reach, never what is on its way as a place of its own
    let all = shelf(&s, "owner", json!({})).await;
    assert_eq!(rows(&all).len(), 6, "{all}");
    for (inputs, says) in [
        (json!({"item": "HAT"}), "HAT"),
        (json!({"sku": "HAT-1"}), "HAT-1"),
        (json!({"item": "SHOE", "sku": "SHOE-38"}), "one of them"),
        (json!({"location": "LOC-TRANSIT"}), "on its way"),
        (json!({"limit": 0}), "limit"),
        (json!({"cursor": "nonsense"}), "cursor"),
    ] {
        invalid(&asked(&s, "owner", inputs).await, says);
    }
}

/// STK-031: what is promised isn't free, what is on its way is told where it goes, and what is closed only while some lie there.
#[tokio::test]
async fn stk_031_promised_coming_and_closed() {
    let s = shop().await;
    let hold = json!({"kind": "quantity", "pending": true, "lines": [
        {"account": "LOC-A", "sku": "SHOE-38", "quantity": "-1"},
        {"account": "BND-CUSTOMERS", "sku": "SHOE-38", "quantity": "1"}]});
    ok(&s, "journal.post", hold, "promised").await;
    let sent = json!({"from": "LOC-B", "to": "LOC-A", "by_transit": true,
                      "lines": [{"sku": "SHOE-39", "quantity": "4"}]});
    ok(&s, "stock.move", sent, "sent").await;
    let answer = shelf(&s, "ann", json!({"item": "SHOE", "location": "LOC-A"})).await;
    assert_eq!(
        rows(&answer),
        [
            "LOC-A SHOE-38 3 1 2 0",
            "LOC-A SHOE-39 0 0 0 4",
            "LOC-A SHOE-40 1 0 1 0"
        ]
    );
    // a place tells what is coming too, though none lies there yet
    let place = shelf(&s, "ann", json!({"location": "LOC-A"})).await;
    assert!(rows(&place).contains(&"LOC-A SHOE-39 0 0 0 4".to_string()));
    ok(&s, "stock.move", json!({"of": "sent"}), "arrived").await;
    let place = shelf(&s, "ann", json!({"location": "LOC-A"})).await;
    assert!(rows(&place).contains(&"LOC-A SHOE-39 4 0 4 0".to_string()));
    // the last 40 sold and the size given up: it is no answer any more, neither to its item nor to its place
    let lost = json!({"location": "LOC-A", "reason": "lost", "lines": [{"sku": "SHOE-40", "quantity": "1"}]});
    ok(&s, "stock.adjust", lost, "lost").await;
    ok(&s, "variant.close", json!({"sku": "SHOE-40"}), "closed").await;
    let answer = shelf(&s, "ann", json!({"item": "SHOE", "location": "LOC-A"})).await;
    assert_eq!(rows(&answer).len(), 2, "{answer}");
}

/// STK-032: the places in reach and no others; a place out of reach answers as one that isn't there; the agent reads what its person
/// may. No answer has a cost, a value or a supplier in it, the owner's neither.
#[tokio::test]
async fn stk_032_in_reach_and_without_a_cost() {
    let s = shop().await;
    for actor in ["ann", "mei", "ann-bot for ann", "ann-back for ann"] {
        let all = shelf(&s, actor, json!({})).await;
        assert!(
            rows(&all).iter().all(|row| !row.starts_with("LOC-B ")) && rows(&all).len() == 3,
            "{actor}: {all}"
        );
        let words = |reply: Reply| reply.error_body().unwrap().message.clone();
        let there = words(asked(&s, actor, json!({"location": "LOC-B"})).await);
        let not = words(asked(&s, actor, json!({"location": "LOC-Z"})).await);
        assert_eq!(there.replace("LOC-B", "LOC-Z"), not, "{actor}");
    }
    let owners = shelf(&s, "owner", json!({"item": "SHOE"})).await;
    assert_eq!(rows(&owners).len(), 9, "three sizes at three places");
    let said = owners.to_string();
    for never in [
        "26.37", "2637", "cost", "value", "average", "minor", "P-SUP",
    ] {
        assert!(!said.contains(never), "{never}: {said}");
    }
    // who has no stock work reads no shelf
    let lee = json!({"code": "lee", "kind": "person"});
    ok(&s, "actor.add", lee, "a-lee").await;
    let nobody = asked(&s, "lee", json!({})).await;
    assert_eq!(
        nobody.error_body().unwrap().code,
        ErrorCode::Forbidden,
        "{nobody:?}"
    );
}

/// STK-033: another shop's in words, for a person who names an article, once the owner turned it on; never its number, its code or
/// its shelf, and never to an agent. Off, nobody is told, and the owner reads how to turn it on.
#[tokio::test]
async fn stk_033_the_other_shop_in_words() {
    let s = shop().await;
    let named = json!({"item": "SHOE"});
    let off = shelf(&s, "ann", named.clone()).await;
    assert!(
        off.get("elsewhere").is_none() && off.get("hint").is_none(),
        "{off}"
    );
    // nothing of it here: who may turn it on reads how, and nobody else
    let none_here = json!({"sku": "BAG-1", "location": "LOC-A"});
    let hint = shelf(&s, "owner", none_here.clone()).await;
    assert!(
        hint["hint"].as_str().unwrap().contains("stock.other_shops"),
        "{hint}"
    );
    // of the whole answer: a page of it, the first or a later one, says nothing of what is free
    for part in [
        json!({"item": "BAG", "limit": 1}),
        json!({"item": "BAG", "cursor": "LOC-B/BAG-1"}),
    ] {
        let page = shelf(&s, "owner", part.clone()).await;
        assert!(page.get("hint").is_none(), "{part}: {page}");
    }
    let nowhere = json!({"item": "DELIVERY"});
    let service = shelf(&s, "owner", nowhere.clone()).await;
    assert!(
        rows(&service).is_empty() && service.get("hint").is_none(),
        "{service}"
    );
    let clerk = shelf(&s, "ann", none_here.clone()).await;
    assert!(clerk.get("hint").is_none(), "{clerk}");
    others_are_told(&s, "true").await;
    // its stockroom isn't a line of its own
    let store =
        json!({"code": "LOC-B-BACK", "name": "Back room B", "kind": "stockroom", "unit": "SHOP-B"});
    ok(&s, "location.add", store, "l-b-back").await;
    let on = shelf(&s, "ann", named.clone()).await;
    assert_eq!(
        on["elsewhere"],
        json!([
            {"shop": "B", "sku": "SHOE-38", "has": "last one"},
            {"shop": "B", "sku": "SHOE-39", "has": "has it"},
            {"shop": "B", "sku": "SHOE-40", "has": "none"}
        ]),
        "{on}"
    );
    assert!(!on["elsewhere"].to_string().contains("LOC-B"), "{on}");
    let service = shelf(&s, "ann", nowhere).await;
    assert!(
        rows(&service).is_empty() && service.get("elsewhere").is_none(),
        "{service}"
    );
    // half a piece, as of goods by weight, is no last one
    let cut = json!({"location": "LOC-B", "reason": "lost", "lines": [{"sku": "BAG-1", "quantity": "3.5"}]});
    ok(&s, "stock.adjust", cut, "cut").await;
    let half = shelf(&s, "ann", json!({"item": "BAG"})).await;
    assert_eq!(half["elsewhere"][0]["has"], "has it", "{half}");
    // promised over there, it isn't to be had
    let hold = json!({"kind": "quantity", "pending": true, "lines": [
        {"account": "LOC-B", "sku": "SHOE-38", "quantity": "-1"},
        {"account": "BND-CUSTOMERS", "sku": "SHOE-38", "quantity": "1"}]});
    ok(&s, "journal.post", hold, "promised").await;
    let on = shelf(&s, "ann", json!({"sku": "SHOE-38"})).await;
    assert_eq!(on["elsewhere"][0]["has"], "none", "{on}");
    // not without a name, not for one place asked for, not to an agent, and not to who sees it all anyway
    for (actor, inputs) in [
        ("ann", json!({})),
        ("ann", json!({"item": "SHOE", "location": "LOC-A"})),
        ("ann-bot for ann", named.clone()),
        ("ann-back for ann", named.clone()),
        ("owner", named.clone()),
    ] {
        let answer = shelf(&s, actor, inputs.clone()).await;
        assert!(
            answer.get("elsewhere").is_none(),
            "{actor} {inputs}: {answer}"
        );
    }
    let hint = shelf(&s, "owner", none_here).await;
    assert!(hint.get("hint").is_none(), "it is on: {hint}");
    others_are_told(&s, "false").await;
    let off = shelf(&s, "ann", named).await;
    assert!(off.get("elsewhere").is_none(), "{off}");
}

/// STK-034: five thousand articles at a place come in pages, each once and in order, and a page is quick.
#[tokio::test]
async fn stk_034_a_full_shelf_comes_in_pages() {
    let s = shop().await;
    // as the ledger writes them, by hand: five thousand commands would be a test of their own
    sqlx::raw_sql(
        "insert into kernel.item (business_id, id, code, kind, created_event_id) \
           select i.business_id, gen_random_uuid(), 'MANY-' || lpad(n::text, 4, '0'), 'good', i.created_event_id \
             from kernel.item i, generate_series(1, 5000) n where i.code = 'BAG'; \
         insert into kernel.item_version (business_id, item_id, version, name, valid_from, created_event_id) \
           select i.business_id, i.id, 1, 'Many of ' || i.code, now(), i.created_event_id from kernel.item i where i.code like 'MANY-%'; \
         insert into kernel.item_variant (business_id, id, item_id, sku, created_event_id) \
           select i.business_id, gen_random_uuid(), i.id, i.code, i.created_event_id from kernel.item i where i.code like 'MANY-%'; \
         insert into kernel.balance (business_id, account_id, variant_id, quantity_posted, updated_event_id) \
           select v.business_id, a.id, v.id, 7, v.created_event_id from kernel.item_variant v, kernel.account a \
            where v.sku like 'MANY-%' and a.code = 'LOC-A'; \
         analyze kernel.item; analyze kernel.item_variant; analyze kernel.item_version; analyze kernel.balance",
    )
    .execute(&s.db.owner)
    .await
    .unwrap();
    let (mut seen, mut cursor, mut pages) = (Vec::new(), Value::Null, 0);
    loop {
        let mut inputs = json!({"location": "LOC-A", "limit": 500});
        if !cursor.is_null() {
            inputs["cursor"] = cursor.clone();
        }
        let began = std::time::Instant::now();
        let page = shelf(&s, "ann", inputs).await;
        let took = began.elapsed();
        assert!(took.as_secs() < 2, "a page took {took:?}");
        seen.extend(rows(&page));
        pages += 1;
        cursor = page["next_cursor"].clone();
        assert_eq!(page["more"], json!(!cursor.is_null()), "{pages}");
        if cursor.is_null() {
            break;
        }
    }
    assert_eq!((pages, seen.len()), (11, 5002));
    let mut sorted = seen.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted, seen, "each once, in order");
    // a page that just holds them all is the last one
    let all = rows(&shelf(&s, "ann", json!({"item": "SHOE"})).await).len();
    let full = shelf(&s, "ann", json!({"item": "SHOE", "limit": all})).await;
    assert_eq!(rows(&full).len(), all);
    assert!(
        full["more"] == false && full.get("next_cursor").is_none(),
        "{full}"
    );
    // without a limit a page is a hundred
    let page = shelf(&s, "ann", json!({"location": "LOC-A"})).await;
    assert_eq!(rows(&page).len(), 100);
}
