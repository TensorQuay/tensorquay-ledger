//! Tests of holds in the answer key (milestone M2, task 4), written before the code, from "Holds, exactly" in
//! `docs/design/m2-kernel.md`, section 6. The kernel will be compared with this answer key, so the key implements the
//! same rules on its own.
//!
//! The answer key, as these tests use it:
//!   place_hold(name, movement)   a pending movement: what it takes is reserved, nothing is posted
//!   post_hold(name, part)        all of it (None), or `part` of each line, scaled alike; the rest is released
//!   void_hold(name)              release all of it
//!   quantity / money             posted; pending_out_quantity / available_quantity, and the same for money

use ledger_sim::answer::{AnswerKey, Line, Movement, ONE, Reason};

/// The shop: LOC-BUGIS may not go below zero; five shoes on the floor; CASH may not go below zero, 80.00 in it.
fn shop() -> AnswerKey {
    let mut key = AnswerKey::new();
    key.forbid_negative("LOC-BUGIS");
    key.forbid_negative("CASH");
    key.apply(&move_shoes("BND-SUPPLIERS", "LOC-BUGIS", 5))
        .unwrap();
    key.apply(&Movement::new(vec![
        Line::money("CASH", "SGD", 8000),
        Line::money("BND-OWNER", "SGD", -8000),
    ]))
    .unwrap();
    key
}

fn move_shoes(from: &str, to: &str, n: i64) -> Movement {
    Movement::new(vec![
        Line::quantity(from, "SHOE-38-BLK", -n * ONE),
        Line::quantity(to, "SHOE-38-BLK", n * ONE),
    ])
}

fn sale(n: i64) -> Movement {
    move_shoes("LOC-BUGIS", "BND-CUSTOMERS", n)
}

#[test]
fn ker_013_a_hold_reserves_what_it_takes_and_posts_nothing() {
    let mut key = shop();
    key.place_hold("h1", &sale(2)).unwrap();
    assert_eq!(
        key.quantity("LOC-BUGIS", "SHOE-38-BLK"),
        5 * ONE,
        "posted is still 5"
    );
    assert_eq!(
        key.pending_out_quantity("LOC-BUGIS", "SHOE-38-BLK"),
        2 * ONE
    );
    assert_eq!(key.available_quantity("LOC-BUGIS", "SHOE-38-BLK"), 3 * ONE);
    assert_eq!(
        key.quantity("BND-CUSTOMERS", "SHOE-38-BLK"),
        0,
        "what a hold would bring in counts for nothing"
    );
}

#[test]
fn ker_019_a_hold_for_more_than_is_available_is_refused() {
    let mut key = shop();
    key.place_hold("h1", &sale(3)).unwrap();
    let refusal = key.place_hold("h2", &sale(3)).unwrap_err();
    assert_eq!(refusal.reason, Reason::BelowZero);
    assert_eq!(
        key.available_quantity("LOC-BUGIS", "SHOE-38-BLK"),
        2 * ONE,
        "unchanged"
    );
    assert!(
        key.post_hold("h2", None).is_err(),
        "the refused hold does not exist"
    );
}

#[test]
fn ker_015_a_posted_entry_may_not_take_what_a_hold_reserved() {
    let mut key = shop();
    key.place_hold("h1", &sale(4)).unwrap();
    let refusal = key.try_apply(&sale(2)).unwrap_err();
    assert_eq!(refusal.reason, Reason::BelowZero, "only 1 is available");
    key.try_apply(&sale(1)).unwrap();
    assert_eq!(key.available_quantity("LOC-BUGIS", "SHOE-38-BLK"), 0);
}

#[test]
fn ker_014_a_part_post_releases_the_rest_and_a_void_releases_all() {
    let mut key = shop();
    key.place_hold("h1", &sale(2)).unwrap();
    key.post_hold("h1", Some(ONE)).unwrap();
    assert_eq!(
        key.quantity("LOC-BUGIS", "SHOE-38-BLK"),
        4 * ONE,
        "posted falls by 1"
    );
    assert_eq!(key.quantity("BND-CUSTOMERS", "SHOE-38-BLK"), ONE);
    assert_eq!(
        key.pending_out_quantity("LOC-BUGIS", "SHOE-38-BLK"),
        0,
        "the other 1 is released"
    );

    key.place_hold("h2", &sale(2)).unwrap();
    assert_eq!(key.available_quantity("LOC-BUGIS", "SHOE-38-BLK"), 2 * ONE);
    key.void_hold("h2").unwrap();
    assert_eq!(
        key.available_quantity("LOC-BUGIS", "SHOE-38-BLK"),
        4 * ONE,
        "the void releases all"
    );
    assert_eq!(
        key.quantity("LOC-BUGIS", "SHOE-38-BLK"),
        4 * ONE,
        "and posts nothing"
    );
}

#[test]
fn a_whole_post_posts_every_line_as_held() {
    let mut key = shop();
    key.place_hold("h1", &sale(2)).unwrap();
    key.post_hold("h1", None).unwrap();
    assert_eq!(key.quantity("LOC-BUGIS", "SHOE-38-BLK"), 3 * ONE);
    assert_eq!(key.available_quantity("LOC-BUGIS", "SHOE-38-BLK"), 3 * ONE);
}

