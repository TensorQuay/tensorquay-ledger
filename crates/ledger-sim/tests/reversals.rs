//! Tests of reversals in the answer key (milestone M2, task 9), written before the code, so that the property test can
//! predict `event.reverse` as the kernel does it (task 6).
//!
//! The answer key, as these tests use it:
//!   apply_named(name, movement)   a posted movement, kept under the name (the key) of the command that posted it
//!   reverse(name, by)             a new movement with every line negated, checked like any other; once; only of a
//!                                 movement posted by apply_named (not a hold, and not a reversal)

use ledger_sim::answer::{AnswerKey, Line, Movement, ONE, Reason};

fn shop() -> AnswerKey {
    let mut key = AnswerKey::new();
    key.forbid_negative("LOC-BUGIS");
    key
}

fn shoes(from: &str, to: &str, n: i64) -> Movement {
    Movement::new(vec![
        Line::quantity(from, "SHOE-38-BLK", -n * ONE),
        Line::quantity(to, "SHOE-38-BLK", n * ONE),
    ])
}

#[test]
fn evt_011_a_reversal_restores_the_balances() {
    let mut key = shop();
    key.apply_named("receive", &shoes("BND-SUPPLIERS", "LOC-BUGIS", 4))
        .unwrap();
    key.apply_named("sale", &shoes("LOC-BUGIS", "BND-CUSTOMERS", 1))
        .unwrap();
    let before = key.digest();
    key.reverse("sale", "undo-sale").unwrap();
    assert_eq!(key.quantity("LOC-BUGIS", "SHOE-38-BLK"), 4 * ONE);
    assert_eq!(key.quantity("BND-CUSTOMERS", "SHOE-38-BLK"), 0);
    assert_ne!(key.digest(), before);
}

#[test]
fn evt_013_a_movement_is_reversed_once() {
    let mut key = shop();
    key.apply_named("receive", &shoes("BND-SUPPLIERS", "LOC-BUGIS", 4))
        .unwrap();
    key.apply_named("sale", &shoes("LOC-BUGIS", "BND-CUSTOMERS", 1))
        .unwrap();
    key.reverse("sale", "undo-1").unwrap();
    let again = key.reverse("sale", "undo-2").unwrap_err();
    assert_eq!(again.reason, Reason::ReversedOnce);
    assert!(again.message.contains("undo-1"), "{}", again.message);
    assert_eq!(
        key.quantity("LOC-BUGIS", "SHOE-38-BLK"),
        4 * ONE,
        "not twice"
    );
}

#[test]
fn evt_014_a_reversal_that_would_break_a_floor_is_refused() {
    let mut key = shop();
    key.apply_named("receive", &shoes("BND-SUPPLIERS", "LOC-BUGIS", 4))
        .unwrap();
    key.apply_named("sale", &shoes("LOC-BUGIS", "BND-CUSTOMERS", 3))
        .unwrap();
    let refused = key.reverse("receive", "undo-receive").unwrap_err();
    assert_eq!(refused.reason, Reason::BelowZero);
    assert_eq!(
        key.quantity("LOC-BUGIS", "SHOE-38-BLK"),
        ONE,
        "nothing changed"
    );
    // and it was not counted as reversed
    key.apply_named("more", &shoes("BND-SUPPLIERS", "LOC-BUGIS", 3))
        .unwrap();
    key.reverse("receive", "undo-receive-2").unwrap();
}

#[test]
fn only_a_posted_movement_is_reversed() {
    let mut key = shop();
    key.apply_named("receive", &shoes("BND-SUPPLIERS", "LOC-BUGIS", 4))
        .unwrap();
    assert_eq!(
        key.reverse("nope", "r1").unwrap_err().reason,
        Reason::NotReversible,
        "unknown"
    );
    key.place_hold("h1", &shoes("LOC-BUGIS", "BND-CUSTOMERS", 1))
        .unwrap();
    assert_eq!(
        key.reverse("h1", "r2").unwrap_err().reason,
        Reason::NotReversible,
        "a hold is voided, not reversed"
    );
    key.apply_named("sale", &shoes("LOC-BUGIS", "BND-CUSTOMERS", 1))
        .unwrap();
    key.reverse("sale", "undo-sale").unwrap();
    assert_eq!(
        key.reverse("undo-sale", "r3").unwrap_err().reason,
        Reason::NotReversible,
        "a reversal is not reversed"
    );
}

#[test]
fn a_name_is_used_once() {
    let mut key = shop();
    key.apply_named("receive", &shoes("BND-SUPPLIERS", "LOC-BUGIS", 4))
        .unwrap();
    assert_eq!(
        key.apply_named("receive", &shoes("BND-SUPPLIERS", "LOC-BUGIS", 1))
            .unwrap_err()
            .reason,
        Reason::NameUsed
    );
    assert_eq!(
        key.place_hold("receive", &shoes("LOC-BUGIS", "BND-CUSTOMERS", 1))
            .unwrap_err()
            .reason,
        Reason::NameUsed
    );
    assert_eq!(key.quantity("LOC-BUGIS", "SHOE-38-BLK"), 4 * ONE);
}
