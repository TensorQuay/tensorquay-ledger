//! `shop-branches` (M8, task 10a; design `m8-shop-track.md`, section 33.2): two shops and a warehouse, the shoes of
//! `shop-small`, 14 days.
//!
//! - **The places:** the warehouse (`LOC-STORE`), the shops at Bugis and Tampines, and the goods on their way between them
//!   (`LOC-TRANSIT`), which belong to the unit above both. Deliveries come to the warehouse only.
//! - **The people:** `staff-bugis` and `staff-tamp` sell at their own shop; `manager-bugis` and `manager-tamp` send for goods, take
//!   them in and count; `keeper` runs the warehouse; `owner` sees it all. Every command is its actor's own: the key knows where each
//!   may work (`places_of`), and a command of somebody somewhere else is a planted refusal.
//! - **Transfers** (`stock.move`, by transit): on the first day both shops are filled at once; from the second day on every second
//!   day one shop's shelf is filled up again, by turns, and the goods arrive two days later, before the doors open. In between they
//!   are on hand at neither shop and in the business's total always.
//! - **Sales** (`sale.record`): 12 to 16 a day at each shop, paid in cash, by card or by PayNow; from the second day a refund a day,
//!   of the shop's own sale, by turns.
//! - **The planted cases:** staff of one shop sell at the other (SIM-016); a transfer that takes two days (SIM-017); a count at the
//!   shop that waits for one (what is on its way is not missing); a pair bought at Bugis given back to the shelf of
//!   Tampines by the owner.
//! - **The key's figures by unit** (SIM-018): what each unit sold, took and gave back, and what lies in it, from the movements alone:
//!   the owner's figures are the sum of all of them, unit by unit.

use super::shop_small::{
    gst_in, input, method_word, money, money_text, parts_of, price, usual_cost, variant,
};
use super::{
    Account, AccountKind, Command, Item, Outcome, Setup, account, below, moment, party, quantity,
    unit,
};
use crate::answer::{Line, Movement, ONE};
use crate::calendar::{Date, Instant, Zone};
use crate::rng::Rng;
use crate::valuation::Valuation;
use std::collections::BTreeMap;

pub(super) const PROFILE: &str = "shop-branches";
/// The rule by which somebody is refused outside the units of their grants.
pub const RULE_NOT_THEIRS: &str = "access.not-permitted";
const STORE: &str = "LOC-STORE";
pub(super) const TRANSIT: &str = "LOC-TRANSIT";
const STYLES: u32 = 20;
const SIZES: [u32; 10] = [36, 37, 38, 39, 40, 41, 42, 43, 44, 45];
/// Pairs of each size on a shop's shelf once it is filled, and in the warehouse after a delivery.
const SHELF: i64 = 3;
const STORED: i64 = 12;
/// A style is ordered again when the warehouse has fewer pairs than this of it, across its sizes.
const REORDER_AT: i64 = 60;
const GST_PERCENT: i64 = 9;
/// A transfer takes this many days.
const ON_THE_WAY: u32 = 2;
const METHODS: [&str; 3] = ["CASH", "CARD-CLEARING", "PAYNOW-CLEARING"];

/// The planted cases, as the manifest names them.
pub const OTHER_SHOP: &str = "staff sell at the other shop";
pub const IN_TRANSIT: &str = "a transfer that takes two days";
pub const COUNT_WHILE_WAITING: &str = "a count while a transfer is on its way";
pub const BACK_AT_THE_OTHER: &str = "a pair of one shop given back at the other";

/// A shop: its place and its people.
struct Branch {
    place: &'static str,
    staff: &'static str,
    manager: &'static str,
}

const BRANCHES: [Branch; 2] = [
    Branch {
        place: "LOC-BUGIS",
        staff: "staff-bugis",
        manager: "manager-bugis",
    },
    Branch {
        place: "LOC-TAMP",
        staff: "staff-tamp",
        manager: "manager-tamp",
    },
];

/// Who works in the world: each actor, the role they hold and the units they hold it at (none: the whole business).
pub const PEOPLE: [(&str, &str, &[&str]); 5] = [
    ("staff-bugis", "staff", &["SHOP-BUGIS"]),
    ("staff-tamp", "staff", &["SHOP-TAMP"]),
    ("manager-bugis", "manager", &["SHOP-BUGIS"]),
    ("manager-tamp", "manager", &["SHOP-TAMP"]),
    ("keeper", "manager", &["WAREHOUSE"]),
];

