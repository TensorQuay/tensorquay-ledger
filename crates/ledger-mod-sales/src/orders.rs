//! The import of a platform's orders (milestone M8, task 9a; design `m8-shop-track.md`, section 27). The rows of one order
//! stand under one name; together they become one `sale.record`, with the platform's own total, tax and shipping. An order the
//! books know is never booked twice: it is given back when it was cancelled since, marked when it was shipped, and any other
//! change is shown and not booked.

use crate::cells::{Cells, Stop, fault};
use ledger_api::{ErrorBody, ErrorCode};
use ledger_gate::module::cells::{cents, money, time, units_of, units_said, value_of_line};
use ledger_gate::module::{
    Boxed, ImportColumns, ImportGroup, ImportGroupPlan, ImportKind, ImportMapping, ImportTarget,
    InputKind, RowCommand, RowPlan, database, plain_word,
};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const KIND: ImportKind = ImportKind {
    kind: "orders",
    command: "sale.record",
    record: "sale",
    key_target: Some("order_id"),
    update: None,
    synonyms: &[
        ("order", &["name", "order name", "order number"]),
        ("order_id", &["id"]),
        ("created_at", &["created at"]),
        ("paid_at", &["paid at"]),
        ("refunded", &["refunded amount"]),
        ("status", &["financial status"]),
        ("cancelled_at", &["cancelled at"]),
        ("fulfilment", &["fulfillment status", "fulfilment status"]),
        ("fulfilled_at", &["fulfilled at"]),
        ("currency", &["currency"]),
        ("subtotal", &["subtotal"]),
        ("shipping", &["shipping"]),
        ("taxes", &["taxes"]),
        ("total", &["total"]),
        ("paid_by", &["payment method"]),
        ("sku", &["lineitem sku"]),
        ("item_id", &["lineitem variant id", "variant id"]),
        ("item_words", &["lineitem name"]),
        ("quantity", &["lineitem quantity"]),
        ("unit_price", &["lineitem price"]),
        ("line_discount", &["lineitem discount"]),
        ("taxable", &["lineitem taxable"]),
    ],
    group_by: Some("order"),
    outside_by: &[],
    open: Some(METHOD),
    keyed: true,
    // each buyer's name, address, phone and e-mail stand in the platform's file
    personal: true,
};

const METHOD: &str = "method.";

/// A platform's word as a name the mapping can hold: `Shop Payments` is `shop-payments`. It is compared without what divides it.
fn as_name(word: &str) -> String {
    let words: Vec<String> = word
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    words.join("-")
}

/// Where a line keeps what the file calls an article nobody has named yet. No field has a blank in its name.
const UNKNOWN: &str = "unknown article";
/// Where it keeps that its article is an answer given after the order was booked: the books have what an earlier answer said.
const LATER: &str = "answered later";
/// Where it keeps which of its words stand for several things, to be remembered with the order.
const MANY: &str = "words of many";

/// What the database is asked about the articles of a file: its columns, numbered from 1; and of a page, its rows.
fn items_asked(batch: &str, mapping: &ImportMapping, groups: Option<&[ImportGroup]>) -> Value {
    let mut asked = json!({"batch": batch, "source": mapping.fixed.get("source")});
    for (column, field) in &mapping.columns {
        if [
            "order",
            "order_id",
            "item_id",
            "sku",
            "item_words",
            "quantity",
            "unit_price",
        ]
        .contains(&field.as_str())
        {
            asked[field.as_str()] = json!(column);
        }
    }
    if let Some(groups) = groups {
        let rows: Vec<i64> = groups
            .iter()
            .flat_map(|group| group.rows.iter().map(|(row, _)| *row))
            .collect();
        asked["rows"] = json!(rows);
    }
    asked
}

/// The groups with each line's SKU the business's own: found by the platform's id, by the SKU or by the words; else what the file
/// calls it, and no SKU.
fn with_articles(groups: &[ImportGroup], found: &Map<String, Value>) -> Vec<ImportGroup> {
    let mut groups = groups.to_vec();
    for (row, values) in groups.iter_mut().flat_map(|group| group.rows.iter_mut()) {
        let Some(article) = found.get(&row.to_string()) else {
            continue;
        };
        if article["later"] == true {
            values.insert(LATER.into(), String::new());
        }
        if article["many"].is_array() {
            values.insert(MANY.into(), article["many"].to_string());
        }
        match article["ours"].as_str() {
            Some(ours) => {
                values.insert("sku".into(), ours.into());
            }
            None => {
                values.remove("sku");
                values.insert(
                    UNKNOWN.into(),
                    article["said"].as_str().unwrap_or_default().into(),
                );
            }
        }
    }
    groups
}

