//! `shop-small` (M8, task 1; design `m8-shop-track.md`, sections 3.2 and 3.5): phase 1's tiny shop on the shop
//! commands, with its planted cases SIM-010 to 015. The tests read the world as a checker would: they take the prices,
//! the costs, the pairs and the rate from the commands' own inputs, and work out the GST and the cost of goods
//! themselves.

use ledger_sim::answer::{Line, ONE};
use ledger_sim::calendar::Date;
use ledger_sim::replay::command_args;
use ledger_sim::valuation::Valuation;
use ledger_sim::world::{Command, Outcome, World};
use std::collections::{BTreeMap, BTreeSet};

fn world(seed: u64, days: u32) -> World {
    World::generate("shop-small", seed, days).unwrap()
}

fn cents(text: &str) -> i64 {
    let (whole, part) = text.split_once('.').unwrap();
    whole.parse::<i64>().unwrap() * 100 + part.parse::<i64>().unwrap()
}

fn inputs<'a>(command: &'a Command, name: &str) -> Vec<&'a str> {
    command
        .inputs
        .iter()
        .filter(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
        .collect()
}

/// The account a payment method's money goes to in the world (M8, task 5a: the world names the method, as
/// `sale.record` takes it; its movement names the account).
fn account_of(method: &str) -> &'static str {
    match method {
        "cash" => "CASH",
        "card" => "CARD-CLEARING",
        "paynow" => "PAYNOW-CLEARING",
        other => panic!("{other} is not a method of the world"),
    }
}

fn money_line(command: &Command, account: &str) -> i64 {
    command
        .movement
        .lines()
        .iter()
        .filter(|line| line.account() == account && line.currency() == Some("SGD"))
        .map(Line::amount)
        .sum()
}

fn quantity_line(command: &Command, account: &str, code: &str) -> i64 {
    command
        .movement
        .lines()
        .iter()
        .filter(|line| line.account() == account && line.currency().is_none())
        .filter(|line| format!("{line:?}").contains(&format!("\"{code}\"")))
        .map(Line::amount)
        .sum()
}

fn date_of(world: &World, command: &Command) -> Date {
    world.setup().zone.date_of(command.at)
}

/// A line's fields: variant, pairs, and the rest.
fn fields(line: &str) -> (String, i64, Vec<String>) {
    let parts: Vec<&str> = line.split(':').collect();
    (
        parts[0].to_string(),
        parts[1].parse().unwrap(),
        parts[2..].iter().map(|p| p.to_string()).collect(),
    )
}

fn planted<'a>(world: &'a World, kind: &str) -> Vec<&'a Command> {
    world
        .commands()
        .iter()
        .filter(|c| c.planted.as_deref() == Some(kind))
        .collect()
}

fn by_key<'a>(world: &'a World, key: &str) -> &'a Command {
    world.commands().iter().find(|c| c.key == key).unwrap()
}

/// The GST rate of a day, read from the world: 9 %, or the rate a planted `raterow.set` gives from its day.
fn percent_on(world: &World, date: Date) -> i64 {
    for change in world.commands().iter().filter(|c| c.name == "raterow.set") {
        let from = inputs(change, "valid_from")[0];
        let rate = inputs(change, "values")[0].strip_prefix("rate:").unwrap();
        if date.to_string().as_str() >= from {
            return rate.parse().unwrap();
        }
    }
    9
}

/// price x rate / (100 + rate), half away from zero
fn gst(gross: i64, percent: i64) -> i64 {
    (gross * percent * 2 + 100 + percent) / ((100 + percent) * 2)
}

/// The day a sale is for: its `effective_at`, or its own.
fn sale_day(world: &World, sale: &Command) -> Date {
    match inputs(sale, "effective_at").first() {
        Some(at) => {
            let day = &at[..10];
            let first = world.setup().first_day;
            (0..400)
                .map(|n| first.plus(n - 30))
                .find(|d| d.to_string() == day)
                .unwrap()
        }
        None => date_of(world, sale),
    }
}

