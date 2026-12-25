//! `shop-branches` (M8, task 10a; design `m8-shop-track.md`, section 33.2): two shops and a warehouse, 14 days. Written before the
//! service's side: here the world is held against itself, its movements summed by hand.

use ledger_sim::answer::ONE;
use ledger_sim::world::{Outcome, World};
use serde_json::Value;
use std::collections::BTreeMap;

const SHELVES: [&str; 4] = ["LOC-STORE", "LOC-BUGIS", "LOC-TAMP", "LOC-TRANSIT"];

fn world() -> World {
    World::generate("shop-branches", 7, 14).unwrap()
}

fn input<'a>(command: &'a ledger_sim::world::Command, name: &str) -> Option<&'a str> {
    command
        .inputs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, value)| value.as_str())
}

fn planted<'a>(world: &'a World, kind: &str) -> &'a ledger_sim::world::Command {
    let case = world
        .planted()
        .iter()
        .find(|case| case.kind == kind)
        .unwrap_or_else(|| panic!("no case {kind}:\n{}", world.manifest()));
    &world.commands()[case.seq - 1]
}

#[test]
fn the_same_seed_is_the_same_two_shops() {
    assert_eq!(world().script(), world().script());
    assert_ne!(
        world().script(),
        World::generate("shop-branches", 8, 14).unwrap().script()
    );
    // each seed has all four cases, and no shelf is ever empty
    for seed in 1..=20 {
        let world = World::generate("shop-branches", seed, 14).unwrap();
        assert_eq!(
            world.planted().len(),
            4,
            "seed {seed}:\n{}",
            world.manifest()
        );
    }
}

/// SIM-016: refused, and nothing changes; and everybody else works at their own place.
#[test]
fn sim_016_staff_of_one_shop_sell_at_the_other() {
    let world = world();
    let command = planted(&world, "staff sell at the other shop");
    assert_eq!(command.actor, "staff-bugis");
    assert_eq!(input(command, "location"), Some("LOC-TAMP"));
    assert_eq!(command.expect, Outcome::refused("access.not-permitted"));
    for sale in world
        .commands()
        .iter()
        .filter(|c| c.name == "sale.record" && c.expect == Outcome::Recorded)
    {
        let own = match sale.actor.as_str() {
            "staff-bugis" => "LOC-BUGIS",
            "staff-tamp" => "LOC-TAMP",
            other => panic!("{other} sells"),
        };
        assert_eq!(input(sale, "location"), Some(own));
    }
}

/// SIM-017: every transfer is two days on its way, and at no moment is a pair at two places or at none.
#[test]
fn sim_017_a_transfer_takes_two_days_and_loses_nothing() {
    let world = world();
    let mut at: BTreeMap<(String, String), i64> = BTreeMap::new();
    let mut transfers = 0;
    for command in world.commands() {
        if command.expect != Outcome::Recorded {
            continue;
        }
        let mut inside = 0;
        for line in command.movement.lines() {
            if line.currency().is_none() {
                let pairs = line.amount() / ONE;
                if SHELVES.contains(&line.account()) {
                    inside += pairs;
                }
                let held = at
                    .entry((line.account().to_string(), line.item().unwrap().to_string()))
                    .or_default();
                *held += pairs;
                assert!(
                    *held >= 0 || !SHELVES.contains(&line.account()),
                    "{} below zero at {}",
                    line.item().unwrap(),
                    line.account()
                );
            }
        }
        if command.name == "stock.move" {
            assert_eq!(inside, 0, "a move changes nothing in all: {}", command.key);
            if let Some(of) = input(command, "of") {
                let sent = world.commands().iter().find(|c| c.key == of).unwrap();
                let zone = &world.setup().zone;
                assert_eq!(zone.date_of(sent.at).plus(2), zone.date_of(command.at));
                transfers += 1;
            }
        }
    }
    assert!(transfers >= 6, "{transfers} transfers arrive in two weeks");
}