/// The units an actor works at; the owner, and whoever isn't listed, everywhere.
pub fn units_of(actor: &str) -> Option<&'static [&'static str]> {
    PEOPLE
        .iter()
        .find(|(code, _, _)| *code == actor)
        .map(|(_, _, units)| *units)
}

pub(super) fn setup(zone: Zone, first_day: Date) -> Setup {
    let place =
        |code: &str, unit: &str| account(code, AccountKind::Quantity, Some(unit), None, false);
    let outside = |code: &str| account(code, AccountKind::Boundary, None, None, true);
    let purse = |code: &str| account(code, AccountKind::Money, None, Some("SGD"), true);
    let mut accounts: Vec<Account> = vec![
        place(STORE, "WAREHOUSE"),
        place("LOC-BUGIS", "SHOP-BUGIS"),
        place("LOC-TAMP", "SHOP-TAMP"),
        place(TRANSIT, "RETAIL"),
    ];
    accounts.extend(["BND-SUPPLIERS", "BND-CUSTOMERS", "BND-ADJUST"].map(outside));
    accounts.extend(
        [
            "CASH",
            "CARD-CLEARING",
            "PAYNOW-CLEARING",
            "SALES",
            "GST-OUTPUT",
            "INVENTORY",
            "COGS",
            "RECEIVED-NOT-BILLED",
            "STOCK-LOSSES",
        ]
        .map(purse),
    );
    Setup {
        profile: PROFILE.to_string(),
        zone,
        first_day,
        units: vec![
            unit("ROOT", None),
            unit("RETAIL", Some("ROOT")),
            unit("SHOP-BUGIS", Some("RETAIL")),
            unit("SHOP-TAMP", Some("RETAIL")),
            unit("WAREHOUSE", Some("RETAIL")),
        ],
        accounts,
        items: (1..=STYLES)
            .map(|style| Item {
                code: format!("STY-{style:02}"),
                kind: String::from("good"),
                variants: SIZES.iter().map(|size| variant(style, *size)).collect(),
                values: Vec::new(),
            })
            .collect(),
        parties: vec![party("P-SUPPLY", "supplier", &[])],
        opening: Vec::new(),
        fields: Vec::new(),
        tables: Vec::new(),
        calculations: Vec::new(),
        rules: Vec::new(),
    }
}

/// A pair sold: its sale's place in the script, where, how it was paid, its price, tax and cost, its day; and whether it came back.
#[derive(Debug, Clone)]
struct Sold {
    index: usize,
    branch: usize,
    method: &'static str,
    code: String,
    price: i64,
    tax: i64,
    cost: i64,
    date: Date,
    back: bool,
}

/// Goods on their way: the transfer's place in the script, to which shop, what, and the day they arrive.
#[derive(Debug, Clone)]
struct Transfer {
    index: usize,
    branch: usize,
    goods: Vec<(String, i64)>,
    arrives: u32,
}

struct World<'a> {
    setup: &'a Setup,
    rng: Rng,
    /// What the whole business has of each variant and what it is worth: a move changes neither.
    stock: Valuation,
    /// Pairs at each place.
    at: BTreeMap<(&'static str, String), i64>,
    commands: Vec<Command>,
    sold: Vec<Sold>,
    under_way: Vec<Transfer>,
}

/// One pair of a sale (`sign` 1), or given back to `place` (`sign` -1), as the books have it.
fn pair(place: &str, line: &Sold, sign: i64) -> Vec<Line> {
    let mut lines = vec![
        quantity(place, &line.code, -sign),
        quantity("BND-CUSTOMERS", &line.code, sign),
        money(line.method, sign * line.price),
        money("SALES", -sign * (line.price - line.tax)),
        money("GST-OUTPUT", -sign * line.tax),
        money("COGS", sign * line.cost),
        money("INVENTORY", -sign * line.cost),
    ];
    lines.retain(|line| line.amount() != 0);
    lines
}

