//! Tests of the simulator's random source and of the answer-key ledger (work package P0-03, first task):
//! cases SIM-001, SIM-002, SIM-003 and SIM-007. Written before the code they test.
//!
//! The answer key is a second, deliberately simple ledger. It shares no code with the service, so that the
//! two can disagree.

use ledger_sim::answer::{AnswerKey, Line, Movement};
use ledger_sim::rng::Rng;

/// Quantities are counted in ten-thousandths, so 2 pairs is 20_000.
const ONE: i64 = 10_000;

fn qty(account: &str, item: &str, pairs: i64) -> Line {
    Line::quantity(account, item, pairs * ONE)
}

fn sgd(account: &str, cents: i64) -> Line {
    Line::money(account, "SGD", cents)
}

/// The tiny shop before day 1: 5 and 3 pairs at the Bugis shop, entered from the adjustment boundary.
fn tiny_shop() -> AnswerKey {
    let mut key = AnswerKey::new();
    key.forbid_negative("LOC-BUGIS");
    key.forbid_negative("LOC-WH");
    key.apply(&Movement::new(vec![
        qty("BND-ADJUST", "SHOE-38-BLK", -5),
        qty("LOC-BUGIS", "SHOE-38-BLK", 5),
    ]))
    .unwrap();
    key.apply(&Movement::new(vec![
        qty("BND-ADJUST", "SHOE-39-BLK", -3),
        qty("LOC-BUGIS", "SHOE-39-BLK", 3),
    ]))
    .unwrap();
    key
}

#[test]
fn sim_001_the_same_seed_gives_the_same_numbers() {
    let mut a = Rng::new(7);
    let mut b = Rng::new(7);
    let first: Vec<u64> = (0..100).map(|_| a.next_u64()).collect();
    let second: Vec<u64> = (0..100).map(|_| b.next_u64()).collect();
    assert_eq!(first, second);
}

#[test]
fn sim_002_another_seed_gives_other_numbers() {
    let mut a = Rng::new(7);
    let mut b = Rng::new(8);
    assert_ne!(a.next_u64(), b.next_u64());
}

#[test]
fn the_random_source_matches_values_worked_out_independently() {
    // expected values from a separate implementation of the same published algorithm (SplitMix64)
    let mut zero = Rng::new(0);
    assert_eq!(
        [zero.next_u64(), zero.next_u64(), zero.next_u64()],
        [0xe220a8397b1dcdaf, 0x6e789e6aa1b965f4, 0x06c45d188009454f]
    );
    let mut seven = Rng::new(7);
    assert_eq!(
        [seven.next_u64(), seven.next_u64(), seven.next_u64()],
        [
            7191089600892374487,
            309689372594955804,
            16616101746815609346
        ]
    );
}

#[test]
fn a_number_below_a_bound_is_below_it_and_a_pick_is_from_the_list() {
    let mut rng = Rng::new(7);
    for bound in [1u64, 2, 3, 10, 1000] {
        for _ in 0..200 {
            assert!(rng.below(bound) < bound);
        }
    }
    let items = ["a", "b", "c"];
    for _ in 0..50 {
        assert!(items.contains(rng.pick(&items)));
    }
    // every value of a small range turns up: the source is not stuck
    let mut seen = [false; 6];
    for _ in 0..500 {
        seen[rng.below(6) as usize] = true;
    }
    assert!(seen.iter().all(|s| *s));
}

