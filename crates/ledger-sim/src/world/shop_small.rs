//! `shop-small` (M8, task 1; design `m8-shop-track.md`, section 3.2): phase 1's tiny shop, written on the shop
//! commands from its first day. `shop-tiny` stays as it is, journals only.
//!
//! - **The shop:** one shop at Bugis (`LOC-BUGIS`), 20 styles of shoe in ten sizes each: 200 variants. A style's shelf
//!   price, GST included, is between S$40.00 and S$120.00, and S$5.00 more in sizes 44 and 45; its usual cost is 45 %
//!   of the smaller sizes' price.
//! - **Deliveries** (`stock.receive`) come before the doors open: every style on the first day, four pairs of each size,
//!   and from then on any style with fewer than 25 pairs left, its sizes brought back to four. Each delivery's cost is
//!   the usual cost, give or take 10 %, so the average moves.
//! - **Sales** (`sale.record`): 28 to 32 a day, one or two lines, one or two pairs a line, paid in cash, by card or by
//!   PayNow. Each line is charged GST included, worked out line by line (design, section 7.4): price × rate ÷ (100 +
//!   rate), rounded half away from zero to the cent, at the rate of the sale's own day.
//! - **Refunds** (`refund.record`): from the second day, one a day, of a one-pair line of an earlier day's sale, put
//!   back on the shelf at the cost its sale took.
//! - **The planted cases** (SIM-010 to 015; design, section 3.5), each on the first day it can happen from its own:
//!   a back-dated sale (day 2), the last pair sold twice (from day 3), an exchange to a dearer size (from day 4), a
//!   change of the GST rate announced on day 5 for day 8 (a made-up rate, to test the date), a refund over the staff's
//!   limit (from day 6), and a count that finds a pair missing (from day 7).
//! - **The key's figures:** the cost of a sale, a refund and a count is the answer key's own average
//!   (`crate::valuation`), never the service's.
//!
//! The commands' inputs are the world's reading of them until their packages land (tasks 2 to 5): the world is red
//! through the service until then, and the commands are written to take these inputs. So are the rule codes of the
//! held cases (`refund-limit`, as phase 1's design names it, and `sale-back-dated`) and the staff's refund limit
//! (S$150.00). The GST rate is the country pack's (task 5c): its table `gst`, band `standard` (code SR), 9 % already;
//! the world changes it there, as a real business does, and defines no table of its own.

use super::{
    Account, AccountKind, Command, Item, Outcome, RULE_NO_NEGATIVE, Setup, account, below, moment,
    party, quantity, unit,
};
use crate::answer::{Line, Movement, ONE};
use crate::calendar::{Date, Instant, Zone};
use crate::rng::Rng;
use crate::valuation::Valuation;
use std::collections::BTreeMap;

pub(super) const PROFILE: &str = "shop-small";
const SHOP: &str = "LOC-BUGIS";
const STYLES: u32 = 20;
const SIZES: [u32; 10] = [36, 37, 38, 39, 40, 41, 42, 43, 44, 45];
/// The sizes that cost S$5.00 more.
const LARGE: u32 = 44;
/// Pairs of each size after a delivery.
const FULL: i64 = 4;
/// A style is delivered again when fewer pairs than this are left of it, across its sizes.
const REORDER_AT: i64 = 25;
const GST_PERCENT: i64 = 9;
/// The country pack's GST table and the band of its code SR.
const GST_TABLE: &str = "gst";
const GST_BAND: &str = "band:standard";
/// SIM-015: a made-up rate, from the eighth day, announced on the fifth.
const NEW_GST_PERCENT: i64 = 10;
const CHANGE_DAY: u32 = 8;
const ANNOUNCED_ON: u32 = 5;
/// The most a member of staff may refund without approval.
const REFUND_LIMIT: i64 = 15_000;
const RULE_REFUND_LIMIT: &str = "refund-limit";
const RULE_BACK_DATED: &str = "sale-back-dated";
const METHODS: [&str; 3] = ["CASH", "CARD-CLEARING", "PAYNOW-CLEARING"];

/// A payment method as `sale.record` takes it (M8, task 5a): the word, whose account is the business's setting
/// `sales.method.<word>`. The world's movement names the account.
pub(super) fn method_word(account: &str) -> &'static str {
    match account {
        "CASH" => "cash",
        "CARD-CLEARING" => "card",
        _ => "paynow",
    }
}
const CURRENCY: &str = "SGD";
/// The customers a sale may name (M8, task 6b): about one sale in four, from its own stream of the seed, so the money
/// and the stock are the same with them as without. P-ALICE-2 is Alice again, merged into P-ALICE from `MERGE_DAY` on,
/// once she has bought under it.
const CUSTOMERS: [&str; 4] = ["P-ALICE", "P-BEN", "P-CHUA", "P-ALICE-2"];
const DUPLICATE: &str = "P-ALICE-2";
const SURVIVOR: &str = "P-ALICE";
const MERGE_DAY: u32 = 5;
/// What the customers' stream adds to the seed.
const CUSTOMERS_STREAM: u64 = 0x6375_7374_6f6d_6572;

