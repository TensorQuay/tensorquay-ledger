//! Random days of a shop, and what must be true of its goods after every one of them (milestone M8): deliveries,
//! some typed wrong, sales, refunds put back on the shelf, and any of them undone, with a shelf that may go below zero and one that may
//! not. No example is worked out here; five sentences are asked after each command, whatever came before:
//!
//! 1. The value the shop keeps is the sum of its lines, and the pieces are the ones this test counted itself.
//! 2. Nothing on hand is worth nothing. Goods, and pieces sold before they came, stand at a cost between the lowest and the highest that
//!    was paid in deliveries that stand; half a cent a piece is rounding.
//! 3. The last cost is that of the last delivery that stands: one undone is none.
//! 4. A sale costs what was paid for goods that stand, never the price of a delivery undone.
//! 5. What is undone at once was never there: the books are what they were before it, to the cent.
//!
//! When it fails it prints the seed and every command so far: shorten them by hand to a test of its own.
#![cfg(all(
    feature = "mod-sales",
    feature = "mod-stock",
    feature = "mod-customers"
))]

mod support;

use ledger_api::{CommandRequest, Reply};
use ledger_gate::module::Modules;
use ledger_gate::{Gate, Principal};
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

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

fn owner() -> Principal {
    Principal {
        actor: "owner".into(),
        kind: "person".into(),
        on_behalf_of: None,
    }
}

async fn run(g: &Gate, command: &str, inputs: Value, key: &str) -> Reply {
    let request = CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    };
    g.run_as(&owner(), command, &request, Some(key), false)
        .await
}

async fn ok(g: &Gate, command: &str, inputs: Value, key: &str) -> Value {
    let reply = run(g, command, inputs, key).await;
    assert!(reply.is_ok(), "{command} {key}: {reply:?}");
    reply.result_value().unwrap().clone()
}

const SKUS: [&str; 3] = ["SHOE-38", "SHOE-39", "BEAD"];
/// What one piece is sold for, in cents: every sale pays it in cash.
const PRICE: i64 = 10_900;

/// One shop with three articles that never came yet.
async fn shop(below_zero: bool) -> (TestDb, Gate) {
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
    for path in [
        "reference/ref-stock-country-1.0.toml",
        "reference/ref-sales-country-1.0.toml",
        "domain/stock-1.4.toml",
        "domain/sales-1.5.toml",
    ] {
        let outcome = install(&installer, &manifest(path), false, None).await;
        assert!(
            matches!(outcome, Outcome::Installed { .. }),
            "{path}: {outcome:?}"
        );
    }
    for (code, value) in [
        ("sales.sales_account", "SALES"),
        ("sales.customers_boundary", "BND-CUSTOMERS"),
        ("sales.method.cash", "CASH"),
        ("tax.rounding", "line"),
    ] {
        let set = json!({"code": code, "value": value});
        ok(&g, "setting.set", set, &format!("set-{code}")).await;
    }
    let place = json!({"code": "LOC-SHOP", "name": "Shop", "kind": "shop", "unit": "ROOT"});
    ok(&g, "location.add", place, "place").await;
    if below_zero {
        let below = json!({"location": "LOC-SHOP", "back_orders": true});
        ok(&g, "location.set", below, "below").await;
    }
    let variants: Vec<Value> = SKUS.iter().map(|sku| json!({"sku": sku})).collect();
    let goods = json!({"code": "GOODS", "name": "Goods", "kind": "good", "variants": variants});
    ok(&g, "item.add", goods, "goods").await;
    let supplier = json!({"code": "P-SUPPLY", "kind": "organisation", "name": "Supply", "roles": ["supplier"]});
    ok(&g, "party.add", supplier, "supply").await;
    (db, g)
}

/// Numbers from a seed, the same on every machine (splitmix64).
struct Dice(u64);

impl Dice {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((z ^ (z >> 31)) % bound as u64).unwrap()
    }
}

/// A line of a paper: the article, its pieces (below zero when sold), and in a delivery the cost of one.
type Line = (usize, i64, Option<i64>);

