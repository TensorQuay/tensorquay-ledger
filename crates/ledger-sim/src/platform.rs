//! An online shop as its platform has it (milestone M8, tasks 10a and 10b: the world `shop-online`): products, orders, refunds and
//! payouts of some weeks, the files the shop would download at each week's end, and what a ledger that read those files must hold. The
//! key is worked out from the platform's records, never from a file or from the ledger. The same seed gives the same files.
//!
//! - **The files** have the platform's own columns: `products.csv`, `orders.csv` (thirty days back, the newest first, so each week's
//!   overlaps the last), `payouts.csv` (every movement of money so far), and `refunds.csv`, the shop's own list of what came back.
//! - **What goes wrong in it, as it does:** orders not paid, or paid a day later, or cancelled before and after the file was read; a
//!   line and a whole order at a discount; refunds with the goods back on the shelf and without; an order whose total doesn't add up;
//!   a product that is new in the third week; most articles without a SKU.
//! - **The day of a sale is the day it was paid.** Money is in cents, moments are minutes since the first day, on the shop's own clock.

use crate::answer::ONE;
use crate::calendar::Date;
use crate::rng::Rng;
use crate::valuation::Valuation;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const DAY: i64 = 24 * 60;
const WEEK: i64 = 7 * DAY;
/// When the files are downloaded: on the seventh day, half past eleven at night.
const DOWNLOADED: i64 = 6 * DAY + 23 * 60 + 30;
/// How far back a file of orders goes.
const BACK: i64 = 30 * DAY;

/// How large the shop is, and which one of them.
#[derive(Debug, Clone, Copy)]
pub struct Size {
    pub seed: u64,
    pub products: u32,
    pub weeks: u32,
    /// Orders a day, about.
    pub orders: u32,
    /// Registered for GST: 9 % stands inside every total.
    pub taxed: bool,
    /// It sells on when nothing is there, and the goods come later.
    pub oversells: bool,
}

#[derive(Debug, Clone)]
struct Article {
    /// What the ledger calls it: the platform's SKU, or the code it makes from the handle and the value.
    code: String,
    handle: String,
    title: String,
    /// The option's value; none for a product without options.
    value: Option<String>,
    sku: String,
    price: i64,
    cost: i64,
    opening: i64,
    /// The week its product was put into the shop, from 0.
    since: i64,
}