/// The checker's walk: each recorded command's stock and cost, from its inputs and the test's own average, checked
/// against the command's money. Returns the stock at each day's end.
fn walk(world: &World) -> Vec<Valuation> {
    let mut key = Valuation::new();
    let mut costs: BTreeMap<(String, String), i64> = BTreeMap::new();
    let mut counts: BTreeMap<String, (String, i64)> = BTreeMap::new();
    let mut ends = Vec::new();
    let mut commands = world.commands().iter().peekable();
    for day_end in world.day_ends() {
        while let Some(c) = commands.next_if(|c| date_of(world, c) <= day_end.date) {
            if c.expect != Outcome::Recorded {
                continue;
            }
            let at = c.seq;
            match c.name.as_str() {
                "stock.receive" => {
                    let mut value = 0;
                    for line in inputs(c, "line") {
                        let (code, pairs, rest) = fields(line);
                        key.receive(&code, pairs * ONE, pairs * cents(&rest[0]))
                            .unwrap();
                        value += pairs * cents(&rest[0]);
                    }
                    assert_eq!(money_line(c, "INVENTORY"), value, "{at}");
                    assert_eq!(money_line(c, "RECEIVED-NOT-BILLED"), -value, "{at}");
                }
                "sale.record" => {
                    let mut cost = 0;
                    for line in inputs(c, "line") {
                        let (code, pairs, _) = fields(line);
                        let line_cost = key.sell(&code, pairs * ONE).unwrap();
                        costs.insert((c.key.clone(), code), line_cost);
                        cost += line_cost;
                    }
                    assert_eq!(money_line(c, "COGS"), cost, "{at}");
                    assert_eq!(money_line(c, "INVENTORY"), -cost, "{at}");
                }
                "refund.record" => {
                    let of = inputs(c, "of")[0];
                    let mut back = 0;
                    for line in inputs(c, "line") {
                        let (code, pairs, _) = fields(line);
                        let cost = costs[&(of.to_string(), code.clone())];
                        key.restock(&code, pairs * ONE, cost).unwrap();
                        back += cost;
                    }
                    assert_eq!(money_line(c, "INVENTORY"), back, "{at}");
                    assert_eq!(money_line(c, "COGS"), -back, "{at}");
                }
                "exchange.record" => {
                    let of = inputs(c, "of")[0];
                    let (old, _, _) = fields(inputs(c, "return")[0]);
                    let old_cost = costs[&(of.to_string(), old.clone())];
                    key.restock(&old, ONE, old_cost).unwrap();
                    let (new, pairs, _) = fields(inputs(c, "line")[0]);
                    let new_cost = key.sell(&new, pairs * ONE).unwrap();
                    assert_eq!(money_line(c, "INVENTORY"), old_cost - new_cost, "{at}");
                    assert_eq!(money_line(c, "COGS"), new_cost - old_cost, "{at}");
                }
                "stockcount.record" => {
                    let (code, counted, _) = fields(inputs(c, "line")[0]);
                    counts.insert(inputs(c, "count")[0].to_string(), (code, counted));
                }
                "stockcount.post" => {
                    let (code, counted) = counts[inputs(c, "count")[0]].clone();
                    let missing = key.on_hand(&code) / ONE - counted;
                    assert_eq!(missing, 1, "{at}");
                    let cost = key.sell(&code, missing * ONE).unwrap();
                    assert_eq!(money_line(c, "STOCK-LOSSES"), cost, "{at}");
                    assert_eq!(money_line(c, "INVENTORY"), -cost, "{at}");
                }
                // a merge of two customers (task 6b) moves nothing
                "stockcount.open" | "raterow.set" | "party.merge" => {}
                other => panic!("{other} is not a shop command"),
            }
        }
        ends.push(key.clone());
    }
    ends
}

