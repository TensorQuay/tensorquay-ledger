//! Goods sent and never arrived (milestone M8, STK-040 to STK-043): after so many days the shop they were going to has a task, which
//! names what is still missing; it closes itself, comes again when it was closed by hand and nothing came, and is one list where there
//! are many. Written before the code.
#![cfg(feature = "mod-stock")]

mod support;

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Map, Value, json};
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

/// The module of stock with two shops, A and B, twenty of three articles at A; `mei` manages A, `raj` manages B.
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
        "domain/stock-1.6.toml",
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
    for (shop, person) in [("A", "mei"), ("B", "raj")] {
        let unit = json!({"code": format!("SHOP-{shop}"), "name": shop});
        ok(&s, "unit.add", unit, &format!("u-{shop}")).await;
        let place = json!({"code": format!("LOC-{shop}"), "name": format!("Shop {shop}"), "kind": "shop",
                           "unit": format!("SHOP-{shop}")});
        ok(&s, "location.add", place, &format!("l-{shop}")).await;
        let add = json!({"code": person, "kind": "person"});
        ok(&s, "actor.add", add, person).await;
        let grant = json!({"actor": person, "role": "manager", "units": [format!("SHOP-{shop}")]});
        ok(&s, "role.grant", grant, &format!("g-{person}")).await;
    }
    let way = json!({"code": "LOC-TRANSIT", "name": "On the way", "kind": "in-transit"});
    ok(&s, "location.add", way, "l-way").await;
    let skus: Vec<Value> = (1..=3).map(|n| json!({"sku": format!("S-{n}")})).collect();
    let shoe = json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": skus});
    ok(&s, "item.add", shoe, "i").await;
    let supplier =
        json!({"code": "P-SUP", "kind": "organisation", "name": "Supply", "roles": ["supplier"]});
    ok(&s, "party.add", supplier, "p").await;
    let lines: Vec<Value> = (1..=3)
        .map(|n| json!({"sku": format!("S-{n}"), "quantity": "20", "unit_cost": "9.00"}))
        .collect();
    let goods = json!({"location": "LOC-A", "supplier": "P-SUP", "lines": lines});
    ok(&s, "stock.receive", goods, "r").await;
    s
}

/// Sent from A to B, so many days ago by the shop's calendar; its number.
async fn sent(s: &Shop, lines: &[(&str, &str)], days: i32, key: &str) -> String {
    sent_to(s, "LOC-B", lines, days, key).await
}

async fn sent_to(s: &Shop, to: &str, lines: &[(&str, &str)], days: i32, key: &str) -> String {
    let lines: Vec<Value> = lines
        .iter()
        .map(|(sku, quantity)| json!({"sku": sku, "quantity": quantity}))
        .collect();
    let away = json!({"from": "LOC-A", "to": to, "by_transit": true, "lines": lines});
    let number = ok(s, "stock.move", away, key).await["document"]
        .as_str()
        .unwrap()
        .to_string();
    sqlx::query("update kernel.document set effective_at = effective_at - $2 * interval '1 day' where number = $1")
        .bind(&number)
        .bind(days)
        .execute(&s.db.owner)
        .await
        .unwrap();
    number
}

async fn on_hand(s: &Shop, place: &str) -> i64 {
    sqlx::query_scalar(
        "select coalesce(sum(k.quantity_posted), 0)::bigint from kernel.balance k join kernel.account a on a.id = k.account_id \
          where a.code = $1",
    )
    .bind(place)
    .fetch_one(&s.db.owner)
    .await
    .unwrap()
}

async fn night(s: &Shop, worker: &str) {
    let ran = s.g.run_job("stock.reorder-night", worker).await.unwrap();
    assert!(format!("{ran:?}").contains("done"), "{ran:?}");
}

