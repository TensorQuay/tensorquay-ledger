//! Tests of the simulator's worlds (work package P0-03, second task): cases SIM-001 and SIM-002 for a whole
//! world, SIM-004, SIM-007 for a whole world, SIM-008 and SIM-009. Written before the code they test.
//!
//! A world is a small business: its set-up, a list of commands in time order, the outcome each command must
//! have, and the answer key at the end of every day. Two worlds exist: a tiny shop and a tiny office with no
//! goods at all.

use ledger_sim::answer::{AnswerKey, Line, Movement, ONE, Reason};
use ledger_sim::calendar::{Date, Instant};
use ledger_sim::world::{AccountKind, Command, Outcome, Setup, World, setup_of};
use std::collections::BTreeSet;
use std::process::Command as Program;

fn date(year: i32, month: u32, day: u32) -> Date {
    Date::new(year, month, day).unwrap()
}

fn shop(seed: u64, days: u32) -> World {
    World::generate("shop-tiny", seed, days).unwrap()
}

fn office(seed: u64, days: u32) -> World {
    World::generate("office-tiny", seed, days).unwrap()
}

fn pairs(account: &str, variant: &str, count: i64) -> Line {
    Line::quantity(account, variant, count * ONE)
}

/// A sale of some pairs of size 38 from the Bugis shop, at a moment of 1 December 2026.
fn sale_at(setup: &Setup, hour: u32, minute: u32, count: i64) -> Command {
    let at = setup.zone.at(date(2026, 12, 1), hour, minute, 0).unwrap();
    Command::journal(
        at,
        "staff",
        Movement::new(vec![
            pairs("LOC-BUGIS", "SHOE-38-BLK", -count),
            pairs("BND-CUSTOMERS", "SHOE-38-BLK", count),
        ]),
    )
}

/// What moves in a world, without the keys, which carry the seed.
fn movements(world: &World) -> Vec<(Instant, String)> {
    world
        .commands()
        .iter()
        .map(|c| (c.at, c.movement.to_string()))
        .collect()
}

// ---------------------------------------------------------------- the set-up is the fixture

#[test]
fn the_set_up_of_the_tiny_shop_is_the_fixture() {
    let setup = setup_of("shop-tiny").unwrap();
    assert_eq!(setup.profile, "shop-tiny");
    assert_eq!(setup.first_day, date(2026, 12, 1));
    assert_eq!(
        setup.zone.text(Instant(0)),
        "1970-01-01T08:00:00+08:00",
        "Singapore time"
    );
    let units: Vec<(&str, Option<&str>)> = setup
        .units
        .iter()
        .map(|u| (u.code.as_str(), u.parent.as_deref()))
        .collect();
    assert_eq!(
        units,
        vec![
            ("ROOT", None),
            ("RETAIL", Some("ROOT")),
            ("SHOP-BUGIS", Some("RETAIL")),
            ("WHOLESALE", Some("ROOT")),
        ]
    );
    let account = |code: &str| {
        setup
            .accounts
            .iter()
            .find(|a| a.code == code)
            .unwrap_or_else(|| panic!("no account {code}"))
    };
    for (code, unit) in [("LOC-BUGIS", "SHOP-BUGIS"), ("LOC-WH", "WHOLESALE")] {
        let a = account(code);
        assert_eq!(a.kind, AccountKind::Quantity);
        assert_eq!(a.unit.as_deref(), Some(unit));
        assert!(a.is_location());
        assert!(!a.allow_negative, "{code} may not go below zero");
    }
    for code in ["BND-SUPPLIERS", "BND-CUSTOMERS", "BND-ADJUST"] {
        let a = account(code);
        assert_eq!(a.kind, AccountKind::Boundary);
        assert!(a.allow_negative, "{code} may go below zero");
        assert!(!a.is_location());
    }
    for code in ["CASH", "SALES", "INVENTORY", "COGS", "RECEIVABLE"] {
        let a = account(code);
        assert_eq!(a.kind, AccountKind::Money);
        assert_eq!(a.currency.as_deref(), Some("SGD"));
    }
    assert_eq!(setup.accounts.len(), 10);
    assert_eq!(setup.items.len(), 1);
    assert_eq!(setup.items[0].code, "SHOE");
    assert_eq!(setup.items[0].kind, "good");
    assert_eq!(setup.items[0].variants, ["SHOE-38-BLK", "SHOE-39-BLK"]);
    let parties: Vec<(&str, &str)> = setup
        .parties
        .iter()
        .map(|p| (p.code.as_str(), p.role.as_str()))
        .collect();
    assert_eq!(
        parties,
        vec![
            ("P-ALICE", "customer"),
            ("P-SUPPLY", "supplier"),
            ("P-MEI", "employee"),
        ]
    );
}