#[test]
fn sim_003_the_answer_key_equals_figures_worked_by_hand() {
    let mut key = tiny_shop();
    // day 1: two pairs of 38 leave to a customer for SGD 120.00 in cash; four pairs of 39 arrive from the supplier
    key.apply(&Movement::new(vec![
        qty("LOC-BUGIS", "SHOE-38-BLK", -2),
        qty("BND-CUSTOMERS", "SHOE-38-BLK", 2),
    ]))
    .unwrap();
    key.apply(&Movement::new(vec![
        sgd("CASH", 12_000),
        sgd("SALES", -12_000),
    ]))
    .unwrap();
    key.apply(&Movement::new(vec![
        qty("BND-SUPPLIERS", "SHOE-39-BLK", -4),
        qty("LOC-BUGIS", "SHOE-39-BLK", 4),
    ]))
    .unwrap();
    // by hand: 5 - 2 = 3 and 3 + 4 = 7 on the shelf; 120.00 in cash; 2 with customers; 4 owed by nobody, taken from the supplier boundary
    assert_eq!(key.quantity("LOC-BUGIS", "SHOE-38-BLK"), 3 * ONE);
    assert_eq!(key.quantity("LOC-BUGIS", "SHOE-39-BLK"), 7 * ONE);
    assert_eq!(key.money("CASH", "SGD"), 12_000);
    assert_eq!(key.money("SALES", "SGD"), -12_000);
    assert_eq!(key.quantity("BND-CUSTOMERS", "SHOE-38-BLK"), 2 * ONE);
    assert_eq!(key.quantity("BND-SUPPLIERS", "SHOE-39-BLK"), -4 * ONE);
    assert_eq!(
        key.quantity("LOC-WH", "SHOE-38-BLK"),
        0,
        "an account nothing touched holds nothing"
    );
}

#[test]
fn sim_007_the_answer_key_refuses_a_movement_that_does_not_balance() {
    let mut key = tiny_shop();
    let before = key.digest();
    // two leave the shelf, one arrives with the customer
    let error = key
        .apply(&Movement::new(vec![
            qty("LOC-BUGIS", "SHOE-38-BLK", -2),
            qty("BND-CUSTOMERS", "SHOE-38-BLK", 1),
        ]))
        .unwrap_err();
    assert!(error.contains("SHOE-38-BLK"), "{error}");
    // balanced in total, but across two different items
    assert!(
        key.apply(&Movement::new(vec![
            qty("LOC-BUGIS", "SHOE-38-BLK", -2),
            qty("BND-CUSTOMERS", "SHOE-39-BLK", 2)
        ]))
        .is_err()
    );
    // balanced in one currency and not in the other
    let mixed = Movement::new(vec![
        sgd("CASH", 100),
        sgd("SALES", -100),
        Line::money("CASH", "USD", 50),
    ]);
    assert!(key.apply(&mixed).unwrap_err().contains("USD"));
    // an empty movement is not a movement
    assert!(key.apply(&Movement::new(vec![])).is_err());
    assert_eq!(key.digest(), before, "a refused movement changes nothing");
}

#[test]
fn the_answer_key_refuses_to_take_more_than_there_is() {
    let mut key = tiny_shop();
    let before = key.digest();
    let error = key
        .apply(&Movement::new(vec![
            qty("LOC-BUGIS", "SHOE-38-BLK", -6),
            qty("BND-CUSTOMERS", "SHOE-38-BLK", 6),
        ]))
        .unwrap_err();
    assert!(
        error.contains("LOC-BUGIS") && error.contains("SHOE-38-BLK"),
        "{error}"
    );
    assert_eq!(key.digest(), before);
    // exactly what is there may leave
    key.apply(&Movement::new(vec![
        qty("LOC-BUGIS", "SHOE-38-BLK", -5),
        qty("BND-CUSTOMERS", "SHOE-38-BLK", 5),
    ]))
    .unwrap();
    assert_eq!(key.quantity("LOC-BUGIS", "SHOE-38-BLK"), 0);
    // a boundary may go below zero
    key.apply(&Movement::new(vec![
        qty("BND-SUPPLIERS", "SHOE-38-BLK", -10),
        qty("LOC-BUGIS", "SHOE-38-BLK", 10),
    ]))
    .unwrap();
    assert_eq!(key.quantity("BND-SUPPLIERS", "SHOE-38-BLK"), -10 * ONE);
}

#[test]
fn a_movement_is_all_or_nothing() {
    let mut key = tiny_shop();
    let before = key.digest();
    // the first pair of lines is fine; the second would take more 39s than there are
    let movement = Movement::new(vec![
        qty("LOC-BUGIS", "SHOE-38-BLK", -1),
        qty("BND-CUSTOMERS", "SHOE-38-BLK", 1),
        qty("LOC-BUGIS", "SHOE-39-BLK", -9),
        qty("BND-CUSTOMERS", "SHOE-39-BLK", 9),
    ]);
    assert!(key.apply(&movement).is_err());
    assert_eq!(key.digest(), before, "nothing of the first pair was kept");
}