#[test]
fn the_shop_has_two_hundred_variants_and_sells_about_thirty_times_a_day() {
    let world = world(7, 14);
    let variants: usize = world
        .setup()
        .items
        .iter()
        .map(|item| item.variants.len())
        .sum();
    assert_eq!(variants, 200);
    let mut a_day: BTreeMap<String, usize> = BTreeMap::new();
    for command in world
        .commands()
        .iter()
        .filter(|c| c.name == "sale.record" && c.planted.is_none())
    {
        *a_day
            .entry(date_of(&world, command).to_string())
            .or_default() += 1;
    }
    assert_eq!(a_day.len(), 14);
    // 28 to 32, and a sale in any slot whose refund or planted case found nothing to act on
    assert!(a_day.values().all(|n| (28..=40).contains(n)), "{a_day:?}");
}

#[test]
fn every_command_is_a_shop_command_and_the_same_seed_makes_the_same_world() {
    let world = world(7, 14);
    let names: BTreeSet<&str> = world.commands().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "exchange.record",
            "party.merge",
            "raterow.set",
            "refund.record",
            "sale.record",
            "stock.receive",
            "stockcount.open",
            "stockcount.post",
            "stockcount.record",
        ])
    );
    assert_eq!(world.script(), self::world(7, 14).script());
    assert_ne!(world.script(), self::world(8, 14).script());
}

#[test]
fn every_style_arrives_before_the_doors_open_on_the_first_day() {
    let world = world(7, 1);
    let receipts: Vec<&Command> = world
        .commands()
        .iter()
        .filter(|c| c.name == "stock.receive")
        .collect();
    assert_eq!(receipts.len(), 20);
    let first_sale = world
        .commands()
        .iter()
        .find(|c| c.name == "sale.record")
        .unwrap();
    assert!(receipts.iter().all(|r| r.at < first_sale.at));
    let lines: usize = receipts.iter().map(|r| inputs(r, "line").len()).sum();
    assert_eq!(lines, 200, "each size of each style");
}

#[test]
fn a_style_that_runs_low_is_delivered_again() {
    let world = world(7, 14);
    let first = world.setup().first_day;
    let later = world
        .commands()
        .iter()
        .filter(|c| c.name == "stock.receive" && date_of(&world, c) > first)
        .count();
    assert!(later > 0, "no style was delivered again in 14 days");
}

#[test]
fn every_sale_charges_gst_included_line_by_line_at_its_days_rate() {
    for seed in [7, 8] {
        let world = world(seed, 14);
        for sale in world.commands().iter().filter(|c| c.name == "sale.record") {
            let percent = percent_on(&world, sale_day(&world, sale));
            let (mut takings, mut tax) = (0, 0);
            for line in inputs(sale, "line") {
                let (_, pairs, rest) = fields(line);
                assert_eq!(rest[1], "SR", "{line}");
                let gross = pairs * cents(&rest[0]);
                takings += gross;
                tax += gst(gross, percent);
            }
            assert_eq!(money_line(sale, "GST-OUTPUT"), -tax, "{}", sale.seq);
            assert_eq!(money_line(sale, "SALES"), -(takings - tax), "{}", sale.seq);
            let pay = inputs(sale, "pay");
            assert_eq!(pay.len(), 1);
            let (method, amount) = pay[0].split_once(':').unwrap();
            assert_eq!(cents(amount), takings);
            assert_eq!(money_line(sale, account_of(method)), takings);
        }
    }
}

#[test]
fn every_sale_is_paid_in_each_way_somewhere() {
    let world = world(7, 3);
    let methods: BTreeSet<&str> = world
        .commands()
        .iter()
        .filter(|c| c.name == "sale.record")
        .flat_map(|c| inputs(c, "pay"))
        .map(|pay| pay.split_once(':').unwrap().0)
        .collect();
    assert_eq!(methods, BTreeSet::from(["card", "cash", "paynow"]));
}

