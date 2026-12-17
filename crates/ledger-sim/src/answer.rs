//! The answer key: a second, deliberately simple ledger.
//!
//! It holds what the record must show after a run. It shares no code with the service and knows nothing of
//! commands, rules or permissions: only accounts, what they hold, and movements that must balance. Where the
//! service and this ledger disagree, both are examined.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// One unit of a quantity: one pair, one day, one hour. Quantities are counted in ten-thousandths, so that half
/// a day or a quarter of an hour is a whole number here.
pub const ONE: i64 = 10_000;

/// Why the answer key refuses a movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// It has no line.
    Empty,
    /// Its lines do not sum to zero for some item or currency.
    Unbalanced,
    /// It would leave an account that may not go below zero holding less than nothing.
    BelowZero,
    /// A sum is too large to hold.
    TooLarge,
    /// A hold of that name was already placed.
    NameUsed,
    /// No hold has that name.
    NoSuchHold,
    /// The hold was already posted or voided.
    HoldResolved,
    /// More than the hold was asked for, or nothing.
    HoldExceeded,
    /// Only a hold whose lines all move the same amount can be posted in part.
    NotUniform,
    /// The movement was already reversed.
    ReversedOnce,
    /// Nothing posted under that name can be reversed: unknown, a hold, or itself a reversal.
    NotReversible,
}

/// A refusal: the reason, and the same in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub reason: Reason,
    pub message: String,
}

impl Refusal {
    fn new(reason: Reason, message: impl Into<String>) -> Self {
        Self {
            reason,
            message: message.into(),
        }
    }
}

/// What an account holds: a count of an item, or money in a currency.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Quantity(String),
    Money(String),
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            What::Quantity(item) => write!(f, "{item}"),
            What::Money(currency) => write!(f, "{currency}"),
        }
    }
}

/// One line of a movement: an amount of something into (or, if negative, out of) an account.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    account: String,
    what: What,
    amount: i64,
    party: Option<String>,
}

impl Line {
    /// A count of an item, in ten-thousandths of a unit.
    pub fn quantity(account: &str, item: &str, amount: i64) -> Self {
        Self {
            account: account.to_string(),
            what: What::Quantity(item.to_string()),
            amount,
            party: None,
        }
    }

    /// Money, in the smallest unit of the currency.
    pub fn money(account: &str, currency: &str, amount: i64) -> Self {
        Self {
            account: account.to_string(),
            what: What::Money(currency.to_string()),
            amount,
            party: None,
        }
    }

    /// The same line, kept under a party: who owes, who is owed, whose leave it is.
    pub fn for_party(mut self, party: &str) -> Self {
        self.party = Some(party.to_string());
        self
    }

    /// The account the line moves into or out of.
    pub fn account(&self) -> &str {
        &self.account
    }

    /// The item counted, if the line is a quantity.
    pub fn item(&self) -> Option<&str> {
        match &self.what {
            What::Quantity(item) => Some(item),
            What::Money(_) => None,
        }
    }

    /// The currency, if the line is money.
    pub fn currency(&self) -> Option<&str> {
        match &self.what {
            What::Money(currency) => Some(currency),
            What::Quantity(_) => None,
        }
    }

    /// The amount: into the account if positive, out of it if negative.
    pub fn amount(&self) -> i64 {
        self.amount
    }

    /// The party the line is kept under, if any.
    pub fn party(&self) -> Option<&str> {
        self.party.as_deref()
    }
}

impl fmt::Display for Line {
    /// The line as text: account, kind, item or currency, signed amount, and the party after an `@`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.what {
            What::Quantity(_) => "quantity",
            What::Money(_) => "money",
        };
        write!(f, "{} {kind} {} {:+}", self.account, self.what, self.amount)?;
        if let Some(party) = &self.party {
            write!(f, " @{party}")?;
        }
        Ok(())
    }
}

/// A set of lines that happen together.
#[derive(Debug, Clone, PartialEq)]
pub struct Movement {
    lines: Vec<Line>,
}

impl Movement {
    /// A movement of these lines.
    pub fn new(lines: Vec<Line>) -> Self {
        Self { lines }
    }