#[test]
fn the_set_up_of_the_tiny_office_is_the_fixture() {
    let setup = setup_of("office-tiny").unwrap();
    assert_eq!(setup.first_day, date(2027, 1, 4));
    assert_eq!(setup.first_day.weekday(), 1, "the office opens on a Monday");
    let units: Vec<(&str, Option<&str>)> = setup
        .units
        .iter()
        .map(|u| (u.code.as_str(), u.parent.as_deref()))
        .collect();
    assert_eq!(units, vec![("ROOT", None), ("OFFICE", Some("ROOT"))]);
    let items: Vec<(&str, &str)> = setup
        .items
        .iter()
        .map(|i| (i.code.as_str(), i.kind.as_str()))
        .collect();
    assert_eq!(items, vec![("LEAVE-DAY", "day"), ("HOUR", "hour")]);
    let accounts: Vec<(&str, AccountKind, bool)> = setup
        .accounts
        .iter()
        .map(|a| (a.code.as_str(), a.kind, a.allow_negative))
        .collect();
    assert_eq!(
        accounts,
        vec![
            ("LEAVE-ANNUAL", AccountKind::Quantity, false),
            ("HOURS", AccountKind::Quantity, true),
            ("BND-ENTITLEMENT", AccountKind::Boundary, true),
            ("BND-WORK", AccountKind::Boundary, true),
        ]
    );
    let people: Vec<(&str, &str, Option<&str>, Option<&str>)> = setup
        .parties
        .iter()
        .map(|p| {
            (
                p.code.as_str(),
                p.role.as_str(),
                p.fact("grade"),
                p.fact("joined"),
            )
        })
        .collect();
    assert_eq!(
        people,
        vec![
            ("P-MEI", "employee", Some("G2"), Some("2025-03-15")),
            ("P-RAJ", "employee", Some("G3"), Some("2020-06-01")),
        ]
    );
    assert!(setup.opening.is_empty(), "an office opens with nothing");
}

#[test]
fn an_unknown_world_or_a_world_of_no_days_is_refused() {
    let error = World::generate("bakery", 7, 28).unwrap_err();
    assert!(
        error.contains("shop-tiny") && error.contains("office-tiny"),
        "{error}"
    );
    assert!(setup_of("bakery").is_err());
    assert!(World::generate("shop-tiny", 7, 0).is_err());
}

// ---------------------------------------------------------------- the first day is worked by hand

#[test]
fn the_first_day_of_the_tiny_shop_is_the_day_worked_by_hand() {
    // Whatever the seed. By hand: the shop opens with 5 pairs of 38 and 3 pairs of 39. Two pairs of 38 leave
    // for SGD 120.00 in cash; four pairs of 39 arrive. So 3 and 7 on the shelf, 120.00 in cash, 2 pairs with
    // customers, and the supplier boundary at minus 4.
    for seed in [7, 8, 12_345] {
        let world = shop(seed, 1);
        assert_eq!(world.commands().len(), 3);
        assert!(world.planted().is_empty());
        let key = world.key_at_end_of(date(2026, 12, 1)).unwrap();
        assert_eq!(key.quantity("LOC-BUGIS", "SHOE-38-BLK"), 3 * ONE);
        assert_eq!(key.quantity("LOC-BUGIS", "SHOE-39-BLK"), 7 * ONE);
        assert_eq!(key.money("CASH", "SGD"), 12_000);
        assert_eq!(key.money("SALES", "SGD"), -12_000);
        assert_eq!(key.quantity("BND-CUSTOMERS", "SHOE-38-BLK"), 2 * ONE);
        assert_eq!(key.quantity("BND-SUPPLIERS", "SHOE-39-BLK"), -4 * ONE);
        assert_eq!(key.quantity("BND-ADJUST", "SHOE-38-BLK"), -5 * ONE);
        assert_eq!(key.quantity("BND-ADJUST", "SHOE-39-BLK"), -3 * ONE);
        assert_eq!(key.quantity("LOC-WH", "SHOE-38-BLK"), 0);
        assert_eq!(key.quantity("LOC-WH", "SHOE-39-BLK"), 0);
    }
}

#[test]
fn the_first_day_of_the_tiny_office_credits_the_leave_worked_by_hand() {
    // By hand, from the fixture's table (G2 14 days, G3 16; one more for each full year of service; at most 18),
    // counted on 1 January 2027:
    //   P-MEI, G2, joined 15 March 2025: one full year, so 14 + 1 = 15.
    //   P-RAJ, G3, joined 1 June 2020: six full years, 16 + 6 = 22, but at most 18.
    for seed in [7, 8] {
        let world = office(seed, 1);
        assert_eq!(world.commands().len(), 2);
        let key = world.key_at_end_of(date(2027, 1, 4)).unwrap();
        assert_eq!(
            key.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-MEI"),
            15 * ONE
        );
        assert_eq!(
            key.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", "P-RAJ"),
            18 * ONE
        );
        assert_eq!(key.quantity("BND-ENTITLEMENT", "LEAVE-DAY"), -33 * ONE);
        assert_eq!(key.quantity("HOURS", "HOUR"), 0);
    }
}