#[test]
fn every_recorded_command_costs_its_goods_at_the_keys_own_average() {
    for seed in [7, 8, 9] {
        let world = world(seed, 14);
        walk(&world);
        // some delivery moved an average: a style's second delivery at another cost than its first
        let mut first_cost: BTreeMap<String, String> = BTreeMap::new();
        let mut moved = false;
        for receipt in world
            .commands()
            .iter()
            .filter(|c| c.name == "stock.receive")
        {
            for line in inputs(receipt, "line") {
                let (code, _, rest) = fields(line);
                let first = first_cost.entry(code).or_insert(rest[0].clone());
                moved |= *first != rest[0];
            }
        }
        assert!(moved, "seed {seed}: no delivery moved an average");
    }
}

#[test]
fn every_days_end_keeps_what_was_received_on_the_shelf_or_in_cost_of_goods() {
    let world = world(7, 14);
    let ends = walk(&world);
    for (day_end, key) in world.day_ends().iter().zip(&ends) {
        let money = |account: &str| day_end.key.money(account, "SGD");
        assert_eq!(
            money("INVENTORY") + money("COGS") + money("STOCK-LOSSES"),
            -money("RECEIVED-NOT-BILLED"),
            "{}",
            day_end.date
        );
        let mut value = 0;
        for item in &world.setup().items {
            for code in &item.variants {
                assert_eq!(
                    day_end.key.quantity("LOC-BUGIS", code),
                    key.on_hand(code),
                    "{code} {}",
                    day_end.date
                );
                value += key.value(code);
            }
        }
        assert_eq!(
            money("INVENTORY"),
            value,
            "stock at average cost, {}",
            day_end.date
        );
    }
}

#[test]
fn a_refund_puts_back_its_lines_price_and_tax_and_names_its_sale() {
    let world = world(7, 14);
    let refunds: Vec<&Command> = world
        .commands()
        .iter()
        .filter(|c| c.name == "refund.record")
        .collect();
    assert!(refunds.len() >= 12, "one a day from the second day");
    for refund in refunds {
        let sale = by_key(&world, inputs(refund, "of")[0]);
        assert_eq!(sale.name, "sale.record");
        assert!(sale.at < refund.at);
        let percent = percent_on(&world, sale_day(&world, sale));
        let (mut takings, mut tax) = (0, 0);
        for line in inputs(refund, "line") {
            assert!(inputs(sale, "line").contains(&line), "{line} is its sale's");
            let (code, pairs, rest) = fields(line);
            let gross = pairs * cents(&rest[0]);
            takings += gross;
            tax += gst(gross, percent);
            assert_eq!(quantity_line(refund, "LOC-BUGIS", &code), pairs * ONE);
        }
        assert_eq!(inputs(refund, "restock"), ["true"]);
        let (method, amount) = inputs(refund, "pay")[0].split_once(':').unwrap();
        assert_eq!(cents(amount), takings);
        assert_eq!(money_line(refund, account_of(method)), -takings);
        assert_eq!(money_line(refund, "GST-OUTPUT"), tax);
    }
}

#[test]
fn the_six_planted_cases_are_in_the_manifest_with_their_outcomes() {
    for seed in 1..=6 {
        let world = world(seed, 14);
        let kinds: Vec<(&str, String)> = world
            .planted()
            .iter()
            .map(|p| (p.kind.as_str(), p.outcome.to_string()))
            .collect();
        let expected = [
            ("a back-dated sale", "held: sale-back-dated"),
            ("the last pair sold twice", "refused: account.no-negative"),
            ("an exchange to a dearer size", "recorded"),
            ("a change of the GST rate", "recorded"),
            ("a refund over the limit", "held: refund-limit"),
            ("a count that finds a pair missing", "recorded"),
        ];
        let mut found: Vec<(&str, &str)> = kinds.iter().map(|(k, o)| (*k, o.as_str())).collect();
        found.sort();
        let mut want = expected.to_vec();
        want.sort();
        assert_eq!(found, want, "seed {seed}");
        assert!(world.manifest().contains("a refund over the limit"));
    }
}