/// The tasks about goods that are late: what they say, the open ones and the closed.
async fn tasks(s: &Shop) -> (Vec<String>, i64) {
    let open = sqlx::query_scalar(
        "select sentence from control.task where kind = 'transfer-late' and status = 'open' order by sentence",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    let closed = sqlx::query_scalar(
        "select count(*) from control.task where kind = 'transfer-late' and status = 'closed'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    (open, closed)
}

async fn read(s: &Shop, actor: &str, name: &str) -> Value {
    let reply = s.g.read_as(&who(actor), name, &Map::new()).await;
    assert!(reply.is_ok(), "{actor} {name}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// STK-040: seven days are no reason, eight are; the task says what is still missing, and it is the shop's the goods were going to.
#[tokio::test]
async fn stk_040_sent_and_not_arrived() {
    let s = shop().await;
    let week = sent(&s, &[("S-1", "2")], 7, "week").await;
    let late = sent(&s, &[("S-1", "3"), ("S-2", "4"), ("S-3", "1")], 8, "late").await;
    // a part has come: only the rest is missing
    let part = json!({"of": "late", "lines": [{"sku": "S-1", "quantity": "2"}, {"sku": "S-2", "quantity": "4"}]});
    ok(&s, "stock.move", part, "part").await;
    night(&s, "one").await;
    let (open, closed) = tasks(&s).await;
    assert_eq!((open.len(), closed), (1, 0), "{open:?}");
    for said in [
        &late,
        "Shop A",
        "Shop B",
        "8 days ago",
        "1 of S-1",
        "1 of S-3",
        "--to",
    ] {
        assert!(open[0].contains(said), "{said}: {}", open[0]);
    }
    assert!(
        !open[0].contains("S-2") && !open[0].contains(&week),
        "{}",
        open[0]
    );
    // the next night says nothing twice
    night(&s, "two").await;
    assert_eq!(tasks(&s).await, (open, 0));
    // who has the parcel or hasn't: B's manager, not A's
    let theirs = read(&s, "raj", "task.list").await.to_string();
    assert!(theirs.contains(&late), "{theirs}");
    let senders = read(&s, "mei", "task.list").await.to_string();
    assert!(!senders.contains(&late), "{senders}");
    let seen = read(&s, "raj", "stock.late").await;
    assert_eq!(seen["days"], 7);
    // what the night goes by is told to nobody
    let told: Vec<&String> = seen.as_object().unwrap().keys().collect();
    assert_eq!(told, ["days", "rows"]);
    assert!(seen["rows"][0].get("rests").is_none(), "{seen}");
    assert_eq!(seen["rows"].as_array().unwrap().len(), 1, "{seen}");
    let row = &seen["rows"][0];
    assert_eq!((&row["transfer"], &row["days"]), (&json!(late), &json!(8)));
    assert_eq!(
        row["missing"],
        json!([{"sku": "S-1", "quantity": "1.0000"}, {"sku": "S-3", "quantity": "1.0000"}])
    );
    assert_eq!(read(&s, "mei", "stock.late").await["rows"], json!([]));
    // eight and a half are what this business takes, and it is held to that: it isn't late any more
    let more = json!({"code": "stock.transit_days", "value": "8.5"});
    ok(&s, "setting.set", more, "more").await;
    night(&s, "three").await;
    assert_eq!(tasks(&s).await, (vec![], 1));
}

/// STK-041: it closes itself, however the goods came to their end; closed by hand with goods still missing it rests as long again,
/// then it comes back.
#[tokio::test]
async fn stk_041_it_closes_itself_and_comes_again() {
    let s = shop().await;
    for (n, key) in ["arrives", "is-lost"].into_iter().enumerate() {
        sent(&s, &[("S-1", "2")], 9 + n as i32, key).await;
    }
    let forgotten = sent(&s, &[("S-2", "1")], 20, "forgotten").await;
    night(&s, "one").await;
    assert_eq!(tasks(&s).await.0.len(), 3);
    ok(&s, "stock.move", json!({"of": "arrives"}), "a").await;
    let lost = json!({"location": "LOC-TRANSIT", "reason": "lost", "of": "is-lost",
                      "lines": [{"sku": "S-1", "quantity": "2"}]});
    ok(&s, "stock.adjust", lost, "l").await;
    night(&s, "two").await;
    let (open, closed) = tasks(&s).await;
    assert_eq!((open.len(), closed), (1, 2), "{open:?}");
    // closed by hand, and nothing came
    let id: String = sqlx::query_scalar(
        "select id::text from control.task where kind = 'transfer-late' and status = 'open'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    let close = json!({"task": id, "note": "I'll ask them"});
    ok(&s, "task.close", close, "by-hand").await;
    night(&s, "three").await;
    assert_eq!(tasks(&s).await, (vec![], 3), "it rests");
    let rests = |days: i32| {
        let owner = s.db.owner.clone();
        async move {
            let mut tx = owner.begin().await.unwrap();
            let seen: Value = sqlx::query_scalar(
                "select mod_stock.late((now() at time zone 'Asia/Singapore')::date + $1) \
                   from (select set_config('ledger.business_id', id::text, true), set_config('ledger.scope', 'all', true) \
                           from foundation.business) x",
            )
            .bind(days)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            seen["rows"][0].clone()
        }
    };
    let week = rests(7).await;
    assert_eq!(
        (&week["transfer"], &week["rests"]),
        (&json!(forgotten), &json!(true))
    );
    assert_eq!(rests(8).await["rests"], json!(false), "it comes again");
}

/// A third shop, C, that `cat` manages.
async fn a_third_shop(s: &Shop) {
    let unit = json!({"code": "SHOP-C", "name": "C"});
    ok(s, "unit.add", unit, "u-C").await;
    let place = json!({"code": "LOC-C", "name": "Shop C", "kind": "shop", "unit": "SHOP-C"});
    ok(s, "location.add", place, "l-C").await;
    let cat = json!({"code": "cat", "kind": "person"});
    ok(s, "actor.add", cat, "cat").await;
    let grant = json!({"actor": "cat", "role": "manager", "units": ["SHOP-C"]});
    ok(s, "role.grant", grant, "g-cat").await;
}

/// STK-042: more than ten to one shop are one task of that shop, with their number and the oldest, as after an upgrade; another shop doesn't
/// find it, and its own are counted by themselves. Once ten are left each has its own.
#[tokio::test]
async fn stk_042_many_are_one_list() {
    let s = shop().await;
    for n in 0..11 {
        sent(&s, &[("S-1", "1")], 10 + n, &format!("t-{n}")).await;
    }
    a_third_shop(&s).await;
    // the oldest of all, and C's
    let other = sent_to(&s, "LOC-C", &[("S-2", "1")], 30, "to-c").await;
    night(&s, "one").await;
    let (open, _) = tasks(&s).await;
    assert_eq!(open.len(), 2, "{open:?}");
    for said in ["11 transfers to Shop B", "20 days", "tql stock late"] {
        assert!(open[0].contains(said), "{said}: {}", open[0]);
    }
    assert!(open[1].contains(&other), "{}", open[1]);
    // the owner has both, B's and C's managers their own, and A's manager, who sent them all, neither
    for (actor, many, one) in [
        ("owner", true, true),
        ("raj", true, false),
        ("cat", false, true),
        ("mei", false, false),
    ] {
        let theirs = read(&s, actor, "task.list").await.to_string();
        assert_eq!(theirs.contains("11 transfers"), many, "{actor}: {theirs}");
        assert_eq!(theirs.contains(&other), one, "{actor}: {theirs}");
    }
    let seen = read(&s, "raj", "stock.late").await;
    assert_eq!(seen["rows"].as_array().unwrap().len(), 11, "{seen}");
    night(&s, "two").await;
    assert_eq!(tasks(&s).await, (open, 0));
    ok(&s, "stock.move", json!({"of": "t-0"}), "one-came").await;
    night(&s, "three").await;
    let (open, closed) = tasks(&s).await;
    assert_eq!((open.len(), closed), (11, 1), "{open:?}");
}

/// STK-043: a transfer sent to the wrong shop is called back by who sent it, or taken in where it turned up, by who sees it and may take
/// goods in there; a third shop fetches nothing by its number. What is said beside it and does nothing is refused, not dropped.
#[tokio::test]
async fn stk_043_taken_in_somewhere_else() {
    let s = shop().await;
    a_third_shop(&s).await;
    let number = sent(&s, &[("S-1", "5")], 0, "wrong").await;
    let before = on_hand(&s, "LOC-A").await;
    // cat's own shop, and a number guessed: there is no such thing
    let fetched = run(
        &s.g,
        "cat",
        "stock.move",
        json!({"of": number, "to": "LOC-C"}),
        "k-1",
    )
    .await;
    let error = fetched.error_body().unwrap();
    assert!(
        error.message.contains("there is no stock move"),
        "{fetched:?}"
    );
    // mei sent it: back to A, not to a shop that isn't hers
    let away = run(
        &s.g,
        "mei",
        "stock.move",
        json!({"of": number, "to": "LOC-C"}),
        "k-2",
    )
    .await;
    assert_eq!(
        away.error_body().unwrap().code,
        ErrorCode::Forbidden,
        "{away:?}"
    );
    // that is asked first: a number that is nothing is answered alike
    let guess = json!({"of": "SM-999999", "to": "LOC-A"});
    let guessed = run(&s.g, "raj", "stock.move", guess, "k-g").await;
    assert_eq!(
        guessed.error_body().unwrap().code,
        ErrorCode::Forbidden,
        "{guessed:?}"
    );
    let two = json!({"of": number, "to": "LOC-A", "lines": [{"sku": "S-1", "quantity": "2"}]});
    let back = run(&s.g, "mei", "stock.move", two, "k-3").await;
    let back = back.result_value().unwrap_or_else(|| panic!("{back:?}"));
    assert_eq!(
        (&back["to"], &back["instead_of"], &back["transfer_status"]),
        (&json!("LOC-A"), &json!("LOC-B"), &json!("in_transit"))
    );
    assert_eq!(on_hand(&s, "LOC-A").await, before + 2);
    // it turned up at C: the owner sees both ends
    let there = json!({"of": number, "to": "LOC-C", "lines": [{"sku": "S-1", "quantity": "1"}]});
    ok(&s, "stock.move", there, "k-4").await;
    assert_eq!(on_hand(&s, "LOC-C").await, 1);
    // the rest where it was sent, named or not: no word of another place
    let rest = run(
        &s.g,
        "raj",
        "stock.move",
        json!({"of": number, "to": "loc-b"}),
        "k-5",
    )
    .await;
    let rest = rest.result_value().unwrap_or_else(|| panic!("{rest:?}"));
    assert!(rest.get("instead_of").is_none(), "{rest}");
    assert_eq!(rest["transfer_status"], "arrived");
    assert_eq!(
        (on_hand(&s, "LOC-B").await, on_hand(&s, "LOC-TRANSIT").await),
        (2, 0)
    );
    sent(&s, &[("S-1", "1")], 0, "again").await;
    for (n, (beside, says)) in [
        (json!({"from": "LOC-A"}), "where it left"),
        (json!({"by_transit": true}), "where it left"),
        (json!({"to": "LOC-TRANSIT"}), "on its way"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut inputs = json!({"of": "again"});
        for (name, value) in beside.as_object().unwrap() {
            inputs[name] = value.clone();
        }
        let reply = run(&s.g, "owner", "stock.move", inputs, &format!("w-{n}")).await;
        let error = reply.error_body().unwrap_or_else(|| panic!("{reply:?}"));
        assert_eq!(error.code, ErrorCode::Invalid, "{reply:?}");
        assert!(error.message.contains(says), "{says}: {reply:?}");
    }
}
