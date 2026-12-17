//! The answer key's average cost (M8, task 1a; decision 0016; design `m8-shop-track.md`, section 4.3). Written before
//! the code. The key works the cost out on its own, so that the service's cost of goods can be checked against it:
//! - the average = the value ÷ the quantity on hand, rounded to the cent, half away from zero;
//! - the last units take what is left, so value and quantity reach zero together;
//! - at zero on hand, the last receipt's cost; below zero, the last cost, and the next receipt covers those units
//!   first, its cost less theirs going to cost of goods;
//! - a refund with restock puts back the cost its sale took.
//!
//! Quantities are in the key's units (`ONE` is one whole unit); money in minor units.

use ledger_sim::answer::ONE;
use ledger_sim::valuation::Valuation;

const PAIR: &str = "SHOE-40-BLK";

fn units(n: i64) -> i64 {
    n * ONE
}

#[test]
fn stk_001_the_average_of_two_receipts_costs_a_sale() {
    let mut key = Valuation::new();
    assert_eq!(key.receive(PAIR, units(10), 20_000), Ok(0));
    assert_eq!(key.receive(PAIR, units(10), 26_000), Ok(0));
    assert_eq!(key.average(PAIR), Some(2_300));
    assert_eq!(key.sell(PAIR, units(4)), Ok(9_200));
    assert_eq!(key.on_hand(PAIR), units(16));
    assert_eq!(key.value(PAIR), 36_800);
    assert_eq!(key.average(PAIR), Some(2_300));
}

#[test]
fn stk_005_value_and_quantity_reach_zero_together() {
    let mut key = Valuation::new();
    key.receive(PAIR, units(3), 1_000).unwrap();
    // 1000 / 3 = 333.33 -> 333; then 667 / 2 = 333.5 -> 334, half away from zero; the last unit takes the 333 left
    assert_eq!(key.sell(PAIR, units(1)), Ok(333));
    assert_eq!(key.sell(PAIR, units(1)), Ok(334));
    assert_eq!(key.sell(PAIR, units(1)), Ok(333));
    assert_eq!(key.on_hand(PAIR), 0);
    assert_eq!(key.value(PAIR), 0);
}

#[test]
fn stk_003_a_refund_with_restock_puts_back_its_sales_cost() {
    let mut key = Valuation::new();
    key.receive(PAIR, units(10), 20_000).unwrap();
    key.receive(PAIR, units(10), 26_000).unwrap();
    let cost = key.sell(PAIR, units(2)).unwrap();
    assert_eq!(cost, 4_600);
    key.receive(PAIR, units(10), 30_000).unwrap();
    let before = key.value(PAIR);
    key.restock(PAIR, units(2), cost).unwrap();
    assert_eq!(
        key.value(PAIR) - before,
        4_600,
        "the sale's cost, not today's average"
    );
    assert_eq!(key.on_hand(PAIR), units(30));
}

#[test]
fn stk_019_below_zero_the_next_receipt_covers_what_was_sold_at_the_last_cost() {
    let mut key = Valuation::new();
    key.receive(PAIR, units(1), 2_000).unwrap();
    key.sell(PAIR, units(1)).unwrap();
    assert_eq!(key.on_hand(PAIR), 0);
    // nothing on hand: the last receipt's cost
    assert_eq!(key.sell(PAIR, units(2)), Ok(4_000));
    assert_eq!(key.on_hand(PAIR), units(-2));
    assert_eq!(key.value(PAIR), -4_000);
    // ten arrive at S$26.00: two cover the pairs sold at S$20.00, and 2 x S$6.00 goes to cost of goods
    assert_eq!(key.receive(PAIR, units(10), 26_000), Ok(1_200));
    assert_eq!(key.on_hand(PAIR), units(8));
    assert_eq!(key.value(PAIR), 20_800);
    assert_eq!(key.average(PAIR), Some(2_600));
}

#[test]
fn a_sale_that_crosses_zero_costs_the_rest_at_the_average_just_before() {
    let mut key = Valuation::new();
    key.receive(PAIR, units(3), 6_000).unwrap();
    // three at the S$20.00 average, and two more at it
    assert_eq!(key.sell(PAIR, units(5)), Ok(10_000));
    assert_eq!(key.on_hand(PAIR), units(-2));
    assert_eq!(key.value(PAIR), -4_000);
    // a receipt too small to cover them all: one is covered, one stays at S$20.00
    assert_eq!(key.receive(PAIR, units(1), 2_600), Ok(600));
    assert_eq!(key.on_hand(PAIR), units(-1));
    assert_eq!(key.value(PAIR), -2_000);
    assert_eq!(
        key.sell(PAIR, units(1)),
        Ok(2_000),
        "still the last cost below zero"
    );
}