#[test]
fn sim_010_the_last_pair_sold_twice_at_the_same_moment() {
    for seed in 1..=6 {
        let world = world(seed, 14);
        let refused = planted(&world, "the last pair sold twice")[0];
        let first = &world.commands()[refused.seq - 2];
        assert_eq!(first.name, "sale.record");
        assert_eq!(first.expect, Outcome::Recorded);
        assert_eq!(first.at, refused.at, "at the same moment");
        assert_eq!(inputs(first, "line").len(), 1);
        let (code, pairs, _) = fields(inputs(first, "line")[0]);
        assert_eq!(fields(inputs(refused, "line")[0]).0, code);
        assert_eq!(pairs, 1);
        // that it was the last pair is the key's: it refuses the second sale as below zero (the manifest test)
    }
}

#[test]
fn sim_011_a_back_dated_sale_is_held_with_its_date() {
    let world = world(7, 14);
    let sale = planted(&world, "a back-dated sale")[0];
    assert_eq!(sale.name, "sale.record");
    assert!(sale_day(&world, sale) < date_of(&world, sale));
    assert_eq!(
        sale.expect,
        Outcome::Held {
            rule: String::from("sale-back-dated")
        }
    );
}

#[test]
fn sim_012_an_exchange_to_a_dearer_size_charges_the_difference_in_one_command() {
    for seed in 1..=6 {
        let world = world(seed, 14);
        let exchange = planted(&world, "an exchange to a dearer size")[0];
        let sale = by_key(&world, inputs(exchange, "of")[0]);
        let (old, _, _) = fields(inputs(exchange, "return")[0]);
        let (new, pairs, rest) = fields(inputs(exchange, "line")[0]);
        let sold = inputs(sale, "line")
            .into_iter()
            .map(fields)
            .find(|(code, _, _)| *code == old)
            .unwrap();
        assert_eq!(&old[..7], &new[..7], "the same style");
        assert!(new[7..] > old[7..], "a larger size");
        let difference = cents(&rest[0]) - cents(&sold.2[0]);
        assert!(difference > 0, "dearer");
        let (method, amount) = inputs(exchange, "pay")[0].split_once(':').unwrap();
        assert_eq!(cents(amount), difference);
        assert_eq!(money_line(exchange, account_of(method)), difference);
        assert_eq!(quantity_line(exchange, "LOC-BUGIS", &old), ONE);
        assert_eq!(quantity_line(exchange, "LOC-BUGIS", &new), -pairs * ONE);
        let percent = percent_on(&world, date_of(&world, exchange));
        let old_tax = gst(
            cents(&sold.2[0]),
            percent_on(&world, sale_day(&world, sale)),
        );
        assert_eq!(
            money_line(exchange, "GST-OUTPUT"),
            old_tax - gst(cents(&rest[0]), percent)
        );
    }
}

#[test]
fn sim_013_a_refund_over_the_limit_is_held() {
    for seed in 1..=6 {
        let world = world(seed, 14);
        let refund = planted(&world, "a refund over the limit")[0];
        let (_, amount) = inputs(refund, "pay")[0].split_once(':').unwrap();
        assert!(cents(amount) > 15_000, "over S$150.00");
        let sale = by_key(&world, inputs(refund, "of")[0]);
        assert_eq!(
            inputs(refund, "line"),
            inputs(sale, "line"),
            "the whole sale"
        );
        assert_eq!(
            refund.expect,
            Outcome::Held {
                rule: String::from("refund-limit")
            }
        );
    }
}

#[test]
fn sim_014_a_count_that_finds_a_pair_missing_posts_it_at_the_average() {
    for seed in 1..=6 {
        let world = world(seed, 14);
        let post = planted(&world, "a count that finds a pair missing")[0];
        assert_eq!(post.name, "stockcount.post");
        assert_eq!(post.actor, "owner", "the owner posts without approval");
        let count = inputs(post, "count")[0];
        let open = by_key(&world, count);
        assert_eq!(open.name, "stockcount.open");
        let record = &world.commands()[post.seq - 2];
        assert_eq!(record.name, "stockcount.record");
        assert_eq!(inputs(record, "count"), [count]);
        let (code, _, _) = fields(inputs(record, "line")[0]);
        assert_eq!(quantity_line(post, "LOC-BUGIS", &code), -ONE);
        assert_eq!(quantity_line(post, "BND-ADJUST", &code), ONE);
        // its cost at the average: checked by the walk
        walk(&world);
    }
}