impl Article {
    /// As an order's line names it.
    fn words(&self) -> String {
        match &self.value {
            Some(value) => format!("{} - {value}", self.title),
            None => self.title.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct Line {
    article: usize,
    pieces: i64,
    discount: i64,
}

#[derive(Debug, Clone)]
struct Order {
    number: i64,
    made: i64,
    paid: Option<i64>,
    shipped: Option<i64>,
    cancelled: Option<i64>,
    lines: Vec<Line>,
    /// Off the whole order.
    code: i64,
    shipping: i64,
    /// The total is written a dollar too high.
    broken: bool,
    /// Money given back without goods, and when: the parcel was late.
    late: Option<(i64, i64)>,
}

/// Pieces of one line of an order that came back.
#[derive(Debug, Clone)]
struct Refund {
    order: usize,
    line: usize,
    pieces: i64,
    at: i64,
    amount: i64,
    restocked: bool,
}

/// Goods the shop bought: they are no part of the platform's files, and are entered by hand.
#[derive(Debug, Clone, Serialize)]
pub struct Delivery {
    pub sku: String,
    pub pieces: i64,
    pub unit_cost_minor: i64,
}

/// A week's end: the files, what came in by hand before them, and what the ledger must hold after them.
#[derive(Debug, Clone, Serialize)]
pub struct Week {
    #[serde(skip)]
    pub files: BTreeMap<String, String>,
    pub deliveries: Vec<Delivery>,
    /// Each account in cents, debits above zero.
    pub accounts: BTreeMap<String, i64>,
    /// Pieces on the shelf of every article that ever lay there.
    pub shelf: BTreeMap<String, i64>,
    /// What was sold, with its tax, by the day it was paid; what came back lowers the day it came back.
    pub sold_by_day: BTreeMap<String, i64>,
    /// Orders booked so far, and those of this week's file whose total doesn't add up.
    pub booked: usize,
    /// Of the booked ones, those that have no day of sending: a parcel sent in part, and one that was cancelled, never get one.
    pub not_shipped: usize,
    pub not_booked: Vec<String>,
    /// Orders of this week's file whose goods are on their way back: they are refused the first time, and booked the second.
    pub waits: Vec<String>,
    /// Orders of which money was given back without goods: a person is asked, until somebody answers.
    pub without_goods: Vec<String>,
    /// Orders the books never had, whose money stands in the payouts so far and doesn't come to nothing: a person is asked about them there too.
    pub paid_unbooked: Vec<String>,
}

/// Rounded half up; both above zero.
fn part(amount: i64, of: i64, by: i64) -> i64 {
    (2 * amount * of + by) / (2 * by)
}

fn money(minor: i64) -> String {
    let sign = if minor < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", minor.abs() / 100, minor.abs() % 100)
}

/// The platform's records.
#[derive(Debug, Clone)]
pub struct Platform {
    size: Size,
    articles: Vec<Article>,
    orders: Vec<Order>,
    refunds: Vec<Refund>,
    deliveries: Vec<Vec<(usize, i64, i64)>>,
}

const THINGS: [&str; 10] = [
    "Shirt", "Dress", "Skirt", "Scarf", "Belt", "Cap", "Sandal", "Tote", "Socks", "Jacket",
];
const MAKES: [&str; 8] = [
    "Linen", "Cotton", "Silk", "Canvas", "Wool", "Denim", "Straw", "Batik",
];
const SIZES: [&str; 6] = ["XS", "S", "M", "L", "XL", "XXL"];

impl Platform {
    /// A shop's weeks, made from its seed.
    pub fn new(size: Size) -> Self {
        let mut rng = Rng::new(size.seed);
        let mut pick = |from: i64, to: i64| -> i64 {
            from + i64::try_from(rng.below(u64::try_from(to - from + 1).unwrap_or(1))).unwrap_or(0)
        };
        let mut articles = Vec::new();
        for n in 0..size.products {
            let (thing, make) = (
                THINGS[(n % 10) as usize],
                MAKES[((n / 10 + n) % 8) as usize],
            );
            let title = format!("{make} {thing} {}", n + 1);
            let handle = title.to_lowercase().replace(' ', "-");
            let price = pick(15, 120) * 100 - 10;
            let cost = part(price, pick(25, 45), 100);
            // the last product comes in the third week; one in four has no sizes, one in five has SKUs of the platform's
            let since = if n + 1 == size.products && size.weeks > 2 {
                2
            } else {
                0
            };
            let sizes = if n % 4 == 3 { 0 } else { pick(3, 6) };
            for value in SIZES
                .iter()
                .take(usize::try_from(sizes).unwrap_or(0))
                .map(|size| Some((*size).to_string()))
                .chain((sizes == 0).then_some(None))
            {
                let made = match &value {
                    Some(value) => format!("{handle}-{value}").to_uppercase(),
                    None => handle.to_uppercase(),
                };
                let sku = if n % 5 == 0 {
                    format!(
                        "{}{:03}-{}",
                        make[..2].to_uppercase(),
                        n + 1,
                        value.as_deref().unwrap_or("0")
                    )
                } else {
                    String::new()
                };
                articles.push(Article {
                    code: if sku.is_empty() { made } else { sku.clone() },
                    handle: handle.clone(),
                    title: title.clone(),
                    value,
                    sku,
                    price,
                    cost,
                    opening: pick(3, 14),
                    since,
                });
            }
        }
        let mut platform = Self {
            size,
            articles,
            orders: Vec::new(),
            refunds: Vec::new(),
            deliveries: vec![Vec::new(); size.weeks as usize],
        };
        platform.trades(&mut pick);
        platform
    }

    /// The weeks as they went: who bought, what came back, what was bought in. Nothing is sold that isn't there: the platform counts too.
    fn trades(&mut self, pick: &mut impl FnMut(i64, i64) -> i64) {
        let mut there: Vec<i64> = (self.articles.iter())
            .map(|article| {
                if article.since == 0 {
                    article.opening
                } else {
                    0
                }
            })
            .collect();
        // what comes back to the shelf later, by the minute it does
        let mut back: BTreeMap<i64, Vec<(usize, i64)>> = BTreeMap::new();
        for day in 0..i64::from(self.size.weeks) * 7 {
            let week = day / 7;
            if day % 7 == 0 {
                for (n, article) in self.articles.iter().enumerate() {
                    if article.since == week && week > 0 {
                        there[n] = article.opening;
                    }
                }
                // on Monday morning the shop buys what runs short, at a price a little other than before
                if week > 0 {
                    let mut short: Vec<usize> = (0..there.len())
                        .filter(|n| there[*n] < 3 && self.articles[*n].since < week)
                        .collect();
                    short.sort_by_key(|n| there[*n]);
                    let below = short.iter().filter(|n| there[**n] < 0).count();
                    short.truncate(below.max(12));
                    for n in short {
                        let (pieces, cost) =
                            (pick(5, 15), part(self.articles[n].cost, pick(90, 115), 100));
                        let pieces = pieces + (-there[n]).max(0);
                        there[n] += pieces;
                        self.deliveries[usize::try_from(week).unwrap_or(0)].push((n, pieces, cost));
                    }
                }
            }
            for _ in 0..pick(
                i64::from(self.size.orders) * 7 / 10,
                i64::from(self.size.orders) * 13 / 10,
            ) {
                let made = day * DAY + pick(8 * 60, 22 * 60 + 50);
                let ready: Vec<i64> = back.range(..=made).map(|(at, _)| *at).collect();
                for at in ready {
                    for (article, pieces) in back.remove(&at).unwrap_or_default() {
                        there[article] += pieces;
                    }
                }
                self.one_order(made, &mut there, &mut back, pick);
            }
        }
        self.orders.sort_by_key(|order| order.made);
        // the numbers follow the time; a refund names its order by its place, so it moves along
        let mut place = vec![0; self.orders.len()];
        for (now, order) in self.orders.iter_mut().enumerate() {
            place[usize::try_from(order.number).unwrap_or(0)] = now;
            order.number = 1001 + i64::try_from(now).unwrap_or(0);
        }
        for refund in &mut self.refunds {
            refund.order = place[refund.order];
        }
        self.refunds
            .sort_by_key(|refund| (refund.at, refund.order, refund.line));
    }

    fn one_order(
        &mut self,
        made: i64,
        there: &mut [i64],
        back: &mut BTreeMap<i64, Vec<(usize, i64)>>,
        pick: &mut impl FnMut(i64, i64) -> i64,
    ) {
        let last = i64::try_from(self.articles.len()).unwrap_or(1) - 1;
        let mut lines: Vec<Line> = Vec::new();
        for _ in 0..pick(1, 3) {
            let article = usize::try_from(pick(0, last)).unwrap_or(0);
            let pieces = if pick(1, 5) == 1 { 2 } else { 1 };
            let there_is = there[article] >= pieces
                || (self.size.oversells && self.articles[article].since * WEEK <= made);
            if !there_is || lines.iter().any(|line| line.article == article) {
                continue;
            }
            there[article] -= pieces;
            let whole = self.articles[article].price * pieces;
            let discount = if pick(1, 10) == 1 {
                part(whole, 10, 100)
            } else {
                0
            };
            lines.push(Line {
                article,
                pieces,
                discount,
            });
        }
        if lines.is_empty() {
            return;
        }
        let place = self.orders.len();
        let sum: i64 = (lines.iter())
            .map(|line| self.articles[line.article].price * line.pieces - line.discount)
            .sum();
        let code = if pick(1, 12) == 1 && sum > 2_000 {
            500
        } else {
            0
        };
        let mut order = Order {
            number: i64::try_from(place).unwrap_or(0),
            made,
            paid: Some(made + pick(1, 3)),
            shipped: None,
            cancelled: None,
            code,
            shipping: if sum - code < 8_000 { 500 } else { 0 },
            broken: false,
            late: None,
            lines,
        };
        let morning = (made / DAY + 1) * DAY + 9 * 60 + pick(0, 90);
        // two on each Sunday evening are there for the file that is downloaded that night: one is paid only the next morning, the other
        // is given back then
        let evening = |minute: i64| minute % WEEK > 6 * DAY + 18 * 60;
        let of_tonight = (self.orders.iter())
            .filter(|one| evening(one.made) && one.made / WEEK == made / WEEK)
            .count();
        match pick(1, 100) {
            _ if evening(made) && of_tonight == 0 => order.paid = Some(morning),
            _ if evening(made) && of_tonight == 1 => order.cancelled = Some(morning),
            // never paid: cancelled two days later, and the goods are free again
            1..=4 => {
                order.paid = None;
                order.cancelled = Some(morning + DAY);
            }
            // paid the next morning
            5..=8 => order.paid = Some(morning),
            // thought better of it the same evening, or the next morning: all of it back, nothing was sent
            9..=12 => {
                order.cancelled = Some(if pick(0, 1) == 0 { made + 45 } else { morning });
            }
            // the first of the second week that nothing else happened to is written wrong
            _ if made > WEEK && !self.orders.iter().any(|one| one.broken) => order.broken = true,
            // and of the next five dollars are given back for a late parcel, without any goods
            _ if made > WEEK && !self.orders.iter().any(|one| one.late.is_some()) => {
                order.late = Some((morning + 3 * DAY, 500));
            }
            _ => {}
        }
        if let Some(at) = order.cancelled {
            let goods = order.lines.iter().map(|line| (line.article, line.pieces));
            back.entry(at).or_default().extend(goods);
        } else {
            let paid = order.paid.unwrap_or(made);
            let sent = (paid / DAY + 1) * DAY + 17 * 60;
            order.shipped = Some(if pick(1, 5) == 1 {
                sent + 2 * DAY
            } else {
                sent
            });
            // a line sent back, whole; where the order had a code its share is another sum, so not there. With tax, only an order's one
            // line: its tax is then the order's own, and no cent of a share is guessed
            let alone = order.lines.len() == 1 && order.shipping == 0;
            let whole = order.code == 0 && !order.broken && order.late.is_none();
            if whole && (alone || !self.size.taxed) && pick(1, 100) <= 8 {
                let line =
                    usize::try_from(pick(0, i64::try_from(order.lines.len()).unwrap_or(1) - 1))
                        .unwrap_or(0);
                let sold = &order.lines[line];
                let (at, restocked) = (sent + pick(4, 8) * DAY - 60, pick(1, 4) != 1);
                // one of two may come back alone, where no discount has to be shared out
                let one =
                    sold.pieces > 1 && sold.discount == 0 && !self.size.taxed && pick(0, 1) == 0;
                let pieces = if one { 1 } else { sold.pieces };
                if restocked {
                    back.entry(at).or_default().push((sold.article, pieces));
                }
                self.refunds.push(Refund {
                    order: place,
                    line,
                    pieces,
                    at,
                    amount: self.articles[sold.article].price * pieces - sold.discount,
                    restocked,
                });
            }
        }
        self.orders.push(order);
    }

    /// What an order comes to, and the tax inside it, as the platform charged it.
    fn total(&self, order: &Order) -> (i64, i64) {
        let goods: i64 = (order.lines.iter())
            .map(|line| self.articles[line.article].price * line.pieces - line.discount)
            .sum();
        let total = goods - order.code + order.shipping;
        if !self.size.taxed {
            return (total, 0);
        }
        // the platform rounds each line and the shipping by itself and adds up: now and then a cent beside nine of a hundred and nine
        let lines = order.lines.iter().map(|line| {
            part(
                self.articles[line.article].price * line.pieces - line.discount,
                9,
                109,
            )
        });
        let tax = if order.code > 0 {
            part(total, 9, 109)
        } else {
            lines.sum::<i64>() + part(order.shipping, 9, 109)
        };
        (total, tax)
    }

    /// Each week's end: the files as they were downloaded, and the key after them.
    pub fn weeks(&self) -> Result<Vec<Week>, String> {
        let first = Date::new(2026, 8, 3)?;
        let day = |minute: i64| first.plus(minute.div_euclid(DAY)).to_string();
        let mut books = Books::default();
        let mut found = Vec::new();
        for week in 0..i64::from(self.size.weeks) {
            let now = week * WEEK + DOWNLOADED;
            let mut files = BTreeMap::new();
            let new = |article: &Article| article.since == week;
            if self.articles.iter().any(new) {
                files.insert("products.csv".to_string(), self.products_file(week, &books));
                for article in self.articles.iter().filter(|article| new(article)) {
                    books.opens(article)?;
                }
            }
            let bought = &self.deliveries[usize::try_from(week).unwrap_or(0)];
            for (article, pieces, cost) in bought {
                books.receives(&self.articles[*article].code, *pieces, *cost)?;
            }
            // the newest first, as the platform lists them: the ledger books them in that order, so the average cost goes by it too
            let mut listed: Vec<usize> = (0..self.orders.len())
                .filter(|n| self.orders[*n].made <= now && self.orders[*n].made > now - BACK)
                .collect();
            listed.reverse();
            files.insert(
                "orders.csv".to_string(),
                self.orders_file(&listed, now, &day),
            );
            let mut asked = Vec::new();
            let mut short = Vec::new();
            for n in listed {
                match self.reads(n, now, &day, &mut books)? {
                    Read::Asked => asked.push(format!("#{}", self.orders[n].number)),
                    Read::Short => short.push(n),
                    Read::Done => {}
                }
            }
            let waits = (short.iter())
                .map(|n| format!("#{}", self.orders[*n].number))
                .collect();
            // a list with nothing on it is no file
            if self.refunds.iter().any(|refund| refund.at <= now) {
                files.insert("refunds.csv".to_string(), self.refunds_file(now, &day));
            }
            // what somebody sent back may have been sold again before the file was read: that order stands above it, and is booked when the
            // file is brought in a second time, after the refunds. Those of it that sold the same goods wait for them too
            let mut late = Vec::new();
            for (n, refund) in self.refunds.iter().enumerate() {
                if refund.at <= now && !books.returned.contains(&n) {
                    if books.sales.contains_key(&refund.order) {
                        books.returned.insert(n);
                        self.comes_back(refund, &day, &mut books)?;
                    } else {
                        late.push(n);
                    }
                }
            }
            for n in short {
                if !matches!(self.reads(n, now, &day, &mut books)?, Read::Done) {
                    return Err(format!(
                        "#{} is short of goods the second time too",
                        self.orders[n].number
                    ));
                }
            }
            for n in late {
                books.returned.insert(n);
                self.comes_back(&self.refunds[n], &day, &mut books)?;
            }
            let (payouts, paid_unbooked) = self.payouts_file(now, &day, &mut books);
            files.insert("payouts.csv".to_string(), payouts);
            let mut accounts = books.accounts.clone();
            let worth = |article: &Article| books.goods.value(&article.code);
            accounts.insert("INVENTORY".into(), self.articles.iter().map(worth).sum());
            found.push(Week {
                files,
                deliveries: (bought.iter())
                    .map(|(article, pieces, cost)| Delivery {
                        sku: self.articles[*article].code.clone(),
                        pieces: *pieces,
                        unit_cost_minor: *cost,
                    })
                    .collect(),
                accounts,
                shelf: (self.articles.iter())
                    .filter(|article| article.since <= week)
                    .map(|article| {
                        (
                            article.code.clone(),
                            books.goods.on_hand(&article.code) / ONE,
                        )
                    })
                    .collect(),
                sold_by_day: books.by_day.clone(),
                booked: books.sales.len(),
                not_shipped: (books.sales.keys())
                    .filter(|n| self.orders[**n].shipped.is_none_or(|at| at > now))
                    .count(),
                not_booked: asked,
                waits,
                paid_unbooked,
                without_goods: (self.orders.iter())
                    .filter(|order| order.late.is_some_and(|(at, _)| at <= now))
                    .map(|order| format!("#{}", order.number))
                    .collect(),
            });
        }
        Ok(found)
    }

    /// What a ledger does with one order of the file.
    fn reads(
        &self,
        n: usize,
        now: i64,
        day: &impl Fn(i64) -> String,
        books: &mut Books,
    ) -> Result<Read, String> {
        let order = &self.orders[n];
        let (total, tax) = self.total(order);
        let Some(paid) = order.paid.filter(|at| *at <= now) else {
            return Ok(Read::Done);
        };
        let cancelled = order.cancelled.filter(|at| *at <= now);
        if let Some(at) = cancelled {
            // known since last week, and all of it given back since; never booked, it stays so
            if let Some(costs) = books.sales.get(&n).cloned()
                && books.undone.insert(n)
            {
                books.moves(&day(at), -total, -tax);
                for (line, cost) in order.lines.iter().zip(costs) {
                    books.restocks(&self.articles[line.article].code, line.pieces, cost)?;
                }
            }
            return Ok(Read::Done);
        }
        if order.broken {
            return Ok(Read::Asked);
        }
        if books.sales.contains_key(&n) {
            return Ok(Read::Done);
        }
        let enough = |line: &Line| {
            self.size.oversells
                || books.goods.on_hand(&self.articles[line.article].code) >= line.pieces * ONE
        };
        if !order.lines.iter().all(enough) {
            return Ok(Read::Short);
        }
        books.moves(&day(paid), total, tax);
        let mut costs = Vec::new();
        for line in &order.lines {
            let cost = (books.goods).sell(&self.articles[line.article].code, line.pieces * ONE)?;
            books.add("COGS", cost);
            costs.push(cost);
        }
        books.sales.insert(n, costs);
        Ok(Read::Done)
    }

    fn comes_back(
        &self,
        refund: &Refund,
        day: &impl Fn(i64) -> String,
        books: &mut Books,
    ) -> Result<(), String> {
        let line = &self.orders[refund.order].lines[refund.line];
        let tax = if self.size.taxed {
            part(refund.amount, 9, 109)
        } else {
            0
        };
        books.moves(&day(refund.at), -refund.amount, -tax);
        if refund.restocked {
            let cost = books
                .sales
                .get(&refund.order)
                .and_then(|costs| costs.get(refund.line));
            let cost = *cost.ok_or("a refund of an order that was not booked")?;
            let cost = part(cost, refund.pieces, line.pieces);
            books.restocks(&self.articles[line.article].code, refund.pieces, cost)?;
        }
        Ok(())
    }

    fn products_file(&self, week: i64, books: &Books) -> String {
        let mut rows = vec![String::from(
            "Title,URL handle,Description,Vendor,Option1 name,Option1 value,SKU,Barcodes,Price,Cost per item,Inventory quantity,Product image URL,Image position,Gift card,Status",
        )];
        let mut before = "";
        for article in self.articles.iter().filter(|article| article.since <= week) {
            let first = article.handle != before;
            before = &article.handle;
            let of_the_first = |text: &str| {
                if first {
                    text.to_string()
                } else {
                    String::new()
                }
            };
            let (option, value) = match &article.value {
                Some(value) => ("Size", value.as_str()),
                None => ("Title", "Default Title"),
            };
            rows.push(
                [
                    of_the_first(&article.title),
                    article.handle.clone(),
                    of_the_first("As worn"),
                    of_the_first("Bugis & Co"),
                    of_the_first(option),
                    value.to_string(),
                    article.sku.clone(),
                    String::new(),
                    money(article.price),
                    money(article.cost),
                    // what is new is counted; what was there says what is there today
                    if article.since == week {
                        article.opening
                    } else {
                        books.goods.on_hand(&article.code) / ONE
                    }
                    .to_string(),
                    of_the_first("https://shop.example/picture.jpg"),
                    of_the_first("1"),
                    of_the_first("false"),
                    of_the_first("active"),
                ]
                .join(","),
            );
        }
        rows.join("\n") + "\n"
    }

    fn orders_file(&self, listed: &[usize], now: i64, day: &impl Fn(i64) -> String) -> String {
        let at = |minute: i64| {
            format!(
                "{} {:02}:{:02}:00 +0800",
                day(minute),
                minute % DAY / 60,
                minute % 60
            )
        };
        let past = |moment: Option<i64>| moment.filter(|at| *at <= now);
        let mut rows = vec![String::from(
            "Name,Email,Financial Status,Paid at,Fulfillment Status,Fulfilled at,Currency,Subtotal,Shipping,Taxes,Total,Created at,Lineitem quantity,Lineitem name,Lineitem price,Lineitem sku,Lineitem taxable,Lineitem discount,Payment Method,Refunded Amount,Cancelled at,Id",
        )];
        for n in listed {
            let order = &self.orders[*n];
            let (total, tax) = self.total(order);
            let (paid, sent, cancelled) =
                (past(order.paid), past(order.shipped), past(order.cancelled));
            let late = order
                .late
                .filter(|(at, _)| *at <= now)
                .map_or(0, |(_, amount)| amount);
            let given: i64 = match (cancelled, paid) {
                (Some(_), Some(_)) => total,
                _ => {
                    late + (self.refunds.iter())
                        .filter(|refund| refund.order == *n && refund.at <= now)
                        .map(|refund| refund.amount)
                        .sum::<i64>()
                }
            };
            // a parcel in two parts is on its way for two days
            let begun = order
                .shipped
                .is_some_and(|at| at > now && at - 2 * DAY <= now)
                && order.lines.len() > 1;
            let state = match (sent, begun, order.number % 2) {
                (Some(_), ..) => "fulfilled",
                (None, true, _) => "partial",
                (None, false, 0) => "unfulfilled",
                _ => "",
            };
            let status = match (paid, cancelled) {
                (None, Some(_)) => "voided",
                (None, None) => "pending",
                (Some(_), _) if given == total => "refunded",
                (Some(_), _) if given > 0 => "partially_refunded",
                _ => "paid",
            };
            for (place, line) in order.lines.iter().enumerate() {
                let article = &self.articles[line.article];
                let of_the_order = |text: String| if place == 0 { text } else { String::new() };
                let when = |moment: Option<i64>| of_the_order(moment.map(at).unwrap_or_default());
                rows.push(
                    [
                        format!("#{}", order.number),
                        format!("buyer{}@buyer.example", order.number % 97),
                        of_the_order(status.into()),
                        when(paid),
                        of_the_order(state.into()),
                        when(sent),
                        of_the_order("SGD".into()),
                        of_the_order(money(total - order.shipping)),
                        of_the_order(money(order.shipping)),
                        of_the_order(money(tax)),
                        of_the_order(money(total + if order.broken { 100 } else { 0 })),
                        at(order.made),
                        line.pieces.to_string(),
                        article.words(),
                        money(article.price),
                        article.sku.clone(),
                        "true".into(),
                        money(line.discount),
                        of_the_order("Shop Payments".into()),
                        of_the_order(money(given)),
                        when(cancelled),
                        of_the_order((5_120_000_000_000 + order.number).to_string()),
                    ]
                    .join(","),
                );
            }
        }
        rows.join("\n") + "\n"
    }

    /// The shop's own list of what came back, all of it so far.
    fn refunds_file(&self, now: i64, day: &impl Fn(i64) -> String) -> String {
        let mut rows = vec![String::from(
            "refund,order,refunded_at,sku,quantity,restock,method,amount",
        )];
        for (n, refund) in self
            .refunds
            .iter()
            .enumerate()
            .filter(|(_, refund)| refund.at <= now)
        {
            let order = &self.orders[refund.order];
            let line = &order.lines[refund.line];
            rows.push(format!(
                "R{},#{},{} {:02}:{:02}:00 +0800,{},{},{},card,{}",
                n + 1,
                order.number,
                day(refund.at),
                refund.at % DAY / 60,
                refund.at % 60,
                self.articles[line.article].code,
                refund.pieces,
                if refund.restocked { "yes" } else { "no" },
                money(refund.amount)
            ));
        }
        rows.join("\n") + "\n"
    }

    /// Every movement of money so far. What moved in one week reaches the bank on the Wednesday after it, as one payout.
    fn payouts_file(
        &self,
        now: i64,
        day: &impl Fn(i64) -> String,
        books: &mut Books,
    ) -> (String, Vec<String>) {
        // when, what, whose, how much, the platform's fee
        let mut moved: Vec<(i64, &str, i64, i64, i64)> = Vec::new();
        for order in &self.orders {
            let (total, _) = self.total(order);
            if let Some(at) = order.paid {
                moved.push((
                    at,
                    "charge",
                    order.number,
                    total,
                    part(total, 34, 1000) + 50,
                ));
                if let Some(at) = order.cancelled {
                    moved.push((at, "refund", order.number, -total, 0));
                }
            }
        }
        for order in &self.orders {
            if let Some((at, amount)) = order.late {
                moved.push((at, "refund", order.number, -amount, 0));
            }
        }
        for refund in &self.refunds {
            moved.push((
                refund.at,
                "refund",
                self.orders[refund.order].number,
                -refund.amount,
                0,
            ));
        }
        moved.retain(|one| one.0 <= now);
        moved.sort_unstable();
        let mut rows = vec![String::from(
            "Transaction Date,Type,Order,Payout Status,Payout Date,Payout ID,Amount,Fee,Net,Currency",
        )];
        let mut paid_out = BTreeSet::new();
        let mut came: BTreeMap<i64, i64> = BTreeMap::new();
        for (at, kind, order, amount, fee) in moved {
            let week = at.div_euclid(WEEK);
            let bank = (week + 1) * WEEK + 2 * DAY + 6 * 60;
            let there = bank <= now;
            rows.push(format!(
                "{} {:02}:{:02}:00 +0800,{kind},#{order},{},{},{},{},{},{},SGD",
                day(at),
                at % DAY / 60,
                at % 60,
                if there { "paid" } else { "pending" },
                if there { day(bank) } else { String::new() },
                if there {
                    (90_000_001 + week).to_string()
                } else {
                    String::new()
                },
                money(amount),
                money(fee),
                money(amount - fee)
            ));
            if there {
                *came.entry(order).or_default() += amount;
            }
            if there && !books.paid_out.contains(&week) {
                paid_out.insert(week);
                books.add("PLATFORM-CLEARING", -amount);
                books.add("FEES", fee);
                books.add("BANK", amount - fee);
            }
        }
        books.paid_out.extend(paid_out);
        let never_booked = |number: i64| {
            let place = self.orders.iter().position(|order| order.number == number);
            place.is_some_and(|place| !books.sales.contains_key(&place))
        };
        let unbooked = (came.iter())
            .filter(|(number, came)| **came != 0 && never_booked(**number))
            .map(|(number, _)| format!("#{number}"))
            .collect();
        (rows.join("\n") + "\n", unbooked)
    }
}

/// What becomes of an order of the file.
enum Read {
    /// Booked, given back, or nothing to do.
    Done,
    /// Its total doesn't add up: a person is asked.
    Asked,
    /// Its goods aren't there yet.
    Short,
}

/// The key as it goes from week to week.
#[derive(Debug, Default)]
struct Books {
    goods: Valuation,
    accounts: BTreeMap<String, i64>,
    by_day: BTreeMap<String, i64>,
    /// The orders booked, by their place, with what each line's goods cost.
    sales: BTreeMap<usize, Vec<i64>>,
    undone: BTreeSet<usize>,
    returned: BTreeSet<usize>,
    paid_out: BTreeSet<i64>,
}

impl Books {
    fn add(&mut self, account: &str, minor: i64) {
        *self.accounts.entry(account.to_string()).or_default() += minor;
    }

    /// Money for goods, or back: from the platform, to sales and the tax.
    fn moves(&mut self, day: &str, total: i64, tax: i64) {
        self.add("PLATFORM-CLEARING", total);
        self.add("SALES", tax - total);
        self.add("GST-OUTPUT", -tax);
        *self.by_day.entry(day.to_string()).or_default() += total;
    }

    fn opens(&mut self, article: &Article) -> Result<(), String> {
        (self.goods).receive(
            &article.code,
            article.opening * ONE,
            article.opening * article.cost,
        )?;
        self.add("OPENING", -article.opening * article.cost);
        Ok(())
    }

    fn receives(&mut self, code: &str, pieces: i64, cost: i64) -> Result<(), String> {
        let late = self.goods.receive(code, pieces * ONE, pieces * cost)?;
        self.add("COGS", late);
        self.add("RECEIVED-NOT-BILLED", -pieces * cost);
        Ok(())
    }

    fn restocks(&mut self, code: &str, pieces: i64, cost: i64) -> Result<(), String> {
        let late = self.goods.restock(code, pieces * ONE, cost)?;
        self.add("COGS", late - cost);
        Ok(())
    }
}