#[test]
fn a_restock_of_a_back_ordered_sale_is_covered_at_its_own_cost() {
    let mut key = Valuation::new();
    key.receive(PAIR, units(1), 2_000).unwrap();
    key.sell(PAIR, units(1)).unwrap();
    let cost = key.sell(PAIR, units(2)).unwrap();
    assert_eq!(key.restock(PAIR, units(2), cost), Ok(0));
    assert_eq!(key.on_hand(PAIR), 0);
    assert_eq!(key.value(PAIR), 0);
}

#[test]
fn a_restock_is_not_a_receipt_for_the_cost_at_zero() {
    let mut key = Valuation::new();
    key.receive(PAIR, units(2), 4_000).unwrap();
    let cost = key.sell(PAIR, units(2)).unwrap();
    key.receive(PAIR, units(1), 2_600).unwrap();
    key.sell(PAIR, units(1)).unwrap();
    key.restock(PAIR, units(2), cost).unwrap();
    key.sell(PAIR, units(2)).unwrap();
    // nothing on hand again: the last receipt was at S$26.00; the restock at S$20.00 is not a receipt
    assert_eq!(key.sell(PAIR, units(1)), Ok(2_600));
}

#[test]
fn nothing_received_ever_has_no_cost() {
    let mut key = Valuation::new();
    assert!(key.sell(PAIR, units(1)).unwrap_err().contains(PAIR));
    assert_eq!(key.on_hand(PAIR), 0);
    assert_eq!(key.average(PAIR), None);
}

#[test]
fn a_movement_of_nothing_is_refused() {
    let mut key = Valuation::new();
    assert!(key.receive(PAIR, 0, 100).is_err());
    assert!(key.receive(PAIR, units(1), -1).is_err());
    // with stock on hand, so that only the quantity can refuse them
    key.receive(PAIR, units(1), 2_000).unwrap();
    assert!(key.sell(PAIR, 0).is_err());
    assert!(key.sell(PAIR, units(-1)).is_err());
    assert!(key.restock(PAIR, units(-1), 100).is_err());
    assert_eq!(key.on_hand(PAIR), units(1));
    assert_eq!(key.value(PAIR), 2_000);
}

#[test]
fn variants_are_kept_apart() {
    let mut key = Valuation::new();
    key.receive(PAIR, units(2), 4_000).unwrap();
    key.receive("SHOE-41-BLK", units(2), 6_000).unwrap();
    assert_eq!(key.sell(PAIR, units(1)), Ok(2_000));
    assert_eq!(key.average("SHOE-41-BLK"), Some(3_000));
}

/// Whatever the order of receipts, sales (some below zero) and restocks: once the last unit is sold and nothing is
/// missing, the value is exactly zero, and the cost of goods plus the corrections equals what was received.
#[test]
fn nothing_is_lost_or_made_over_many_movements() {
    for seed in 1..=200_u64 {
        let mut rng = ledger_sim::rng::Rng::new(seed);
        let mut key = Valuation::new();
        let (mut received, mut costed) = (0_i64, 0_i64);
        let mut sales: Vec<(i64, i64)> = Vec::new();
        key.receive(PAIR, units(1), 1_999).unwrap();
        received += 1_999;
        for _ in 0..60 {
            match rng.below(3) {
                0 => {
                    let n = 1 + rng.below(9) as i64;
                    let value = n * (1_500 + rng.below(1_500) as i64);
                    costed += key.receive(PAIR, units(n), value).unwrap();
                    received += value;
                }
                1 => {
                    let n = 1 + rng.below(4) as i64;
                    let cost = key.sell(PAIR, units(n)).unwrap();
                    costed += cost;
                    sales.push((n, cost));
                }
                _ => {
                    if let Some((n, cost)) = sales.pop() {
                        costed -= cost;
                        costed += key.restock(PAIR, units(n), cost).unwrap();
                    }
                }
            }
        }
        // cover anything missing, then sell what is left
        if key.on_hand(PAIR) < 0 {
            let n = -key.on_hand(PAIR) / ONE;
            costed += key.receive(PAIR, units(n), n * 2_000).unwrap();
            received += n * 2_000;
        }
        if key.on_hand(PAIR) > 0 {
            costed += key.sell(PAIR, key.on_hand(PAIR)).unwrap();
        }
        assert_eq!(key.on_hand(PAIR), 0, "seed {seed}");
        assert_eq!(key.value(PAIR), 0, "seed {seed}");
        assert_eq!(
            costed, received,
            "seed {seed}: cost of goods and corrections against receipts"
        );
    }
}