/// The planted cases, as the manifest names them.
pub const LAST_PAIR: &str = "the last pair sold twice";
pub const BACK_DATED: &str = "a back-dated sale";
pub const EXCHANGE: &str = "an exchange to a dearer size";
pub const REFUND_OVER_LIMIT: &str = "a refund over the limit";
pub const COUNT_MISSING: &str = "a count that finds a pair missing";
pub const RATE_CHANGE: &str = "a change of the GST rate";

pub(super) fn variant(style: u32, size: u32) -> String {
    format!("STY-{style:02}-{size}")
}

/// The style and the size of a variant.
pub(super) fn parts_of(code: &str) -> Result<(u32, u32), String> {
    let style = code.get(4..6).and_then(|s| s.parse().ok());
    let size = code.get(7..9).and_then(|s| s.parse().ok());
    style
        .zip(size)
        .ok_or_else(|| format!("{code} names no style and size"))
}

/// A variant's shelf price, GST included, in cents.
pub(super) fn price(style: u32, size: u32) -> i64 {
    4_000 + 500 * i64::from(style * 7 % 17) + if size >= LARGE { 500 } else { 0 }
}

/// A style's usual cost: 45 % of its smaller sizes' price, to the cent.
pub(super) fn usual_cost(style: u32) -> i64 {
    price(style, SIZES[0]) * 45 / 100
}

/// `n / d` rounded half away from zero, for `n` of zero or more and `d` above zero.
fn rounded(n: i64, d: i64) -> i64 {
    (n + d / 2) / d
}

/// The GST in a price that includes it.
pub(super) fn gst_in(gross: i64, percent: i64) -> i64 {
    rounded(gross * percent, 100 + percent)
}

