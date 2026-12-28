//! `shop-busy` (M8, task 10a; design `m8-shop-track.md`, section 3.4): a shop of thousands of variants that sells hundreds of
//! times a day, for as many days as are asked. It proves that nothing drifts in years of trading, and that no day gets slower.
//!
//! The other worlds are made whole and kept. Two years of this one would be 365,000 sales and 730 copies of 20,000 balances. So
//! it is made **a day at a time**: [`Busy::next_day`] gives the day's commands and moves its own books on; what is kept is what
//! a shop keeps, its shelf, its accounts and the last sales that may come back. Its memory does not grow with the days.
//!
//! - **The shop:** one place, `LOC-BUSY`; styles in ten sizes, prices and usual costs as in `shop-small`. One style in five is
//!   popular and gets four of five sales, so some shelves empty fast and others stand for months.
//! - **Before the doors open,** at eight, a delivery (`stock.receive`) for each style that runs low: all of them on the first day.
//! - **Sales** (`sale.record`), GST included, in cash, by card or by PayNow. **Refunds** (`refund.record`) from the second day,
//!   one for fifty sales, of a pair sold in the last days, back on the shelf at the cost its sale took.
//! - **Every thirtieth day** somebody sells one pair more than there is: refused, and nothing moves.
//! - **The books** are worked out here: the average cost by [`crate::valuation`], the tax line by line. Never from an answer.
//!
//! The same seed gives the same days, so a run that was stopped is gone on with by making the days before again, unsent.

use super::shop_small::{gst_in, money_text, price, usual_cost};
use super::{RULE_NO_NEGATIVE, below};
use crate::answer::ONE;
use crate::bench::Call;
use crate::calendar::{Date, Zone};
use crate::rng::Rng;
use crate::valuation::Valuation;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// The place the shop sells at.
pub const PLACE: &str = "LOC-BUSY";
const SUPPLIER: &str = "P-BUSY-SUPPLY";
const SIZES: [u32; 10] = [36, 37, 38, 39, 40, 41, 42, 43, 44, 45];
/// Pairs of each size after a delivery, and the pairs of a style, over its sizes, below which it is delivered again.
const FULL: i64 = 6;
const REORDER_AT: i64 = 30;
/// Styles named by one delivery.
const STYLES_A_DELIVERY: usize = 10;
const GST_PERCENT: i64 = 9;
const METHODS: [(&str, &str); 3] = [
    ("cash", "CASH"),
    ("card", "CARD-CLEARING"),
    ("paynow", "PAYNOW-CLEARING"),
];
/// The sold pairs that may still come back: the last ones only.
const MAY_COME_BACK: usize = 400;
const OVERSOLD_EVERY: u32 = 30;
const DELIVERED_AT: u32 = 8;
const OPENS_AT: i64 = 10 * 3_600;
const OPEN_FOR: i64 = 11 * 3_600;

/// What must become of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    Recorded,
    /// Refused by this rule; nothing moves.
    Refused(&'static str),
}

/// A day: its commands in order, each with what must become of it.
#[derive(Debug, Clone)]
pub struct Day {
    pub date: Date,
    pub calls: Vec<(Call, Want)>,
    /// What the day's deliveries, sales and refunds moved, in and out apart: "SALES out" in cents, "B0001-36 LOC-BUSY out" in the key's
    /// units. Apart, as a sale booked twice and taken back nets to nothing. What they did not move is left out.
    pub moved: BTreeMap<String, i64>,
}

/// A pair that was sold alone on its line and may come back.
#[derive(Debug, Clone)]
struct Pair {
    sale: String,
    sku: String,
    price: i64,
    tax: i64,
    cost: i64,
    method: (&'static str, &'static str),
}

/// The shop and its own books: see the head of this file.
#[derive(Debug, Clone)]
pub struct Busy {
    seed: u64,
    styles: u32,
    sales: i64,
    zone: Zone,
    first_day: Date,
    done: u32,
    rng: Rng,
    stock: Valuation,
    money: BTreeMap<&'static str, i64>,
    /// Units come from the suppliers and gone to the customers, of each variant.
    supplied: BTreeMap<String, i64>,
    sold: BTreeMap<String, i64>,
    may_come_back: VecDeque<Pair>,
    /// The styles sold since the last look at the shelves.
    touched: BTreeSet<u32>,
}