#[test]
fn sim_015_a_change_of_the_gst_rate_takes_effect_on_its_date() {
    let world = world(7, 14);
    let change = planted(&world, "a change of the GST rate")[0];
    assert_eq!(change.actor, "owner");
    let from = inputs(change, "valid_from")[0];
    assert!(
        date_of(&world, change).to_string().as_str() < from,
        "announced ahead"
    );
    assert_eq!(inputs(change, "values"), ["rate:10"]);
    // the country pack's table, through its code SR, as a real business changes it (M8, task 5c): the world has no
    // table of its own
    assert_eq!(inputs(change, "table"), ["gst"]);
    assert_eq!(inputs(change, "keys"), ["band:standard"]);
    assert!(
        world.setup().tables.is_empty(),
        "{:?}",
        world.setup().tables
    );
    let (before, after): (Vec<&Command>, Vec<&Command>) = world
        .commands()
        .iter()
        .filter(|c| c.name == "sale.record")
        .partition(|c| sale_day(&world, c).to_string().as_str() < from);
    assert!(!before.is_empty() && !after.is_empty());
    // a sale of one pair at S$60.00 would carry S$4.95 before and S$5.45 after
    assert_eq!(
        gst(6_000, percent_on(&world, sale_day(&world, before[0]))),
        495
    );
    assert_eq!(
        gst(6_000, percent_on(&world, sale_day(&world, after[0]))),
        545
    );
    // a world too short to reach the date has no change
    assert!(planted(&self::world(7, 7), "a change of the GST rate").is_empty());
}

#[test]
fn a_sale_reads_as_a_tql_call() {
    let world = world(7, 1);
    let sale = world
        .commands()
        .iter()
        .find(|c| c.name == "sale.record")
        .unwrap();
    let args = command_args(sale, &world.setup().zone).unwrap();
    assert_eq!(args[..4], ["sale", "record", "--location", "LOC-BUGIS"]);
    assert_eq!(args[4], "--line");
    assert!(args.contains(&String::from("--payment")));
    assert_eq!(args[args.len() - 2], "--key");
    assert!(args[args.len() - 1].starts_with("shop-small-7-"));
}

/// A stock line reads as `tql` takes a record, in its long form (M8, task 4): the world keeps `SKU:pairs:cost`, the
/// call says `sku=...,quantity=...,unit_cost=...`; a count's line `sku=...,counted=...`.
#[test]
fn a_stock_line_reads_in_its_long_form() {
    let world = world(7, 1);
    let receipt = world
        .commands()
        .iter()
        .find(|c| c.name == "stock.receive")
        .unwrap();
    let short = inputs(receipt, "line")[0].to_string();
    let args = command_args(receipt, &world.setup().zone).unwrap();
    let at = args.iter().position(|a| a == "--line").unwrap();
    let (sku, pairs, cost) = {
        let parts: Vec<&str> = short.split(':').collect();
        (parts[0], parts[1], parts[2])
    };
    assert_eq!(
        args[at + 1],
        format!("sku={sku},quantity={pairs},unit_cost={cost}")
    );
    let count = World::generate("shop-small", 7, 7).unwrap();
    if let Some(record) = count
        .commands()
        .iter()
        .find(|c| c.name == "stockcount.record")
    {
        let args = command_args(record, &count.setup().zone).unwrap();
        let line = &args[args.iter().position(|a| a == "--line").unwrap() + 1];
        assert!(
            line.starts_with("sku=") && line.contains(",counted="),
            "{line}"
        );
    }
}