    /// The lines, in the order given.
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }
}

impl fmt::Display for Movement {
    /// The lines as text, separated by semicolons.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, line) in self.lines.iter().enumerate() {
            if i > 0 {
                write!(f, "; ")?;
            }
            write!(f, "{line}")?;
        }
        Ok(())
    }
}

type Key = (String, What, Option<String>);

/// The expected state of a business: what every account holds.
/// Where a hold stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldState {
    Pending,
    Posted,
    Voided,
}

#[derive(Debug, Clone)]
struct Hold {
    movement: Movement,
    state: HoldState,
}

#[derive(Debug, Clone, Default)]
pub struct AnswerKey {
    balances: BTreeMap<Key, i64>,
    no_negative: BTreeSet<String>,
    /// What pending holds have reserved, by balance: what their lines take out.
    pending_out: BTreeMap<Key, i64>,
    holds: BTreeMap<String, Hold>,
    /// Movements posted under a name (the key of the command that posted them), for reversals.
    posted: BTreeMap<String, Posted>,
    /// What came in and what went out of each balance, since the beginning (M7, task 5c): a line above zero came in,
    /// a line below went out. A report's "credited" and "taken" are checked against it.
    moved: BTreeMap<Key, (i64, i64)>,
    /// The day the movements applied from now on take effect (M7, task 5d), `YYYY-MM-DD`; none until one is set.
    day: Option<String>,
    /// What came in and went out of each balance on each day, by the day a movement takes effect.
    moved_on: BTreeMap<(String, Key), (i64, i64)>,
}

#[derive(Debug, Clone)]
struct Posted {
    movement: Movement,
    reversed_by: Option<String>,
    is_reversal: bool,
}

/// What a movement takes out of each balance, as positive amounts.
fn reservation(movement: &Movement) -> BTreeMap<Key, i64> {
    let mut taken = BTreeMap::new();
    for line in movement.lines.iter().filter(|line| line.amount < 0) {
        *taken
            .entry((line.account.clone(), line.what.clone(), line.party.clone()))
            .or_insert(0) -= line.amount;
    }
    taken
}

impl AnswerKey {
    /// An empty business.
    pub fn new() -> Self {
        Self::default()
    }

    /// From now on this account may not hold less than nothing, for any item, currency or party.
    pub fn forbid_negative(&mut self, account: &str) {
        self.no_negative.insert(account.to_string());
    }

    /// Apply a movement, in full or not at all.
    ///
    /// It is refused if it has no line, if its lines do not sum to zero for each item and each currency, or if
    /// it would leave an account that may not go below zero holding less than nothing.
    pub fn apply(&mut self, movement: &Movement) -> Result<(), String> {
        self.try_apply(movement).map_err(|refusal| refusal.message)
    }