/// An amount in or out of something, on its own side.
fn moves(moved: &mut BTreeMap<String, i64>, what: &str, amount: i64) {
    if amount != 0 {
        let side = if amount > 0 { "in" } else { "out" };
        *moved.entry(format!("{what} {side}")).or_default() += amount.abs();
    }
}

fn sku(style: u32, size: u32) -> String {
    format!("B{style:04}-{size}")
}

impl Busy {
    /// The shop on the evening before its first day: nothing on the shelf.
    pub fn new(seed: u64, styles: u32, sales: i64) -> Result<Self, String> {
        if !(1..=9_999).contains(&styles) || !(1..=5_000).contains(&sales) {
            return Err(String::from(
                "a busy shop has 1 to 9,999 styles and 1 to 5,000 sales a day",
            ));
        }
        Ok(Self {
            seed,
            styles,
            sales,
            zone: Zone::fixed(8, 0)?,
            first_day: Date::new(2024, 1, 1)?,
            done: 0,
            rng: Rng::new(seed),
            stock: Valuation::new(),
            money: BTreeMap::new(),
            supplied: BTreeMap::new(),
            sold: BTreeMap::new(),
            may_come_back: VecDeque::new(),
            touched: BTreeSet::new(),
        })
    }

    /// The days made so far.
    pub fn done(&self) -> u32 {
        self.done
    }

    fn key(&self, what: &str) -> String {
        format!("busy-{}-{what}", self.seed)
    }

    fn call(&self, command: &str, inputs: Value, what: &str) -> Call {
        Call {
            command: command.to_string(),
            inputs,
            key: self.key(what),
        }
    }

    /// What the shop is told once, before its first day. The accounts are the country packs'.
    pub fn setup(&self) -> Vec<Call> {
        let mut calls = vec![
            self.call(
                "location.add",
                json!({"code": PLACE, "name": "The busy shop", "kind": "shop", "unit": "ROOT"}),
                "place",
            ),
            self.call(
                "party.add",
                json!({"code": SUPPLIER, "kind": "organisation", "name": "Supplier", "roles": ["supplier"]}),
                "supplier",
            ),
        ];
        let mut settings = vec![
            ("sales.sales_account".to_string(), "SALES"),
            ("sales.customers_boundary".to_string(), "BND-CUSTOMERS"),
            ("tax.rounding".to_string(), "line"),
        ];
        settings.extend(METHODS.map(|(word, account)| (format!("sales.method.{word}"), account)));
        for (code, value) in settings {
            let what = format!("setting-{code}");
            calls.push(self.call("setting.set", json!({"code": code, "value": value}), &what));
        }
        for style in 1..=self.styles {
            let variants: Vec<Value> = SIZES
                .iter()
                .map(|size| json!({"sku": sku(style, *size)}))
                .collect();
            calls.push(self.call(
                "item.add",
                json!({"code": format!("B{style:04}"), "name": format!("Shoe {style}"), "kind": "good", "variants": variants}),
                &format!("item-{style}"),
            ));
        }
        calls
    }

    fn book(&mut self, moved: &mut BTreeMap<String, i64>, account: &'static str, cents: i64) {
        *self.money.entry(account).or_default() += cents;
        moves(moved, account, cents);
    }

    /// Units of a variant sold (`units` above zero) or come back.
    fn hand_over(&mut self, moved: &mut BTreeMap<String, i64>, code: &str, units: i64) {
        *self.sold.entry(code.to_string()).or_default() += units;
        moves(moved, &format!("{code} {PLACE}"), -units);
        moves(moved, &format!("{code} BND-CUSTOMERS"), units);
    }

    /// The `n`th of `of` moments of the day's opening hours.
    fn moment(&self, date: Date, n: i64, of: i64) -> Result<String, String> {
        let second = OPENS_AT + OPEN_FOR * n / of.max(1);
        let part =
            |value: i64| u32::try_from(value).map_err(|_| String::from("a moment of no day"));
        let at = self.zone.at(
            date,
            part(second / 3_600)?,
            part(second / 60 % 60)?,
            part(second % 60)?,
        )?;
        Ok(self.zone.text(at))
    }

