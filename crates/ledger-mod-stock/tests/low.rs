//! The reorder decision of the consumer `stock.low` and of the nightly check, without a database (milestone M8, task 4;
//! design `m8-shop-track.md`, section 18.2.8; STK-017 at level 1). Written before the code.
//!
//! As these tests use it: `ledger_mod_stock::low::decide(on_hand, min_qty, open)` gives `Action::Open`,
//! `Action::Close` or `Action::Nothing`; `low::to_order(target, on_hand, in_transit)` the quantity a task asks for.
//! Quantities are in ten-thousandths of a unit, as the kernel keeps four places.

use ledger_mod_stock::low::{Action, decide, to_order};

const ONE: i64 = 10_000;

#[test]
fn stk_017_one_open_task_through_a_week() {
    // min 5: falls to 4 (none open: open one), then 3 (one open: nothing), a receipt to 8 (close it), a fall to 4
    // (open a new one)
    assert_eq!(decide(4 * ONE, 5 * ONE, false), Action::Open);
    assert_eq!(decide(3 * ONE, 5 * ONE, true), Action::Nothing);
    assert_eq!(decide(8 * ONE, 5 * ONE, true), Action::Close);
    assert_eq!(decide(4 * ONE, 5 * ONE, false), Action::Open);
}

#[test]
fn at_the_minimum_is_not_below_it() {
    assert_eq!(decide(5 * ONE, 5 * ONE, false), Action::Nothing);
    assert_eq!(decide(5 * ONE, 5 * ONE, true), Action::Close);
    assert_eq!(decide(9 * ONE, 5 * ONE, false), Action::Nothing);
    // below zero (back-orders on) is below the minimum too
    assert_eq!(decide(-2 * ONE, 5 * ONE, false), Action::Open);
}

#[test]
fn the_quantity_to_order_counts_what_is_on_its_way() {
    assert_eq!(to_order(10 * ONE, 4 * ONE, 0), 6 * ONE);
    assert_eq!(to_order(10 * ONE, 4 * ONE, 4 * ONE), 2 * ONE);
    // never below nothing
    assert_eq!(to_order(10 * ONE, 4 * ONE, 9 * ONE), 0);
    assert_eq!(to_order(10 * ONE, -2 * ONE, 0), 12 * ONE);
}