    /// The same as `apply`, and a refusal says which of the reasons it is.
    pub fn try_apply(&mut self, movement: &Movement) -> Result<(), Refusal> {
        if movement.lines.is_empty() {
            return Err(Refusal::new(
                Reason::Empty,
                "a movement has at least one line",
            ));
        }
        let mut sums: BTreeMap<&What, i64> = BTreeMap::new();
        let mut next: BTreeMap<Key, i64> = BTreeMap::new();
        for line in &movement.lines {
            let sum = sums.entry(&line.what).or_insert(0);
            *sum = sum
                .checked_add(line.amount)
                .ok_or_else(|| Refusal::new(Reason::TooLarge, "a sum is too large"))?;
            let key = (line.account.clone(), line.what.clone(), line.party.clone());
            let held = next
                .get(&key)
                .or_else(|| self.balances.get(&key))
                .copied()
                .unwrap_or(0);
            next.insert(
                key,
                held.checked_add(line.amount)
                    .ok_or_else(|| Refusal::new(Reason::TooLarge, "a balance is too large"))?,
            );
        }
        if let Some((what, sum)) = sums.iter().find(|(_, sum)| **sum != 0) {
            return Err(Refusal::new(
                Reason::Unbalanced,
                format!("the movement does not balance for {what}: its lines sum to {sum}"),
            ));
        }
        for (key, posted) in &next {
            let (account, what, party) = key;
            let amount = &(posted - self.pending_out.get(key).copied().unwrap_or(0));
            if *amount < 0 && self.no_negative.contains(account) {
                let whose = party
                    .as_ref()
                    .map(|p| format!(" for {p}"))
                    .unwrap_or_default();
                return Err(Refusal::new(
                    Reason::BelowZero,
                    format!("{account} would hold {amount} of {what}{whose}, which is below zero"),
                ));
            }
        }
        for (key, amount) in next {
            if amount == 0 {
                self.balances.remove(&key);
            } else {
                self.balances.insert(key, amount);
            }
        }
        // posted: each line came in or went out of its balance, since the beginning and on the day it takes effect
        for line in &movement.lines {
            let balance = (line.account.clone(), line.what.clone(), line.party.clone());
            let mut sums = vec![self.moved.entry(balance.clone()).or_insert((0, 0))];
            if let Some(day) = &self.day {
                sums.push(
                    self.moved_on
                        .entry((day.clone(), balance))
                        .or_insert((0, 0)),
                );
            }
            for moved in sums {
                if line.amount > 0 {
                    moved.0 += line.amount;
                } else {
                    moved.1 -= line.amount;
                }
            }
        }
        Ok(())
    }

    /// Apply a movement and keep it under a name, so that it can be reversed.
    pub fn apply_named(&mut self, name: &str, movement: &Movement) -> Result<(), Refusal> {
        if self.posted.contains_key(name) || self.holds.contains_key(name) {
            return Err(Refusal::new(
                Reason::NameUsed,
                format!("the name {name} was already used"),
            ));
        }
        self.try_apply(movement)?;
        self.posted.insert(
            name.to_string(),
            Posted {
                movement: movement.clone(),
                reversed_by: None,
                is_reversal: false,
            },
        );
        Ok(())
    }

    /// Reverse the movement posted under `name`, by a new one named `by` with every line negated, checked like any other;
    /// once. A hold is voided, not reversed, and a reversal is not reversed (as the kernel does it).
    pub fn reverse(&mut self, name: &str, by: &str) -> Result<(), Refusal> {
        let Some(first) = self
            .posted
            .get(name)
            .filter(|posted| !posted.is_reversal)
            .cloned()
        else {
            return Err(Refusal::new(
                Reason::NotReversible,
                format!("{name} posted nothing that can be reversed"),
            ));
        };
        if let Some(done) = &first.reversed_by {
            return Err(Refusal::new(
                Reason::ReversedOnce,
                format!("{name} was already reversed, by {done}"),
            ));
        }
        if self.posted.contains_key(by) || self.holds.contains_key(by) {
            return Err(Refusal::new(
                Reason::NameUsed,
                format!("the name {by} was already used"),
            ));
        }
        let negated = Movement::new(
            first
                .movement
                .lines
                .iter()
                .map(|line| Line {
                    amount: -line.amount,
                    ..line.clone()
                })
                .collect(),
        );
        self.try_apply(&negated)?;
        self.posted.get_mut(name).expect("the first").reversed_by = Some(by.to_string());
        self.posted.insert(
            by.to_string(),
            Posted {
                movement: negated,
                reversed_by: None,
                is_reversal: true,
            },
        );
        Ok(())
    }

