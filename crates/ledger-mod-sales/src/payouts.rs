//! The import of a platform's payouts, one row a transaction (milestone M8, task 9b; design `m8-shop-track.md`, section 30). The
//! rows of one payout stand under its id; together they are one `payout.record`. The file can't show whether rows are missing, so
//! it is never said to be whole: what the bank received is given by a person, or asked of them.

use crate::cells::{Cells, Stop, fault};
use ledger_gate::module::cells::{cents, day, money, time};
use ledger_gate::module::{
    Boxed, ImportColumns, ImportGroup, ImportGroupPlan, ImportKind, ImportMapping, ImportTarget,
    InputKind, RowCommand, RowPlan, database, plain_word,
};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const KIND: ImportKind = ImportKind {
    kind: "payout_transactions",
    command: "payout.record",
    record: "payout",
    key_target: Some("payout"),
    update: None,
    synonyms: &[
        ("payout", &["payout id"]),
        ("paid_on", &["payout date"]),
        ("status", &["payout status"]),
        ("type", &["type"]),
        ("order", &["order"]),
        ("happened_at", &["transaction date"]),
        ("amount", &["amount"]),
        ("fee", &["fee"]),
        ("net", &["net"]),
        ("currency", &["currency"]),
    ],
    group_by: Some("payout"),
    outside_by: &[],
    open: None,
    keyed: true,
    personal: false,
};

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
    use InputKind::{Choice, Decimal, Text};
    vec![
        // a file of before the platform gave its payouts an id has one for the whole file
        target("payout", Text, true, &[]),
        target("paid_on", Text, true, &[]),
        target("status", Text, true, &[]),
        target("type", Text, true, &[]),
        target("order", Text, false, &[]),
        // tells the rows from before the first day; one that can't be read tells nothing, and is no fault
        target("happened_at", Text, false, &[]),
        target("amount", Decimal, true, &[]),
        target("fee", Decimal, true, &[]),
        target("net", Decimal, true, &[]),
        target("currency", Text, true, &[]),
        target("source", Text, true, &[]),
        target("bank_net", Decimal, false, &[]),
        target("reversed", Choice, false, &["skip", "again"]),
    ]
}

/// What the platform's word for a payout says of its money.
enum Standing {
    InTheBank,
    NotYet,
    Failed,
    Unknown,
}

fn standing(word: &str) -> Standing {
    match plain_word(word).as_str() {
        // withdrawn: a payout below zero, taken from the bank
        "deposited" | "paid" | "withdrawn" => Standing::InTheBank,
        "pending" | "scheduled" | "intransit" => Standing::NotYet,
        "failed" | "canceled" | "cancelled" => Standing::Failed,
        _ => Standing::Unknown,
    }
}

/// One of the three kinds of row the books know, by the platform's word. A word nobody knows is an adjustment: it moved the bank,
/// and a person is asked what it was.
fn kind_of_row(word: &str) -> &'static str {
    match plain_word(word).as_str() {
        "charge" | "shopcashcredit" => "charge",
        "refund" | "refundfailure" => "refund",
        _ => "adjustment",
    }
}

const NOT_YET: &str = "not paid out yet";