/// Values of the whole file: a column can't give them.
const OF_THE_FILE: [&str; 8] = [
    "source",
    "location",
    "tax_code",
    "shipping_tax_code",
    "untaxed_tax_code",
    "export_tax_code",
    "prices_include_tax",
    "reversed",
];

fn target(field: &str, kind: InputKind, required: bool, choices: &[&str]) -> ImportTarget {
    ImportTarget {
        field: field.into(),
        kind,
        required,
        choices: choices.iter().map(ToString::to_string).collect(),
        custom: false,
        within: None,
    }
}

fn fields() -> Vec<ImportTarget> {
    use InputKind::{Choice, Code, Decimal, Flag, Text};
    vec![
        target("order", Text, true, &[]),
        target("order_id", Text, true, &[]),
        target("created_at", Text, true, &[]),
        target("paid_at", Text, false, &[]),
        target("status", Text, true, &[]),
        target("cancelled_at", Text, false, &[]),
        target("refunded", Decimal, false, &[]),
        target("fulfilment", Text, false, &[]),
        target("fulfilled_at", Text, false, &[]),
        target("currency", Text, true, &[]),
        target("subtotal", Decimal, true, &[]),
        target("shipping", Decimal, false, &[]),
        target("taxes", Decimal, true, &[]),
        target("total", Decimal, true, &[]),
        target("paid_by", Text, true, &[]),
        // what was sold, by the shop's own SKU, by the platform's id or by its words: one of the three (M8, section 31)
        target("sku", Text, false, &[]),
        target("item_id", Text, false, &[]),
        target("item_words", Text, false, &[]),
        target("quantity", Decimal, true, &[]),
        target("unit_price", Decimal, true, &[]),
        target("line_discount", Decimal, false, &[]),
        target("taxable", Flag, false, &[]),
        target("party", Code, false, &[]),
        target("source", Text, true, &[]),
        target("location", Code, true, &[]),
        // left out by a business that isn't registered for tax; a registered one is told at each order (M8, section 26)
        target("tax_code", Code, false, &[]),
        target("shipping_tax_code", Code, false, &[]),
        target("untaxed_tax_code", Code, false, &[]),
        target("export_tax_code", Code, false, &[]),
        target("prices_include_tax", Flag, false, &[]),
        target("reversed", Choice, false, &["skip", "again"]),
    ]
}

/// Whether a spreadsheet rounded an order's id: `5.12E+12` for all that begin alike. The platform's are thirteen digits.
fn rounded(id: &str) -> bool {
    id.split_once("E+").is_some_and(|(digits, power)| {
        !power.is_empty()
            && power.chars().all(|c| c.is_ascii_digit())
            && !digits.is_empty()
            && digits
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '.' | ','))
    })
}

/// One order of the file.
struct Order<'a> {
    cells: Cells<'a>,
    group: &'a ImportGroup,
    mapping: &'a ImportMapping,
}

impl<'a> std::ops::Deref for Order<'a> {
    type Target = Cells<'a>;
    fn deref(&self) -> &Cells<'a> {
        &self.cells
    }
}