/// A sale's line and payment read as `tql` takes records, in their long form (M8, task 5a): the world keeps
/// `SKU:pairs:price:code` and `method:amount`; the call says `sku=...,quantity=...,unit_price=...,tax_code=...` and
/// `--payment method=...,amount=...`.
#[test]
fn a_sale_line_and_payment_read_in_their_long_form() {
    let world = world(7, 1);
    let sale = world
        .commands()
        .iter()
        .find(|c| c.name == "sale.record")
        .unwrap();
    let line: Vec<&str> = inputs(sale, "line")[0].split(':').collect();
    let pay: Vec<&str> = inputs(sale, "pay")[0].split(':').collect();
    let args = command_args(sale, &world.setup().zone).unwrap();
    let at = args.iter().position(|a| a == "--line").unwrap();
    assert_eq!(
        args[at + 1],
        format!(
            "sku={},quantity={},unit_price={},tax_code={}",
            line[0], line[1], line[2], line[3]
        )
    );
    let at = args.iter().position(|a| a == "--payment").unwrap();
    assert_eq!(args[at + 1], format!("method={},amount={}", pay[0], pay[1]));
    assert!(!args.contains(&String::from("--pay")));
}

/// A refund's and an exchange's records read in their long form, and each sale, refund and exchange carries the world's
/// time as `--effective-at` (M8, task 5c): replayed later, each takes its own day's rate; the back-dated sale keeps its
/// own. An exchange's payment may be below zero.
#[test]
fn refunds_and_exchanges_read_in_their_long_form_with_their_time() {
    let world = world(7, 9);
    let zone = world.setup().zone;
    let refund = world
        .commands()
        .iter()
        .find(|c| c.name == "refund.record")
        .unwrap();
    let args = command_args(refund, &zone).unwrap();
    let line: Vec<&str> = inputs(refund, "line")[0].split(':').collect();
    let at = args.iter().position(|a| a == "--line").unwrap();
    assert_eq!(
        args[at + 1],
        format!(
            "sku={},quantity={},unit_price={},tax_code={}",
            line[0], line[1], line[2], line[3]
        )
    );
    let pay: Vec<&str> = inputs(refund, "pay")[0].split(':').collect();
    let at = args.iter().position(|a| a == "--payment").unwrap();
    assert_eq!(args[at + 1], format!("method={},amount={}", pay[0], pay[1]));
    let at = args.iter().position(|a| a == "--of").unwrap();
    assert!(args[at + 1].starts_with("shop-small-7-"), "{args:?}");
    let at = args.iter().position(|a| a == "--effective-at").unwrap();
    assert_eq!(args[at + 1], zone.text(refund.at));
    assert_eq!(args[args.len() - 2], "--key");
    let exchange = planted(&world, "an exchange to a dearer size")[0];
    let args = command_args(exchange, &zone).unwrap();
    let back: Vec<&str> = inputs(exchange, "return")[0].split(':').collect();
    let at = args.iter().position(|a| a == "--return").unwrap();
    assert_eq!(
        args[at + 1],
        format!("sku={},quantity={}", back[0], back[1])
    );
    let at = args.iter().position(|a| a == "--line").unwrap();
    assert!(args[at + 1].starts_with("sku="), "{args:?}");
    let at = args.iter().position(|a| a == "--payment").unwrap();
    assert!(args[at + 1].starts_with("method="), "{args:?}");
    assert!(args.contains(&String::from("--effective-at")));
    for sale in world.commands().iter().filter(|c| c.name == "sale.record") {
        let args = command_args(sale, &zone).unwrap();
        let times: Vec<&String> = args
            .iter()
            .zip(args.iter().skip(1))
            .filter(|(flag, _)| *flag == "--effective-at")
            .map(|(_, time)| time)
            .collect();
        match inputs(sale, "effective_at").first() {
            Some(own) => assert_eq!(times, [own], "the back-dated sale keeps its own"),
            None => assert_eq!(times, [&zone.text(sale.at)]),
        }
    }
}