#[test]
fn the_script_reads_one_command_a_line() {
    let world = shop(7, 1);
    let script = world.script();
    let lines: Vec<&str> = script.lines().collect();
    assert_eq!(
        lines,
        vec![
            "00001 2026-12-01T10:15:00+08:00 staff journal.post shop-tiny-7-00001 [LOC-BUGIS quantity SHOE-38-BLK -20000; BND-CUSTOMERS quantity SHOE-38-BLK +20000] => recorded",
            "00002 2026-12-01T10:15:01+08:00 staff journal.post shop-tiny-7-00002 [CASH money SGD +12000; SALES money SGD -12000] => recorded",
            "00003 2026-12-01T15:30:00+08:00 staff journal.post shop-tiny-7-00003 [BND-SUPPLIERS quantity SHOE-39-BLK -40000; LOC-BUGIS quantity SHOE-39-BLK +40000] => recorded",
        ]
    );
}

// ---------------------------------------------------------------- SIM-001, SIM-002: the seed

#[test]
fn sim_001_the_same_seed_gives_the_same_world() {
    for profile in ["shop-tiny", "office-tiny"] {
        let a = World::generate(profile, 7, 28).unwrap();
        let b = World::generate(profile, 7, 28).unwrap();
        assert!(a.commands().len() > 28, "{profile}: a world does things");
        assert_eq!(a.script(), b.script(), "{profile}");
        assert_eq!(a.manifest(), b.manifest(), "{profile}");
        assert_eq!(a.day_ends().len(), 28);
        for (x, y) in a.day_ends().iter().zip(b.day_ends()) {
            assert_eq!(x.date, y.date);
            assert_eq!(x.key.digest(), y.key.digest(), "{profile}, {}", x.date);
        }
    }
}

#[test]
fn sim_002_another_seed_gives_other_commands() {
    for profile in ["shop-tiny", "office-tiny"] {
        let a = World::generate(profile, 7, 28).unwrap();
        let b = World::generate(profile, 8, 28).unwrap();
        assert_ne!(movements(&a), movements(&b), "{profile}");
        assert_ne!(
            a.day_ends().last().unwrap().key.digest(),
            b.day_ends().last().unwrap().key.digest(),
            "{profile}"
        );
        // but the first day, which is worked by hand, is the same for every seed
        let first = a.setup().first_day;
        let of_first_day = |w: &World| -> Vec<(Instant, String)> {
            movements(w)
                .into_iter()
                .filter(|(at, _)| w.setup().zone.date_of(*at) == first)
                .collect()
        };
        assert_eq!(of_first_day(&a), of_first_day(&b), "{profile}");
        assert!(!of_first_day(&a).is_empty());
    }
}

// ---------------------------------------------------------------- SIM-004: a world with no goods

#[test]
fn sim_004_a_world_with_no_goods() {
    let world = office(7, 28);
    let setup = world.setup();
    let kinds: BTreeSet<&str> = setup.items.iter().map(|i| i.kind.as_str()).collect();
    assert_eq!(kinds, BTreeSet::from(["day", "hour"]));
    assert!(
        setup.accounts.iter().all(|a| !a.is_location()),
        "no location"
    );
    assert!(
        setup.accounts.iter().all(|a| a.kind != AccountKind::Money),
        "no money"
    );
    assert!(setup.parties.iter().all(|p| p.role == "employee"));
    assert!(world.commands().len() > 28);
    for command in world.commands() {
        for line in command.movement.lines() {
            assert!(
                matches!(line.item(), Some("LEAVE-DAY") | Some("HOUR")),
                "command {} moves {line}",
                command.seq
            );
            assert_eq!(line.currency(), None);
        }
    }
    // the shop, for contrast, has goods, locations and money
    let shop = setup_of("shop-tiny").unwrap();
    assert!(shop.items.iter().any(|i| i.kind == "good"));
    assert!(shop.accounts.iter().any(|a| a.is_location()));
    assert!(shop.accounts.iter().any(|a| a.kind == AccountKind::Money));
}

// ---------------------------------------------------------------- SIM-007: the world checks itself

#[test]
fn sim_007_a_world_whose_script_does_not_balance_is_refused() {
    let setup = setup_of("shop-tiny").unwrap();
    let good = sale_at(&setup, 11, 0, 1);
    let at = setup.zone.at(date(2026, 12, 1), 12, 0, 0).unwrap();
    let unbalanced = Command::journal(
        at,
        "staff",
        Movement::new(vec![
            pairs("LOC-BUGIS", "SHOE-38-BLK", -2),
            pairs("BND-CUSTOMERS", "SHOE-38-BLK", 1),
        ]),
    );
    let error =
        World::from_script(setup.clone(), 7, 1, vec![good.clone(), unbalanced]).unwrap_err();
    assert!(error.contains("command 2"), "{error}");
    assert!(error.contains("does not balance"), "{error}");
    // without the bad command the same script is a world
    let world = World::from_script(setup, 7, 1, vec![good]).unwrap();
    assert_eq!(world.commands().len(), 1);
}