impl World<'_> {
    fn push(
        &mut self,
        at: Instant,
        actor: &str,
        name: &str,
        inputs: Vec<(String, String)>,
        lines: Vec<Line>,
    ) -> usize {
        let mut command = Command::call(at, actor, name, &[], Movement::new(lines));
        command.inputs = inputs;
        self.commands.push(command);
        self.commands.len() - 1
    }

    fn on_hand(&self, place: &'static str, code: &str) -> i64 {
        self.at
            .get(&(place, code.to_string()))
            .copied()
            .unwrap_or(0)
    }

    fn change(&mut self, place: &'static str, code: &str, pairs: i64) {
        *self.at.entry((place, code.to_string())).or_default() += pairs;
    }

    fn variants() -> impl Iterator<Item = String> {
        (1..=STYLES).flat_map(|style| SIZES.iter().map(move |size| variant(style, *size)))
    }

    /// Before the doors open: the warehouse is filled up in the styles that run low, each at its cost of the day.
    fn deliveries(&mut self, date: Date) -> Result<(), String> {
        for style in 1..=STYLES {
            let left: i64 = SIZES
                .iter()
                .map(|size| self.on_hand(STORE, &variant(style, *size)))
                .sum();
            if left >= REORDER_AT {
                continue;
            }
            let cost = usual_cost(style) * (90 + below(&mut self.rng, 21)) / 100;
            let mut inputs = vec![input("location", STORE), input("supplier", "P-SUPPLY")];
            let (mut lines, mut value) = (Vec::new(), 0);
            for size in SIZES {
                let code = variant(style, size);
                let pairs = STORED - self.on_hand(STORE, &code);
                if pairs <= 0 {
                    continue;
                }
                self.stock.receive(&code, pairs * ONE, pairs * cost)?;
                self.change(STORE, &code, pairs);
                lines.push(quantity("BND-SUPPLIERS", &code, -pairs).for_party("P-SUPPLY"));
                lines.push(quantity(STORE, &code, pairs));
                inputs.push(input(
                    "line",
                    format!("{code}:{pairs}:{}", money_text(cost)),
                ));
                value += pairs * cost;
            }
            lines.push(money("INVENTORY", value));
            lines.push(money("RECEIVED-NOT-BILLED", -value).for_party("P-SUPPLY"));
            let at = self.setup.zone.at(date, 7, style, 0)?;
            self.push(at, "keeper", "stock.receive", inputs, lines);
        }
        Ok(())
    }

    /// What a shop's shelf lacks and the warehouse has: at most what is there.
    fn wanted(&self, branch: usize) -> Vec<(String, i64)> {
        let place = BRANCHES[branch].place;
        let coming = |code: &str| -> i64 {
            self.under_way
                .iter()
                .filter(|sent| sent.branch == branch)
                .flat_map(|sent| &sent.goods)
                .filter(|(sent, _)| sent == code)
                .map(|(_, pairs)| pairs)
                .sum()
        };
        Self::variants()
            .filter_map(|code| {
                let lacks = SHELF - self.on_hand(place, &code) - coming(&code);
                let pairs = lacks.min(self.on_hand(STORE, &code));
                (pairs > 0).then_some((code, pairs))
            })
            .collect()
    }

    /// The warehouse sends a shop what its shelf lacks: at once on the first day, by transit after it. The keeper's own command:
    /// the goods leave the keeper's place.
    fn send(&mut self, at: Instant, day: u32, branch: usize, by_transit: bool) -> bool {
        let goods = self.wanted(branch);
        if goods.is_empty() {
            return false;
        }
        let place = BRANCHES[branch].place;
        let lands = if by_transit { TRANSIT } else { place };
        let mut inputs = vec![input("from", STORE), input("to", place)];
        if by_transit {
            inputs.push(input("by_transit", "true"));
        }
        let mut lines = Vec::new();
        for (code, pairs) in &goods {
            inputs.push(input("line", format!("{code}:{pairs}")));
            lines.push(quantity(STORE, code, -pairs));
            lines.push(quantity(lands, code, *pairs));
        }
        for (code, pairs) in &goods {
            self.change(STORE, code, -pairs);
            self.change(lands, code, *pairs);
        }
        // goods for a shop are sent by who sees both ends: the owner
        let index = self.push(at, "owner", "stock.move", inputs, lines);
        if by_transit {
            if !self
                .commands
                .iter()
                .any(|c| c.planted.is_some() && c.name == "stock.move")
            {
                self.commands[index].planted = Some(IN_TRANSIT.to_string());
            }
            self.under_way.push(Transfer {
                index,
                branch,
                goods,
                arrives: day + ON_THE_WAY,
            });
        }
        true
    }

    /// What was sent two days ago arrives: the shop's manager takes it in, all of it.
    fn arrivals(&mut self, date: Date, day: u32) -> Result<(), String> {
        let (due, later): (Vec<Transfer>, Vec<Transfer>) = std::mem::take(&mut self.under_way)
            .into_iter()
            .partition(|sent| sent.arrives <= day);
        self.under_way = later;
        for sent in due {
            let Branch { place, manager, .. } = BRANCHES[sent.branch];
            let mut lines = Vec::new();
            for (code, pairs) in &sent.goods {
                lines.push(quantity(TRANSIT, code, -pairs));
                lines.push(quantity(place, code, *pairs));
                self.change(TRANSIT, code, -pairs);
                self.change(place, code, *pairs);
            }
            let at = self.setup.zone.at(date, 9, 0, 0)?;
            self.push(
                at,
                manager,
                "stock.move",
                vec![input("of", format!("@{}", sent.index))],
                lines,
            );
        }
        Ok(())
    }

    fn sale_of(
        &self,
        branch: usize,
        code: &str,
        method: &'static str,
        cost: i64,
        date: Date,
    ) -> Result<Sold, String> {
        let (style, size) = parts_of(code)?;
        let price = price(style, size);
        Ok(Sold {
            index: 0,
            branch,
            method,
            code: code.to_string(),
            price,
            tax: gst_in(price, GST_PERCENT),
            cost,
            date,
            back: false,
        })
    }

    fn inputs_of(sold: &Sold, place: &str) -> Vec<(String, String)> {
        vec![
            input("location", place),
            input(
                "line",
                format!("{}:1:{}:SR", sold.code, money_text(sold.price)),
            ),
            input(
                "pay",
                format!("{}:{}", method_word(sold.method), money_text(sold.price)),
            ),
        ]
    }

    fn method(&mut self) -> &'static str {
        METHODS[usize::try_from(below(&mut self.rng, 3)).unwrap_or(0)]
    }

    fn on_the_shelf(&self, branch: usize) -> Vec<String> {
        let place = BRANCHES[branch].place;
        Self::variants()
            .filter(|code| self.on_hand(place, code) > 0)
            .collect()
    }

    /// One pair off the shop's own shelf.
    fn sell(&mut self, at: Instant, branch: usize) -> Result<(), String> {
        let shelf = self.on_the_shelf(branch);
        if shelf.is_empty() {
            return Err(format!(
                "{PROFILE}: a shelf is empty, and no shop of it ever is"
            ));
        }
        let code = self.rng.pick(&shelf).clone();
        let method = self.method();
        let cost = self.stock.sell(&code, ONE)?;
        let date = self.setup.zone.date_of(at);
        let mut sold = self.sale_of(branch, &code, method, cost, date)?;
        let Branch { place, staff, .. } = BRANCHES[branch];
        self.change(place, &code, -1);
        sold.index = self.push(
            at,
            staff,
            "sale.record",
            Self::inputs_of(&sold, place),
            pair(place, &sold, 1),
        );
        self.sold.push(sold);
        Ok(())
    }

    /// SIM-016: staff of one shop sell a pair off the other's shelf. Refused, and nothing changes.
    fn sell_elsewhere(&mut self, at: Instant) -> Result<bool, String> {
        let (theirs, other) = (0, 1);
        let shelf = self.on_the_shelf(other);
        let Some(code) = shelf.first() else {
            return Ok(false);
        };
        let cost = self.stock.clone().sell(code, ONE)?;
        let sold = self.sale_of(other, code, "CASH", cost, self.setup.zone.date_of(at))?;
        let place = BRANCHES[other].place;
        let index = self.push(
            at,
            BRANCHES[theirs].staff,
            "sale.record",
            Self::inputs_of(&sold, place),
            pair(place, &sold, 1),
        );
        self.commands[index].planted = Some(OTHER_SHOP.to_string());
        self.commands[index].expect = Outcome::refused(RULE_NOT_THEIRS);
        Ok(true)
    }

    /// A pair of an earlier day's sale given back and put on a shelf: the shop's own, by its staff; or, planted, the other shop's,
    /// by the owner.
    fn give_back(&mut self, at: Instant, branch: usize, elsewhere: bool) -> Result<bool, String> {
        let date = self.setup.zone.date_of(at);
        let found: Vec<usize> = (0..self.sold.len())
            .filter(|s| {
                let sold = &self.sold[*s];
                sold.branch == branch && !sold.back && sold.date < date
            })
            .collect();
        if found.is_empty() {
            return Ok(false);
        }
        let s = *self.rng.pick(&found);
        self.sold[s].back = true;
        let sold = self.sold[s].clone();
        self.stock.restock(&sold.code, ONE, sold.cost)?;
        let (place, actor) = if elsewhere {
            (BRANCHES[1 - branch].place, "owner")
        } else {
            (BRANCHES[branch].place, BRANCHES[branch].staff)
        };
        self.change(place, &sold.code, 1);
        let mut inputs = vec![
            input("of", format!("@{}", sold.index)),
            input(
                "line",
                format!("{}:1:{}:SR", sold.code, money_text(sold.price)),
            ),
            input("restock", "true"),
        ];
        if elsewhere {
            inputs.push(input("location", place));
        }
        inputs.push(input(
            "pay",
            format!("{}:{}", method_word(sold.method), money_text(sold.price)),
        ));
        let index = self.push(at, actor, "refund.record", inputs, pair(place, &sold, -1));
        if elsewhere {
            self.commands[index].planted = Some(BACK_AT_THE_OTHER.to_string());
        }
        Ok(true)
    }

    /// A shop counts a size that is also on its way to it. What lies there is counted, one pair fewer than the books; what
    /// is on its way is not missing.
    fn count(&mut self, at: Instant) -> Result<bool, String> {
        let Some((branch, code)) = self.under_way.iter().find_map(|sent| {
            sent.goods
                .iter()
                .find(|(code, _)| self.on_hand(BRANCHES[sent.branch].place, code) > 0)
                .map(|(code, _)| (sent.branch, code.clone()))
        }) else {
            return Ok(false);
        };
        let Branch { place, manager, .. } = BRANCHES[branch];
        let counted = self.on_hand(place, &code) - 1;
        let open = self.push(
            at,
            manager,
            "stockcount.open",
            vec![input("location", place)],
            Vec::new(),
        );
        let reference = format!("@{open}");
        let inputs = vec![
            input("count", reference.clone()),
            input("line", format!("{code}:{counted}")),
        ];
        self.push(
            Instant(at.0 + 1),
            manager,
            "stockcount.record",
            inputs,
            Vec::new(),
        );
        let cost = self.stock.sell(&code, ONE)?;
        self.change(place, &code, -1);
        let index = self.push(
            Instant(at.0 + 2),
            "owner",
            "stockcount.post",
            vec![input("count", reference)],
            vec![
                quantity(place, &code, -1),
                quantity("BND-ADJUST", &code, 1),
                money("STOCK-LOSSES", cost),
                money("INVENTORY", -cost),
            ],
        );
        self.commands[index].planted = Some(COUNT_WHILE_WAITING.to_string());
        Ok(true)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plant {
    OtherShop,
    CountWhileWaiting,
    BackAtTheOther,
}

impl Plant {
    /// The first day it may happen.
    fn first_day(self) -> u32 {
        match self {
            Plant::OtherShop => 2,
            Plant::CountWhileWaiting => 3,
            Plant::BackAtTheOther => 5,
        }
    }
}

/// The days of the two shops, as commands in time order.
pub(super) fn script(setup: &Setup, seed: u64, days: u32) -> Result<Vec<Command>, String> {
    let zone = setup.zone;
    let mut world = World {
        setup,
        rng: Rng::new(seed),
        stock: Valuation::new(),
        at: BTreeMap::new(),
        commands: Vec::new(),
        sold: Vec::new(),
        under_way: Vec::new(),
    };
    let mut waiting = vec![
        Plant::OtherShop,
        Plant::CountWhileWaiting,
        Plant::BackAtTheOther,
    ];
    for day in 1..=days {
        let date = setup.first_day.plus(i64::from(day) - 1);
        world.deliveries(date)?;
        if day == 1 {
            for branch in 0..BRANCHES.len() {
                let at = zone.at(date, 8, 10 * u32::try_from(branch).unwrap_or(0), 0)?;
                world.send(at, day, branch, false);
            }
        }
        world.arrivals(date, day)?;
        // from the second day on, every second day, to one shop after the other
        if day % 2 == 0 {
            let branch = usize::try_from(day / 2 - 1).unwrap_or(0) % BRANCHES.len();
            world.send(zone.at(date, 9, 30, 0)?, day, branch, true);
        }
        let each = [12 + below(&mut world.rng, 5), 12 + below(&mut world.rng, 5)];
        let mut extras: Vec<Plant> = waiting
            .iter()
            .copied()
            .filter(|plant| plant.first_day() <= day)
            .collect();
        let slots = each[0] + each[1] + i64::from(day >= 2);
        let mut left = each;
        for slot in 0..slots {
            let at = moment(zone, date, slot, slots, &mut world.rng)?;
            // a planted case beside the sale of its slot, the first of them after the second sale of the day
            if slot >= 2
                && let Some(plant) = extras.pop()
            {
                let done = match plant {
                    Plant::OtherShop => world.sell_elsewhere(at)?,
                    Plant::CountWhileWaiting => world.count(at)?,
                    Plant::BackAtTheOther => world.give_back(at, 0, true)?,
                };
                if done {
                    waiting.retain(|waits| *waits != plant);
                }
            }
            // a count takes three seconds: what follows it in the slot comes after
            let at = Instant(at.0 + 3);
            if day >= 2 && slot == slots / 2 {
                let branch = usize::try_from(day % 2).unwrap_or(0);
                world.give_back(at, branch, false)?;
                continue;
            }
            let branch = usize::from(left[0] == 0 || (left[1] > 0 && slot % 2 == 1));
            left[branch] -= 1;
            world.sell(at, branch)?;
        }
    }
    Ok(world.commands)
}

/// What one unit did on a day, and what lies in it at the day's end: pairs sold and given back, takings less what was paid back by
/// method, GST on them, the cost of what went out, and its pairs on hand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Figures {
    pub sold: i64,
    pub back: i64,
    pub takings: BTreeMap<String, i64>,
    pub gst: i64,
    pub cost: i64,
    pub on_hand: i64,
}