/// Cents as `tql` takes money: 6000 is "60.00".
pub(super) fn money_text(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

pub(super) fn money(account: &str, cents: i64) -> Line {
    Line::money(account, CURRENCY, cents)
}

pub(super) fn input(name: &str, value: impl Into<String>) -> (String, String) {
    (name.to_string(), value.into())
}

pub(super) fn setup(zone: Zone, first_day: Date) -> Setup {
    let accounts: Vec<Account> = vec![
        account(SHOP, AccountKind::Quantity, Some("SHOP-BUGIS"), None, false),
        account("BND-SUPPLIERS", AccountKind::Boundary, None, None, true),
        account("BND-CUSTOMERS", AccountKind::Boundary, None, None, true),
        account("BND-ADJUST", AccountKind::Boundary, None, None, true),
        account("CASH", AccountKind::Money, None, Some(CURRENCY), true),
        account(
            "CARD-CLEARING",
            AccountKind::Money,
            None,
            Some(CURRENCY),
            true,
        ),
        account(
            "PAYNOW-CLEARING",
            AccountKind::Money,
            None,
            Some(CURRENCY),
            true,
        ),
        account("SALES", AccountKind::Money, None, Some(CURRENCY), true),
        account("GST-OUTPUT", AccountKind::Money, None, Some(CURRENCY), true),
        account("INVENTORY", AccountKind::Money, None, Some(CURRENCY), true),
        account("COGS", AccountKind::Money, None, Some(CURRENCY), true),
        account(
            "RECEIVED-NOT-BILLED",
            AccountKind::Money,
            None,
            Some(CURRENCY),
            true,
        ),
        account(
            "STOCK-LOSSES",
            AccountKind::Money,
            None,
            Some(CURRENCY),
            true,
        ),
    ];
    let items = (1..=STYLES)
        .map(|style| Item {
            code: format!("STY-{style:02}"),
            kind: String::from("good"),
            variants: SIZES.iter().map(|size| variant(style, *size)).collect(),
            values: Vec::new(),
        })
        .collect();
    Setup {
        profile: PROFILE.to_string(),
        zone,
        first_day,
        units: vec![
            unit("ROOT", None),
            unit("RETAIL", Some("ROOT")),
            unit("SHOP-BUGIS", Some("RETAIL")),
        ],
        accounts,
        items,
        parties: vec![
            party("P-SUPPLY", "supplier", &[]),
            party("P-ALICE", "customer", &[]),
            party("P-BEN", "customer", &[]),
            party("P-CHUA", "customer", &[]),
            party(DUPLICATE, "customer", &[]),
        ],
        opening: Vec::new(),
        fields: Vec::new(),
        tables: Vec::new(),
        calculations: Vec::new(),
        rules: Vec::new(),
    }
}

/// A line of a sale, as the key keeps it for its refund or exchange.
#[derive(Debug, Clone)]
struct SoldLine {
    code: String,
    pairs: i64,
    price: i64,
    tax: i64,
    cost: i64,
}

/// A recorded sale: its place in the script, how it was paid, its lines, its day; and whether anything of it has been
/// refunded or exchanged yet.
#[derive(Debug, Clone)]
struct Sold {
    index: usize,
    method: &'static str,
    lines: Vec<SoldLine>,
    date: Date,
    open: bool,
}

impl Sold {
    fn takings(&self) -> i64 {
        self.lines.iter().map(|line| line.pairs * line.price).sum()
    }
}

/// The lines of a sale (`sign` 1) or of their refund with restock (`sign` -1), paid by `method`. A line of nothing is
/// left out.
fn movement_of(lines: &[SoldLine], method: &str, sign: i64) -> Vec<Line> {
    let mut out = Vec::new();
    let (mut takings, mut tax, mut cost) = (0, 0, 0);
    for line in lines {
        out.push(quantity(SHOP, &line.code, -sign * line.pairs));
        out.push(quantity("BND-CUSTOMERS", &line.code, sign * line.pairs));
        takings += line.pairs * line.price;
        tax += line.tax;
        cost += line.cost;
    }
    out.extend([
        money(method, sign * takings),
        money("SALES", -sign * (takings - tax)),
        money("GST-OUTPUT", -sign * tax),
        money("COGS", sign * cost),
        money("INVENTORY", -sign * cost),
    ]);
    out.retain(|line| line.amount() != 0);
    out
}

fn sale_inputs(lines: &[SoldLine], method: &str) -> Vec<(String, String)> {
    sale_inputs_to(None, lines, method)
}

/// A sale's inputs, naming its customer if it has one.
fn sale_inputs_to(party: Option<&str>, lines: &[SoldLine], method: &str) -> Vec<(String, String)> {
    let mut inputs = vec![input("location", SHOP)];
    if let Some(party) = party {
        inputs.push(input("party", party));
    }
    for line in lines {
        inputs.push(input(
            "line",
            format!("{}:{}:{}:SR", line.code, line.pairs, money_text(line.price)),
        ));
    }
    let takings: i64 = lines.iter().map(|line| line.pairs * line.price).sum();
    inputs.push(input(
        "pay",
        format!("{}:{}", method_word(method), money_text(takings)),
    ));
    inputs
}

struct Shop<'a> {
    setup: &'a Setup,
    days: u32,
    rng: Rng,
    stock: Valuation,
    variants: Vec<String>,
    commands: Vec<Command>,
    sold: Vec<Sold>,
    /// The customers' own stream (task 6b), whether the duplicate has bought, and whether it is merged.
    customers: Rng,
    duplicate_bought: bool,
    merged: bool,
}