#[test]
fn a_command_that_takes_more_than_there_is_must_not_pass_as_recorded() {
    let setup = setup_of("shop-tiny").unwrap();
    // 5 pairs of 38 on the shelf: 6 cannot leave
    let six = sale_at(&setup, 11, 0, 6);
    let error = World::from_script(setup, 7, 1, vec![six]).unwrap_err();
    assert!(error.contains("command 1"), "{error}");
    assert!(error.contains("below zero"), "{error}");
}

#[test]
fn a_planted_refusal_the_answer_key_would_accept_is_a_fault_of_the_world() {
    let setup = setup_of("shop-tiny").unwrap();
    // 5 pairs on the shelf: selling 5 is no oversell, whatever the plant says
    let wrong =
        sale_at(&setup, 11, 0, 5).planted("oversell", Outcome::refused("account.no-negative"));
    let error = World::from_script(setup, 7, 1, vec![wrong]).unwrap_err();
    assert!(error.contains("command 1"), "{error}");
    assert!(error.contains("would be recorded"), "{error}");
}

#[test]
fn a_refusal_for_another_reason_than_the_one_named_is_a_fault_of_the_world() {
    let setup = setup_of("shop-tiny").unwrap();
    let at = setup.zone.at(date(2026, 12, 1), 11, 0, 0).unwrap();
    // it does not balance, but it is planted as "below zero"
    let wrong = Command::journal(
        at,
        "staff",
        Movement::new(vec![
            pairs("LOC-BUGIS", "SHOE-38-BLK", -2),
            pairs("BND-CUSTOMERS", "SHOE-38-BLK", 1),
        ]),
    )
    .planted("oversell", Outcome::refused("account.no-negative"));
    let error = World::from_script(setup, 7, 1, vec![wrong]).unwrap_err();
    assert!(error.contains("entry.balances"), "{error}");
    assert!(error.contains("account.no-negative"), "{error}");
}

#[test]
fn a_refusal_that_is_not_a_planted_case_is_a_fault_of_the_world() {
    let setup = setup_of("shop-tiny").unwrap();
    let silent = sale_at(&setup, 11, 0, 6).expecting(Outcome::refused("account.no-negative"));
    let error = World::from_script(setup, 7, 1, vec![silent]).unwrap_err();
    assert!(error.contains("not a planted case"), "{error}");
}

#[test]
fn commands_out_of_time_order_or_outside_the_days_are_refused() {
    let setup = setup_of("shop-tiny").unwrap();
    let error = World::from_script(
        setup.clone(),
        7,
        1,
        vec![sale_at(&setup, 12, 0, 1), sale_at(&setup, 11, 0, 1)],
    )
    .unwrap_err();
    assert!(error.contains("command 2"), "{error}");
    assert!(error.contains("time order"), "{error}");

    // a command on 2 December in a world of one day
    let next_day = setup.zone.at(date(2026, 12, 2), 9, 0, 0).unwrap();
    let late = Command::journal(
        next_day,
        "staff",
        Movement::new(vec![
            pairs("LOC-BUGIS", "SHOE-38-BLK", -1),
            pairs("BND-CUSTOMERS", "SHOE-38-BLK", 1),
        ]),
    );
    let error = World::from_script(setup.clone(), 7, 1, vec![late.clone()]).unwrap_err();
    assert!(error.contains("2026-12-02"), "{error}");
    assert!(error.contains("outside"), "{error}");
    // the same command in a world of two days is fine
    assert!(World::from_script(setup.clone(), 7, 2, vec![late]).is_ok());

    // and one before the first day
    let early = Command::journal(
        setup.zone.at(date(2026, 11, 30), 23, 59, 59).unwrap(),
        "staff",
        Movement::new(vec![
            pairs("LOC-BUGIS", "SHOE-38-BLK", -1),
            pairs("BND-CUSTOMERS", "SHOE-38-BLK", 1),
        ]),
    );
    assert!(World::from_script(setup, 7, 2, vec![early]).is_err());
}

// ---------------------------------------------------------------- SIM-008: the day ends

