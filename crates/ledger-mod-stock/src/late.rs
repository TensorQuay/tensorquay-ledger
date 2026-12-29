//! Goods sent and never taken in (milestone M8): the read `stock.late`, and what the night's check of stock does about it. A task for
//! each transfer that is on its way for more days than the business allows, at the shop it was going to; one list for a shop that many are
//! late for, as on the first night after an upgrade. What is late, and since when, is `mod_stock.late`'s (migration 0016).

use crate::GROUP;
use ledger_api::CommandInfo;
use ledger_gate::module::{Boxed, ReadHandler, database};
use ledger_gate::{Gate, Principal};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// As many to one place each have a task of their own; more are one list.
const EACH: usize = 10;

/// The place of a row or a list.
fn to(row: &Value) -> &str {
    row["to"].as_str().unwrap_or_default()
}

/// The commands to run for what the read says.
pub(crate) fn actions(seen: &Value) -> Vec<(&'static str, Value)> {
    let close = |task: &Value, note: &str| ("task.close", json!({"task": task, "note": note}));
    let mut all: Vec<_> = seen["done"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|task| close(task, "it isn't late any more"))
        .collect();
    // each place by itself: a list is of one place, so that its own people have it and nobody else does
    let each = |name: &str| seen[name].as_array().into_iter().flatten();
    let mut places: BTreeMap<&str, (Vec<&Value>, Option<&Value>)> = BTreeMap::new();
    for row in each("rows").filter(|row| row["task"].is_null()) {
        places.entry(to(row)).or_default().0.push(row);
    }
    for list in each("lists") {
        places.entry(to(list)).or_default().1 = Some(list);
    }
    for (place, (rows, list)) in places {
        let open = list
            .map(|list| &list["task"])
            .filter(|task| !task.is_null());
        if rows.len() > EACH {
            // one list, unless there is one, or it was closed by hand not long ago
            if open.is_none() && list.is_none_or(|list| list["rests"] != true) {
                all.push(("transfer.flag", json!({"to": place})));
            }
            continue;
        }
        if let Some(task) = open {
            let note = if rows.is_empty() {
                "nothing is late any more"
            } else {
                "few enough for a task each"
            };
            all.push(close(task, note));
        }
        let fresh = rows.iter().filter(|row| row["rests"] != true);
        all.extend(fresh.map(|row| ("transfer.flag", json!({"transfer": row["transfer"]}))));
    }
    all
}

/// The read `stock.late`.
pub struct Late;

impl ReadHandler for Late {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "stock.late".into(),
            summary: "Goods sent to a place you see and not arrived after the days your business allows: what is still missing, and since when"
                .into(),
            inputs: vec![],
        }
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn run<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        _inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value> {
        Box::pin(async move {
            let mut tx = gate.session(principal).await?;
            let mut seen: Value = sqlx::query_scalar("select mod_stock.late(null)")
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?;
            tx.rollback().await.map_err(database)?;
            // what the night goes by is no answer to anybody else
            if principal.kind != "job" {
                if let Some(seen) = seen.as_object_mut() {
                    seen.retain(|name, _| matches!(name.as_str(), "days" | "rows"));
                }
                for row in seen["rows"].as_array_mut().into_iter().flatten() {
                    if let Some(row) = row.as_object_mut() {
                        row.remove("rests");
                    }
                }
            }
            Ok(seen)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(to: &str, n: usize) -> Value {
        json!({"transfer": format!("SM-{to}{n}"), "to": to, "task": null, "rests": false})
    }

    /// So many to A, and A's list.
    fn seen(rows: usize, list: Value, rests: bool) -> Value {
        let rows: Vec<Value> = (0..rows).map(|n| row("A", n)).collect();
        json!({"rows": rows, "lists": [{"to": "A", "task": list, "rests": rests}], "done": []})
    }

    #[test]
    fn a_task_each_or_one_list() {
        let flags = |seen: &Value| -> Vec<Value> {
            actions(seen)
                .into_iter()
                .map(|(_, inputs)| inputs)
                .collect()
        };
        assert_eq!(
            flags(&seen(2, Value::Null, false)),
            [json!({"transfer": "SM-A0"}), json!({"transfer": "SM-A1"})]
        );
        assert_eq!(flags(&seen(10, Value::Null, false)).len(), 10);
        assert_eq!(flags(&seen(11, Value::Null, false)), [json!({"to": "A"})]);
        // there is one, or it was closed not long ago
        assert!(flags(&seen(11, json!("t"), false)).is_empty());
        assert!(flags(&seen(11, Value::Null, true)).is_empty());
        // the list goes when a few are left, and each of those has its own
        assert_eq!(actions(&seen(1, json!("t"), false)).len(), 2);
        assert_eq!(
            actions(&seen(0, json!("t"), false)),
            [(
                "task.close",
                json!({"task": "t", "note": "nothing is late any more"})
            )]
        );
        // one that has its task, one that rests, one that is done
        let mut some = seen(2, Value::Null, false);
        some["rows"][0]["task"] = json!("a");
        some["rows"][1]["rests"] = json!(true);
        some["done"] = json!(["b"]);
        assert_eq!(
            actions(&some),
            [(
                "task.close",
                json!({"task": "b", "note": "it isn't late any more"})
            )]
        );
    }

    #[test]
    fn many_to_one_place_are_no_list_of_another() {
        let both = |a: usize, b: usize| {
            let rows: Vec<Value> = (0..a)
                .map(|n| row("A", n))
                .chain((0..b).map(|n| row("B", n)))
                .collect();
            actions(&json!({"rows": rows, "lists": [], "done": []}))
        };
        // twelve, but six to each: each has its own
        assert_eq!(both(6, 6).len(), 12);
        assert_eq!(
            both(11, 1),
            [
                ("transfer.flag", json!({"to": "A"})),
                ("transfer.flag", json!({"transfer": "SM-B0"}))
            ]
        );
    }
}
