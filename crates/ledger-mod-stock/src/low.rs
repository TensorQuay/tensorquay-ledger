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

/// The commands whose events move stock, by name. A sale, a refund and an exchange are added here by tasks 5a and 5c.
pub const MOVES_STOCK: [&str; 4] = [
    "stock.receive",
    "stock.move",
    "stock.adjust",
    "stockcount.post",
];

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
            for (n, (command, inputs)) in actions(&rows, &format!("event {seq}"))
                .into_iter()
                .enumerate()
            {
                gate.feed_command(self.name(), seq, n as u32, command, inputs)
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
            for (n, (command, inputs)) in due.into_iter().enumerate() {
                let request = CommandRequest {
                    inputs: inputs.as_object().cloned().unwrap_or_default(),
                    reason: Some(format!("the nightly check of stock, run {run}")),
                    source: None,
                    state_token: None,
                };
                let key = format!("{}-{run}-{n}", self.kind());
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
