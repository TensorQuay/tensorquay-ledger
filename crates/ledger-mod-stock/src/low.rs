//! Low stock and its tasks (design `m8-shop-track.md`, section 18.2.8; STK-017): the feed consumer `stock.low` and the
//! nightly check `stock.reorder-night`. Both read the module's read `stock.low` as the job, and act through the gate as
//! the job: `reorder.flag` opens a pair's task (one open per pair, kept by the database's index), `task.close` closes it
//! when the stock is back. Every action carries a key made of who acts and what for, so acting twice is a replay.

use ledger_api::{CommandRequest, ErrorBody, ErrorCode};
use ledger_gate::module::{Boxed, FeedConsumer, Job};
use ledger_gate::{Gate, Principal};
use serde_json::{Value, json};

/// What to do with a pair's task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Open,
    Close,
    Nothing,
}

/// Below the minimum with no task open: open one. At or above it with one open: close it. Quantities in
/// ten-thousandths.
pub fn decide(on_hand: i64, min_qty: i64, open: bool) -> Action {
    match (on_hand < min_qty, open) {
        (true, false) => Action::Open,
        (false, true) => Action::Close,
        _ => Action::Nothing,
    }
}

/// What a task asks to order: the target less what is on hand and on its way; never below nothing.
pub fn to_order(target: i64, on_hand: i64, in_transit: i64) -> i64 {
    (target - on_hand - in_transit).max(0)
}

/// A quantity as the kernel writes it ("4.0000"), in ten-thousandths.
fn quantity(value: &Value) -> i64 {
    let text = value.as_str().unwrap_or("0");
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let value: i64 = format!("{whole}{:0<4}", &part[..part.len().min(4)])
        .parse()
        .unwrap_or(0);
    if negative { -value } else { value }
}

/// The commands to run for the reorder points read: `(command, inputs)`, in the order read.
fn actions(rows: &Value, note: &str) -> Vec<(&'static str, Value)> {
    rows["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            // a closed shop runs short of nothing: the task that stood open goes, and none is opened (M8)
            if row["closed"] == true {
                return (!row["task"].is_null()).then(|| {
                    let place = row["location"].as_str().unwrap_or_default();
                    ("task.close", json!({"task": row["task"], "note": format!("the shop of {place} is closed: {note}")}))
                });
            }
            match decide(quantity(&row["on_hand"]), quantity(&row["min_qty"]), !row["task"].is_null()) {
                Action::Open => Some((
                    "reorder.flag",
                    json!({"sku": row["sku"], "location": row["location"]}),
                )),
                Action::Close => Some((
                    "task.close",
                    json!({"task": row["task"], "note": format!("{} {} back to {}: {note}",
                        row["sku"].as_str().unwrap_or_default(), row["location"].as_str().unwrap_or_default(),
                        row["on_hand"].as_str().unwrap_or_default())}),
                )),
                Action::Nothing => None,
            }
        })
        .collect()
}

/// The feed consumer `stock.low`: for each event that moved stock, the pairs it moved that have a reorder point.
pub struct Consumer;

/// The commands whose events move goods at a place, by name; the sales module's among them, as a shop runs low by what it
/// sells. The end-to-end run looks through all its events for one that is missing here.
pub const MOVES_STOCK: [&str; 17] = [
    "stock.receive",
    "stock.move",
    "stock.adjust",
    "stock.open",
    "stockcount.post",
    "sale.record",
    "invoice.issue",
    "invoice.void",
    "quote.accept",
    "refund.record",
    "refund.reverse",
    "exchange.record",
    "event.reverse",
    "journal.post",
    "hold.post",
    "calculation.post",
    "calculation.recheck",
];

