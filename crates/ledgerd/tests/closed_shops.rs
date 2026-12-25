//! A shop closes empty and stays empty (milestone M8, ORG-014). Before, a unit closed with goods in it, with goods on their way to
//! it and while it was counted; goods could still be moved into it afterwards, and nothing got them out. Written before the code.
#![cfg(feature = "mod-stock")]

mod support;

use ledger_api::{CommandRequest, ErrorCode, Reply};
use ledger_gate::Gate;
use ledger_gate::module::Modules;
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
    Arc::new(Modules::new(vec![Box::new(ledger_mod_stock::Stock)]).unwrap())
}

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run(command, &request, Some(key), false).await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

/// Refused by this rule; its words.
fn words(reply: &Reply, rule: &str) -> String {
    let error = reply
        .error_body()
        .unwrap_or_else(|| panic!("refused by {rule}: {reply:?}"));
    assert_eq!(error.code, ErrorCode::Refused, "{reply:?}");
    assert_eq!(
        error.rule.as_ref().map(|r| r.id.as_str()),
        Some(rule),
        "{reply:?}"
    );
    error.message.clone()
}

async fn close(s: &Shop, key: &str) -> Reply {
    run(&s.g, "unit.close", json!({"unit": "SHOP-B"}), key).await
}

fn goods(from: &str, to: &str, by_transit: bool, lines: &[(&str, &str)]) -> Value {
    let lines: Vec<Value> = lines
        .iter()
        .map(|(sku, quantity)| json!({"sku": sku, "quantity": quantity}))
        .collect();
    json!({"from": from, "to": to, "by_transit": by_transit, "lines": lines})
}

/// Two shops, SHOP-A and SHOP-B, a location each, and the transit location of the whole business. Seven sizes of a shoe, S-1 to
/// S-7, ten of each at A; nothing at B.
async fn shop() -> Shop {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Two Shops",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules());
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "domain/stock-1.2.toml",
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
    for shop in ["A", "B"] {
        ok(
            &g,
            "unit.add",
            json!({"code": format!("SHOP-{shop}"), "name": shop}),
            &format!("u-{shop}"),
        )
        .await;
        ok(
            &g,
            "location.add",
            json!({"code": format!("LOC-{shop}"), "name": shop, "kind": "shop", "unit": format!("SHOP-{shop}")}),
            &format!("l-{shop}"),
        )
        .await;
    }
    ok(
        &g,
        "location.add",
        json!({"code": "LOC-TRANSIT", "name": "In transit", "kind": "in-transit"}),
        "l-transit",
    )
    .await;
    let sizes: Vec<Value> = (1..=7).map(|n| json!({"sku": format!("S-{n}")})).collect();
    ok(
        &g,
        "item.add",
        json!({"code": "SHOE", "name": "Shoe", "kind": "good", "variants": sizes}),
        "i-shoe",
    )
    .await;
    ok(
        &g,
        "party.add",
        json!({"code": "P-SUP", "kind": "organisation", "name": "Supplier", "roles": ["supplier"]}),
        "p-sup",
    )
    .await;
    let lines: Vec<Value> = (1..=7)
        .map(|n| json!({"sku": format!("S-{n}"), "quantity": "10", "unit_cost": "20.00"}))
        .collect();
    ok(
        &g,
        "stock.receive",
        json!({"location": "LOC-A", "supplier": "P-SUP", "lines": lines}),
        "r-a",
    )
    .await;
    Shop { db, g }
}

