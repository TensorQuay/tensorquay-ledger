//! The online shop as its platform has it (milestone M8, tasks 10a and 10b): what is planted is there, the files of one seed are the same
//! every time, and the key adds up by itself. That a ledger agrees with it is `ledgerd`'s `online_world`.

use ledger_sim::platform::{Platform, Size, Week};
use std::collections::BTreeSet;

fn size(seed: u64, taxed: bool) -> Size {
    Size {
        seed,
        products: 24,
        weeks: 6,
        orders: 15,
        taxed,
        oversells: seed == 3,
    }
}

fn weeks(seed: u64, taxed: bool) -> Vec<Week> {
    Platform::new(size(seed, taxed)).weeks().unwrap()
}

/// The cells of a file under some of its headers, row by row.
fn cells(week: &Week, file: &str, wanted: &[&str]) -> Vec<Vec<String>> {
    let mut lines = week.files[file].lines();
    let heads: Vec<&str> = lines.next().unwrap().split(',').collect();
    let places: Vec<usize> = (wanted.iter())
        .map(|name| heads.iter().position(|head| head == name).unwrap())
        .collect();
    lines
        .map(|line| {
            let row: Vec<&str> = line.split(',').collect();
            assert_eq!(row.len(), heads.len(), "{file}: {line}");
            places.iter().map(|at| row[*at].to_string()).collect()
        })
        .collect()
}

#[test]
fn one_seed_writes_the_same_files_every_time() {
    let (one, again, other) = (weeks(1, false), weeks(1, false), weeks(2, false));
    for (a, b) in one.iter().zip(&again) {
        assert_eq!(a.files, b.files);
        assert_eq!(a.accounts, b.accounts);
    }
    assert_ne!(one[0].files["orders.csv"], other[0].files["orders.csv"]);
}

/// Everything the world is for happens in it.
#[test]
fn what_is_planted_is_there() {
    for (seed, taxed) in [(1, false), (2, true)] {
        let weeks = weeks(seed, taxed);
        let last = weeks.last().unwrap();
        let orders = cells(
            last,
            "orders.csv",
            &[
                "Name",
                "Financial Status",
                "Cancelled at",
                "Lineitem sku",
                "Lineitem discount",
                "Taxes",
            ],
        );
        let states: BTreeSet<&str> = orders.iter().map(|row| row[1].as_str()).collect();
        for state in ["paid", "refunded", "voided"] {
            assert!(states.contains(state), "no order is {state}: {states:?}");
        }
        assert!(
            orders.iter().any(|row| row[3].is_empty())
                && orders.iter().any(|row| !row[3].is_empty())
        );
        assert!(
            orders.iter().any(|row| row[4] != "0.00"),
            "a line at a discount"
        );
        assert_eq!(
            orders
                .iter()
                .any(|row| !row[5].is_empty() && row[5] != "0.00"),
            taxed
        );
        assert_eq!(weeks[1].not_booked.len(), 1, "one order doesn't add up");
        assert_eq!(last.without_goods.len(), 1, "money back for a late parcel");
        assert!(
            last.paid_unbooked == weeks[1].not_booked,
            "seed {seed}: the one that doesn't add up is paid out all the same: {:?}",
            last.paid_unbooked
        );
        assert!(
            weeks.iter().any(|week| !week.waits.is_empty()),
            "seed {seed}: no order waits for goods that come back"
        );
        // each file overlaps the one before, and one order was unpaid in a file and paid in the next
        let of = |week: &Week, status: &str| -> BTreeSet<String> {
            let rows = cells(week, "orders.csv", &["Name", "Financial Status"]);
            rows.into_iter()
                .filter(|row| row[1] == status)
                .map(|row| row[0].clone())
                .collect()
        };
        let later = weeks.windows(2).any(|two| {
            of(&two[0], "pending")
                .intersection(&of(&two[1], "paid"))
                .count()
                > 0
        });
        let undone = weeks.windows(2).any(|two| {
            of(&two[0], "paid")
                .intersection(&of(&two[1], "refunded"))
                .count()
                > 0
        });
        assert!(later, "seed {seed}: no order is paid between two files");
        assert!(
            undone,
            "seed {seed}: no order is given back between two files"
        );
        let sent: BTreeSet<String> = (weeks.iter())
            .flat_map(|week| cells(week, "orders.csv", &["Fulfillment Status"]))
            .map(|row| row[0].clone())
            .collect();
        for state in ["fulfilled", "partial", "unfulfilled", ""] {
            assert!(sent.contains(state), "seed {seed}: no order is \"{state}\"");
        }
        let back = cells(last, "refunds.csv", &["restock"]);
        let answers: BTreeSet<&str> = back.iter().map(|row| row[0].as_str()).collect();
        assert_eq!(answers, BTreeSet::from(["no", "yes"]), "seed {seed}");
        assert!(
            weeks[0].files.contains_key("products.csv")
                && weeks[2].files.contains_key("products.csv")
        );
        assert!(!weeks[1].files.contains_key("products.csv"));
        assert!(weeks.iter().skip(1).any(|week| !week.deliveries.is_empty()));
        assert!(
            (weeks.iter()).all(|week| 0 < week.not_shipped && week.not_shipped < week.booked),
            "seed {seed}: at each week's end some parcels wait"
        );
    }
}

