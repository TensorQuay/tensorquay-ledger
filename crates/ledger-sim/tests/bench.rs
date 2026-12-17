//! The load generator of the budgets (milestone M6, task 8: OPS-002). Written before the code, from
//! `docs/design/m6-foundation-exit.md`, "Task 8 in detail". What it sends must be well formed, and its percentiles
//! right, before any figure it measures means anything.

use ledger_sim::bench::{Shop, percentile};
use serde_json::Value;
use std::collections::BTreeSet;

#[test]
fn the_busy_shop_s_set_up_names_every_variant_and_stocks_it() {
    let shop = Shop::new(1000, 50);
    let setup = shop.setup();
    let variants: BTreeSet<String> = setup
        .iter()
        .filter(|c| c.command == "item.add")
        .flat_map(|c| {
            c.inputs["variants"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["sku"].as_str().unwrap().to_string())
        })
        .collect();
    assert_eq!(variants.len(), 1000, "every variant once");
    assert_eq!(
        setup.iter().filter(|c| c.command == "item.add").count(),
        100,
        "ten variants an item"
    );
    assert_eq!(
        setup.iter().filter(|c| c.command == "party.add").count(),
        50
    );
    // every variant is stocked, by journals that balance for each variant
    let mut stocked = BTreeSet::new();
    for receipt in setup.iter().filter(|c| c.command == "journal.post") {
        balances(&receipt.inputs);
        for line in receipt.inputs["lines"].as_array().unwrap() {
            if line["account"] == "LOC-SHOP" {
                stocked.insert(line["sku"].as_str().unwrap().to_string());
            }
        }
        assert!(
            receipt.inputs.to_string().len() < 512 * 1024,
            "within the body limit"
        );
    }
    assert_eq!(stocked, variants);
    let keys: BTreeSet<&str> = setup.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys.len(), setup.len(), "keys never repeat");
}

fn balances(journal: &Value) {
    let mut sums = std::collections::BTreeMap::<String, f64>::new();
    for line in journal["lines"].as_array().unwrap() {
        let (what, amount) = match line["sku"].as_str() {
            Some(sku) => (
                sku.to_string(),
                line["quantity"].as_str().unwrap().parse::<f64>().unwrap(),
            ),
            None => (
                line["currency"].as_str().unwrap().to_string(),
                line["amount_minor"].as_i64().unwrap() as f64,
            ),
        };
        *sums.entry(what).or_default() += amount;
    }
    assert!(sums.values().all(|s| *s == 0.0), "{journal}");
}

#[test]
fn sales_balance_their_keys_never_repeat_and_they_alternate_goods_and_money() {
    let shop = Shop::new(1000, 50);
    let sales: Vec<_> = (0..200).map(|n| shop.sale(n, "run-1")).collect();
    let keys: BTreeSet<&str> = sales.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys.len(), 200);
    for (n, sale) in sales.iter().enumerate() {
        assert_eq!(sale.command, "journal.post");
        balances(&sale.inputs);
        let kind = sale.inputs["kind"].as_str().unwrap();
        assert_eq!(
            kind,
            if n % 2 == 0 { "quantity" } else { "money" },
            "sale {n}"
        );
    }
    // another run's keys differ: two runs never replay each other
    assert_ne!(shop.sale(0, "run-1").key, shop.sale(0, "run-2").key);
}

#[test]
fn percentiles_are_by_nearest_rank() {
    let mut samples: Vec<f64> = (1..=100).map(f64::from).collect();
    samples.reverse();
    assert_eq!(percentile(&samples, 50.0), 50.0);
    assert_eq!(percentile(&samples, 95.0), 95.0);
    assert_eq!(percentile(&samples, 99.0), 99.0);
    assert_eq!(percentile(&samples, 100.0), 100.0);
    assert_eq!(percentile(&[7.0], 95.0), 7.0);
    assert!(percentile(&[], 95.0).is_nan());
}