/// The figures of each unit at the end of each day, from the recorded movements alone: a command's money is its place's, a pair on
/// hand lies in its place's unit. The owner's are their sum.
pub(super) fn figures(setup: &Setup, commands: &[Command]) -> BTreeMap<(Date, String), Figures> {
    let unit_of: BTreeMap<&str, &str> = setup
        .accounts
        .iter()
        .filter_map(|account| Some((account.code.as_str(), account.unit.as_deref()?)))
        .collect();
    // a place where nothing has moved yet holds nothing, and is there all the same
    let mut shelves: BTreeMap<&str, i64> = unit_of.values().map(|unit| (*unit, 0)).collect();
    let mut by: BTreeMap<(Date, String), Figures> = BTreeMap::new();
    for command in commands.iter().filter(|c| c.expect == Outcome::Recorded) {
        let date = setup.zone.date_of(command.at);
        let lines = command.movement.lines();
        for line in lines {
            if let Some(unit) = unit_of.get(line.account())
                && line.currency().is_none()
            {
                *shelves.entry(unit).or_default() += line.amount() / ONE;
            }
        }
        let goods_at = lines
            .iter()
            .find_map(|line| unit_of.get(line.account()).copied());
        // whose sale it is: a pair given back at the other shop is that sale's shop's, the paper's own unit
        if let Some(unit) = goods_at
            && matches!(command.name.as_str(), "sale.record" | "refund.record")
        {
            let of = command
                .inputs
                .iter()
                .find(|(name, _)| name == "of")
                .and_then(|(_, key)| commands.iter().find(|c| c.key == *key))
                .and_then(|sale| {
                    sale.movement
                        .lines()
                        .iter()
                        .find_map(|line| unit_of.get(line.account()).copied())
                });
            let entry = by
                .entry((date, of.unwrap_or(unit).to_string()))
                .or_default();
            for line in lines {
                match line.account() {
                    "BND-CUSTOMERS" if line.amount() > 0 => entry.sold += line.amount() / ONE,
                    "BND-CUSTOMERS" => entry.back -= line.amount() / ONE,
                    "GST-OUTPUT" => entry.gst -= line.amount(),
                    "COGS" => entry.cost += line.amount(),
                    method if METHODS.contains(&method) => {
                        *entry.takings.entry(method.to_string()).or_default() += line.amount();
                    }
                    _ => {}
                }
            }
        }
        for (unit, pairs) in &shelves {
            by.entry((date, (*unit).to_string())).or_default().on_hand = *pairs;
        }
    }
    by
}