    /// Place a hold: a pending movement. It is checked as a posted one, and what it takes out is reserved; nothing
    /// is posted. An account that may not go below zero may not go below zero in what is available.
    pub fn place_hold(&mut self, name: &str, movement: &Movement) -> Result<(), Refusal> {
        if self.holds.contains_key(name) || self.posted.contains_key(name) {
            return Err(Refusal::new(
                Reason::NameUsed,
                format!("the name {name} was already used"),
            ));
        }
        // the same checks as a posted movement: it has lines, and they balance for each item and currency
        let mut sums: BTreeMap<&What, i64> = BTreeMap::new();
        for line in &movement.lines {
            *sums.entry(&line.what).or_insert(0) += line.amount;
        }
        if movement.lines.is_empty() {
            return Err(Refusal::new(
                Reason::Empty,
                "a movement has at least one line",
            ));
        }
        if let Some((what, sum)) = sums.iter().find(|(_, sum)| **sum != 0) {
            return Err(Refusal::new(
                Reason::Unbalanced,
                format!("the movement does not balance for {what}: its lines sum to {sum}"),
            ));
        }
        let taken = reservation(movement);
        for (key, take) in &taken {
            let (account, what, party) = key;
            let posted = self.balances.get(key).copied().unwrap_or(0);
            let reserved = self.pending_out.get(key).copied().unwrap_or(0);
            if self.no_negative.contains(account) && posted - reserved - take < 0 {
                let whose = party
                    .as_ref()
                    .map(|p| format!(" for {p}"))
                    .unwrap_or_default();
                return Err(Refusal::new(
                    Reason::BelowZero,
                    format!(
                        "{account} has {} of {what}{whose} available; the hold takes {take}",
                        posted - reserved
                    ),
                ));
            }
        }
        for (key, take) in taken {
            *self.pending_out.entry(key).or_insert(0) += take;
        }
        self.holds.insert(
            name.to_string(),
            Hold {
                movement: movement.clone(),
                state: HoldState::Pending,
            },
        );
        Ok(())
    }

    /// Post a hold as `post_hold` does, and keep what it posted under the name `by`, so that it can be reversed (the
    /// kernel reverses the post of a hold like any posted journal).
    pub fn post_hold_named(
        &mut self,
        name: &str,
        part: Option<i64>,
        by: &str,
    ) -> Result<(), Refusal> {
        if self.posted.contains_key(by) || self.holds.contains_key(by) {
            return Err(Refusal::new(
                Reason::NameUsed,
                format!("the name {by} was already used"),
            ));
        }
        let before = self.balances.clone();
        self.post_hold(name, part)?;
        // what was posted: the change of every balance
        let mut lines = Vec::new();
        for (key, amount) in &self.balances {
            let was = before.get(key).copied().unwrap_or(0);
            if *amount != was {
                lines.push(Line {
                    account: key.0.clone(),
                    what: key.1.clone(),
                    amount: amount - was,
                    party: key.2.clone(),
                });
            }
        }
        for (key, was) in &before {
            if !self.balances.contains_key(key) {
                lines.push(Line {
                    account: key.0.clone(),
                    what: key.1.clone(),
                    amount: -was,
                    party: key.2.clone(),
                });
            }
        }
        self.posted.insert(
            by.to_string(),
            Posted {
                movement: Movement::new(lines),
                reversed_by: None,
                is_reversal: false,
            },
        );
        Ok(())
    }

    /// Post a hold: all of it, or `part` of each line, scaled alike. The whole reservation is released.
    pub fn post_hold(&mut self, name: &str, part: Option<i64>) -> Result<(), Refusal> {
        let hold = self.pending_hold(name)?;
        let lines: Vec<Line> = match part {
            None => hold.movement.lines.clone(),
            Some(part) => {
                let held = hold
                    .movement
                    .lines
                    .first()
                    .map(|line| line.amount.abs())
                    .unwrap_or(0);
                if hold
                    .movement
                    .lines
                    .iter()
                    .any(|line| line.amount.abs() != held)
                {
                    return Err(Refusal::new(
                        Reason::NotUniform,
                        format!(
                            "the lines of {name} do not all move the same amount: only all of it can be posted"
                        ),
                    ));
                }
                if part <= 0 || part > held {
                    return Err(Refusal::new(
                        Reason::HoldExceeded,
                        format!("{name} holds {held} on each line; {part} cannot be posted"),
                    ));
                }
                hold.movement
                    .lines
                    .iter()
                    .map(|line| Line {
                        amount: line.amount.signum() * part,
                        ..line.clone()
                    })
                    .collect()
            }
        };
        let released = reservation(&hold.movement);
        self.release(&released);
        if let Err(refusal) = self.try_apply(&Movement::new(lines)) {
            // nothing changes: the reservation is put back
            for (key, take) in released {
                *self.pending_out.entry(key).or_insert(0) += take;
            }
            return Err(refusal);
        }
        self.holds.get_mut(name).expect("the hold").state = HoldState::Posted;
        Ok(())
    }