#[test]
fn who_owes_is_kept_by_party() {
    let mut key = tiny_shop();
    key.apply(&Movement::new(vec![
        sgd("RECEIVABLE", 12_000).for_party("P-ALICE"),
        sgd("SALES", -12_000),
    ]))
    .unwrap();
    assert_eq!(key.money_of("RECEIVABLE", "SGD", "P-ALICE"), 12_000);
    assert_eq!(key.money_of("RECEIVABLE", "SGD", "P-BOB"), 0);
    assert_eq!(
        key.money("RECEIVABLE", "SGD"),
        12_000,
        "the account's total is the sum over parties"
    );
}

#[test]
fn days_and_hours_are_counted_like_goods() {
    // the goods-free world: 14 days of leave credited to an employee, 3 taken
    let mut key = AnswerKey::new();
    key.forbid_negative("LEAVE-ANNUAL");
    key.apply(&Movement::new(vec![
        qty("BND-ENTITLEMENT", "LEAVE-DAY", -14),
        qty("LEAVE-ANNUAL", "LEAVE-DAY", 14).for_party("P-MEI"),
    ]))
    .unwrap();
    key.apply(&Movement::new(vec![
        qty("LEAVE-ANNUAL", "LEAVE-DAY", -3).for_party("P-MEI"),
        qty("BND-ENTITLEMENT", "LEAVE-DAY", 3),
    ]))
    .unwrap();
    assert_eq!(
        key.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        11 * ONE
    );
    // another employee has none, and cannot take any
    let error = key
        .apply(&Movement::new(vec![
            qty("LEAVE-ANNUAL", "LEAVE-DAY", -1).for_party("P-RAJ"),
            qty("BND-ENTITLEMENT", "LEAVE-DAY", 1),
        ]))
        .unwrap_err();
    assert!(error.contains("P-RAJ"), "{error}");
}

#[test]
fn the_digest_is_the_same_for_the_same_state_whatever_the_order() {
    let mut a = AnswerKey::new();
    let mut b = AnswerKey::new();
    let first = Movement::new(vec![sgd("CASH", 100), sgd("SALES", -100)]);
    let second = Movement::new(vec![
        qty("BND-ADJUST", "SHOE-38-BLK", -1),
        qty("LOC-BUGIS", "SHOE-38-BLK", 1),
    ]);
    a.apply(&first).unwrap();
    a.apply(&second).unwrap();
    b.apply(&second).unwrap();
    b.apply(&first).unwrap();
    assert_eq!(a.digest(), b.digest());
    // a balance that returns to zero leaves no trace in the digest
    let back = Movement::new(vec![sgd("CASH", -100), sgd("SALES", 100)]);
    a.apply(&back).unwrap();
    let mut c = AnswerKey::new();
    c.apply(&second).unwrap();
    assert_eq!(a.digest(), c.digest());
}