#[test]
fn sim_008_a_sale_at_the_last_second_and_one_at_midnight_fall_on_different_days() {
    let setup = setup_of("shop-tiny").unwrap();
    let (first, second) = (date(2026, 12, 1), date(2026, 12, 2));
    let sale = |at: Instant| {
        Command::journal(
            at,
            "staff",
            Movement::new(vec![
                pairs("LOC-BUGIS", "SHOE-38-BLK", -1),
                pairs("BND-CUSTOMERS", "SHOE-38-BLK", 1),
            ]),
        )
    };
    let last_second = setup.zone.at(first, 23, 59, 59).unwrap();
    let midnight = setup.zone.at(second, 0, 0, 0).unwrap();
    assert_eq!(midnight.0 - last_second.0, 1, "one second apart");
    let world = World::from_script(setup, 7, 2, vec![sale(last_second), sale(midnight)]).unwrap();
    // 5 pairs at the start: 4 at the end of the first day, 3 at the end of the second
    let on_shelf = |day: Date| {
        world
            .key_at_end_of(day)
            .map(|k| k.quantity("LOC-BUGIS", "SHOE-38-BLK"))
    };
    assert_eq!(on_shelf(first), Some(4 * ONE));
    assert_eq!(on_shelf(second), Some(3 * ONE));
    assert_eq!(on_shelf(date(2026, 12, 3)), None, "the world has two days");
    assert_eq!(on_shelf(date(2026, 11, 30)), None);
    assert_eq!(world.day_ends().len(), 2);
}

#[test]
fn a_day_on_which_nothing_happens_still_ends() {
    let setup = setup_of("shop-tiny").unwrap();
    let world = World::from_script(setup, 7, 3, vec![]).unwrap();
    assert_eq!(world.day_ends().len(), 3);
    let digests: BTreeSet<String> = world.day_ends().iter().map(|d| d.key.digest()).collect();
    assert_eq!(digests.len(), 1, "three day ends, all the opening state");
    assert_eq!(
        world
            .key_at_end_of(date(2026, 12, 3))
            .unwrap()
            .quantity("LOC-BUGIS", "SHOE-38-BLK"),
        5 * ONE
    );
}

// ---------------------------------------------------------------- SIM-009: planted cases are known

#[test]
fn sim_009_planted_cases_are_listed_with_position_and_right_outcome() {
    for (world, kinds) in [
        (
            shop(7, 28),
            vec![
                ("oversell", Outcome::refused("account.no-negative")),
                ("unbalanced", Outcome::refused("entry.balances")),
                ("last-unit", Outcome::Recorded),
            ],
        ),
        (
            office(7, 28),
            vec![
                ("overdraw", Outcome::refused("account.no-negative")),
                ("unbalanced", Outcome::refused("entry.balances")),
            ],
        ),
    ] {
        let profile = world.setup().profile.clone();
        let planted = world.planted();
        assert!(planted.len() >= kinds.len(), "{profile}");
        let mut ids = BTreeSet::new();
        for p in planted {
            assert!(
                ids.insert(p.id.clone()),
                "{profile}: {} appears twice",
                p.id
            );
            let command = &world.commands()[p.seq - 1];
            assert_eq!(
                command.seq, p.seq,
                "{profile}: the position is the command's"
            );
            assert_eq!(command.planted.as_deref(), Some(p.kind.as_str()));
            assert_eq!(command.expect, p.outcome);
            assert_eq!(world.setup().zone.date_of(command.at), p.date);
        }
        // no command is planted without being listed, and nothing is refused without being planted
        let marked = world
            .commands()
            .iter()
            .filter(|c| c.planted.is_some())
            .count();
        assert_eq!(marked, planted.len(), "{profile}");
        assert!(
            world
                .commands()
                .iter()
                // M5: a journal over the limit is held, not refused, and is not planted
                .all(
                    |c| matches!(c.expect, Outcome::Recorded | Outcome::Held { .. })
                        || c.planted.is_some()
                ),
            "{profile}"
        );
        // every kind of the world is there, each with its right outcome
        for (kind, outcome) in &kinds {
            let of_kind: Vec<_> = planted.iter().filter(|p| p.kind == *kind).collect();
            assert!(
                !of_kind.is_empty(),
                "{profile}: no planted case of kind {kind}"
            );
            assert!(
                of_kind.iter().all(|p| p.outcome == *outcome),
                "{profile}: {kind} must be {outcome}"
            );
        }
        let known: BTreeSet<&str> = kinds.iter().map(|(k, _)| *k).collect();
        assert!(planted.iter().all(|p| known.contains(p.kind.as_str())));
        // and the manifest says it in words, one line a case
        let manifest = world.manifest();
        for p in planted {
            let line = manifest
                .lines()
                .find(|l| l.starts_with(&p.id))
                .unwrap_or_else(|| panic!("{profile}: {} is not in the manifest", p.id));
            assert!(line.contains(&format!("command {:05}", p.seq)), "{line}");
            assert!(line.contains(&p.date.to_string()), "{line}");
            assert!(line.contains(&p.kind), "{line}");
            assert!(line.contains(&p.outcome.to_string()), "{line}");
        }
        assert!(manifest.contains("refused: account.no-negative"));
        assert!(manifest.contains("refused: entry.balances"));
        // the script marks the same commands
        let script = world.script();
        for p in planted {
            let line = script.lines().nth(p.seq - 1).unwrap();
            assert!(line.contains(&p.id) && line.contains(&p.kind), "{line}");
        }
    }
}