    fn deliveries(&mut self, day: &mut Day) -> Result<(), String> {
        let looked_at: Vec<u32> = if self.done == 0 {
            (1..=self.styles).collect()
        } else {
            std::mem::take(&mut self.touched).into_iter().collect()
        };
        let low: Vec<u32> = looked_at
            .into_iter()
            .filter(|style| {
                let left: i64 = SIZES
                    .iter()
                    .map(|size| self.stock.on_hand(&sku(*style, *size)))
                    .sum();
                left < REORDER_AT * ONE
            })
            .collect();
        for (n, styles) in low.chunks(STYLES_A_DELIVERY).enumerate() {
            let (mut lines, mut value) = (Vec::new(), 0);
            for style in styles {
                let cost = usual_cost(*style) * (90 + below(&mut self.rng, 21)) / 100;
                for size in SIZES {
                    let code = sku(*style, size);
                    let pairs = FULL - self.stock.on_hand(&code) / ONE;
                    if pairs <= 0 {
                        continue;
                    }
                    self.stock.receive(&code, pairs * ONE, pairs * cost)?;
                    *self.supplied.entry(code.clone()).or_default() -= pairs * ONE;
                    moves(&mut day.moved, &format!("{code} {PLACE}"), pairs * ONE);
                    moves(
                        &mut day.moved,
                        &format!("{code} BND-SUPPLIERS"),
                        -pairs * ONE,
                    );
                    value += pairs * cost;
                    lines.push(
                        json!({"sku": code, "quantity": pairs.to_string(), "unit_cost": money_text(cost)}),
                    );
                }
            }
            self.book(&mut day.moved, "INVENTORY", value);
            self.book(&mut day.moved, "RECEIVED-NOT-BILLED", -value);
            let at = self.zone.at(day.date, DELIVERED_AT, 0, 0)?;
            let call = self.call(
                "stock.receive",
                json!({"location": PLACE, "supplier": SUPPLIER, "lines": lines, "effective_at": self.zone.text(at)}),
                &format!("{}-in-{n}", self.done + 1),
            );
            day.calls.push((call, Want::Recorded));
        }
        Ok(())
    }

    /// A variant for a sale: of a popular style four times in five.
    fn wanted(&mut self) -> (u32, u32) {
        let popular = i64::from(self.styles.div_ceil(5));
        let bound = if below(&mut self.rng, 5) == 0 {
            i64::from(self.styles)
        } else {
            popular
        };
        let style = 1 + u32::try_from(below(&mut self.rng, bound)).unwrap_or(0);
        (style, *self.rng.pick(&SIZES))
    }

    fn sale(&mut self, day: &mut Day, n: i64, of: i64) -> Result<(), String> {
        let mut picks: Vec<(u32, u32, i64)> = Vec::new();
        let lines =
            1 + i64::from(below(&mut self.rng, 4) == 0) + i64::from(below(&mut self.rng, 10) == 0);
        // a size that is sold out is not asked for again and again: a customer looks at a few
        for _ in 0..lines * 4 {
            if i64::try_from(picks.len()).is_ok_and(|have| have == lines) {
                break;
            }
            let (style, size) = self.wanted();
            let left = self.stock.on_hand(&sku(style, size)) / ONE;
            if left < 1 || picks.iter().any(|(s, z, _)| (*s, *z) == (style, size)) {
                continue;
            }
            let pairs = if left >= 2 && below(&mut self.rng, 6) == 0 {
                2
            } else {
                1
            };
            picks.push((style, size, pairs));
        }
        if picks.is_empty() {
            return Ok(());
        }
        let method = *self.rng.pick(&METHODS);
        let what = format!("{}-sale-{n}", self.done + 1);
        let (mut inputs, mut takings) = (Vec::new(), 0);
        for (style, size, pairs) in picks {
            let code = sku(style, size);
            let each = price(style, size);
            let tax = gst_in(pairs * each, GST_PERCENT);
            let cost = self.stock.sell(&code, pairs * ONE)?;
            self.hand_over(&mut day.moved, &code, pairs * ONE);
            self.touched.insert(style);
            takings += pairs * each;
            self.book(&mut day.moved, "SALES", -(pairs * each - tax));
            self.book(&mut day.moved, "GST-OUTPUT", -tax);
            self.book(&mut day.moved, "COGS", cost);
            self.book(&mut day.moved, "INVENTORY", -cost);
            inputs.push(json!({"sku": code, "quantity": pairs.to_string(), "unit_price": money_text(each), "tax_code": "SR"}));
            if pairs == 1 {
                self.may_come_back.push_back(Pair {
                    sale: self.key(&what),
                    sku: code,
                    price: each,
                    tax,
                    cost,
                    method,
                });
                if self.may_come_back.len() > MAY_COME_BACK {
                    self.may_come_back.pop_front();
                }
            }
        }
        self.book(&mut day.moved, method.1, takings);
        let at = self.moment(day.date, n, of)?;
        let call = self.call(
            "sale.record",
            json!({"location": PLACE, "lines": inputs, "effective_at": at,
                   "payments": [{"method": method.0, "amount": money_text(takings)}]}),
            &what,
        );
        day.calls.push((call, Want::Recorded));
        Ok(())
    }