#[test]
fn ker_020_posting_more_than_the_hold_is_refused_and_the_hold_is_unchanged() {
    let mut key = shop();
    key.place_hold("h1", &sale(2)).unwrap();
    let refusal = key.post_hold("h1", Some(3 * ONE)).unwrap_err();
    assert_eq!(refusal.reason, Reason::HoldExceeded);
    assert_eq!(
        key.pending_out_quantity("LOC-BUGIS", "SHOE-38-BLK"),
        2 * ONE,
        "still held"
    );
    key.post_hold("h1", Some(2 * ONE)).unwrap();
}

#[test]
fn ker_021_a_hold_is_resolved_once() {
    let mut key = shop();
    key.place_hold("h1", &sale(2)).unwrap();
    key.post_hold("h1", None).unwrap();
    assert_eq!(
        key.void_hold("h1").unwrap_err().reason,
        Reason::HoldResolved
    );
    assert_eq!(
        key.post_hold("h1", None).unwrap_err().reason,
        Reason::HoldResolved
    );
    key.place_hold("h2", &sale(1)).unwrap();
    key.void_hold("h2").unwrap();
    assert_eq!(
        key.void_hold("h2").unwrap_err().reason,
        Reason::HoldResolved
    );
    assert_eq!(
        key.quantity("LOC-BUGIS", "SHOE-38-BLK"),
        3 * ONE,
        "nothing moved twice"
    );
}

#[test]
fn a_hold_name_is_used_once_and_an_unknown_hold_is_named() {
    let mut key = shop();
    key.place_hold("h1", &sale(1)).unwrap();
    assert_eq!(
        key.place_hold("h1", &sale(1)).unwrap_err().reason,
        Reason::NameUsed
    );
    let refusal = key.post_hold("nope", None).unwrap_err();
    assert_eq!(refusal.reason, Reason::NoSuchHold);
    assert!(refusal.message.contains("nope"), "{}", refusal.message);
}

#[test]
fn only_a_hold_whose_lines_move_alike_can_be_posted_in_part() {
    let mut key = shop();
    // two shoes out, one to a customer and one to the repair shop: the lines do not all move the same amount
    let split = Movement::new(vec![
        Line::quantity("LOC-BUGIS", "SHOE-38-BLK", -2 * ONE),
        Line::quantity("BND-CUSTOMERS", "SHOE-38-BLK", ONE),
        Line::quantity("BND-REPAIR", "SHOE-38-BLK", ONE),
    ]);
    key.place_hold("h1", &split).unwrap();
    assert_eq!(
        key.post_hold("h1", Some(ONE)).unwrap_err().reason,
        Reason::NotUniform
    );
    key.post_hold("h1", None).unwrap();
    assert_eq!(key.quantity("BND-REPAIR", "SHOE-38-BLK"), ONE);
}

#[test]
fn money_is_held_the_same_way() {
    let mut key = shop();
    let pay = |minor: i64| {
        Movement::new(vec![
            Line::money("CASH", "SGD", -minor),
            Line::money("BND-SUPPLIERS", "SGD", minor),
        ])
    };
    key.place_hold("deposit", &pay(5000)).unwrap();
    assert_eq!(key.money("CASH", "SGD"), 8000);
    assert_eq!(key.available_money("CASH", "SGD"), 3000);
    assert_eq!(
        key.try_apply(&pay(4000)).unwrap_err().reason,
        Reason::BelowZero
    );
    key.post_hold("deposit", Some(2000)).unwrap();
    assert_eq!(key.money("CASH", "SGD"), 6000);
    assert_eq!(key.available_money("CASH", "SGD"), 6000);
}

#[test]
fn a_hold_kept_under_a_party_reserves_that_party_s_balance_only() {
    let mut key = AnswerKey::new();
    key.forbid_negative("LEAVE-ANNUAL");
    let grant = |who: &str, days: i64| {
        Movement::new(vec![
            Line::quantity("BND-ENTITLEMENT", "LEAVE-DAY", -days * ONE),
            Line::quantity("LEAVE-ANNUAL", "LEAVE-DAY", days * ONE).for_party(who),
        ])
    };
    let take = |who: &str, days: i64| {
        Movement::new(vec![
            Line::quantity("LEAVE-ANNUAL", "LEAVE-DAY", -days * ONE).for_party(who),
            Line::quantity("BND-LEAVE-TAKEN", "LEAVE-DAY", days * ONE),
        ])
    };
    key.apply(&grant("P-MEI", 3)).unwrap();
    key.apply(&grant("P-TOM", 3)).unwrap();
    key.place_hold("mei-trip", &take("P-MEI", 3)).unwrap();
    assert_eq!(
        key.try_apply(&take("P-MEI", 1)).unwrap_err().reason,
        Reason::BelowZero
    );
    key.try_apply(&take("P-TOM", 1)).unwrap();
}

#[test]
fn the_pending_digest_lists_every_reservation() {
    let mut key = shop();
    assert_eq!(key.pending_digest(), "");
    key.place_hold("h1", &sale(2)).unwrap();
    assert_eq!(
        key.pending_digest(),
        "LOC-BUGIS\tquantity\tSHOE-38-BLK\t-\t20000\n"
    );
    key.void_hold("h1").unwrap();
    assert_eq!(key.pending_digest(), "");
}