    /// Void a hold: its whole reservation is released and nothing is posted.
    pub fn void_hold(&mut self, name: &str) -> Result<(), Refusal> {
        let hold = self.pending_hold(name)?;
        self.release(&reservation(&hold.movement));
        self.holds.get_mut(name).expect("the hold").state = HoldState::Voided;
        Ok(())
    }

    fn pending_hold(&self, name: &str) -> Result<Hold, Refusal> {
        let hold = self.holds.get(name).ok_or_else(|| {
            Refusal::new(Reason::NoSuchHold, format!("there is no hold named {name}"))
        })?;
        if hold.state != HoldState::Pending {
            let how = if hold.state == HoldState::Posted {
                "posted"
            } else {
                "voided"
            };
            return Err(Refusal::new(
                Reason::HoldResolved,
                format!("the hold {name} was already {how}"),
            ));
        }
        Ok(hold.clone())
    }

    fn release(&mut self, released: &BTreeMap<Key, i64>) {
        for (key, take) in released {
            let left = self.pending_out.get(key).copied().unwrap_or(0) - take;
            if left == 0 {
                self.pending_out.remove(key);
            } else {
                self.pending_out.insert(key.clone(), left);
            }
        }
    }

    /// What holds have reserved of an item in an account, over all parties.
    pub fn pending_out_quantity(&self, account: &str, item: &str) -> i64 {
        Self::sum(
            &self.pending_out,
            account,
            &What::Quantity(item.to_string()),
        )
    }

    /// What an account holds of an item and is not reserved: posted minus pending out.
    pub fn available_quantity(&self, account: &str, item: &str) -> i64 {
        self.quantity(account, item) - self.pending_out_quantity(account, item)
    }

    /// What an account holds of an item for one party and is not reserved (M6, task 7: a person's leave, less what
    /// their open requests reserve).
    pub fn available_quantity_of(&self, account: &str, item: &str, party: &str) -> i64 {
        let what = What::Quantity(item.to_string());
        let reserved: i64 = self
            .pending_out
            .iter()
            .filter(|((a, w, p), _)| a == account && *w == what && p.as_deref() == Some(party))
            .map(|(_, amount)| *amount)
            .sum();
        self.quantity_of(account, item, party) - reserved
    }

    /// What an account holds in a currency and is not reserved.
    pub fn available_money(&self, account: &str, currency: &str) -> i64 {
        self.money(account, currency)
            - Self::sum(
                &self.pending_out,
                account,
                &What::Money(currency.to_string()),
            )
    }

    fn sum(map: &BTreeMap<Key, i64>, account: &str, what: &What) -> i64 {
        map.iter()
            .filter(|((a, w, _), _)| a == account && w == what)
            .map(|(_, amount)| *amount)
            .sum()
    }

    /// Every reservation as text, in the form of `digest`: one line for each balance a pending hold takes from.
    pub fn pending_digest(&self) -> String {
        let mut text = String::new();
        for ((account, what, party), amount) in &self.pending_out {
            let kind = match what {
                What::Quantity(_) => "quantity",
                What::Money(_) => "money",
            };
            let party = party.as_deref().unwrap_or("-");
            text.push_str(&format!("{account}\t{kind}\t{what}\t{party}\t{amount}\n"));
        }
        text
    }

    /// What an account holds of an item, over all parties.
    pub fn quantity(&self, account: &str, item: &str) -> i64 {
        self.total(account, &What::Quantity(item.to_string()), None)
    }

    /// What an account holds of an item for one party.
    pub fn quantity_of(&self, account: &str, item: &str, party: &str) -> i64 {
        self.total(account, &What::Quantity(item.to_string()), Some(party))
    }

    /// What an account holds in a currency, over all parties.
    pub fn money(&self, account: &str, currency: &str) -> i64 {
        self.total(account, &What::Money(currency.to_string()), None)
    }