impl Shop<'_> {
    fn push(&mut self, command: Command) -> usize {
        self.commands.push(command);
        self.commands.len() - 1
    }

    fn call(
        at: Instant,
        actor: &str,
        name: &str,
        inputs: Vec<(String, String)>,
        lines: Vec<Line>,
    ) -> Command {
        let mut command = Command::call(at, actor, name, &[], Movement::new(lines));
        command.inputs = inputs;
        command
    }

    /// The GST rate of a day.
    fn percent_on(&self, date: Date) -> i64 {
        let change = self.setup.first_day.plus(i64::from(CHANGE_DAY) - 1);
        if self.days >= CHANGE_DAY && date >= change {
            NEW_GST_PERCENT
        } else {
            GST_PERCENT
        }
    }

    /// Lines of `(variant, pairs)` priced on `date` and costed out of `stock`.
    fn lines(
        stock: &mut Valuation,
        picks: &[(String, i64)],
        percent: i64,
    ) -> Result<Vec<SoldLine>, String> {
        picks
            .iter()
            .map(|(code, pairs)| {
                let (style, size) = parts_of(code)?;
                let price = price(style, size);
                Ok(SoldLine {
                    code: code.clone(),
                    pairs: *pairs,
                    price,
                    tax: gst_in(pairs * price, percent),
                    cost: stock.sell(code, pairs * ONE)?,
                })
            })
            .collect()
    }

    fn method(&mut self) -> &'static str {
        METHODS[usize::try_from(below(&mut self.rng, 3)).unwrap_or(0)]
    }

    /// A recorded sale of these pairs.
    fn sell(&mut self, at: Instant, picks: &[(String, i64)]) -> Result<(), String> {
        let date = self.setup.zone.date_of(at);
        let percent = self.percent_on(date);
        let lines = Self::lines(&mut self.stock, picks, percent)?;
        let method = self.method();
        let party = self.customer();
        let command = Self::call(
            at,
            "staff",
            "sale.record",
            sale_inputs_to(party, &lines, method),
            movement_of(&lines, method, 1),
        );
        let index = self.push(command);
        self.sold.push(Sold {
            index,
            method,
            lines,
            date,
            open: true,
        });
        Ok(())
    }

    /// The customer a sale names, if any (task 6b): one sale in four, from the customers' own stream; the duplicate
    /// no longer once merged.
    fn customer(&mut self) -> Option<&'static str> {
        if below(&mut self.customers, 4) != 0 {
            return None;
        }
        let named: Vec<&'static str> = CUSTOMERS
            .into_iter()
            .filter(|party| !(self.merged && *party == DUPLICATE))
            .collect();
        let party = *self.customers.pick(&named);
        self.duplicate_bought |= party == DUPLICATE;
        Some(party)
    }

    /// Before the doors open from `MERGE_DAY` on (task 6b): the duplicate customer merged into the survivor, once it
    /// has bought. A change of records: nothing moves.
    fn merge(&mut self, date: Date, day: u32) -> Result<(), String> {
        if self.merged || !self.duplicate_bought || day < MERGE_DAY {
            return Ok(());
        }
        let at = self.setup.zone.at(date, 7, 30, 0)?;
        let inputs = vec![input("survivor", SURVIVOR), input("duplicate", DUPLICATE)];
        self.push(Self::call(at, "owner", "party.merge", inputs, Vec::new()));
        self.merged = true;
        Ok(())
    }

    /// Before the doors open: a delivery of each style that runs low (every style on the first day).
    fn deliveries(&mut self, date: Date) -> Result<(), String> {
        for style in 1..=STYLES {
            let left: i64 = SIZES
                .iter()
                .map(|size| self.stock.on_hand(&variant(style, *size)))
                .sum();
            if left >= REORDER_AT * ONE {
                continue;
            }
            let cost = usual_cost(style) * (90 + below(&mut self.rng, 21)) / 100;
            let (mut lines, mut value) = (Vec::new(), 0);
            let mut inputs = vec![input("location", SHOP), input("supplier", "P-SUPPLY")];
            for size in SIZES {
                let code = variant(style, size);
                let pairs = FULL - self.stock.on_hand(&code) / ONE;
                if pairs <= 0 {
                    continue;
                }
                if self.stock.receive(&code, pairs * ONE, pairs * cost)? != 0 {
                    return Err(format!(
                        "{code} was below zero in {PROFILE}, which never sells what it lacks"
                    ));
                }
                lines.push(quantity("BND-SUPPLIERS", &code, -pairs));
                lines.push(quantity(SHOP, &code, pairs));
                inputs.push(input(
                    "line",
                    format!("{code}:{pairs}:{}", money_text(cost)),
                ));
                value += pairs * cost;
            }
            lines.push(money("INVENTORY", value));
            lines.push(money("RECEIVED-NOT-BILLED", -value));
            let at = self.setup.zone.at(date, 8, style, 0)?;
            self.push(Self::call(at, "staff", "stock.receive", inputs, lines));
        }
        Ok(())
    }

    /// An ordinary sale: one or two lines of what is on the shelf.
    fn ordinary_sale(&mut self, at: Instant) -> Result<(), String> {
        let on_shelf: Vec<String> = self
            .variants
            .iter()
            .filter(|code| self.stock.on_hand(code) > 0)
            .cloned()
            .collect();
        if on_shelf.is_empty() {
            return Ok(());
        }
        let mut codes = vec![self.rng.pick(&on_shelf).clone()];
        if on_shelf.len() > 1 && below(&mut self.rng, 4) == 0 {
            let second = self.rng.pick(&on_shelf).clone();
            if second != codes[0] {
                codes.push(second);
            }
        }
        let mut picks = Vec::new();
        for code in codes {
            let pairs = if self.stock.on_hand(&code) >= 2 * ONE && below(&mut self.rng, 5) == 0 {
                2
            } else {
                1
            };
            picks.push((code, pairs));
        }
        self.sell(at, &picks)
    }

    /// The open sales of days before `date` with a line that `fits`, as (sale, line).
    fn candidates(
        &self,
        date: Date,
        fits: impl Fn(&Sold, &SoldLine) -> bool,
    ) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for (s, sold) in self.sold.iter().enumerate() {
            if !sold.open || sold.date >= date {
                continue;
            }
            for (l, line) in sold.lines.iter().enumerate() {
                if fits(sold, line) {
                    found.push((s, l));
                }
            }
        }
        found
    }

    /// An ordinary refund: a one-pair line of an earlier day's sale, put back on the shelf at its sale's cost.
    fn refund(&mut self, at: Instant) -> Result<bool, String> {
        let date = self.setup.zone.date_of(at);
        let found = self.candidates(date, |_, line| {
            line.pairs == 1 && line.price <= REFUND_LIMIT
        });
        if found.is_empty() {
            return Ok(false);
        }
        let (s, l) = *self.rng.pick(&found);
        let sold = &mut self.sold[s];
        sold.open = false;
        let (line, method, index) = (sold.lines[l].clone(), sold.method, sold.index);
        if self
            .stock
            .restock(&line.code, line.pairs * ONE, line.cost)?
            != 0
        {
            return Err(format!("{} was below zero in {PROFILE}", line.code));
        }
        let mut inputs = vec![input("of", format!("@{index}"))];
        inputs.push(input(
            "line",
            format!("{}:{}:{}:SR", line.code, line.pairs, money_text(line.price)),
        ));
        inputs.push(input("restock", "true"));
        inputs.push(input(
            "pay",
            format!(
                "{}:{}",
                method_word(method),
                money_text(line.pairs * line.price)
            ),
        ));
        let lines = movement_of(std::slice::from_ref(&line), method, -1);
        self.push(Self::call(at, "staff", "refund.record", inputs, lines));
        Ok(true)
    }

    /// SIM-011: yesterday's sale entered today. Held for approval with its date; nothing changes.
    fn back_dated(&mut self, at: Instant) -> Result<bool, String> {
        let zone = self.setup.zone;
        let dated = zone.at(zone.date_of(at).plus(-1), 15, 0, 0)?;
        let Some(code) = self
            .variants
            .iter()
            .find(|code| self.stock.on_hand(code) > 0)
            .cloned()
        else {
            return Ok(false);
        };
        let lines = Self::lines(
            &mut self.stock.clone(),
            &[(code, 1)],
            self.percent_on(zone.date_of(dated)),
        )?;
        let method = self.method();
        let mut inputs = sale_inputs(&lines, method);
        inputs.push(input("effective_at", zone.text(dated)));
        let command = Self::call(
            at,
            "staff",
            "sale.record",
            inputs,
            movement_of(&lines, method, 1),
        )
        .planted(
            BACK_DATED,
            Outcome::Held {
                rule: RULE_BACK_DATED.to_string(),
            },
        );
        self.push(command);
        Ok(true)
    }

    /// SIM-010: the last pair of a variant sold at two tills at the same moment. One is recorded; the other is
    /// refused, naming the stock.
    fn last_pair(&mut self, at: Instant) -> Result<bool, String> {
        let last: Vec<String> = self
            .variants
            .iter()
            .filter(|code| self.stock.on_hand(code) == ONE)
            .cloned()
            .collect();
        if last.is_empty() {
            return Ok(false);
        }
        let code = self.rng.pick(&last).clone();
        self.sell(at, &[(code.clone(), 1)])?;
        let percent = self.percent_on(self.setup.zone.date_of(at));
        let lines = Self::lines(&mut self.stock.clone(), &[(code, 1)], percent)?;
        let method = self.method();
        let command = Self::call(
            at,
            "staff",
            "sale.record",
            sale_inputs(&lines, method),
            movement_of(&lines, method, 1),
        )
        .planted(LAST_PAIR, Outcome::refused(RULE_NO_NEGATIVE));
        self.push(command);
        Ok(true)
    }

    /// SIM-012: a pair of an earlier day's sale exchanged for the next size up, which is dearer. One event: the pair
    /// back at its sale's cost, the new one out at the average, and the difference paid.
    fn exchange(&mut self, at: Instant) -> Result<bool, String> {
        let date = self.setup.zone.date_of(at);
        let stock = &self.stock;
        let found = self.candidates(date, |_, line| {
            line.pairs == 1
                && parts_of(&line.code).is_ok_and(|(style, size)| {
                    size == LARGE - 1 && stock.on_hand(&variant(style, LARGE)) > 0
                })
        });
        if found.is_empty() {
            return Ok(false);
        }
        let (s, l) = *self.rng.pick(&found);
        let sold = &mut self.sold[s];
        sold.open = false;
        let (old, method, index) = (sold.lines[l].clone(), sold.method, sold.index);
        let (style, _) = parts_of(&old.code)?;
        if self.stock.restock(&old.code, ONE, old.cost)? != 0 {
            return Err(format!("{} was below zero in {PROFILE}", old.code));
        }
        let percent = self.percent_on(date);
        let new = Self::lines(&mut self.stock, &[(variant(style, LARGE), 1)], percent)?;
        let difference = new[0].price - old.price;
        let mut lines = movement_of(std::slice::from_ref(&old), method, -1);
        lines.extend(movement_of(&new, method, 1));
        let inputs = vec![
            input("of", format!("@{index}")),
            input("return", format!("{}:1", old.code)),
            input(
                "line",
                format!("{}:1:{}:SR", new[0].code, money_text(new[0].price)),
            ),
            input(
                "pay",
                format!("{}:{}", method_word(method), money_text(difference)),
            ),
        ];
        let command = Self::call(at, "staff", "exchange.record", inputs, lines)
            .planted(EXCHANGE, Outcome::Recorded);
        self.push(command);
        Ok(true)
    }

    /// SIM-015: the owner sets the new rate ahead of its day.
    fn rate_change(&mut self, at: Instant) -> Result<bool, String> {
        let from = self.setup.first_day.plus(i64::from(CHANGE_DAY) - 1);
        let inputs = vec![
            input("table", GST_TABLE),
            input("keys", GST_BAND),
            input("values", format!("rate:{NEW_GST_PERCENT}")),
            input("valid_from", from.to_string()),
        ];
        let command = Self::call(at, "owner", "raterow.set", inputs, Vec::new())
            .planted(RATE_CHANGE, Outcome::Recorded);
        self.push(command);
        Ok(true)
    }

    /// SIM-013: a whole earlier sale refunded, over the staff's limit. Held for approval; nothing changes.
    fn refund_over_limit(&mut self, at: Instant) -> Result<bool, String> {
        let date = self.setup.zone.date_of(at);
        let found: Vec<usize> = self
            .sold
            .iter()
            .enumerate()
            .filter(|(_, sold)| sold.open && sold.date < date && sold.takings() > REFUND_LIMIT)
            .map(|(s, _)| s)
            .collect();
        if found.is_empty() {
            return Ok(false);
        }
        let s = *self.rng.pick(&found);
        let sold = &mut self.sold[s];
        sold.open = false;
        let sold = sold.clone();
        let mut inputs = vec![input("of", format!("@{}", sold.index))];
        for line in &sold.lines {
            inputs.push(input(
                "line",
                format!("{}:{}:{}:SR", line.code, line.pairs, money_text(line.price)),
            ));
        }
        inputs.push(input("restock", "true"));
        inputs.push(input(
            "pay",
            format!(
                "{}:{}",
                method_word(sold.method),
                money_text(sold.takings())
            ),
        ));
        let command = Self::call(
            at,
            "staff",
            "refund.record",
            inputs,
            movement_of(&sold.lines, sold.method, -1),
        )
        .planted(
            REFUND_OVER_LIMIT,
            Outcome::Held {
                rule: RULE_REFUND_LIMIT.to_string(),
            },
        );
        self.push(command);
        Ok(true)
    }

    /// SIM-014: a count of one variant finds a pair fewer than the books. Opened and recorded by staff, posted by the
    /// owner (who needs no approval): the missing pair goes to stock losses at the average of the moment.
    fn count(&mut self, at: Instant) -> Result<bool, String> {
        let found: Vec<String> = self
            .variants
            .iter()
            .filter(|code| self.stock.on_hand(code) >= 2 * ONE)
            .cloned()
            .collect();
        if found.is_empty() {
            return Ok(false);
        }
        let code = self.rng.pick(&found).clone();
        let counted = self.stock.on_hand(&code) / ONE - 1;
        let open = self.push(Self::call(
            at,
            "staff",
            "stockcount.open",
            vec![input("location", SHOP)],
            Vec::new(),
        ));
        let reference = format!("@{open}");
        let inputs = vec![
            input("count", reference.clone()),
            input("line", format!("{code}:{counted}")),
        ];
        self.push(Self::call(
            Instant(at.0 + 1),
            "staff",
            "stockcount.record",
            inputs,
            Vec::new(),
        ));
        let cost = self.stock.sell(&code, ONE)?;
        let lines = vec![
            quantity(SHOP, &code, -1),
            quantity("BND-ADJUST", &code, 1),
            money("STOCK-LOSSES", cost),
            money("INVENTORY", -cost),
        ];
        let command = Self::call(
            Instant(at.0 + 2),
            "owner",
            "stockcount.post",
            vec![input("count", reference)],
            lines,
        )
        .planted(COUNT_MISSING, Outcome::Recorded);
        self.push(command);
        Ok(true)
    }
}

