//! The answer key's average cost (M8, task 1a; decision 0016; design `m8-shop-track.md`, section 4.3).
//!
//! The service keeps each variant's value in `kernel.valuation`; the key keeps its own here, worked out without the
//! service's code, so that a sale's cost of goods can be checked against it.
//! - **The average** = the value ÷ the quantity on hand, for one whole unit, rounded to the minor unit, half away
//!   from zero. A sale of fewer units than are on hand costs the average times the units.
//! - **The last units take what is left,** so value and quantity reach zero together.
//! - **At zero on hand** a sale costs the last receipt's cost. **Below zero** (back-orders) the units beyond what was
//!   on hand cost the last cost: the average just before zero, or the last receipt's. The next receipt covers them
//!   first: for those units, the receipt's cost less the cost they were sold at goes to cost of goods, so no guess
//!   stays in the value.
//! - **A refund with restock** puts back the cost its sale took. It is not a receipt: the cost at zero stays the
//!   last receipt's.
//!
//! Quantities are in the key's units (`ONE` is one whole unit); money in minor units.

use crate::answer::ONE;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default)]
struct Book {
    /// In the key's units; below zero after a sale of more than was on hand.
    on_hand: i64,
    /// In minor units; below zero with the quantity.
    value: i64,
    /// The last receipt's cost of one whole unit.
    last_receipt: Option<i64>,
    /// While below zero: the cost of one whole unit at which the missing units were sold.
    sold_below_zero_at: Option<i64>,
}

/// The value of each variant's stock, as the answer key works it out.
#[derive(Debug, Clone, Default)]
pub struct Valuation {
    books: BTreeMap<String, Book>,
}

/// `n / d`, rounded half away from zero; `d` is above zero.
fn rounded(n: i128, d: i128) -> i128 {
    let half = d / 2;
    if n >= 0 {
        (n + half) / d
    } else {
        -((-n + half) / d)
    }
}

/// `amount × quantity ÷ ONE`, rounded: the cost of a quantity at a cost of one whole unit.
fn cost_of(unit_cost: i64, quantity: i64) -> Result<i64, String> {
    narrow(rounded(
        i128::from(unit_cost) * i128::from(quantity),
        i128::from(ONE),
    ))
}

fn narrow(n: i128) -> Result<i64, String> {
    i64::try_from(n).map_err(|_| String::from("an amount is too large"))
}

impl Book {
    /// The cost of one whole unit while there is stock; none at zero or below.
    fn average(&self) -> Result<Option<i64>, String> {
        if self.on_hand <= 0 {
            return Ok(None);
        }
        narrow(rounded(
            i128::from(self.value) * i128::from(ONE),
            i128::from(self.on_hand),
        ))
        .map(Some)
    }

    /// Units in, at a value: a receipt, or a restock at its sale's cost. Returns what goes to cost of goods for units
    /// that were sold below zero and are covered now.
    fn add(&mut self, quantity: i64, value: i64) -> Result<i64, String> {
        let mut correction = 0;
        if self.on_hand < 0 {
            let missing = -self.on_hand;
            let covered = quantity.min(missing);
            let sold_at = self
                .sold_below_zero_at
                .ok_or_else(|| String::from("stock below zero has no cost it was sold at"))?;
            let share = narrow(rounded(
                i128::from(value) * i128::from(covered),
                i128::from(quantity),
            ))?;
            correction = share - cost_of(sold_at, covered)?;
        }
        self.on_hand = self
            .on_hand
            .checked_add(quantity)
            .ok_or_else(|| String::from("a quantity is too large"))?;
        self.value = narrow(i128::from(self.value) + i128::from(value) - i128::from(correction))?;
        if self.on_hand >= 0 {
            self.sold_below_zero_at = None;
        }
        Ok(correction)
    }
}

impl Valuation {
    /// No stock of anything.
    pub fn new() -> Self {
        Self::default()
    }

    /// A receipt of `quantity` for `value`. Returns what goes to cost of goods for units it covers that were sold
    /// below zero (0 when none).
    pub fn receive(&mut self, variant: &str, quantity: i64, value: i64) -> Result<i64, String> {
        if quantity <= 0 || value < 0 {
            return Err(format!(
                "a receipt of {variant} takes a quantity above zero and a value of zero or more"
            ));
        }
        let unit = narrow(rounded(
            i128::from(value) * i128::from(ONE),
            i128::from(quantity),
        ))?;
        let book = self.books.entry(variant.to_string()).or_default();
        let correction = book.add(quantity, value)?;
        book.last_receipt = Some(unit);
        Ok(correction)
    }

    /// A sale of `quantity`. Returns its cost of goods.
    pub fn sell(&mut self, variant: &str, quantity: i64) -> Result<i64, String> {
        if quantity <= 0 {
            return Err(format!("a sale of {variant} takes a quantity above zero"));
        }
        let book = self.books.entry(variant.to_string()).or_default();
        let cost = if book.on_hand > 0 {
            let average = book.average()?.unwrap_or(0);
            if quantity < book.on_hand {
                cost_of(average, quantity)?
            } else {
                // the last units take what is left; any beyond them cost the average just before zero
                let beyond = quantity - book.on_hand;
                if beyond > 0 {
                    book.sold_below_zero_at = Some(average);
                }
                book.value + cost_of(average, beyond)?
            }
        } else {
            let unit = if book.on_hand < 0 {
                book.sold_below_zero_at
            } else {
                book.last_receipt
            }
            .ok_or_else(|| format!("{variant} has never been received: its cost is not known"))?;
            book.sold_below_zero_at = Some(unit);
            cost_of(unit, quantity)?
        };
        book.on_hand -= quantity;
        book.value = narrow(i128::from(book.value) - i128::from(cost))?;
        Ok(cost)
    }

    /// A refund that puts `quantity` back on the shelf at `cost`, the cost its sale took. Returns what goes to cost of
    /// goods for units it covers that were sold below zero at another cost (0 when none).
    pub fn restock(&mut self, variant: &str, quantity: i64, cost: i64) -> Result<i64, String> {
        if quantity <= 0 || cost < 0 {
            return Err(format!(
                "a restock of {variant} takes a quantity above zero and its sale's cost"
            ));
        }
        self.books
            .entry(variant.to_string())
            .or_default()
            .add(quantity, cost)
    }

    /// What is on hand, in the key's units, across every location.
    pub fn on_hand(&self, variant: &str) -> i64 {
        self.books.get(variant).map_or(0, |book| book.on_hand)
    }

    /// The value of what is on hand, in minor units.
    pub fn value(&self, variant: &str) -> i64 {
        self.books.get(variant).map_or(0, |book| book.value)
    }

    /// The cost of one whole unit, while there is stock.
    pub fn average(&self, variant: &str) -> Option<i64> {
        self.books
            .get(variant)
            .and_then(|book| book.average().ok().flatten())
    }
}