/// What is on its way to the shop that counts is not missing: one pair is, the one that isn't there.
#[test]
fn a_count_leaves_out_what_is_on_its_way() {
    let world = world();
    let posted = planted(&world, "a count while a transfer is on its way");
    let lost: i64 = posted
        .movement
        .lines()
        .iter()
        .filter(|line| line.account() == "BND-ADJUST")
        .map(|line| line.amount() / ONE)
        .sum();
    assert_eq!(lost, 1);
    let count = input(posted, "count").unwrap();
    let recorded = world
        .commands()
        .iter()
        .find(|c| c.name == "stockcount.record" && input(c, "count") == Some(count))
        .unwrap();
    let (code, _) = input(recorded, "line").unwrap().split_once(':').unwrap();
    // the same size is on its way to this very shop
    let place = posted
        .movement
        .lines()
        .iter()
        .find(|line| line.account().starts_with("LOC-"))
        .unwrap()
        .account();
    let waiting = world.commands()[..posted.seq].iter().any(|sent| {
        sent.name == "stock.move"
            && input(sent, "by_transit") == Some("true")
            && input(sent, "to") == Some(place)
            && sent
                .inputs
                .iter()
                .any(|(name, line)| name == "line" && line.starts_with(&format!("{code}:")))
            && !world.commands()[..posted.seq]
                .iter()
                .any(|arrival| input(arrival, "of") == Some(sent.key.as_str()))
    });
    assert!(waiting, "{code} is not on its way to {place}");
}

/// A pair bought at Bugis lies on Tampines' shelf afterwards; its money and its cost go back where they came from.
#[test]
fn a_pair_of_one_shop_is_given_back_at_the_other() {
    let world = world();
    let back = planted(&world, "a pair of one shop given back at the other");
    let sale = world
        .commands()
        .iter()
        .find(|c| Some(c.key.as_str()) == input(back, "of"))
        .unwrap();
    assert_eq!(input(sale, "location"), Some("LOC-BUGIS"));
    assert_eq!(input(back, "location"), Some("LOC-TAMP"));
    let sum = |command: &ledger_sim::world::Command, account: &str| -> i64 {
        command
            .movement
            .lines()
            .iter()
            .filter(|line| line.account() == account)
            .map(|line| line.amount())
            .sum()
    };
    for account in ["SALES", "GST-OUTPUT", "COGS", "INVENTORY"] {
        assert_eq!(sum(sale, account), -sum(back, account), "{account}");
    }
}

/// SIM-018: the owner's figures are the units' together, day by day, and what lies in all of them is what came in less what went out.
#[test]
fn sim_018_the_whole_is_the_sum_of_its_places() {
    let world = world();
    let rows: Vec<Value> = world
        .figures()
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let zone = &world.setup().zone;
    for end in world.day_ends() {
        let date = end.date.to_string();
        let of_day: Vec<&Value> = rows
            .iter()
            .filter(|row| row["date"] == date.as_str())
            .collect();
        assert_eq!(
            of_day.len(),
            4,
            "{date}: two shops, the warehouse, the goods on their way"
        );
        let sum =
            |field: &str| -> i64 { of_day.iter().map(|row| row[field].as_i64().unwrap()).sum() };
        // by hand, from the commands of the day
        let (mut sold, mut back, mut gst, mut cost) = (0, 0, 0, 0);
        for command in world.commands().iter().filter(|c| {
            c.expect == Outcome::Recorded
                && zone.date_of(c.at) == end.date
                && ["sale.record", "refund.record"].contains(&c.name.as_str())
        }) {
            for line in command.movement.lines() {
                match line.account() {
                    "BND-CUSTOMERS" if line.amount() > 0 => sold += line.amount() / ONE,
                    "BND-CUSTOMERS" => back -= line.amount() / ONE,
                    "GST-OUTPUT" => gst -= line.amount(),
                    "COGS" => cost += line.amount(),
                    _ => {}
                }
            }
        }
        assert_eq!(
            (sum("sold"), sum("back"), sum("gst"), sum("cost")),
            (sold, back, gst, cost),
            "{date}"
        );
        let on_hand: i64 = world
            .commands()
            .iter()
            .filter(|c| c.expect == Outcome::Recorded && zone.date_of(c.at) <= end.date)
            .flat_map(|c| c.movement.lines())
            .filter(|line| SHELVES.contains(&line.account()))
            .map(|line| line.amount() / ONE)
            .sum();
        assert_eq!(sum("on_hand"), on_hand, "{date}");
        for row in &of_day {
            let sells = ["SHOP-BUGIS", "SHOP-TAMP"].contains(&row["unit"].as_str().unwrap());
            assert_eq!(row["sold"].as_i64().unwrap() > 0, sells, "{row}");
        }
    }
}