/// What a slot of the day that is not an ordinary sale holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extra {
    Refund,
    Plant(Plant),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Plant {
    BackDated,
    LastPair,
    Exchange,
    RateChange,
    RefundOverLimit,
    Count,
}

impl Plant {
    /// The first day it may happen.
    fn first_day(self) -> u32 {
        match self {
            Plant::BackDated => 2,
            Plant::LastPair => 3,
            Plant::Exchange => 4,
            Plant::RateChange => ANNOUNCED_ON,
            Plant::RefundOverLimit => 6,
            Plant::Count => 7,
        }
    }
}

/// The shop's days, as commands; the key's own valuation gives each sale, refund and count its cost.
pub(super) fn script(setup: &Setup, seed: u64, days: u32) -> Result<Vec<Command>, String> {
    let zone = setup.zone;
    let mut shop = Shop {
        setup,
        days,
        rng: Rng::new(seed),
        stock: Valuation::new(),
        variants: setup
            .items
            .iter()
            .flat_map(|item| item.variants.iter().cloned())
            .collect(),
        commands: Vec::new(),
        sold: Vec::new(),
        customers: Rng::new(seed.wrapping_add(CUSTOMERS_STREAM)),
        duplicate_bought: false,
        merged: false,
    };
    let mut waiting = vec![
        Plant::BackDated,
        Plant::LastPair,
        Plant::Exchange,
        Plant::RefundOverLimit,
        Plant::Count,
    ];
    if days >= CHANGE_DAY {
        waiting.insert(3, Plant::RateChange);
    }
    for day in 1..=days {
        let date = setup.first_day.plus(i64::from(day) - 1);
        shop.merge(date, day)?;
        shop.deliveries(date)?;
        let sales = 28 + below(&mut shop.rng, 5);
        let mut extras: Vec<Extra> = waiting
            .iter()
            .filter(|plant| plant.first_day() <= day)
            .map(|plant| Extra::Plant(*plant))
            .collect();
        if day >= 2 {
            extras.push(Extra::Refund);
        }
        let slots = sales + i64::try_from(extras.len()).unwrap_or(0);
        // the extras spread through the day, the rest of the slots ordinary sales
        let place = |k: usize| {
            (i64::try_from(k).unwrap_or(0) + 1) * slots
                / (i64::try_from(extras.len()).unwrap_or(0) + 1)
        };
        let mut next = 0;
        for slot in 0..slots {
            let at = moment(zone, date, slot, slots, &mut shop.rng)?;
            if next < extras.len() && slot == place(next) {
                let done = match extras[next] {
                    Extra::Refund => shop.refund(at)?,
                    Extra::Plant(plant) => {
                        let done = match plant {
                            Plant::BackDated => shop.back_dated(at)?,
                            Plant::LastPair => shop.last_pair(at)?,
                            Plant::Exchange => shop.exchange(at)?,
                            Plant::RateChange => shop.rate_change(at)?,
                            Plant::RefundOverLimit => shop.refund_over_limit(at)?,
                            Plant::Count => shop.count(at)?,
                        };
                        if done {
                            waiting.retain(|waits| *waits != plant);
                        }
                        done
                    }
                };
                next += 1;
                if done {
                    continue;
                }
            }
            shop.ordinary_sale(at)?;
        }
    }
    Ok(shop.commands)
}