#[test]
fn a_refused_command_changes_nothing() {
    for world in [shop(7, 28), office(7, 28)] {
        let recorded: Vec<Command> = world
            .commands()
            .iter()
            .filter(|c| c.expect == Outcome::Recorded)
            .cloned()
            .collect();
        assert!(recorded.len() < world.commands().len(), "some are refused");
        let plain = World::from_script(world.setup().clone(), 7, 28, recorded).unwrap();
        for (a, b) in world.day_ends().iter().zip(plain.day_ends()) {
            assert_eq!(a.key.digest(), b.key.digest(), "{}", a.date);
        }
    }
}

#[test]
fn the_last_unit_case_leaves_exactly_nothing_on_the_shelf() {
    let world = shop(7, 28);
    let cases: Vec<_> = world
        .planted()
        .iter()
        .filter(|p| p.kind == "last-unit")
        .collect();
    assert!(!cases.is_empty());
    for p in cases {
        // the world up to and with that command
        let upto = world.commands()[..p.seq].to_vec();
        let partial = World::from_script(world.setup().clone(), 7, 28, upto).unwrap();
        let line = &world.commands()[p.seq - 1].movement.lines()[0];
        assert_eq!(line.account(), "LOC-BUGIS");
        assert!(line.amount() < 0);
        let key = &partial.day_ends().last().unwrap().key;
        assert_eq!(
            key.quantity("LOC-BUGIS", line.item().unwrap()),
            0,
            "{}",
            p.id
        );
    }
}

// ---------------------------------------------------------------- what four weeks hold

#[test]
fn four_weeks_of_the_shop_hold_sales_deliveries_and_money_that_add_up() {
    let world = shop(7, 28);
    let end = &world.day_ends().last().unwrap().key;
    assert!(
        end.money("SALES", "SGD") < -12_000,
        "sales after the first day"
    );
    // in this subset money moves only by sales and by a customer paying: cash and what is owed equal the sales
    assert_eq!(
        end.money("CASH", "SGD") + end.money("RECEIVABLE", "SGD") + end.money("SALES", "SGD"),
        0
    );
    // what is owed is kept under the customer's name, and is never negative
    assert_eq!(
        end.money("RECEIVABLE", "SGD"),
        end.money_of("RECEIVABLE", "SGD", "P-ALICE")
    );
    for day in world.day_ends() {
        assert!(
            day.key.money_of("RECEIVABLE", "SGD", "P-ALICE") >= 0,
            "{}",
            day.date
        );
    }
    // goods are neither made nor lost: for each size, all accounts together hold nothing
    for variant in ["SHOE-38-BLK", "SHOE-39-BLK"] {
        let total: i64 = [
            "LOC-BUGIS",
            "LOC-WH",
            "BND-SUPPLIERS",
            "BND-CUSTOMERS",
            "BND-ADJUST",
        ]
        .iter()
        .map(|account| end.quantity(account, variant))
        .sum();
        assert_eq!(total, 0, "{variant}");
    }
    // every price is SGD 60.00 a pair: what customers hold, times the price, is the sales
    let with_customers =
        end.quantity("BND-CUSTOMERS", "SHOE-38-BLK") + end.quantity("BND-CUSTOMERS", "SHOE-39-BLK");
    // M5, task 10: a payment over the limit is held for a person's approval, so its sale is not in the record yet
    let held_sales: i64 = world
        .commands()
        .iter()
        .filter(|c| matches!(c.expect, Outcome::Held { .. }))
        .flat_map(|c| c.movement.lines())
        .filter(|l| l.account() == "SALES")
        .map(|l| l.amount())
        .sum();
    assert_eq!(
        with_customers / ONE * 6_000,
        -(end.money("SALES", "SGD") + held_sales)
    );
    // the warehouse was used, and stock was counted and corrected at least once
    assert!(world.script().contains("LOC-WH"));
    assert!(
        end.quantity("BND-ADJUST", "SHOE-38-BLK") + end.quantity("BND-ADJUST", "SHOE-39-BLK")
            > -8 * ONE
    );
}

#[test]
fn four_weeks_of_the_office_hold_leave_and_hours_on_working_days_only() {
    let world = office(7, 28);
    let zone = world.setup().zone;
    for command in world.commands() {
        assert!(
            zone.date_of(command.at).weekday() <= 5,
            "command {} is at a weekend",
            command.seq
        );
    }
    let end = &world.day_ends().last().unwrap().key;
    for (person, credited) in [("P-MEI", 15), ("P-RAJ", 18)] {
        assert!(
            end.quantity_of("HOURS", "HOUR", person) > 0,
            "{person} worked"
        );
        let left = end.quantity_of("LEAVE-ANNUAL", "LEAVE-DAY", person);
        assert!((0..=credited * ONE).contains(&left), "{person} has {left}");
    }
    // somebody took leave in four weeks, and a half day at least once in the script
    let left: i64 = end.quantity("LEAVE-ANNUAL", "LEAVE-DAY");
    assert!(left < 33 * ONE, "no leave was taken");
    // days and hours are neither made nor lost
    assert_eq!(
        end.quantity("LEAVE-ANNUAL", "LEAVE-DAY") + end.quantity("BND-ENTITLEMENT", "LEAVE-DAY"),
        0
    );
    assert_eq!(
        end.quantity("HOURS", "HOUR") + end.quantity("BND-WORK", "HOUR"),
        0
    );
}