/// Refused with what is there, five at most by name; moved out, it closes. Less than none is not empty either.
#[tokio::test]
async fn a_shop_with_goods_in_it_does_not_close() {
    let s = shop().await;
    let all: Vec<(String, &str)> = (1..=7).map(|n| (format!("S-{n}"), "2")).collect();
    let all: Vec<(&str, &str)> = all.iter().map(|(sku, q)| (sku.as_str(), *q)).collect();
    ok(
        &s.g,
        "stock.move",
        goods("LOC-A", "LOC-B", false, &all),
        "in",
    )
    .await;
    let said = words(&close(&s, "c-1").await, "unit.goods");
    assert!(
        said.contains("2 of S-1 at LOC-B") && said.contains("2 of S-5 at LOC-B and 2 more"),
        "{said}"
    );
    assert!(
        !said.contains("S-6") && said.contains("write them off"),
        "{said}"
    );
    ok(
        &s.g,
        "stock.move",
        goods("LOC-B", "LOC-A", false, &all[..6]),
        "out",
    )
    .await;
    let said = words(&close(&s, "c-2").await, "unit.goods");
    assert!(
        said.contains("2 of S-7 at LOC-B;") && !said.contains("more"),
        "{said}"
    );
    ok(
        &s.g,
        "stock.adjust",
        json!({"location": "LOC-B", "reason": "lost", "lines": [{"sku": "S-7", "quantity": "2"}]}),
        "lost",
    )
    .await;
    // a place that may go below none
    ok(
        &s.g,
        "account.add",
        json!({"code": "LOC-B2", "name": "B, sold ahead", "kind": "quantity", "unit": "SHOP-B", "allow_negative": true}),
        "l-b2",
    )
    .await;
    let journal = |from: &str, to: &str| {
        json!({"kind": "quantity", "unit": "ROOT", "lines": [
            {"account": from, "sku": "S-1", "quantity": "-1"},
            {"account": to, "sku": "S-1", "quantity": "1"}]})
    };
    ok(&s.g, "journal.post", journal("LOC-B2", "LOC-A"), "below").await;
    let said = words(&close(&s, "c-3").await, "unit.goods");
    assert!(
        said.contains("-1 of S-1 at LOC-B2") && said.contains("receive what is missing"),
        "{said}"
    );
    ok(&s.g, "journal.post", journal("LOC-A", "LOC-B2"), "level").await;
    assert!(close(&s, "c-4").await.is_ok());
    // said again, not refused
    assert!(close(&s, "c-5").await.is_ok());
}

/// Goods on their way to it, a count of it, a hold on its location under a paper of the whole business: each is named.
#[tokio::test]
async fn a_shop_with_something_open_does_not_close() {
    let s = shop().await;
    let way = ok(
        &s.g,
        "stock.move",
        goods("LOC-A", "LOC-B", true, &[("S-1", "3")]),
        "way",
    )
    .await;
    let said = words(&close(&s, "c-1").await, "unit.goods-coming");
    assert!(
        said.contains(way["document"].as_str().unwrap()) && said.contains("LOC-B"),
        "{said}"
    );
    ok(&s.g, "stock.move", json!({"of": "way"}), "arrives").await;
    // sent away from it: on their way from a shop, they don't keep it open
    ok(
        &s.g,
        "stock.move",
        goods("LOC-B", "LOC-A", true, &[("S-1", "3")]),
        "back",
    )
    .await;
    let count = ok(
        &s.g,
        "stockcount.open",
        json!({"location": "LOC-B"}),
        "count",
    )
    .await;
    let said = words(&close(&s, "c-2").await, "unit.open-count");
    assert!(said.contains(count["count"].as_str().unwrap()), "{said}");
    ok(&s.g, "stockcount.cancel", json!({"count": "count"}), "stop").await;
    ok(
        &s.g,
        "journal.post",
        json!({"kind": "quantity", "unit": "ROOT", "pending": true, "lines": [
            {"account": "LOC-A", "sku": "S-2", "quantity": "-1"},
            {"account": "LOC-B", "sku": "S-2", "quantity": "1"}]}),
        "hold",
    )
    .await;
    words(&close(&s, "c-3").await, "unit.open-documents");
    ok(&s.g, "hold.void", json!({"hold": "hold"}), "void").await;
    assert!(close(&s, "c-4").await.is_ok());
    // what it had sent arrives, though it is closed
    ok(&s.g, "stock.move", json!({"of": "back"}), "back-arrives").await;
}