/// A customer's figures in the key (task 6b, CUS-009): pairs bought, pairs given back, net in cents (after returns,
/// before GST), visits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Bought {
    pub bought: i64,
    pub returned: i64,
    pub net: i64,
    pub visits: i64,
}

/// The GST rate of a day of a world of `days` days from `first_day`.
fn percent_of(first_day: Date, days: u32, date: Date) -> i64 {
    if days >= CHANGE_DAY && date >= first_day.plus(i64::from(CHANGE_DAY) - 1) {
        NEW_GST_PERCENT
    } else {
        GST_PERCENT
    }
}

/// The figures of each customer, under its survivor, from the world's recorded commands as the documents keep them: a
/// sale's lines at its day's rate and one visit; a refund's line back at its sale's figures; an exchange's pair back at
/// its share of its sale's line (rounded half up, as the kernel shares a line) and its new pair at the exchange's day's
/// rate, no visit.
pub(super) fn purchases(
    setup: &Setup,
    days: u32,
    commands: &[Command],
) -> Result<BTreeMap<String, Bought>, String> {
    let zone = setup.zone;
    let percent = |command: &Command| percent_of(setup.first_day, days, zone.date_of(command.at));
    let named = |command: &Command, name: &str| -> Vec<String> {
        command
            .inputs
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
            .collect()
    };
    // a line "code:pairs:price[:tax code]" as (code, pairs, price in cents)
    let line_of = |line: &str| -> Result<(String, i64, i64), String> {
        let parts: Vec<&str> = line.split(':').collect();
        let cents = |text: &str| -> Option<i64> {
            let (whole, part) = text.split_once('.')?;
            Some(whole.parse::<i64>().ok()? * 100 + part.parse::<i64>().ok()?)
        };
        match parts.as_slice() {
            [code, pairs, price, ..] => Ok((
                (*code).to_string(),
                pairs
                    .parse()
                    .map_err(|_| format!("a line of {pairs} pairs"))?,
                cents(price).ok_or_else(|| format!("a price of {price}"))?,
            )),
            _ => Err(format!("the line {line} has no price")),
        }
    };
    let net_of = |pairs: i64, price: i64, percent: i64| {
        let total = pairs * price;
        total - gst_in(total, percent)
    };
    let sale_of = |command: &Command| -> Result<&Command, String> {
        let of = named(command, "of").into_iter().next().unwrap_or_default();
        commands
            .iter()
            .find(|c| c.key == of)
            .ok_or_else(|| format!("{} names no sale ({of})", command.key))
    };
    let mut by: BTreeMap<String, Bought> = BTreeMap::new();
    let mut survivor: BTreeMap<String, String> = BTreeMap::new();
    for command in commands.iter().filter(|c| c.expect == Outcome::Recorded) {
        match command.name.as_str() {
            "sale.record" => {
                let Some(party) = named(command, "party").into_iter().next() else {
                    continue;
                };
                let entry = by.entry(party).or_default();
                for line in named(command, "line") {
                    let (_, pairs, price) = line_of(&line)?;
                    entry.bought += pairs;
                    entry.net += net_of(pairs, price, percent(command));
                }
                entry.visits += 1;
            }
            "refund.record" => {
                let sale = sale_of(command)?;
                let Some(party) = named(sale, "party").into_iter().next() else {
                    continue;
                };
                let entry = by.entry(party).or_default();
                for line in named(command, "line") {
                    let (_, pairs, price) = line_of(&line)?;
                    entry.returned += pairs;
                    entry.net -= net_of(pairs, price, percent(sale));
                }
            }
            "exchange.record" => {
                let sale = sale_of(command)?;
                let Some(party) = named(sale, "party").into_iter().next() else {
                    continue;
                };
                let entry = by.entry(party).or_default();
                for back in named(command, "return") {
                    let (code, returned) = back
                        .split_once(':')
                        .and_then(|(code, n)| Some((code.to_string(), n.parse::<i64>().ok()?)))
                        .ok_or_else(|| format!("a return of {back}"))?;
                    let (pairs, price) = named(sale, "line")
                        .iter()
                        .map(|line| line_of(line))
                        .collect::<Result<Vec<_>, _>>()?
                        .into_iter()
                        .find(|(sold, _, _)| *sold == code)
                        .map(|(_, pairs, price)| (pairs, price))
                        .ok_or_else(|| {
                            format!("{} gives back {code}, not of its sale", command.key)
                        })?;
                    let total = pairs * price;
                    let tax = gst_in(total, percent(sale));
                    let share = |whole: i64| (2 * whole * returned + pairs) / (2 * pairs);
                    entry.returned += returned;
                    entry.net -= share(total) - share(tax);
                }
                for line in named(command, "line") {
                    let (_, pairs, price) = line_of(&line)?;
                    entry.bought += pairs;
                    entry.net += net_of(pairs, price, percent(command));
                }
            }
            "party.merge" => {
                let (Some(kept), Some(gone)) = (
                    named(command, "survivor").into_iter().next(),
                    named(command, "duplicate").into_iter().next(),
                ) else {
                    continue;
                };
                survivor.insert(gone, kept);
            }
            _ => {}
        }
    }
    let mut key: BTreeMap<String, Bought> = BTreeMap::new();
    for (party, figures) in by {
        let entry = key
            .entry(survivor.get(&party).cloned().unwrap_or(party))
            .or_default();
        entry.bought += figures.bought;
        entry.returned += figures.returned;
        entry.net += figures.net;
        entry.visits += figures.visits;
    }
    Ok(key)
}