/// Something done: the number of its paper, and its lines.
#[derive(Debug, Clone)]
struct Done {
    paper: String,
    lines: Vec<Line>,
    sale: bool,
    /// Undone, or refunded: it is left alone from then on.
    closed: bool,
}

/// What the books say of an article: pieces and value by their lines; the value, the last cost and the cost below zero as kept.
type Kept = (i64, i64, Option<i64>, Option<i64>, Option<i64>);

async fn kept(db: &TestDb, sku: &str) -> Kept {
    sqlx::query_as(
        "select coalesce(sum(l.values_quantity), 0)::bigint, coalesce(sum(l.amount_minor), 0)::bigint, \
                max(k.amount_minor), max(k.last_receipt_cost_minor), max(k.below_zero_cost_minor) \
           from kernel.item_variant v \
           left join kernel.valuation k on k.business_id = v.business_id and k.variant_id = v.id \
           left join kernel.entry_line l on l.business_id = v.business_id and l.values_variant_id = v.id \
                and exists (select 1 from kernel.entry e where e.business_id = l.business_id and e.id = l.entry_id and e.phase = 'posted') \
          where v.sku = $1",
    )
    .bind(sku)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// What a sale's goods cost: each article, its cost and its pieces.
async fn costs_of_sale(db: &TestDb, paper: &str) -> Vec<(String, i64, i64)> {
    sqlx::query_as(
        "select v.sku, coalesce(sum(l.cost_minor), 0)::bigint, sum(l.quantity)::bigint from kernel.document d \
           join kernel.document_line l on l.business_id = d.business_id and l.document_id = d.id \
           join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id \
          where d.number = $1 group by v.sku",
    )
    .bind(paper)
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

fn money(minor: i64) -> String {
    format!("{}.{:02}", minor / 100, minor % 100)
}

/// The books of all three articles.
async fn books(db: &TestDb) -> Vec<Kept> {
    let mut all = Vec::new();
    for sku in SKUS {
        all.push(kept(db, sku).await);
    }
    all
}

/// Lines of random articles and pieces.
fn some_lines(dice: &mut Dice, most: usize) -> Vec<(usize, i64)> {
    (0..=dice.below(most))
        .map(|_| (dice.below(SKUS.len()), [1, 2, 3, 5, 8][dice.below(5)]))
        .collect()
}

/// `commands` random ones from `seed`; after each, the five sentences.
async fn random_days(seed: u64, commands: usize, below_zero: bool) {
    let (db, g) = shop(below_zero).await;
    let mut dice = Dice(seed);
    let mut done: Vec<Done> = Vec::new();
    let mut said: Vec<String> = Vec::new();
    let (mut recorded, mut undone, mut at_once) = (0, 0, 0);
    // how many pieces of each article ever moved, and papers: what rounding may come to
    let mut moved = [0_i64; SKUS.len()];
    // the last paper recorded, and the books before it
    let mut latest: Option<(usize, Vec<Kept>)> = None;
    for n in 0..commands {
        let open: Vec<usize> = (0..done.len()).filter(|i| !done[*i].closed).collect();
        let sales: Vec<usize> = (open.iter().copied()).filter(|i| done[*i].sale).collect();
        let (words, command, inputs, next, closes) = match dice.below(10) {
            0..=2 => {
                // one to three lines, an article perhaps twice; one cost in eight is typed wrong by a hundred
                let lines: Vec<Line> = some_lines(&mut dice, 3)
                    .into_iter()
                    .map(|(sku, pieces)| {
                        let cost = i64::try_from(1_000 + 50 * dice.below(13)).unwrap()
                            * if dice.below(8) == 0 { 100 } else { 1 };
                        (sku, pieces, Some(cost))
                    })
                    .collect();
                let given: Vec<Value> = (lines.iter())
                    .map(|(sku, pieces, cost)| {
                        json!({"sku": SKUS[*sku], "quantity": pieces.to_string(), "unit_cost": money(cost.unwrap())})
                    })
                    .collect();
                let words: Vec<String> = (lines.iter())
                    .map(|(sku, pieces, cost)| {
                        format!("{pieces} {} at {}", SKUS[*sku], money(cost.unwrap()))
                    })
                    .collect();
                let inputs =
                    json!({"location": "LOC-SHOP", "supplier": "P-SUPPLY", "lines": given});
                (
                    format!("receive {}", words.join(", ")),
                    "stock.receive",
                    inputs,
                    Some((lines, false, false)),
                    None,
                )
            }
            3..=6 => {
                let lines = some_lines(&mut dice, 2);
                let pieces: i64 = lines.iter().map(|(_, pieces)| pieces).sum();
                let given: Vec<Value> = (lines.iter())
                    .map(|(sku, pieces)| {
                        json!({"sku": SKUS[*sku], "quantity": pieces.to_string(), "unit_price": money(PRICE), "tax_code": "SR"})
                    })
                    .collect();
                let words: Vec<String> = (lines.iter())
                    .map(|(sku, pieces)| format!("{pieces} {}", SKUS[*sku]))
                    .collect();
                let inputs = json!({"location": "LOC-SHOP", "lines": given,
                    "payments": [{"method": "cash", "amount": money(PRICE * pieces)}]});
                let lines = lines
                    .into_iter()
                    .map(|(sku, pieces)| (sku, -pieces, None))
                    .collect();
                (
                    format!("sell {}", words.join(", ")),
                    "sale.record",
                    inputs,
                    Some((lines, true, false)),
                    None,
                )
            }
            7 if !sales.is_empty() => {
                let i = sales[dice.below(sales.len())];
                let of = &done[i];
                // the whole sale comes back: an article sold in two lines as one
                let mut back = [0_i64; SKUS.len()];
                of.lines
                    .iter()
                    .for_each(|(sku, pieces, _)| back[*sku] -= pieces);
                let lines: Vec<Line> = (0..SKUS.len())
                    .filter(|sku| back[*sku] > 0)
                    .map(|sku| (sku, back[sku], None))
                    .collect();
                let given: Vec<Value> = (lines.iter())
                    .map(|(sku, pieces, _)| json!({"sku": SKUS[*sku], "quantity": pieces.to_string()}))
                    .collect();
                let pieces: i64 = back.iter().sum();
                let inputs = json!({"of": of.paper, "restock": true, "lines": given,
                    "payments": [{"method": "cash", "amount": money(PRICE * pieces)}]});
                (
                    format!("refund {} on the shelf", of.paper),
                    "refund.record",
                    inputs,
                    Some((lines, false, true)),
                    Some(i),
                )
            }
            _ if !open.is_empty() => {
                // every second time the last paper, if it still stands: what is undone at once was never there
                let last = latest
                    .as_ref()
                    .map(|(i, _)| *i)
                    .filter(|i| !done[*i].closed);
                let i = match last {
                    Some(i) if dice.below(2) == 0 => i,
                    _ => open[dice.below(open.len())],
                };
                (
                    format!("undo {}", done[i].paper),
                    "event.reverse",
                    json!({"event": done[i].paper}),
                    None,
                    Some(i),
                )
            }
            _ => continue,
        };
        let before = books(&db).await;
        let reply = run(&g, command, inputs, &format!("k{n}")).await;
        said.push(format!(
            "{words}{}",
            if reply.is_ok() { "" } else { ": refused" }
        ));
        let told = || {
            format!(
                "seed {seed}, below zero {below_zero}, after {} commands:\n{}\n{reply:?}",
                said.len(),
                said.join("\n")
            )
        };
        let now = books(&db).await;
        if !reply.is_ok() {
            assert_eq!(before, now, "refused, and yet something moved: {}", told());
            continue;
        }
        recorded += 1;
        if let Some(i) = closes {
            done[i].closed = true;
        }
        if let Some((lines, sale, closed)) = next {
            let paper = reply.result_value().unwrap()["document"]
                .as_str()
                .unwrap()
                .to_string();
            if sale {
                for (sku, cost, pieces) in costs_of_sale(&db, &paper).await {
                    let n = SKUS.iter().position(|one| *one == sku).unwrap();
                    let paid = paid_for(&done, n);
                    if let (Some(least), Some(most)) = (paid.iter().min(), paid.iter().max()) {
                        let room = 2 * pieces + moved[n];
                        assert!(
                            cost >= least * pieces - room && cost <= most * pieces + room,
                            "4: {pieces} {sku} sold at a cost of {}, and what stands cost {} to {}: {}",
                            money(cost),
                            money(*least),
                            money(*most),
                            told()
                        );
                    }
                }
            }
            lines
                .iter()
                .for_each(|(sku, pieces, _)| moved[*sku] += pieces.abs() + 1);
            done.push(Done {
                paper,
                lines,
                sale,
                closed,
            });
            latest = Some((done.len() - 1, before));
        } else if let Some(i) = closes {
            undone += 1;
            // what is undone counts no more
            done[i].lines.clear();
            if let Some((last, was)) = latest.take()
                && last == i
            {
                at_once += 1;
                for ((n, sku), (then, now)) in SKUS.iter().enumerate().zip(was.iter().zip(&now)) {
                    // short of pieces, their one cost may be rounded anew
                    let room = if then.0 < 0 { then.0.abs() + 1 } else { 0 };
                    assert!(
                        then.0 == now.0
                            && (then.1 - now.1).abs() <= room
                            && paid_for(&done, n).last().copied() == now.3,
                        "5: undone at once, and {sku} isn't what it was: {then:?}, now {now:?}: {}",
                        told()
                    );
                }
            }
        }
        for (n, sku) in SKUS.iter().enumerate() {
            let (pieces, by_lines, value, last, below) = now[n];
            let lines = || {
                done.iter()
                    .flat_map(|d| &d.lines)
                    .filter(|line| line.0 == n)
            };
            assert_eq!(
                pieces,
                lines().map(|line| line.1).sum::<i64>(),
                "1: {sku}: {}",
                told()
            );
            assert_eq!(by_lines, value.unwrap_or(0), "1: {sku}: {}", told());
            let paid = paid_for(&done, n);
            assert_eq!(
                last,
                paid.last().copied(),
                "3: the last cost of {sku}: {}",
                told()
            );
            if pieces == 0 {
                assert_eq!(
                    by_lines,
                    0,
                    "2: no {sku} is there, and it has a value: {}",
                    told()
                );
                continue;
            }
            let (count, worth) = (pieces.abs(), by_lines * pieces.signum());
            if let (Some(least), Some(most)) = (paid.iter().min(), paid.iter().max()) {
                assert!(
                    worth >= least * count - moved[n] && worth <= most * count + moved[n],
                    "2: {pieces} {sku} worth {by_lines}, and what stands cost {} to {}: {}",
                    money(*least),
                    money(*most),
                    told()
                );
            } else {
                assert!(worth >= 0, "2: {pieces} {sku} worth {by_lines}: {}", told());
            }
            if pieces < 0 {
                let open = below.unwrap_or(0) * pieces;
                assert!(
                    (open - by_lines).abs() <= count,
                    "2: {sku} is short by {pieces} at {below:?}, booked at {by_lines}: {}",
                    told()
                );
            }
        }
    }
    // a test that did nothing proves nothing
    assert!(
        recorded > commands / 2 && undone > commands / 20 && at_once > commands / 50,
        "{recorded} recorded, {undone} undone, {at_once} at once"
    );
    assert_eq!(kernel_check(&db).await, 0, "the night's check: seed {seed}");
}

/// The costs of one piece in the deliveries of an article that stand, in their order.
fn paid_for(done: &[Done], sku: usize) -> Vec<i64> {
    let lines = done.iter().flat_map(|d| &d.lines);
    lines
        .filter(|line| line.0 == sku)
        .filter_map(|line| line.2)
        .collect()
}

/// How many differences the night's check finds.
async fn kernel_check(db: &TestDb) -> i64 {
    sqlx::query_scalar(
        "select jsonb_array_length(kernel.reconcile(b.id))::bigint from foundation.business b",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

#[tokio::test]
async fn goods_are_worth_what_was_paid_on_a_shelf_that_stops_at_zero() {
    for seed in [1, 2, 3] {
        random_days(seed, 200, false).await;
    }
}

#[tokio::test]
async fn goods_are_worth_what_was_paid_on_a_shelf_that_goes_below_zero() {
    for seed in [4, 5, 6] {
        random_days(seed, 200, true).await;
    }
}
