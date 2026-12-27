//! Goods without a cost (milestone M8): counted onto a shelf before the business valued its stock, they are worth nothing in
//! its books until `stock.open` gives them a cost. A sale of them is recorded, as no sale stops at the counter; the feed
//! consumer `stock.no-cost` opens one task for the variant sold, and the nightly check one that lists what still stands
//! without, so that a shop learns it on the first night and not from its accountant.

use crate::GROUP;
use ledger_api::{CommandInfo, ErrorBody, InputKind, InputSpec};
use ledger_gate::module::{Boxed, COST, FeedConsumer, ReadHandler, WITHOUT, database};
use ledger_gate::{Gate, Principal};
use serde_json::{Map, Value, json};

/// What an opening's reply warns of for a variant sold before it at no cost.
pub(crate) fn missing(sold: &Value) -> Value {
    let quantity = sold["quantity"].as_str().unwrap_or_default();
    let quantity =
        quantity
            .split_once('.')
            .map_or(quantity.to_string(), |(whole, part)| {
                match part.trim_end_matches('0') {
                    "" => whole.to_string(),
                    part => format!("{whole}.{part}"),
                }
            });
    let minor = sold["missing_minor"].as_i64().unwrap_or(0);
    let words = |missing: &str| {
        format!(
            "{quantity} of {} were sold before at no cost: {missing} is missing. They stay as they are; a journal can post it",
            sold["sku"].as_str().unwrap_or_default()
        )
    };
    json!({"warning": "stock.sold-at-no-cost", "sku": sold["sku"], "missing_minor": minor,
           "message": words(&format!("{}.{:02} of cost of goods", minor / 100, minor % 100)),
           // for who may not read costs
           WITHOUT: {"class": COST, "message": words("their cost of goods"), "fields": ["missing_minor"]}})
}

/// The commands to run for what the read `stock.uncosted` says: a task for each variant sold and not yet flagged; and at
/// night the one that lists what stands without a cost.
pub(crate) fn actions(seen: &Value, night: bool) -> Vec<(&'static str, Value)> {
    let rows = || seen["rows"].as_array().into_iter().flatten();
    let above_zero = |value: &Value| {
        value.as_str().is_some_and(|text| {
            !text.starts_with('-') && text.bytes().any(|b| (b'1'..=b'9').contains(&b))
        })
    };
    let mut all: Vec<_> = rows()
        .filter(|row| row["task"].is_null() && above_zero(&row["sold_at_no_cost"]))
        .map(|row| ("uncosted.flag", json!({"sku": row["sku"]})))
        .collect();
    if night && seen["listed"] == false && rows().any(|row| above_zero(&row["on_hand"])) {
        all.push(("uncosted.flag", json!({})));
    }
    all
}

/// The feed consumer `stock.no-cost`: for each event that sold goods.
pub struct Consumer;

/// The commands whose events sell goods, by name.
const SELLS: [&str; 4] = [
    "sale.record",
    "invoice.issue",
    "quote.accept",
    "exchange.record",
];

impl FeedConsumer for Consumer {
    fn name(&self) -> &'static str {
        "stock.no-cost"
    }

    fn commands(&self) -> &'static [&'static str] {
        &SELLS
    }

    fn on_event<'a>(&'a self, gate: &'a Gate, event: &'a Value) -> Boxed<'a, ()> {
        Box::pin(async move {
            let seq = event["seq"].as_i64().unwrap_or_default();
            let seen = gate
                .feed_read(self.name(), "stock.uncosted", json!({"event": seq}))
                .await?;
            for (command, inputs) in actions(&seen, false) {
                let what = crate::low::about(command, &inputs);
                gate.feed_command(self.name(), seq, what, command, inputs)
                    .await?;
            }
            Ok(())
        })
    }
}

/// The read `stock.uncosted`.
pub struct Uncosted;

impl ReadHandler for Uncosted {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "stock.uncosted".into(),
            summary: "Variants that never had a cost: what is on hand of each and what was sold at no cost; tql stock open \
                      gives them one"
                .into(),
            inputs: vec![InputSpec::new(
                "event",
                InputKind::Integer,
                false,
                "Only what this event sold (the job's)",
            )],
        }
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn run<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value> {
        Box::pin(async move {
            let mut tx = gate.session(principal).await?;
            let seen: Value = sqlx::query_scalar("select mod_stock.uncosted_seen($1)")
                .bind(inputs.get("event").and_then(Value::as_i64))
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?;
            tx.rollback().await.map_err(database)?;
            Ok::<_, ErrorBody>(seen)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_for_what_was_sold_and_one_list_at_night() {
        let seen = json!({"listed": false, "rows": [
            {"sku": "A", "on_hand": "7.0000", "sold_at_no_cost": "3.0000", "task": null},
            {"sku": "B", "on_hand": "2.0000", "sold_at_no_cost": "0.0000", "task": null},
            {"sku": "C", "on_hand": "0.0000", "sold_at_no_cost": "1.0000", "task": "t"}]});
        let a = ("uncosted.flag", json!({"sku": "A"}));
        assert_eq!(actions(&seen, false), std::slice::from_ref(&a));
        assert_eq!(actions(&seen, true), [a, ("uncosted.flag", json!({}))]);
        assert!(actions(&json!({"listed": true, "rows": [{"sku": "B", "on_hand": "2", "sold_at_no_cost": "0", "task": null}]}), true).is_empty());
    }

    #[test]
    fn what_is_missing_is_said() {
        let said = missing(&json!({"sku": "SHOE-38", "quantity": "3.0000", "missing_minor": 7800}));
        let words = said["message"].as_str().unwrap();
        assert!(
            words.starts_with(
                "3 of SHOE-38 were sold before at no cost: 78.00 of cost of goods is missing"
            ),
            "{words}"
        );
    }
}
