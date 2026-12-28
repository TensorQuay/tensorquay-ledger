//! The read `stock.list` (milestone M8): what lies on the shelf, for whoever works in a shop and for their agent. How many, how many
//! of them are promised, how many are free and how many are on their way; no cost and no value, for nobody. Every figure is
//! `mod_stock.shelf`'s (migration 0011), and so is what may be told of another shop.

use crate::{GROUP, code};
use ledger_api::{CommandInfo, ErrorBody, ErrorCode, InputKind, InputSpec};
use ledger_gate::module::{Boxed, ReadHandler, database};
use ledger_gate::{Gate, Principal};
use serde_json::{Map, Value, json};

/// Whether staff are told of another shop, in words.
const OTHER_SHOPS: &str = "stock.other_shops";
const PAGE: i64 = 100;
const MOST: i64 = 500;

pub struct Shelf;

/// Where a page ended: a place's code and a sku, which hold no `/`.
fn after(cursor: &str) -> Option<(&str, &str)> {
    let (place, sku) = cursor.split_once('/')?;
    let word = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    (word(place) && word(sku)).then_some((place, sku))
}

impl ReadHandler for Shelf {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "stock.list".into(),
            summary: "What lies on the shelf, by place: on hand, promised, free and on its way; an article you name answers in every size, none too"
                .into(),
            inputs: vec![
                code("location", false, "One place; every one the reader sees when not given"),
                code("item", false, "An item: all its variants"),
                InputSpec::new("sku", InputKind::Text, false, "One variant, by its SKU or its barcode"),
                InputSpec::new("limit", InputKind::Integer, false, "At most this many rows, 1 to 500; 100 when not given"),
                InputSpec::new("cursor", InputKind::Text, false, "Where the last page ended: its next_cursor, as it came"),
            ],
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
            let invalid = |message: String| ErrorBody::new(ErrorCode::Invalid, message);
            let most = inputs.get("limit").and_then(Value::as_i64).unwrap_or(PAGE);
            if !(1..=MOST).contains(&most) {
                return Err(invalid(format!("limit is {most}: it is 1 to {MOST}")));
            }
            let mut asked = json!({"location": inputs.get("location"), "item": inputs.get("item"), "sku": inputs.get("sku"),
                                   "limit": most});
            if let Some(cursor) = inputs.get("cursor").and_then(Value::as_str) {
                let Some((place, sku)) = after(cursor) else {
                    return Err(invalid(
                        "the cursor is a page's next_cursor, as it came".to_string(),
                    ));
                };
                asked["after_place"] = json!(place);
                asked["after_sku"] = json!(sku);
            }
            let mut tx = gate.session(principal).await?;
            let mut answer: Value = sqlx::query_scalar("select mod_stock.shelf($1)")
                .bind(asked)
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?;
            tx.rollback().await.map_err(database)?;
            // one more than asked for says that there are more
            let mut more = false;
            if let Some(rows) = answer["rows"].as_array_mut()
                && rows.len() as i64 > most
            {
                rows.truncate(most as usize);
                more = true;
            }
            answer["more"] = json!(more);
            if more && let Some(last) = answer["rows"].as_array().and_then(|rows| rows.last()) {
                let text = |name: &str| last[name].as_str().unwrap_or_default();
                answer["next_cursor"] = json!(format!("{}/{}", text("location"), text("sku")));
            }
            let silent = answer
                .as_object_mut()
                .and_then(|answer| answer.remove("silent"))
                .is_some();
            if silent && principal.kind == "person" {
                let set = json!({"code": OTHER_SHOPS, "value": "true"});
                let may = gate
                    .may_begin(
                        principal,
                        "setting.set",
                        set.as_object().unwrap_or(&Map::new()),
                    )
                    .await;
                if may.is_ok() {
                    answer["hint"] = json!(format!(
                        "Who works in one shop isn't told what another has. To let them read it in words, for an article they name: \
                         tql setting set --code {OTHER_SHOPS} --value true"
                    ));
                }
            }
            Ok(answer)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::after;

    #[test]
    fn a_cursor_is_a_place_and_an_article() {
        assert_eq!(after("LOC-A/SHOE-38.b_2"), Some(("LOC-A", "SHOE-38.b_2")));
        for wrong in [
            "",
            "LOC-A",
            "/SHOE",
            "LOC-A/",
            "LOC-A/a/b",
            "LOC A/x",
            "LOC-A/x'",
        ] {
            assert_eq!(after(wrong), None, "{wrong}");
        }
    }
}