/// The key's figures per customer (task 6b, CUS-009), worked out here from the world's own commands: each recorded
/// sale to a party (its lines' total less their tax, at the rate of the sale's day; one visit), each refund (its whole
/// line back, at its sale's figures), each exchange (one pair back at its sale's line's share, one new pair at the
/// exchange's day's rate; no visit); a duplicate merged later counted under its survivor. Equal to `world --purchases`.
#[test]
fn the_key_s_purchases() {
    let (seed, days) = (7, 9);
    let world = world(seed, days);
    // party -> (bought pairs, returned pairs, net in cents, visits)
    let mut by: BTreeMap<String, (i64, i64, i64, i64)> = BTreeMap::new();
    let mut merged: BTreeMap<String, String> = BTreeMap::new();
    let party_of = |sale: &Command| inputs(sale, "party").first().map(|p| p.to_string());
    let net_of = |line: &str, percent: i64| {
        let (_, pairs, rest) = fields(line);
        let total = pairs * cents(&rest[0]);
        (pairs, total - gst(total, percent))
    };
    for command in world
        .commands()
        .iter()
        .filter(|c| c.expect == Outcome::Recorded)
    {
        match command.name.as_str() {
            "sale.record" => {
                let Some(party) = party_of(command) else {
                    continue;
                };
                let percent = percent_on(&world, sale_day(&world, command));
                let entry = by.entry(party).or_default();
                for line in inputs(command, "line") {
                    let (pairs, net) = net_of(line, percent);
                    entry.0 += pairs;
                    entry.2 += net;
                }
                entry.3 += 1;
            }
            "refund.record" => {
                let sale = by_key(&world, inputs(command, "of")[0]);
                let Some(party) = party_of(sale) else {
                    continue;
                };
                let percent = percent_on(&world, sale_day(&world, sale));
                let entry = by.entry(party).or_default();
                for line in inputs(command, "line") {
                    let (pairs, net) = net_of(line, percent);
                    entry.1 += pairs;
                    entry.2 -= net;
                }
            }
            "exchange.record" => {
                let sale = by_key(&world, inputs(command, "of")[0]);
                let Some(party) = party_of(sale) else {
                    continue;
                };
                let (code, _, _) = fields(inputs(command, "return")[0]);
                let sold = inputs(sale, "line")
                    .into_iter()
                    .find(|line| fields(line).0 == code)
                    .unwrap();
                let (pairs, price) = (fields(sold).1, cents(&fields(sold).2[0]));
                let total = pairs * price;
                let tax = gst(total, percent_on(&world, sale_day(&world, sale)));
                // one pair of the line: its share, rounded half up
                let share = |whole: i64| (2 * whole + pairs) / (2 * pairs);
                let entry = by.entry(party).or_default();
                entry.1 += 1;
                entry.2 -= share(total) - share(tax);
                let (new_pairs, new_net) = net_of(
                    inputs(command, "line")[0],
                    percent_on(&world, date_of(&world, command)),
                );
                entry.0 += new_pairs;
                entry.2 += new_net;
            }
            "party.merge" => {
                merged.insert(
                    inputs(command, "duplicate")[0].to_string(),
                    inputs(command, "survivor")[0].to_string(),
                );
            }
            _ => {}
        }
    }
    assert!(!merged.is_empty(), "the world merges a duplicate");
    let mut key: BTreeMap<String, (i64, i64, i64, i64)> = BTreeMap::new();
    for (party, figures) in by {
        let survivor = merged.get(&party).cloned().unwrap_or(party);
        let entry = key.entry(survivor).or_default();
        entry.0 += figures.0;
        entry.1 += figures.1;
        entry.2 += figures.2;
        entry.3 += figures.3;
    }
    assert!(key.len() >= 3, "{key:?}");
    let expected: serde_json::Map<String, serde_json::Value> = key
        .into_iter()
        .map(|(party, (bought, returned, net, visits))| {
            (
                party,
                serde_json::json!({"bought_qty": format!("{bought}.0000"), "returned_qty": format!("{returned}.0000"),
                                   "bought_net": net, "visits": visits}),
            )
        })
        .collect();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ledger-sim"))
        .args([
            "world",
            "--profile",
            "shop-small",
            "--seed",
            &seed.to_string(),
            "--days",
            &days.to_string(),
            "--purchases",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let printed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed, serde_json::Value::Object(expected));
}