/// The key by itself: money from nowhere goes nowhere, and goods cost what was paid for them.
#[test]
fn the_key_adds_up() {
    for (seed, taxed) in [(1, false), (2, true), (3, false), (4, true)] {
        let weeks = weeks(seed, taxed);
        // what a products file says lay there, of the articles that no file had before
        let mut known = BTreeSet::new();
        let mut opening = |week: &Week| -> i64 {
            let cents = |text: &str| text.replace('.', "").parse::<i64>().unwrap();
            let heads = [
                "URL handle",
                "Option1 value",
                "Cost per item",
                "Inventory quantity",
            ];
            (cells(week, "products.csv", &heads).iter())
                .filter(|row| known.insert((row[0].clone(), row[1].clone())))
                .map(|row| cents(&row[2]) * row[3].parse::<i64>().unwrap())
                .sum()
        };
        let (mut there, mut bought) = (0, 0);
        for week in &weeks {
            if week.files.contains_key("products.csv") {
                there += opening(week);
            }
            bought += week
                .deliveries
                .iter()
                .map(|one| one.pieces * one.unit_cost_minor)
                .sum::<i64>();
            let of = |account: &str| week.accounts.get(account).copied().unwrap_or(0);
            let money = ["SALES", "GST-OUTPUT", "PLATFORM-CLEARING", "BANK", "FEES"];
            assert_eq!(
                money.iter().map(|account| of(account)).sum::<i64>(),
                0,
                "seed {seed}"
            );
            assert_eq!(of("INVENTORY") + of("COGS"), there + bought, "seed {seed}");
            assert_eq!(-of("OPENING"), there, "seed {seed}");
            assert_eq!(-of("RECEIVED-NOT-BILLED"), bought);
            assert_eq!(
                week.sold_by_day.values().sum::<i64>(),
                -of("SALES") - of("GST-OUTPUT")
            );
            assert!(
                seed == 3 || week.shelf.values().all(|pieces| *pieces >= 0),
                "sold what wasn't there: {:?}",
                week.shelf
            );
        }
        // the bank has what the paid rows of the file say
        let last = weeks.last().unwrap();
        let cents = |text: &str| text.replace('.', "").parse::<i64>().unwrap();
        let net: i64 = (cells(last, "payouts.csv", &["Payout Status", "Net"]).iter())
            .filter(|row| row[0] == "paid")
            .map(|row| cents(&row[1]))
            .sum();
        assert_eq!(net, last.accounts["BANK"], "seed {seed}");
    }
}

/// The shop that sells on at nothing is short of something at a week's end, and what is short comes.
#[test]
fn one_shop_sells_what_it_has_not_got() {
    let weeks = weeks(3, false);
    let short = |week: &Week| week.shelf.values().filter(|pieces| **pieces < 0).count();
    assert!(
        weeks.iter().any(|week| short(week) > 0),
        "nothing was ever short"
    );
    assert!(
        weeks
            .iter()
            .skip(1)
            .any(|week| week.deliveries.iter().any(|one| one.pieces > 15))
    );
}