#[test]
fn every_seed_gives_a_sound_world() {
    for profile in ["shop-tiny", "office-tiny"] {
        for seed in 1..=40 {
            let world = World::generate(profile, seed, 28)
                .unwrap_or_else(|e| panic!("{profile}, seed {seed}: {e}"));
            let setup = world.setup();
            // a day end for every day, in order
            assert_eq!(world.day_ends().len(), 28);
            for (i, end) in world.day_ends().iter().enumerate() {
                assert_eq!(end.date, setup.first_day.plus(i as i64));
            }
            // commands numbered from 1, in time order, with keys that never repeat
            let mut keys = BTreeSet::new();
            let mut previous: Option<Instant> = None;
            for (i, command) in world.commands().iter().enumerate() {
                assert_eq!(command.seq, i + 1);
                // M5, task 10: the office credits leave by calculation and rechecks a planted promotion
                assert!(
                    [
                        "journal.post",
                        "calculation.post",
                        "party.update",
                        "calculation.recheck",
                        "hold.post",
                        "hold.void"
                    ]
                    .contains(&command.name.as_str()),
                    "{}",
                    command.name
                );
                assert!(keys.insert(command.key.clone()), "{} repeats", command.key);
                assert!(previous.is_none_or(|p| command.at >= p), "seed {seed}");
                previous = Some(command.at);
            }
            // what may not go below zero never does, at any day end
            let guarded: BTreeSet<&str> = setup
                .accounts
                .iter()
                .filter(|a| !a.allow_negative)
                .map(|a| a.code.as_str())
                .collect();
            assert!(!guarded.is_empty());
            for end in world.day_ends() {
                for line in end.key.digest().lines() {
                    let columns: Vec<&str> = line.split('\t').collect();
                    let amount: i64 = columns[4].parse().unwrap();
                    assert!(
                        amount >= 0 || !guarded.contains(columns[0]),
                        "{profile}, seed {seed}, {}: {line}",
                        end.date
                    );
                }
            }
            // a planted case every third day makes nine in four weeks, and the kinds take turns: so the three
            // kinds of the shop come three times each, and the two of the office five times and four
            let mut by_kind: std::collections::BTreeMap<&str, usize> =
                std::collections::BTreeMap::new();
            for planted in world.planted() {
                *by_kind.entry(planted.kind.as_str()).or_default() += 1;
            }
            let mut counts: Vec<usize> = by_kind.values().copied().collect();
            counts.sort_unstable();
            let expected = if profile == "shop-tiny" {
                vec![3, 3, 3]
            } else {
                vec![4, 5]
            };
            assert_eq!(counts, expected, "{profile}, seed {seed}: {by_kind:?}");
        }
    }
}

// ---------------------------------------------------------------- the answer key says why

#[test]
fn the_answer_key_says_why_it_refuses() {
    let mut key = AnswerKey::new();
    key.forbid_negative("LOC-BUGIS");
    let empty = Movement::new(vec![]);
    let unbalanced = Movement::new(vec![
        pairs("LOC-BUGIS", "SHOE-38-BLK", 2),
        pairs("BND-ADJUST", "SHOE-38-BLK", -1),
    ]);
    let too_much = Movement::new(vec![
        pairs("LOC-BUGIS", "SHOE-38-BLK", -1),
        pairs("BND-CUSTOMERS", "SHOE-38-BLK", 1),
    ]);
    for (movement, reason) in [
        (&empty, Reason::Empty),
        (&unbalanced, Reason::Unbalanced),
        (&too_much, Reason::BelowZero),
    ] {
        let refusal = key.try_apply(movement).unwrap_err();
        assert_eq!(refusal.reason, reason);
        // the words are those the plain form gives
        assert_eq!(key.apply(movement).unwrap_err(), refusal.message);
    }
    assert_eq!(key.digest(), "", "a refusal changes nothing");
}