    fn refund(&mut self, day: &mut Day, n: i64, of: i64) -> Result<(), String> {
        if self.may_come_back.is_empty() {
            return Ok(());
        }
        let len = i64::try_from(self.may_come_back.len()).unwrap_or(1);
        let at = usize::try_from(below(&mut self.rng, len)).unwrap_or(0);
        let Some(pair) = self.may_come_back.remove(at) else {
            return Ok(());
        };
        self.stock.restock(&pair.sku, ONE, pair.cost)?;
        self.hand_over(&mut day.moved, &pair.sku, -ONE);
        self.book(&mut day.moved, "SALES", pair.price - pair.tax);
        self.book(&mut day.moved, "GST-OUTPUT", pair.tax);
        self.book(&mut day.moved, "COGS", -pair.cost);
        self.book(&mut day.moved, "INVENTORY", pair.cost);
        self.book(&mut day.moved, pair.method.1, -pair.price);
        let when = self.moment(day.date, n, of)?;
        let call = self.call(
            "refund.record",
            json!({"of": pair.sale, "lines": [{"sku": pair.sku, "quantity": "1"}], "restock": true, "effective_at": when,
                   "payments": [{"method": pair.method.0, "amount": money_text(pair.price)}]}),
            &format!("{}-back-{n}", self.done + 1),
        );
        day.calls.push((call, Want::Recorded));
        Ok(())
    }

    /// One pair more than there is: refused, and nothing moves.
    fn oversold(&mut self, day: &mut Day, of: i64) -> Result<(), String> {
        let (style, size) = self.wanted();
        let code = sku(style, size);
        let pairs = self.stock.on_hand(&code) / ONE + 1;
        let each = price(style, size);
        let at = self.moment(day.date, of, of)?;
        let call = self.call(
            "sale.record",
            json!({"location": PLACE, "effective_at": at,
                   "lines": [{"sku": code, "quantity": pairs.to_string(), "unit_price": money_text(each), "tax_code": "SR"}],
                   "payments": [{"method": "cash", "amount": money_text(pairs * each)}]}),
            &format!("{}-oversold", self.done + 1),
        );
        day.calls.push((call, Want::Refused(RULE_NO_NEGATIVE)));
        Ok(())
    }

    /// The next day's commands; the shop's own books stand at its end.
    pub fn next_day(&mut self) -> Result<Day, String> {
        let mut day = Day {
            date: self.first_day.plus(i64::from(self.done)),
            calls: Vec::new(),
            moved: BTreeMap::new(),
        };
        self.deliveries(&mut day)?;
        // five in a hundred more or less, by the day
        let spread = self.sales / 20;
        let sales = self.sales - spread + below(&mut self.rng, 2 * spread + 1);
        for n in 0..sales {
            // a pair sold before comes back between the sales
            if self.done > 0 && n % 50 == 25 {
                self.refund(&mut day, n, sales)?;
            }
            self.sale(&mut day, n, sales)?;
        }
        if (self.done + 1).is_multiple_of(OVERSOLD_EVERY) {
            self.oversold(&mut day, sales)?;
        }
        self.done += 1;
        Ok(day)
    }