/// What an action is about, for its key: the task it closes, the transfer that is late, or the goods and the place it opens one for. One event may
/// make several, and after a crash between two only the second is left to do.
pub(crate) fn about(command: &str, inputs: &Value) -> String {
    let of = |name: &str| inputs[name].as_str().unwrap_or_default();
    match command {
        "task.close" => format!("close-{}", of("task")),
        "transfer.flag" => format!("{command}-{}{}", of("transfer"), of("to")),
        _ => format!("{command}-{}@{}", of("sku"), of("location")),
    }
}

impl FeedConsumer for Consumer {
    fn name(&self) -> &'static str {
        "stock.low"
    }

    fn commands(&self) -> &'static [&'static str] {
        &MOVES_STOCK
    }

    fn on_event<'a>(&'a self, gate: &'a Gate, event: &'a Value) -> Boxed<'a, ()> {
        Box::pin(async move {
            let seq = event["seq"].as_i64().unwrap_or_default();
            let rows = gate
                .feed_read(self.name(), "stock.low", json!({"all": true, "event": seq}))
                .await?;
            for (command, inputs) in actions(&rows, &format!("event {seq}")) {
                let what = about(command, &inputs);
                gate.feed_command(self.name(), seq, what, command, inputs)
                    .await?;
            }
            Ok(())
        })
    }
}

/// The nightly check: every reorder point, so a minimum changed with no stock moved is caught by the morning.
pub struct Nightly;

impl Job for Nightly {
    fn kind(&self) -> &'static str {
        "stock.reorder-night"
    }

    /// After the core's nightly jobs (02:00 and 02:30).
    fn nightly_at(&self) -> Option<&'static str> {
        Some("03:00")
    }

    fn run<'a>(&'a self, gate: &'a Gate, run: &'a str) -> Boxed<'a, Value> {
        Box::pin(async move {
            let rows = gate
                .feed_read(self.kind(), "stock.low", json!({"all": true}))
                .await?;
            let job = Principal::built_in("job");
            let mut acted = 0;
            // what stands or was sold without a cost, looked at in the same round (M8)
            let uncosted = gate
                .feed_read(self.kind(), "stock.uncosted", json!({}))
                .await?;
            let mut due = actions(&rows, "the nightly check");
            due.extend(crate::uncosted::actions(&uncosted, true));
            // and what was sent and never came
            let late = gate.feed_read(self.kind(), "stock.late", json!({})).await?;
            due.extend(crate::late::actions(&late));
            for (command, inputs) in due {
                let what = about(command, &inputs);
                let request = CommandRequest {
                    inputs: inputs.as_object().cloned().unwrap_or_default(),
                    reason: Some(format!("the nightly check of stock, run {run}")),
                    source: None,
                    state_token: None,
                };
                let key = format!("{}-{run}-{what}", self.kind());
                let reply = gate
                    .run_as(&job, command, &request, Some(&key), false)
                    .await;
                if !reply.is_ok() {
                    return Err(reply.error_body().cloned().unwrap_or_else(|| {
                        ErrorBody::new(ErrorCode::Error, format!("{command} gave no answer"))
                    }));
                }
                acted += 1;
            }
            Ok(json!({"acted": acted}))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key holds 200 signs: the longest action of the night, of the longest SKU at the longest place, still fits.
    #[test]
    fn the_longest_key_fits() {
        let (sku, location) = ("S".repeat(64), "L".repeat(64));
        let what = about("reorder.flag", &json!({"sku": sku, "location": location}));
        let run = "01a2b5a4-f0a2-729e-ba63-3c6c19713578";
        assert!(format!("{}-{run}-{what}", Nightly.kind()).len() <= 200);
        assert_eq!(what, format!("reorder.flag-{sku}@{location}"));
        // two late transfers of one night are two commands
        let late = |number: &str| about("transfer.flag", &json!({"transfer": number}));
        assert_ne!(late("SM-000001"), late("SM-000002"));
        // and so are the lists of two shops
        let many = |to: &str| about("transfer.flag", &json!({"to": to}));
        assert_ne!(many("LOC-A"), many("LOC-B"));
    }
}