#[test]
fn a_line_and_a_movement_read_as_text() {
    let line = Line::quantity("LOC-BUGIS", "SHOE-38-BLK", -2 * ONE);
    assert_eq!(line.to_string(), "LOC-BUGIS quantity SHOE-38-BLK -20000");
    assert_eq!(
        (
            line.account(),
            line.item(),
            line.currency(),
            line.amount(),
            line.party()
        ),
        ("LOC-BUGIS", Some("SHOE-38-BLK"), None, -20_000, None)
    );
    let owed = Line::money("RECEIVABLE", "SGD", 12_000).for_party("P-ALICE");
    assert_eq!(owed.to_string(), "RECEIVABLE money SGD +12000 @P-ALICE");
    assert_eq!(
        (
            owed.account(),
            owed.item(),
            owed.currency(),
            owed.amount(),
            owed.party()
        ),
        ("RECEIVABLE", None, Some("SGD"), 12_000, Some("P-ALICE"))
    );
    let movement = Movement::new(vec![owed, Line::money("SALES", "SGD", -12_000)]);
    assert_eq!(
        movement.to_string(),
        "RECEIVABLE money SGD +12000 @P-ALICE; SALES money SGD -12000"
    );
    assert_eq!(movement.lines().len(), 2);
}

// ---------------------------------------------------------------- the program

fn program(arguments: &[&str]) -> (Option<i32>, String, String) {
    let output = Program::new(env!("CARGO_BIN_EXE_ledger-sim"))
        .args(arguments)
        .output()
        .expect("the simulator runs");
    (
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn the_program_prints_a_world_its_planted_cases_and_its_day_ends() {
    let world = shop(7, 28);
    let (code, out, _) = program(&[
        "world",
        "--profile",
        "shop-tiny",
        "--seed",
        "7",
        "--days",
        "28",
    ]);
    assert_eq!(code, Some(0));
    assert_eq!(out, world.script());
    // the seed and the days have defaults: 7 and 28
    let (_, by_default, _) = program(&["world", "--profile", "shop-tiny"]);
    assert_eq!(by_default, out);

    let (code, out, _) = program(&["world", "--profile", "shop-tiny", "--manifest"]);
    assert_eq!(code, Some(0));
    assert_eq!(out, world.manifest());

    let (code, out, _) = program(&[
        "world",
        "--profile",
        "office-tiny",
        "--days",
        "1",
        "--day-ends",
    ]);
    assert_eq!(code, Some(0));
    assert_eq!(
        out,
        "== 2027-01-04\n\
         BND-ENTITLEMENT\tquantity\tLEAVE-DAY\t-\t-330000\n\
         LEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-MEI\t150000\n\
         LEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-RAJ\t180000\n"
    );
    // what came in and went out of each balance, up to each day end (M7, task 5c)
    let (code, out, _) = program(&[
        "world",
        "--profile",
        "office-tiny",
        "--days",
        "1",
        "--moved",
    ]);
    assert_eq!(code, Some(0));
    assert_eq!(
        out,
        "== 2027-01-04\n\
         BND-ENTITLEMENT\tquantity\tLEAVE-DAY\t-\t0\t330000\n\
         LEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-MEI\t150000\t0\n\
         LEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-RAJ\t180000\t0\n"
    );
    // the same by the day each movement takes effect, as the whole world's record tells it at its end (M7, task 5d):
    // on the second day P-MEI is promoted and her leave rechecked, and the day more she gets is of the first day
    let (code, by_command, _) = program(&[
        "world",
        "--profile",
        "office-tiny",
        "--days",
        "2",
        "--moved",
    ]);
    assert_eq!(code, Some(0));
    assert!(
        by_command
            .starts_with("== 2027-01-04\nBND-ENTITLEMENT\tquantity\tLEAVE-DAY\t-\t0\t330000\n"),
        "{by_command}"
    );
    let (code, as_of, _) = program(&[
        "world",
        "--profile",
        "office-tiny",
        "--days",
        "2",
        "--moved-as-of",
    ]);
    assert_eq!(code, Some(0));
    let first_day = as_of.split("== ").nth(1).unwrap_or_default();
    assert!(first_day.starts_with("2027-01-04\n"), "{as_of}");
    assert!(
        first_day.contains("LEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-MEI\t160000\t0\n"),
        "{as_of}"
    );
    assert!(
        first_day.contains("LEAVE-ANNUAL\tquantity\tLEAVE-DAY\tP-RAJ\t180000\t0\n"),
        "{as_of}"
    );
    assert!(
        first_day.contains("BND-ENTITLEMENT\tquantity\tLEAVE-DAY\t-\t0\t340000\n"),
        "{as_of}"
    );
    assert_eq!(as_of.matches("== ").count(), 2, "{as_of}");
}

#[test]
fn the_program_refuses_what_it_does_not_know() {
    for arguments in [
        vec!["world", "--profile", "bakery"],
        vec!["world"],
        vec!["world", "--profile", "shop-tiny", "--seed", "seven"],
        vec!["world", "--profile", "shop-tiny", "--days", "0"],
        vec!["world", "--profile", "shop-tiny", "--loud"],
        vec!["worlds"],
    ] {
        let (code, out, err) = program(&arguments);
        assert_eq!(code, Some(64), "{arguments:?}");
        assert_eq!(out, "", "{arguments:?}: nothing on standard output");
        assert!(err.contains("usage:"), "{arguments:?}: {err}");
    }
}