    /// What every account holds, as [`crate::replay`] reads a `balance.list`: "account kind what party" to its amount, zeros
    /// left out.
    pub fn balances(&self) -> BTreeMap<String, i64> {
        let mut all = BTreeMap::new();
        for (account, cents) in &self.money {
            // what is owed is owed to somebody
            let to = if *account == "RECEIVED-NOT-BILLED" {
                SUPPLIER
            } else {
                "-"
            };
            all.insert(format!("{account} money SGD {to}"), *cents);
        }
        for (code, units) in &self.supplied {
            all.insert(
                format!("{PLACE} quantity {code} -"),
                self.stock.on_hand(code),
            );
            all.insert(format!("BND-SUPPLIERS quantity {code} {SUPPLIER}"), *units);
        }
        for (code, units) in &self.sold {
            all.insert(format!("BND-CUSTOMERS quantity {code} -"), *units);
        }
        all.retain(|_, amount| *amount != 0);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(seed: u64, n: u32) -> (Busy, Vec<Day>) {
        let mut shop = Busy::new(seed, 40, 60).unwrap();
        let days = (0..n).map(|_| shop.next_day().unwrap()).collect();
        (shop, days)
    }

    /// SIM-024's ground: the same seed gives the same days, another seed others; no key twice.
    #[test]
    fn the_same_seed_the_same_days() {
        let text = |days: &[Day]| {
            days.iter()
                .flat_map(|day| &day.calls)
                .map(|(call, _)| format!("{} {} {}", call.key, call.command, call.inputs))
                .collect::<Vec<_>>()
        };
        let (one, two, other) = (days(7, 35).1, days(7, 35).1, days(8, 35).1);
        assert_eq!(text(&one), text(&two));
        assert_ne!(text(&one), text(&other));
        let keys: BTreeSet<&str> = one
            .iter()
            .flat_map(|day| &day.calls)
            .map(|(call, _)| call.key.as_str())
            .collect();
        assert_eq!(
            keys.len(),
            one.iter().map(|day| day.calls.len()).sum::<usize>()
        );
    }

    /// The books close: money sums to nothing, each variant's units too, and the stock account is what the shelf is worth.
    #[test]
    fn its_own_books_close_every_day() {
        let mut shop = Busy::new(3, 40, 60).unwrap();
        let (mut refunds, mut refused, mut deliveries) = (0, 0, 0);
        for _ in 0..60 {
            let day = shop.next_day().unwrap();
            // goods and money each go somewhere: as much in as out
            for goods in [true, false] {
                let side = |side: &str| -> i64 {
                    day.moved
                        .iter()
                        .filter(|(what, _)| what.starts_with('B') == goods && what.ends_with(side))
                        .map(|(_, amount)| amount)
                        .sum()
                };
                assert_eq!(side(" in"), side(" out"), "{}", day.date);
            }
            assert_eq!(shop.money.values().sum::<i64>(), 0);
            let worth: i64 = shop
                .supplied
                .keys()
                .map(|code| shop.stock.value(code))
                .sum();
            assert_eq!(shop.money["INVENTORY"], worth, "{}", day.date);
            for (code, supplied) in &shop.supplied {
                let sold = shop.sold.get(code).copied().unwrap_or(0);
                assert_eq!(shop.stock.on_hand(code) + supplied + sold, 0, "{code}");
                assert!(shop.stock.on_hand(code) >= 0);
            }
            for (call, want) in &day.calls {
                refunds += u32::from(call.command == "refund.record");
                deliveries += u32::from(call.command == "stock.receive" && shop.done() > 1);
                refused += u32::from(*want != Want::Recorded);
            }
        }
        assert!(refunds >= 59 && deliveries > 0, "{refunds} {deliveries}");
        assert_eq!(refused, 2, "the thirtieth day and the sixtieth");
    }

    /// What is kept does not grow with the days.
    #[test]
    fn it_keeps_what_a_shop_keeps() {
        let kept = |shop: &Busy| {
            shop.supplied.len() + shop.sold.len() + shop.may_come_back.len() + shop.money.len()
        };
        let (shop, _) = days(5, 200);
        assert!(
            kept(&shop) <= 400 + 400 + MAY_COME_BACK + 8,
            "{}",
            kept(&shop)
        );
    }
}