impl Order<'_> {
    fn id(&self) -> &str {
        self.of("order_id").unwrap_or_default()
    }

    fn shipped(&self) -> bool {
        self.of("fulfilment")
            .is_some_and(|word| plain_word(word) == "fulfilled")
    }

    /// The way to pay of the business that the platform's word is.
    fn method(&self) -> Result<String, Stop> {
        let word = self.need("paid_by")?;
        if word.contains(" + ") {
            return Err(Stop::Fault(
                "paid_by",
                format!("paid by {word}: the file doesn't say how much each: record it by hand"),
            ));
        }
        self.mapping
            .fixed
            .iter()
            .find(|(field, _)| {
                field
                    .strip_prefix(METHOD)
                    .is_some_and(|known| plain_word(known) == plain_word(word))
            })
            .map(|(_, method)| method.trim().to_string())
            .ok_or_else(|| {
                Stop::Fault(
                    "paid_by",
                    format!(
                        "\"{word}\" is no way to pay yet: say which it is: --fixed {METHOD}{}:card",
                        as_name(word)
                    ),
                )
            })
    }

    /// Whether the order is a sale yet, by its financial status.
    fn sold(&self) -> Result<(), Stop> {
        let word = self.need("status")?;
        match plain_word(word).as_str() {
            "paid" | "partiallyrefunded" | "refunded" => Ok(()),
            "pending" | "authorized" | "partiallypaid" => Err(Stop::Skip("not paid yet".into())),
            "voided" | "expired" => Err(Stop::Skip(format!("{word}: never paid"))),
            _ => Err(Stop::Fault(
                "status",
                format!("\"{word}\" is no status Ledger knows of an order"),
            )),
        }
    }

    /// The sale the order is.
    fn sale(
        &self,
        currency: Option<&str>,
        again: Option<&str>,
    ) -> Result<Map<String, Value>, Stop> {
        self.sold()?;
        let theirs = self.need("currency")?;
        if currency.is_some_and(|ours| !ours.eq_ignore_ascii_case(theirs)) {
            return Err(Stop::Fault(
                "currency",
                format!(
                    "the order is in {theirs}, the business's sales are in {}",
                    currency.unwrap_or_default()
                ),
            ));
        }
        // an order not paid is no sale: its day is the day it was paid
        let at = self
            .moment("paid_at")?
            .or(self.moment("created_at")?)
            .ok_or_else(|| {
                Stop::Fault(
                    "created_at",
                    format!("{} has no created_at", self.group.name),
                )
            })?;
        let (subtotal, taxes, total) = (
            self.amount("subtotal")?,
            self.amount("taxes")?,
            self.amount("total")?,
        );
        let shipping = self.amount_or_none("shipping")?;
        let figures = json!({"subtotal": money(subtotal), "shipping": money(shipping), "taxes": money(taxes), "total": money(total)});
        if total == 0 {
            let why = "a sale of 0.00 is not a sale: goods given away are a stock adjustment";
            return Err(Stop::Ask("total", why.into(), figures));
        }
        let mut lines = Vec::new();
        let mut value = 0_i64;
        for (row, values) in &self.group.rows {
            let of = |field: &'static str| {
                values.get(field).map(String::as_str).ok_or_else(|| {
                    Stop::Fault(field, format!("row {row}: required, and the cell is empty"))
                })
            };
            if let Some(said) = values.get(UNKNOWN) {
                return Err(Stop::Fault(
                    "sku",
                    format!(
                        "row {row}: nobody has said yet which of your articles \"{said}\" is: see unknown_items, and answer with tql import answer"
                    ),
                ));
            }
            let (sku, quantity, price) = (of("sku")?, of("quantity")?, of("unit_price")?);
            let amount = |field: &'static str, text: &str| {
                cents(text).ok_or_else(|| {
                    Stop::Fault(
                        field,
                        format!("row {row}: {text} is not an amount in cents"),
                    )
                })
            };
            let unit = amount("unit_price", price)?;
            let off = values
                .get("line_discount")
                .map_or(Ok(0), |text| amount("line_discount", text))?;
            value += value_of_line(quantity, unit).ok_or_else(|| {
                Stop::Fault(
                    "quantity",
                    format!("row {row}: {quantity} is not a quantity"),
                )
            })? - off;
            let taxed = !values.get("taxable").is_some_and(|word| {
                matches!(plain_word(word).as_str(), "no" | "n" | "false" | "0")
            });
            // an order the platform charged no tax on is most often sent abroad: the business says so, or its codes are asked about
            let abroad = self
                .whole("export_tax_code")
                .filter(|_| taxed && taxes == 0);
            let general = self.whole("tax_code");
            let code = abroad.or(if taxed {
                general
            } else {
                self.whole("untaxed_tax_code")
            });
            if code.is_none() && general.is_some() {
                return Err(Stop::Fault(
                    "taxable",
                    format!(
                        "row {row}: {sku} is not taxable, and the mapping has no untaxed_tax_code"
                    ),
                ));
            }
            let mut line = json!({"sku": sku, "quantity": quantity, "unit_price": money(unit)});
            if let Some(code) = code {
                line["tax_code"] = json!(code);
            }
            if off != 0 {
                line["discount"] = json!(money(off));
            }
            lines.push(line);
        }
        let discount = value - (total - shipping);
        // with no tax too: else a gap in the order of a business that isn't registered would be a discount
        if subtotal + shipping != total || discount < 0 || taxes > total {
            return Err(Stop::Ask(
                "total",
                format!(
                    "the order doesn't add up: lines {}, subtotal {}, shipping {}, taxes {}, total {}",
                    money(value),
                    money(subtotal),
                    money(shipping),
                    money(taxes),
                    money(total)
                ),
                figures,
            ));
        }
        let mut sale = json!({
            "location": self.whole("location"), "lines": lines, "source": self.whole("source"),
            "outside_ref": self.id(), "order_name": self.group.name, "effective_at": at,
            "payments": [{"method": self.method()?, "amount": money(total)}], "tax_stated": money(taxes),
        });
        if discount > 0 {
            sale["order_discount"] = json!(money(discount));
        }
        if shipping > 0 {
            sale["shipping"] = json!(money(shipping));
            if let Some(code) = self
                .whole("export_tax_code")
                .filter(|_| taxes == 0)
                .or(self.whole("shipping_tax_code"))
                .or(self.whole("tax_code"))
            {
                sale["shipping_tax_code"] = json!(code);
            }
        }
        if let Some(party) = self.of("party") {
            sale["party"] = json!(party);
        }
        if let Some(again) = again {
            sale["again"] = json!(again);
        }
        Ok(sale.as_object().cloned().unwrap_or_default())
    }

    /// What is left of a known order that was cancelled since, given back: on the shelf again unless it was shipped.
    fn given_back(
        &self,
        known: &Value,
        number: &str,
        shipped: bool,
    ) -> Result<Map<String, Value>, Stop> {
        let left = known["left_minor"].as_i64().unwrap_or_default();
        let mut back = json!({
            "of": number, "lines": known["left"], "restock": !shipped,
            "payments": [{"method": self.method()?, "amount": money(left)}],
        });
        if let Some(at) = self.moment("cancelled_at")? {
            back["effective_at"] = json!(at);
        }
        Ok(back.as_object().cloned().unwrap_or_default())
    }

    fn plan(&self, known: &Value, currency: Option<&str>) -> Result<ImportGroupPlan, Stop> {
        let ids: BTreeSet<&String> = self
            .group
            .rows
            .iter()
            .filter_map(|(_, values)| values.get("order_id"))
            .collect();
        if ids.len() > 1 {
            return Err(Stop::Fault(
                "order_id",
                format!("two orders have the name {}", self.group.name),
            ));
        }
        let id = self.need("order_id")?;
        if let Some(other) = known["other_name"].as_str() {
            let whose = if other.is_empty() {
                "another order's".to_string()
            } else {
                format!("order {other}'s")
            };
            return Err(Stop::Fault(
                "order_id",
                format!("the id {id} is {whose} in the books: two orders can't have one id"),
            ));
        }
        let command = |command: &str, inputs| {
            ImportGroupPlan::of(RowPlan::Command(RowCommand {
                command: command.into(),
                inputs,
                item_of_row: None,
                check_as: None,
            }))
        };
        let number = known["document"].as_str().unwrap_or_default();
        let cancelled = self.of("cancelled_at").is_some();
        if known["known"] != true {
            // sold before its shelf was opened: its goods were not counted there, whatever else its rows say
            if let Some(paid) = known["early"]
                .as_str()
                .filter(|_| known["elsewhere"].is_null())
            {
                self.sold()?;
                let first = known["first_day"].as_str().unwrap_or_default();
                return Err(Stop::Skip(
                    if known["books"].as_str().is_some_and(|books| paid < books) {
                        format!(
                            "paid on {paid}, before your first day, {first}: what the platform owed you on that morning has it"
                        )
                    } else {
                        let place = self.whole("location").unwrap_or_default();
                        format!(
                            "paid on {paid}, before {place} was opened on {first}: its goods were not counted there. If the platform still owes it \
                             to you, its payout asks"
                        )
                    },
                ));
            }
            let sale = self.sale(currency, None)?;
            // the source is typed for each file, and is half of the key
            if let Some(other) = known["elsewhere"].as_str() {
                let named = if number.is_empty() { "a sale" } else { number };
                return Err(Stop::Fault(
                    "source",
                    format!("{named} is this order already, from {other}: use that source"),
                ));
            }
            let (back, total) = (self.amount_or_none("refunded")?, self.amount("total")?);
            if cancelled && back == total && !self.shipped() {
                return Err(Stop::Skip(
                    "cancelled before it came in: nothing to book".into(),
                ));
            }
            let mut plan = command("sale.record", sale);
            if cancelled || back > 0 {
                plan.settle = Some(json!({"would_ask": self.given(back, total)}));
            }
            return Ok(plan);
        }
        if known["undone"] == true {
            if self.whole("reversed") == Some("again") && !number.is_empty() {
                return Ok(command("sale.record", self.sale(currency, Some(number))?));
            }
            return Err(Stop::Skip(
                format!("{number} was reversed: not booked again")
                    .trim()
                    .to_string(),
            ));
        }
        let shipped = self.shipped() || !known["shipped_on"].is_null();
        let whole = known["total_minor"].as_i64().unwrap_or_default();
        let left = known["left_minor"].as_i64().unwrap_or_default();
        let mut plan = ImportGroupPlan::of(RowPlan::DuplicateOfRecord(number.to_string()));
        // cancelled is not given back: the platform lets a shop keep the money, or a part of it. What the file says was given
        // back decides, and what the books gave back already is no question
        let back = self.amount_or_none("refunded")?;
        if cancelled && left > 0 && back == whole && !self.group.done && !number.is_empty() {
            let mut plan = command("refund.record", self.given_back(known, number, shipped)?);
            plan.note = Some(format!("cancelled: refund of {}", money(left)));
            return Ok(plan);
        }
        // anything else given back that the books don't have is a question; its words are the module's, as a payout may ask it too
        if let Some(asks) = known["asks"].as_str() {
            plan.settle = Some(json!({"would_ask": asks}));
            return Ok(plan);
        }
        // an answer put right since the order was booked: the export has not changed, and the books keep what was sold then
        let answered = self
            .group
            .rows
            .iter()
            .any(|(_, values)| values.contains_key(LATER));
        if answered && self.of("total").and_then(cents) == Some(whole) {
            plan.note = Some(
                "booked before an answer about its articles was given: it stays as it was booked"
                    .into(),
            );
        } else if let Some(ask) = self.changed(known, number, whole) {
            plan.note = Some("changed in the export: not booked".into());
            plan.settle = Some(json!({"ask": ask}));
        } else if shipped && known["shipped_on"].is_null() {
            plan.note = Some("shipped".into());
        }
        Ok(plan)
    }

    /// What the preview says will be asked of a new order of which money was given back already: the books ask it once the sale is in
    /// (`mod_sales.refund_asks`), with its number.
    fn given(&self, back: i64, whole: i64) -> String {
        let (name, back, whole) = (&self.group.name, money(back), money(whole));
        if self.of("cancelled_at").is_some() {
            format!(
                "Order {name} was cancelled, and {back} of {whole} was given back: the sale is booked, and what came back is asked"
            )
        } else {
            format!(
                "Of order {name} {back} of {whole} was given back, and the books have 0.00: which goods, and did they come back?"
            )
        }
    }

    /// The question about a known order with another total now, or other goods at the same total: a size swapped before it was
    /// shipped. The file doesn't say what changed, so it says both.
    fn changed(&self, known: &Value, number: &str, whole: i64) -> Option<Value> {
        let total = self.of("total").and_then(cents)?;
        let held: BTreeMap<String, i128> = known["goods"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(sku, units)| Some((sku.to_uppercase(), units_of(units.as_str()?)?)))
            .collect();
        // a row that can't be read says nothing of the goods: then only the totals are compared
        let theirs = self.group.rows.iter().try_fold(
            BTreeMap::<String, i128>::new(),
            |mut goods, (_, values)| {
                *goods.entry(values.get("sku")?.to_uppercase()).or_default() +=
                    units_of(values.get("quantity")?)?;
                Some(goods)
            },
        );
        if total == whole && theirs.as_ref().is_none_or(|goods| *goods == held) {
            return None;
        }
        let said = |goods: &BTreeMap<String, i128>| {
            goods
                .iter()
                .map(|(sku, units)| format!("{} {sku}", units_said(*units)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (ours, now) = (
            said(&held),
            theirs.as_ref().map_or("goods it doesn't name".into(), said),
        );
        let named = if number.is_empty() {
            "the books"
        } else {
            number
        };
        Some(
            json!({"figures": {"total": money(total), "goods": now, "booked": money(whole), "booked_goods": ours},
                    "sentence": format!("Order {} has changed since it was booked: {named} has {ours} at {}, the export has {now} at {}. \
                                         Record the difference by hand, or leave it", self.group.name, money(whole), money(total))}),
        )
    }

    /// The day the order was shipped, as the file has it: its own day, or the day of its order when it names none.
    fn shipped_on(&self) -> Option<String> {
        let at = self.of("fulfilled_at").or(self.of("created_at"))?;
        self.shipped()
            .then(|| time(at))
            .flatten()
            .map(|at| at[..10].to_string())
    }

    fn planned(
        &self,
        known: &Value,
        currency: Option<&str>,
        same_id: Option<&BTreeSet<&str>>,
    ) -> ImportGroupPlan {
        let mut settle = json!({"id": self.id(), "name": self.group.name});
        if let Some(day) = self.shipped_on() {
            settle["shipped_on"] = json!(day);
        }
        // the books keep what the file says was given back, of an order they know and of one that comes in with it: the question is
        // theirs, whichever file asks first
        let back = self.of("refunded").and_then(cents).unwrap_or(0);
        let cancelled = self.of("cancelled_at").is_some();
        if known["undone"] != true && (known["known"] == true || back > 0 || cancelled) {
            settle["refunded_minor"] = json!(back);
            settle["cancelled"] = json!(cancelled);
        }
        let planned = match same_id {
            Some(names) => {
                let names: Vec<&str> = names.iter().copied().collect();
                Err(Stop::Fault(
                    "order_id",
                    format!(
                        "{} have the id {}: two orders can't have one id",
                        names.join(" and "),
                        self.id()
                    ),
                ))
            }
            None => self.plan(known, currency),
        };
        let mut plan = match planned {
            Ok(mut plan) => {
                if let Some(asked) = plan.settle.take() {
                    for (word, value) in asked.as_object().into_iter().flatten() {
                        settle[word] = value.clone();
                    }
                }
                plan
            }
            Err(Stop::Skip(why)) => ImportGroupPlan::of(RowPlan::Skipped(why)),
            Err(Stop::Fault(field, why)) => ImportGroupPlan::of(fault(field, why)),
            Err(Stop::Ask(field, why, figures)) => {
                settle["ask"] = json!({"figures": figures,
                    "sentence": format!("Order {} was not booked: {why}. Record it by hand, or leave it", self.group.name)});
                ImportGroupPlan::of(fault(field, why))
            }
        };
        let many: Vec<Value> = self
            .group
            .rows
            .iter()
            .filter_map(|(_, values)| serde_json::from_str::<Vec<Value>>(values.get(MANY)?).ok())
            .flatten()
            .collect();
        if !many.is_empty() {
            settle["many"] = json!(many);
        }
        if settle.as_object().is_some_and(|said| said.len() > 2) {
            plan.settle = Some(settle);
        }
        plan
    }
}

/// The orders kind's columns, beside the module's own trait.
pub(crate) struct Orders;

impl ImportColumns for Orders {
    fn targets<'a>(
        &'a self,
        _tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
        _business: &'a str,
        targets: &'a mut Vec<ImportTarget>,
    ) -> Boxed<'a, ()> {
        *targets = fields();
        Box::pin(async { Ok(()) })
    }

    fn file_only(&self, field: &str) -> bool {
        OF_THE_FILE.contains(&field)
    }

    fn row(
        &self,
        _mapping: &ImportMapping,
        _uploaded_at: &str,
        _inputs: &mut Map<String, Value>,
        _warnings: &mut BTreeSet<String>,
    ) {
    }

    fn mapped(&self, mapping: &ImportMapping) -> Option<String> {
        let has = |field: &str| mapping.columns.values().any(|mapped| mapped == field);
        // it is the source of the answers too, as externalid.map takes one, with .words after it
        let source = mapping
            .fixed
            .get("source")
            .map(|source| source.trim())
            .unwrap_or_default();
        let shaped = source.len() <= 58
            && source.starts_with(|c: char| c.is_ascii_alphanumeric())
            && source
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if !source.is_empty() && !shaped {
            return Some("source: one word of letters, digits, dots and dashes, at most 58 of them, such as myshop: type the same one every time".into());
        }
        if !["sku", "item_id", "item_words"].into_iter().any(has) {
            return Some("sku: a line says what was sold by its SKU, by the platform's id (item_id) or by its words (item_words): map one of them".into());
        }
        if !has("refunded") && !mapping.fixed.contains_key("refunded") {
            return Some("refunded: an order says what was given back of it only there: map the refunded amount too (--fixed \"refunded:0\" if the \
                         file has none)".into());
        }
        let exclusive = mapping
            .fixed
            .get("prices_include_tax")
            .is_some_and(|word| matches!(plain_word(word).as_str(), "no" | "n" | "false" | "0"));
        exclusive.then(|| {
            "prices_include_tax: this business records prices with their tax in them".into()
        })
    }

    fn groups<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        batch: &'a str,
        mapping: &'a ImportMapping,
        groups: &'a [ImportGroup],
    ) -> Boxed<'a, Vec<ImportGroupPlan>> {
        Box::pin(async move {
            // the goods of every order leave one location: till sales of two shops are two files
            let tills: Vec<String> = sqlx::query_scalar("select unnest(mod_sales.till_places($1))")
                .bind(batch)
                .fetch_all(&mut **tx)
                .await
                .map_err(database)?;
            if tills.len() > 1 {
                return Err(ErrorBody::new(
                    ErrorCode::Refused,
                    format!("this file has till sales of {}: one file a shop, and none of this one is booked", tills.join(" and ")),
                )
                .with_rule("import.two-shops", "sales")
                .with_fact("places", json!(tills)));
            }
            // the file proves whether its tax is inside its totals: one order says it for all of them
            let columns: BTreeMap<&str, usize> = mapping
                .columns
                .iter()
                .map(|(column, field)| (field.as_str(), *column))
                .collect();
            let column = |field: &str| columns.get(field).copied();
            let on_top: Option<String> = sqlx::query_scalar("select mod_sales.tax_on_top($1)")
                .bind(json!({"batch": batch, "name": column("order"), "subtotal": column("subtotal"),
                             "shipping": column("shipping"), "taxes": column("taxes"), "total": column("total")}))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            if let Some(name) = on_top {
                return Err(ErrorBody::new(
                    ErrorCode::Refused,
                    format!("order {name} adds its taxes to the total: this export's prices don't include tax, and none of it is booked"),
                )
                .with_rule("import.tax-on-top", "sales")
                .with_fact("order", name));
            }
            let found: Map<String, Value> =
                sqlx::query_scalar::<_, Value>("select mod_sales.items_found($1)")
                    .bind(items_asked(batch, mapping, Some(groups)))
                    .fetch_one(&mut **tx)
                    .await
                    .map_err(database)?
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
            let groups = &with_articles(groups, &found);
            let orders: Vec<Order> = groups
                .iter()
                .map(|group| Order {
                    cells: Cells { group, mapping },
                    group,
                    mapping,
                })
                .collect();
            if let Some(order) = orders.iter().find(|order| rounded(order.id())) {
                return Err(ErrorBody::new(
                    ErrorCode::Refused,
                    format!("order {} has the id {}: a spreadsheet rounded it, and others to the same. Bring in the file as the platform gave \
                             it, not one saved again; none of this one is booked", order.group.name, order.id()),
                )
                .with_rule("import.rounded-ids", "sales")
                .with_fact("order", order.group.name.as_str()));
            }
            // one id under two names: which of them the books would hold is a guess
            let mut names: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
            for order in orders.iter().filter(|order| !order.id().is_empty()) {
                names
                    .entry(order.id())
                    .or_default()
                    .insert(&order.group.name);
            }
            let named: Vec<Value> = orders
                .iter()
                .map(|order| json!({"id": order.id(), "name": order.group.name, "total_minor": order.of("total").and_then(cents),
                    "refunded_minor": order.of("refunded").and_then(cents), "cancelled": order.of("cancelled_at").is_some()}))
                .collect();
            let mut held: Value = sqlx::query_scalar("select mod_sales.orders_known($1)")
                .bind(json!({"source": mapping.fixed.get("source"), "orders": named}))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            // the day an order was paid, against the day its shelf was opened
            let paid: Vec<Option<String>> = orders
                .iter()
                .map(|order| time(order.of("paid_at").or(order.of("created_at"))?))
                .collect();
            let first: Value = sqlx::query_scalar("select mod_sales.before_first_day($1)")
                .bind(
                    json!({"location": mapping.fixed.get("location").map(|place| place.trim()),
                             "moments": paid.iter().flatten().collect::<BTreeSet<_>>()}),
                )
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            for (n, at) in paid.iter().enumerate() {
                if let Some(day) = at.as_ref().and_then(|at| first["before"].get(at)) {
                    let known = &mut held["orders"][n];
                    known["early"] = day.clone();
                    known["first_day"] = first["first_day"].clone();
                    known["books"] = first["books"].clone();
                }
            }
            Ok(orders
                .iter()
                .enumerate()
                .map(|(n, order)| {
                    let same = names.get(order.id()).filter(|names| names.len() > 1);
                    order.planned(&held["orders"][n], held["currency"].as_str(), same)
                })
                .collect())
        })
    }

    /// The articles nobody has named yet, over the whole file: each once, with how many orders wait for it; and the answers it is read by
    /// (M8, section 31): a wrong one is seen there before it sells the wrong size.
    fn asks<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        batch: &'a str,
        mapping: &'a ImportMapping,
    ) -> Boxed<'a, Vec<(&'static str, Value)>> {
        Box::pin(async move {
            let mut said: Value = sqlx::query_scalar("select mod_sales.items_asked($1)")
                .bind(items_asked(batch, mapping, None))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            if said["unknown"]["count"] != 0 {
                let known: Option<Value> =
                    sqlx::query_scalar("select mod_sales.known_elsewhere($1)")
                        .bind(items_asked(batch, mapping, None))
                        .fetch_one(&mut **tx)
                        .await
                        .map_err(database)?;
                if let Some(known) = known {
                    said["unknown"]["note"] = json!(format!(
                        "no article is known under the source {} yet; {} of these are known under {}: was the source typed differently?",
                        mapping
                            .fixed
                            .get("source")
                            .map_or("", |source| source.trim()),
                        known["count"],
                        known["source"].as_str().unwrap_or_default()
                    ));
                }
            }
            Ok([("unknown_items", "unknown"), ("answers_used", "used")]
                .into_iter()
                .map(|(name, of)| (name, said[of].clone()))
                .filter(|(_, all)| all["count"] != 0)
                .collect())
        })
    }

    fn settled<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        mapping: &'a ImportMapping,
        settle: Vec<Value>,
    ) -> Boxed<'a, ()> {
        Box::pin(async move {
            if settle.is_empty() {
                return Ok(());
            }
            let many: Vec<&Value> = settle
                .iter()
                .filter_map(|order| order["many"].as_array())
                .flatten()
                .collect();
            if !many.is_empty() {
                sqlx::query("select mod_sales.remember_many($1)")
                    .bind(json!({"source": mapping.fixed.get("source"), "many": many}))
                    .execute(&mut **tx)
                    .await
                    .map_err(database)?;
            }
            sqlx::query("select mod_sales.settle_orders($1)")
                .bind(json!({"source": mapping.fixed.get("source"), "orders": settle}))
                .execute(&mut **tx)
                .await
                .map_err(database)?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_platform_s_word_as_a_name() {
        for (word, name) in [
            ("Shop Payments", "shop-payments"),
            ("PayNow", "paynow"),
            ("Cash on Delivery (COD)", "cash-on-delivery-cod"),
        ] {
            assert_eq!(as_name(word), name);
            assert_eq!(plain_word(name), plain_word(word), "found by it");
        }
    }
}