/// Nothing goes into a closed shop: not from another shop, not by transit, not by taking back what had left it.
#[tokio::test]
async fn nothing_goes_into_a_closed_shop() {
    let s = shop().await;
    ok(
        &s.g,
        "stock.move",
        goods("LOC-A", "LOC-B", false, &[("S-1", "3")]),
        "in",
    )
    .await;
    ok(
        &s.g,
        "stock.adjust",
        json!({"location": "LOC-B", "reason": "damaged", "lines": [{"sku": "S-1", "quantity": "3"}]}),
        "damaged",
    )
    .await;
    assert!(close(&s, "c").await.is_ok());
    for (n, by_transit) in [false, true].into_iter().enumerate() {
        let reply = run(
            &s.g,
            "stock.move",
            goods("LOC-A", "LOC-B", by_transit, &[("S-1", "1")]),
            &format!("late-{n}"),
        )
        .await;
        let said = words(&reply, "unit.closed");
        assert!(said.contains("SHOP-B") && said.contains("LOC-B"), "{said}");
    }
    let reply = run(
        &s.g,
        "event.reverse",
        json!({"event": "damaged"}),
        "taken-back",
    )
    .await;
    words(&reply, "unit.closed");
    let there: i64 = sqlx::query_scalar(
        "select count(*) from kernel.balance k join kernel.account a on a.id = k.account_id \
          where a.code in ('LOC-B', 'LOC-TRANSIT') and k.quantity_posted <> 0",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(there, 0);
}

/// Emptied and closed, a shop asks for no goods: the reorder task that stood open is closed by the night's check, and no other is
/// opened. While it was open it did ask.
#[tokio::test]
async fn a_closed_shop_asks_for_no_goods() {
    let s = shop().await;
    ok(
        &s.g,
        "reorder.set",
        json!({"sku": "S-1", "location": "LOC-B", "min_qty": "3", "target_qty": "10"}),
        "point",
    )
    .await;
    let tasks = |s: &Shop| {
        let owner = s.db.owner.clone();
        async move {
            sqlx::query_as::<_, (i64, i64)>(
                "select count(*) filter (where status = 'open'), count(*) filter (where status = 'closed') \
                   from control.task where kind = 'reorder'",
            )
            .fetch_one(&owner)
            .await
            .unwrap()
        }
    };
    s.g.run_job("stock.reorder-night", "night").await.unwrap();
    assert_eq!(tasks(&s).await, (1, 0));
    assert!(close(&s, "c").await.is_ok());
    for night in ["first", "second"] {
        s.g.run_job("stock.reorder-night", night).await.unwrap();
        assert_eq!(tasks(&s).await, (0, 1), "the {night} night after");
    }
    let low = s.g.read("stock.low", &serde_json::Map::new()).await;
    assert_eq!(low.result_value().unwrap()["rows"], json!([]), "{low:?}");
}

/// Goods that come in while the shop is being closed: the close waits for them, and is refused.
#[tokio::test]
async fn goods_and_a_close_at_the_same_moment() {
    let s = shop().await;
    ok(
        &s.g,
        "stock.move",
        goods("LOC-A", "LOC-B", false, &[("S-1", "1")]),
        "in",
    )
    .await;
    ok(
        &s.g,
        "stock.move",
        goods("LOC-B", "LOC-A", false, &[("S-1", "1")]),
        "out",
    )
    .await;
    let mut held = s.db.owner.begin().await.unwrap();
    sqlx::query(
        "select 1 from kernel.balance k join kernel.account a on a.id = k.account_id \
          where a.code = 'LOC-B' for update of k",
    )
    .fetch_all(&mut *held)
    .await
    .unwrap();
    let waiting = |n: i64| {
        let pool = s.db.owner.clone();
        async move {
            for _ in 0..200 {
                let now: i64 = sqlx::query_scalar(
                    "select count(distinct l.pid) from pg_locks l join pg_stat_activity a on a.pid = l.pid \
                  where not l.granted and a.datname = current_database()",
                )
                .fetch_one(&pool)
                .await
                .unwrap();
                if now >= n {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            panic!("{n} sessions never waited");
        }
    };
    let (comes, closes, ()) = tokio::join!(
        run(
            &s.g,
            "stock.move",
            goods("LOC-A", "LOC-B", false, &[("S-1", "2")]),
            "comes"
        ),
        async {
            waiting(1).await;
            close(&s, "c").await
        },
        async {
            waiting(2).await;
            held.commit().await.unwrap();
        }
    );
    assert!(comes.is_ok(), "{comes:?}");
    assert!(
        words(&closes, "unit.goods").contains("2 of S-1"),
        "{closes:?}"
    );
}