/// The answer key keeps what came in and what went out of each balance, beside what it holds (milestone M7, task 5c:
/// the reports' "credited" and "taken" are checked against it). A line above zero came in; a line below went out.
#[test]
fn the_answer_key_keeps_what_came_in_and_what_went_out() {
    let mut key = AnswerKey::new();
    let credit = |days: i64, who: &str| {
        Movement::new(vec![
            qty("BND-ENTITLEMENT", "LEAVE-DAY", -days),
            qty("LEAVE-ANNUAL", "LEAVE-DAY", days).for_party(who),
        ])
    };
    let taken = |days: i64, who: &str| {
        Movement::new(vec![
            qty("LEAVE-ANNUAL", "LEAVE-DAY", -days).for_party(who),
            qty("BND-ENTITLEMENT", "LEAVE-DAY", days),
        ])
    };
    key.apply(&credit(14, "P-MEI")).unwrap();
    key.apply(&credit(18, "P-RAJ")).unwrap();
    key.apply(&taken(2, "P-MEI")).unwrap();
    key.apply(&taken(3, "P-MEI")).unwrap();
    assert_eq!(
        key.moved_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-MEI")),
        (14 * ONE, 5 * ONE)
    );
    assert_eq!(
        key.moved_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-RAJ")),
        (18 * ONE, 0)
    );
    assert_eq!(
        key.moved_of("BND-ENTITLEMENT", "LEAVE-DAY", None),
        (5 * ONE, 32 * ONE)
    );
    // what it holds is what came in less what went out
    assert_eq!(
        key.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
        9 * ONE
    );
    // a movement that is refused moves nothing
    key.forbid_negative("LEAVE-ANNUAL");
    assert!(key.apply(&taken(10, "P-MEI")).is_err());
    assert_eq!(
        key.moved_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-MEI")),
        (14 * ONE, 5 * ONE)
    );
    // a hold moves nothing until it is posted; a reversal is lines of its own: what came in goes out again
    key.place_hold("h1", &taken(1, "P-MEI")).unwrap();
    assert_eq!(
        key.moved_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-MEI")),
        (14 * ONE, 5 * ONE)
    );
    key.post_hold("h1", None).unwrap();
    assert_eq!(
        key.moved_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-MEI")),
        (14 * ONE, 6 * ONE)
    );
    key.apply_named("c2", &credit(1, "P-RAJ")).unwrap();
    key.reverse("c2", "r2").unwrap();
    assert_eq!(
        key.moved_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-RAJ")),
        (19 * ONE, ONE)
    );
    assert_eq!(
        key.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-RAJ"),
        18 * ONE
    );
    // as text, one line for each balance that ever moved: account, kind, what, party, in, out
    let moved = key.moved();
    assert!(
        moved.contains("LEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-MEI\t140000\t60000\n"),
        "{moved}"
    );
    assert!(
        moved.contains("LEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-RAJ\t190000\t10000\n"),
        "{moved}"
    );
    assert_eq!(moved.lines().count(), 3, "{moved}");
}

/// A movement is kept under the day it takes effect (milestone M7, task 5d): a report by period is checked against
/// what had come in and gone out by a day, and a correction made later of an earlier day's value counts by that day.
#[test]
fn the_answer_key_keeps_a_movement_under_the_day_it_takes_effect() {
    let mut key = AnswerKey::new();
    let credit = |days: i64| {
        Movement::new(vec![
            qty("BND-ENTITLEMENT", "LEAVE-DAY", -days),
            qty("LEAVE-ANNUAL", "LEAVE-DAY", days).for_party("P-MEI"),
        ])
    };
    let taken = |days: i64| {
        Movement::new(vec![
            qty("LEAVE-ANNUAL", "LEAVE-DAY", -days).for_party("P-MEI"),
            qty("BND-ENTITLEMENT", "LEAVE-DAY", days),
        ])
    };
    key.on_day("2027-01-04");
    key.apply(&credit(15)).unwrap();
    key.on_day("2027-02-10");
    key.apply(&taken(2)).unwrap();
    // in September a value of 4 January is corrected: the correction takes effect on 4 January
    key.on_day("2027-01-04");
    key.apply(&credit(1)).unwrap();
    key.on_day("2027-09-20");
    key.apply(&taken(3)).unwrap();
    let leave = |day: &str| key.moved_as_of_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-MEI"), day);
    assert_eq!(leave("2027-01-03"), (0, 0));
    assert_eq!(leave("2027-01-04"), (16 * ONE, 0));
    assert_eq!(leave("2027-01-31"), (16 * ONE, 0));
    assert_eq!(leave("2027-02-10"), (16 * ONE, 2 * ONE));
    assert_eq!(leave("2027-12-31"), (16 * ONE, 5 * ONE));
    // since the beginning, whatever the days: the same as the last day's
    assert_eq!(
        key.moved_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-MEI")),
        (16 * ONE, 5 * ONE)
    );
    // as text, in the form of `moved`
    assert_eq!(
        key.moved_as_of("2027-01-31"),
        "BND-ENTITLEMENT\tquantity\tLEAVE-DAY\t-\t0\t160000\nLEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-MEI\t160000\t0\n"
    );
    // a refused movement is kept under no day
    key.forbid_negative("LEAVE-ANNUAL");
    key.on_day("2027-10-01");
    assert!(key.apply(&taken(100)).is_err());
    assert_eq!(
        key.moved_as_of_of("LEAVE-ANNUAL", "LEAVE-DAY", Some("P-MEI"), "2027-12-31"),
        (16 * ONE, 5 * ONE)
    );
}