fn plan(cells: Cells, known: &Value, held: &Value) -> Result<ImportGroupPlan, Stop> {
    let (alone, currency) = (
        held["payouts_in_file"].as_i64() == Some(1),
        held["currency"].as_str(),
    );
    let nobodys = |order: &str| {
        held["unfound"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|word| word == order)
    };
    // from before the first day, of no order the books have: it comes out of what the platform owed on that morning
    let first = &held["first"];
    let early = |values: &BTreeMap<String, String>| {
        values
            .get("happened_at")
            .and_then(|text| time(text))
            .is_some_and(|at| first["before"].get(&at).is_some())
            && values.get("order").is_none_or(|order| nobodys(order))
    };
    // a charge and its refund, in this payout or with those before it: an order cancelled before any file had it, and nothing to ask
    let nothing = |order: &str| -> Result<bool, Stop> {
        let before = &held["before"][order];
        let (mut total, mut refund) = (
            before["minor"].as_i64().unwrap_or_default(),
            before["refund"] == true,
        );
        for at in 0..cells.group.rows.len() {
            let kind = kind_of_row(cells.cell(at, "type")?);
            if kind != "adjustment"
                && !early(&cells.group.rows[at].1)
                && cells.group.rows[at].1.get("order").map(String::as_str) == Some(order)
            {
                total += cells.cell_cents(at, "amount")?;
                refund |= kind == "refund";
            }
        }
        Ok(total == 0 && refund)
    };
    let mut unfound = Vec::new();
    let reference = &cells.group.name;
    let mut waiting = 0;
    for (row, values) in &cells.group.rows {
        let word = values.get("status").map_or("", String::as_str);
        match standing(word) {
            Standing::InTheBank => {}
            Standing::NotYet => waiting += 1,
            Standing::Failed => {
                return Err(Stop::Fault(
                    "status",
                    format!("row {row}: the payout is {word}: its money isn't in the bank"),
                ));
            }
            Standing::Unknown => {
                return Err(Stop::Fault(
                    "status",
                    format!("row {row}: \"{word}\" is no status Ledger knows of a payout"),
                ));
            }
        }
    }
    if waiting == cells.group.rows.len() {
        return Err(Stop::Skip(NOT_YET.into()));
    }
    cells.same("status")?;
    let paid_on = cells.same_day("paid_on")?;
    let theirs = cells.same("currency")?.unwrap_or_default();
    if let Some(ours) = currency.filter(|ours| !ours.eq_ignore_ascii_case(theirs)) {
        return Err(Stop::Fault(
            "currency",
            format!("the payout is in {theirs}, the clearing account in {ours}"),
        ));
    }
    let (mut gross, mut fees, mut net) = (0_i64, 0_i64, 0_i64);
    let (mut transactions, mut asked) = (Vec::new(), Vec::new());
    let (mut before, mut before_net, mut before_fees) = (0, 0_i64, 0_i64);
    for at in 0..cells.group.rows.len() {
        let word = cells.cell(at, "type")?;
        let (amount, fee, row_net) = (
            cells.cell_cents(at, "amount")?,
            cells.cell_cents(at, "fee")?,
            cells.cell_cents(at, "net")?,
        );
        let kind = kind_of_row(word);
        let values = &cells.group.rows[at].1;
        let gone = early(values);
        if gone {
            before += 1;
            before_net += row_net;
            before_fees += fee;
        }
        if !gone && kind == "adjustment" && plain_word(word) != "reservedfunds" {
            asked.push(format!("{word} {}", money(amount)));
        }
        let mut row = json!({"kind": kind, "amount": money(amount), "fee": money(fee), "net": money(row_net),
                             "platform_type": plain_type(word)});
        if let Some(at) = values.get("happened_at").and_then(|text| time(text)) {
            row["happened_at"] = json!(at);
        }
        if let Some(order) = values.get("order") {
            row["order"] = json!(order);
            if !gone && nobodys(order) && kind != "adjustment" {
                unfound.push(format!("{order} {}", money(amount)));
                if !nothing(order)? {
                    asked.push(format!("{word} {order} {}", money(amount)));
                }
            }
        }
        (gross, fees, net) = (gross + amount, fees + fee, net + row_net);
        transactions.push(row);
    }
    let rows = transactions.len() as i64;
    let undone = known["undone"] == true;
    let number = known["document"].as_str().unwrap_or("a payout");
    if known["known"] == true && !undone {
        let figure = |name: &str| known[name].as_i64().unwrap_or_default();
        if (
            figure("rows"),
            figure("amount_minor"),
            figure("fee_minor"),
            figure("net_minor"),
        ) == (rows, gross, fees, net)
        {
            return Ok(ImportGroupPlan::of(RowPlan::DuplicateOfRecord(
                number.into(),
            )));
        }
        return Err(Stop::Fault(
            "payout",
            format!(
                "{number} was recorded with {} rows and {}; this file has {rows} and {}: one of the two was cut. If this one is right, \
             reverse {number}, then bring it in again",
                figure("rows"),
                money(figure("net_minor")),
                money(net)
            ),
        ));
    }
    if undone && cells.whole("reversed") != Some("again") {
        return Err(Stop::Skip(format!(
            "{number} was reversed: not booked again"
        )));
    }
    if let Some(first) = first["first_day"]
        .as_str()
        .filter(|first| paid_on.as_str() < *first)
    {
        return Err(Stop::Skip(format!(
            "paid out on {paid_on}, before your first day, {first}: what your bank had on that morning has it"
        )));
    }
    // the source is typed for each file, and is half of the key; and a payout typed in by hand has one row where the file has forty. The same
    // number with the same net is the same payout: a second one would be in the bank twice
    let others = known["elsewhere"].as_array().cloned().unwrap_or_default();
    let named = |other: &Value| other["document"].as_str().unwrap_or("a payout").to_string();
    if let Some(other) = others
        .iter()
        .find(|other| other["net_minor"].as_i64() == Some(net))
    {
        let from = match other["source"]
            .as_str()
            .filter(|source| *source != "payouts")
        {
            Some(source) => {
                let source = source.strip_suffix("-payouts").unwrap_or(source);
                format!("from {source}: use that source")
            }
            None => "recorded without a source: reverse it to bring in this one".to_string(),
        };
        return Err(Stop::Fault(
            "source",
            format!("{} is this payout already, {from}", named(other)),
        ));
    }
    // what reached the bank, when a person says it: of one payout alone
    let bank = cells
        .whole("bank_net")
        .map(|text| {
            cents(text)
                .ok_or_else(|| Stop::Fault("bank_net", format!("{text} is not an amount in cents")))
        })
        .transpose()?;
    if bank.is_some() && !alone {
        return Err(Stop::Fault(
            "bank_net",
            "the file holds more than one payout: what the bank received is said of one alone"
                .into(),
        ));
    }
    let mut inputs = json!({"reference": reference, "paid_on": paid_on, "transactions": transactions,
                            "net": money(bank.unwrap_or(net)), "source": cells.whole("source"), "currency": theirs});
    if undone {
        inputs["again"] = json!(number);
    }
    let mut plan = ImportGroupPlan::of(RowPlan::Command(RowCommand {
        command: "payout.record".into(),
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        item_of_row: None,
        check_as: None,
    }));
    let mut note = format!(
        "paid {paid_on}: {rows} rows, gross {}, fees {}, net {}",
        money(gross),
        money(fees),
        money(net)
    );
    if bank.is_none() {
        note.push_str(&format!(
            ". Compare {} with your bank: this file can't show whether rows are missing",
            money(net)
        ));
    }
    if !unfound.is_empty() {
        note.push_str(&format!(". {} of its rows name orders the books don't have ({}): bring in the orders file first", unfound.len(), first_ten(&unfound)));
    }
    if before > 0 {
        note.push_str(&format!(". {before} of its rows are from before your first day: {} comes out of what the platform owed you on that morning, \
             and their fees, {}, were taken off it already", money(before_net), money(before_fees)));
        if first["owed"] != true {
            asked.push(format!(
                "{before} rows from before your first day, {}: the books don't say what the platform owed you on that morning",
                money(before_net)
            ));
        }
    }
    if !asked.is_empty() {
        plan.settle = Some(json!({"would_ask": format!("What were these? {}", first_ten(&asked))}));
    }
    plan.note = Some(note);
    Ok(plan)
}