    /// What an account holds in a currency for one party.
    pub fn money_of(&self, account: &str, currency: &str, party: &str) -> i64 {
        self.total(account, &What::Money(currency.to_string()), Some(party))
    }

    fn total(&self, account: &str, what: &What, party: Option<&str>) -> i64 {
        self.balances
            .iter()
            .filter(|((a, w, p), _)| {
                a == account && w == what && party.is_none_or(|party| p.as_deref() == Some(party))
            })
            .map(|(_, amount)| *amount)
            .sum()
    }

    /// What came in and what went out of an account, for an item, for one party or for all, since the beginning.
    pub fn moved_of(&self, account: &str, item: &str, party: Option<&str>) -> (i64, i64) {
        self.moved
            .iter()
            .filter(|((a, what, p), _)| {
                a == account
                    && matches!(what, What::Quantity(i) if i == item)
                    && party.is_none_or(|party| p.as_deref() == Some(party))
            })
            .fold((0, 0), |sum, (_, moved)| (sum.0 + moved.0, sum.1 + moved.1))
    }

    /// From now on a movement takes effect on this day (`YYYY-MM-DD`): the day of its command, or for a correction the
    /// day of the value it corrects.
    pub fn on_day(&mut self, day: &str) {
        self.day = Some(day.to_string());
    }

    /// What had come in and gone out of each balance by a day, counting every movement that takes effect on or before
    /// it, whenever it was made.
    fn moved_by(&self, day: &str) -> BTreeMap<&Key, (i64, i64)> {
        let mut sums: BTreeMap<&Key, (i64, i64)> = BTreeMap::new();
        for ((on, balance), moved) in &self.moved_on {
            if on.as_str() <= day {
                let sum = sums.entry(balance).or_insert((0, 0));
                *sum = (sum.0 + moved.0, sum.1 + moved.1);
            }
        }
        sums
    }

    /// What had come in and gone out of an account by a day, for an item, for one party or for all.
    pub fn moved_as_of_of(
        &self,
        account: &str,
        item: &str,
        party: Option<&str>,
        day: &str,
    ) -> (i64, i64) {
        self.moved_by(day)
            .iter()
            .filter(|((a, what, p), _)| {
                a == account
                    && matches!(what, What::Quantity(i) if i == item)
                    && party.is_none_or(|party| p.as_deref() == Some(party))
            })
            .fold((0, 0), |sum, (_, moved)| (sum.0 + moved.0, sum.1 + moved.1))
    }

    /// The same for every balance, as text in the form of `moved`.
    pub fn moved_as_of(&self, day: &str) -> String {
        let mut text = String::new();
        for ((account, what, party), (came_in, went_out)) in self.moved_by(day) {
            let kind = match what {
                What::Quantity(_) => "quantity",
                What::Money(_) => "money",
            };
            let party = party.as_deref().unwrap_or("-");
            text.push_str(&format!(
                "{account}\t{kind}\t{what}\t{party}\t{came_in}\t{went_out}\n"
            ));
        }
        text
    }

    /// What came in and went out of every balance that ever moved, as text in a fixed order: account, kind, what,
    /// party, in, out.
    pub fn moved(&self) -> String {
        let mut text = String::new();
        for ((account, what, party), (came_in, went_out)) in &self.moved {
            let kind = match what {
                What::Quantity(_) => "quantity",
                What::Money(_) => "money",
            };
            let party = party.as_deref().unwrap_or("-");
            text.push_str(&format!(
                "{account}\t{kind}\t{what}\t{party}\t{came_in}\t{went_out}\n"
            ));
        }
        text
    }

    /// The whole state as text, one line for each balance that is not zero, in a fixed order. Two answer keys
    /// in the same state give the same text, however they got there.
    pub fn digest(&self) -> String {
        let mut text = String::new();
        for ((account, what, party), amount) in &self.balances {
            let kind = match what {
                What::Quantity(_) => "quantity",
                What::Money(_) => "money",
            };
            let party = party.as_deref().unwrap_or("-");
            text.push_str(&format!("{account}\t{kind}\t{what}\t{party}\t{amount}\n"));
        }
        text
    }
}