/// The first ten by name and the rest counted: a first day's payout may name hundreds of orders.
fn first_ten<T: AsRef<str>>(all: &[T]) -> String {
    let named: Vec<&str> = all.iter().take(10).map(AsRef::as_ref).collect();
    match all.len().checked_sub(10) {
        Some(more) if more > 0 => format!("{} and {more} more", named.join(", ")),
        _ => named.join(", "),
    }
}

/// The platform's word as it is kept: in small letters, words joined by a line.
fn plain_type(word: &str) -> String {
    word.split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .to_lowercase()
        .chars()
        .take(100)
        .collect()
}

pub(crate) struct Payouts;

impl ImportColumns for Payouts {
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
        matches!(field, "source" | "bank_net" | "reversed")
    }

    fn row(
        &self,
        _: &ImportMapping,
        _: &str,
        _: &mut Map<String, Value>,
        _: &mut BTreeSet<String>,
    ) {
    }

    fn unread(&self, headers: &[String]) -> Vec<String> {
        let gst = headers
            .iter()
            .any(|header| matches!(plain_word(header).as_str(), "gst" | "vat"));
        gst.then(|| "this file has a GST column, which is not read: the fee's GST is worked out from its tax code".to_string())
            .into_iter()
            .collect()
    }

    /// A transaction has no payout before it is paid out. One that says it was, and names none, is a fault.
    fn nameless(&self, _kind: &str, values: &BTreeMap<String, String>) -> Option<String> {
        let word = values.get("status")?;
        matches!(standing(word), Standing::NotYet).then(|| NOT_YET.to_string())
    }

    fn groups<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        batch: &'a str,
        mapping: &'a ImportMapping,
        groups: &'a [ImportGroup],
    ) -> Boxed<'a, Vec<ImportGroupPlan>> {
        Box::pin(async move {
            let column = mapping
                .columns
                .iter()
                .find(|(_, field)| *field == "payout")
                .map(|(column, _)| *column);
            let references: Vec<&str> = groups.iter().map(|group| group.name.as_str()).collect();
            let orders: BTreeSet<&String> = groups
                .iter()
                .flat_map(|group| &group.rows)
                .filter_map(|(_, values)| values.get("order"))
                .collect();
            let mut held: Value = sqlx::query_scalar("select mod_sales.payouts_known($1)")
                .bind(json!({"batch": batch, "column": column, "source": mapping.fixed.get("source"), "payouts": references, "orders": orders}))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            let moments: BTreeSet<String> = groups
                .iter()
                .flat_map(|group| &group.rows)
                .filter_map(|(_, values)| time(values.get("happened_at")?))
                .collect();
            let days: BTreeSet<String> = groups
                .iter()
                .flat_map(|group| &group.rows)
                .filter_map(|(_, values)| day(values.get("paid_on")?))
                .collect();
            held["first"] = sqlx::query_scalar("select mod_sales.before_first_day($1)")
                .bind(json!({"moments": moments, "days": days}))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            Ok(groups
                .iter()
                .enumerate()
                .map(|(n, group)| {
                    planned(plan(Cells { group, mapping }, &held["payouts"][n], &held))
                })
                .collect())
        })
    }
}

/// A plan, or why there is none, for a kind that asks nothing of its own when a page is recorded.
pub(crate) fn planned(plan: Result<ImportGroupPlan, Stop>) -> ImportGroupPlan {
    match plan {
        Ok(plan) => plan,
        Err(Stop::Skip(why)) => ImportGroupPlan::of(RowPlan::Skipped(why)),
        Err(Stop::Fault(field, why) | Stop::Ask(field, why, _)) => {
            ImportGroupPlan::of(fault(field, why))
        }
    }
}
