//! The first day's stock from a platform's two files (milestone M8, task 9b; design `m8-shop-track.md`, section 30). The inventory
//! file says how many are where and never what they cost; the product file says what each costs and not where it is. Each is
//! brought in as it was exported, and nobody joins them by hand.

use ledger_gate::module::cells::{cents, money, units_of, units_said};
use ledger_gate::module::{
    Boxed, ImportColumns, ImportGroup, ImportGroupPlan, ImportKind, ImportMapping, ImportTarget,
    InputKind, RowCommand, RowFault, RowPlan, database, outside_columns, plain_word,
};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// What names an article in a platform's file, whether or not it has a SKU: its product's handle and its options' values.
const NAMED_BY: &[&str] = &["handle", "option1", "option2", "option3"];

pub(crate) const LEVELS: ImportKind = ImportKind {
    kind: "stock_levels",
    command: "stock.open",
    record: "stock",
    key_target: Some("sku"),
    update: None,
    synonyms: &[
        ("sku", &["sku", "variant sku"]),
        ("handle", &["url handle"]),
        ("option1", &["option1 value"]),
        ("option2", &["option2 value"]),
        ("option3", &["option3 value"]),
        ("location", &["location"]),
        // the product file of a shop with one place has the quantity too
        (
            "on_hand",
            &[
                "on hand (current)",
                "on hand",
                "inventory quantity",
                "variant inventory qty",
            ],
        ),
        ("committed", &["committed (not editable)", "committed"]),
        ("unit_cost", &["cost per item", "cost"]),
    ],
    group_by: Some("sku"),
    outside_by: NAMED_BY,
    open: None,
    keyed: true,
    personal: false,
};

pub(crate) const COSTS: ImportKind = ImportKind {
    kind: "stock_costs",
    command: "stock.open",
    record: "cost",
    key_target: Some("sku"),
    update: None,
    synonyms: &[
        ("sku", &["sku", "variant sku"]),
        ("handle", &["url handle"]),
        ("option1", &["option1 value"]),
        ("option2", &["option2 value"]),
        ("option3", &["option3 value"]),
        ("unit_cost", &["cost per item", "cost"]),
    ],
    group_by: Some("sku"),
    outside_by: NAMED_BY,
    open: None,
    keyed: true,
    personal: false,
};

fn target(field: &str, kind: InputKind, required: bool) -> ImportTarget {
    ImportTarget {
        field: field.into(),
        kind,
        required,
        choices: Vec::new(),
        custom: false,
        within: None,
    }
}

/// The fields of a row that name its article, and of which platform those names are.
fn naming() -> Vec<ImportTarget> {
    let mut fields = vec![target("sku", InputKind::Text, false)];
    fields.extend(
        NAMED_BY
            .iter()
            .map(|field| target(field, InputKind::Text, false)),
    );
    fields.push(target("source", InputKind::Code, false));
    fields
}

/// Why a mapping that names no article is refused.
fn names_nothing(mapping: &ImportMapping) -> Option<String> {
    let has = |field: &str| mapping.columns.values().any(|mapped| mapped == field);
    if outside_columns(&LEVELS, mapping).is_some() || has("sku") {
        return None;
    }
    Some(if has("handle") {
        "source: the rows are named by the platform's handle: say which platform, as with its products (--fixed \"source:myshop\")".into()
    } else {
        "sku: a row says which article it is by its SKU, or by the platform's handle and options: map one of them".into()
    })
}

/// A product's further picture: nothing in the row but its handle.
fn picture(values: &BTreeMap<String, String>) -> bool {
    ["sku", "on_hand", "committed", "unit_cost"]
        .iter()
        .chain(&NAMED_BY[1..])
        .all(|field| !values.contains_key(*field))
}

const PICTURE: &str = "a further picture of a product";

/// The groups with the articles' own SKUs for names, where the file names them as the platform does; none for what nobody knows.
/// Without a `source` they are named by SKU already.
async fn ours(
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    batch: &str,
    mapping: &ImportMapping,
    groups: &[ImportGroup],
) -> Result<Vec<Option<ImportGroup>>, ledger_api::ErrorBody> {
    let Some(named_by) = outside_columns(&LEVELS, mapping) else {
        return Ok(groups.iter().cloned().map(Some).collect());
    };
    let sku = mapping
        .columns
        .iter()
        .find(|(_, field)| *field == "sku")
        .map(|(column, _)| *column);
    let names: Vec<&str> = groups.iter().map(|group| group.name.as_str()).collect();
    let skus: Value = sqlx::query_scalar("select mod_stock.skus_of($1)")
        .bind(json!({"source": mapping.fixed.get("source").map(|source| source.trim()), "batch": batch,
                     "named_by": named_by, "sku": sku, "names": names}))
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
    Ok(groups
        .iter()
        .enumerate()
        .map(|(n, group)| {
            let mut group = group.clone();
            group.name = skus[n].as_str()?.to_string();
            group.rows.retain(|(_, values)| !picture(values));
            Some(group)
        })
        .collect())
}

/// What is said of a group nobody knows an article for: its picture rows alone are nothing.
fn unknown(group: &ImportGroup) -> ImportGroupPlan {
    if group.rows.iter().all(|(_, values)| picture(values)) {
        return skipped(PICTURE);
    }
    fault(
        "handle",
        format!(
            "{} is no article here yet: bring in the products first (--kind products), with the same source",
            group.name
        ),
    )
}

fn fault(field: &str, why: String) -> ImportGroupPlan {
    ImportGroupPlan::of(RowPlan::Fault(RowFault {
        column: None,
        header: None,
        field: Some(field.into()),
        why,
    }))
}

fn skipped(why: impl Into<String>) -> ImportGroupPlan {
    ImportGroupPlan::of(RowPlan::Skipped(why.into()))
}

fn opened(lines: Vec<Value>, later: bool, at: Option<&String>) -> ImportGroupPlan {
    let mut inputs = Map::from_iter([("lines".to_string(), json!(lines))]);
    if later {
        inputs.insert("cost_later".into(), json!(true));
    }
    if let Some(at) = at {
        inputs.insert("effective_at".into(), json!(at.trim()));
    }
    ImportGroupPlan::of(RowPlan::Command(RowCommand {
        command: "stock.open".into(),
        inputs,
        item_of_row: None,
        check_as: None,
    }))
}

/// The units of a cell; `Not stocked` is the platform's word for goods a place never had.
fn units(text: &str) -> Option<i128> {
    match text.strip_prefix('-') {
        _ if plain_word(text) == "notstocked" => Some(0),
        Some(rest) => units_of(rest).map(|units| -units),
        None => units_of(text),
    }
}

fn signed(units: i128) -> String {
    let sign = if units < 0 { "-" } else { "" };
    format!("{sign}{}", units_said(units.abs()))
}

/// The goods of one SKU at every place of the file: what is there and not sold already. `known`: whether the SKU exists, and where it
/// has come in before.
fn levels(
    group: &ImportGroup,
    mapping: &ImportMapping,
    places: &Value,
    known: &Value,
) -> ImportGroupPlan {
    if known["exists"] != true {
        return fault(
            "sku",
            format!(
                "there is no SKU {} here: bring in the products first (--kind items)",
                group.name
            ),
        );
    }
    // one SKU on several sizes: without the platform's names they would all become this one article
    let sizes: BTreeSet<Vec<Option<&String>>> = group
        .rows
        .iter()
        .map(|(_, values)| NAMED_BY.iter().map(|field| values.get(*field)).collect())
        .collect();
    if sizes.len() > 1 {
        return fault(
            "sku",
            format!(
                "{} stands on {} different sizes in this file: say whose file it is, and they are told apart (--fixed \"source:myshop\")",
                group.name,
                sizes.len()
            ),
        );
    }
    let mut lines = Vec::new();
    let mut there = BTreeSet::new();
    let mut costs = BTreeSet::new();
    for (row, values) in &group.rows {
        let Some(place) = values.get("location") else {
            return fault(
                "location",
                format!("row {row}: required, and the cell is empty"),
            );
        };
        let word = place.trim().to_uppercase();
        let Some(code) = places["codes"][&word]
            .as_str()
            .or(places["names"][&word].as_str())
        else {
            return fault(
                "location",
                format!(
                    "row {row}: there is no location {place}: call it as one of yours is called, or by its code"
                ),
            );
        };
        let read = |field: &str| values.get(field).map_or(Some(0), |text| units(text));
        let Some((on_hand, committed)) = values
            .get("on_hand")
            .and_then(|text| units(text))
            .zip(read("committed"))
        else {
            return fault(
                "on_hand",
                format!("row {row}: how many are there is no number"),
            );
        };
        let free = on_hand - committed;
        if free < 0 {
            return fault(
                "on_hand",
                format!(
                    "row {row}: {} on hand and {} sold already: count what is there, then open it by hand",
                    signed(on_hand),
                    signed(committed)
                ),
            );
        }
        if free == 0 {
            continue;
        }
        // there without a cost, a file that has one gives it (the ledger asks that the quantities agree)
        let gives = known["has_cost"] != true && values.contains_key("unit_cost");
        if !gives
            && known["at"]
                .as_array()
                .is_some_and(|at| at.contains(&json!(code)))
        {
            there.insert(code);
            continue;
        }
        let mut line = json!({"location": code, "sku": group.name, "quantity": units_said(free)});
        if let Some(cost) = values.get("unit_cost") {
            let Some(minor) = cents(cost).filter(|minor| *minor > 0) else {
                return fault(
                    "unit_cost",
                    format!("row {row}: {cost} is no cost: an amount above zero, or an empty cell"),
                );
            };
            line["unit_cost"] = json!(money(minor));
        }
        costs.insert(line.get("unit_cost").is_some());
        lines.push(line);
    }
    let there = there.into_iter().collect::<Vec<_>>().join(" and ");
    let once = format!(
        "it is at {there} already, and stock is opened once: what you counted now is a count (tql stockcount open)"
    );
    if lines.is_empty() {
        return skipped(if there.is_empty() {
            "nothing of it is there to open".to_string()
        } else {
            once
        });
    }
    if costs.len() > 1 {
        return fault(
            "unit_cost",
            format!(
                "{} has a cost at one place and none at another: give it at each, or at none",
                group.name
            ),
        );
    }
    let later = costs.contains(&false);
    let mut plan = opened(lines, later, mapping.fixed.get("effective_at"));
    let mut notes = Vec::new();
    if !there.is_empty() {
        notes.push(once);
    }
    if later {
        notes.push("no cost yet: bring in the product file as stock_costs".into());
    }
    let has = |field: &str| {
        mapping.columns.values().any(|mapped| mapped == field) || mapping.fixed.contains_key(field)
    };
    if !has("committed") {
        notes.push("no column says what is sold already: nothing is taken off".into());
    }
    if !notes.is_empty() {
        plan.note = Some(notes.join("; "));
    }
    plan
}

/// What one SKU costs, for everything of it that stands without a cost.
fn costs(
    group: &ImportGroup,
    mapping: &ImportMapping,
    known: &Value,
    all_seen: bool,
) -> ImportGroupPlan {
    if known["exists"] != true {
        return skipped("there is no such SKU here");
    }
    if known["has_cost"] == true {
        return skipped("it has a cost already");
    }
    let there = known["there"].as_array().cloned().unwrap_or_default();
    if there.is_empty() {
        return skipped("nothing of it is on hand");
    }
    let given: BTreeSet<&String> = group
        .rows
        .iter()
        .filter_map(|(_, values)| values.get("unit_cost"))
        .collect();
    let mut given = given.into_iter();
    let Some(cost) = given.next() else {
        return fault(
            "unit_cost",
            format!(
                "{} has no cost in the file, and stands without one",
                group.name
            ),
        );
    };
    if let Some(other) = given.next() {
        return fault(
            "unit_cost",
            format!(
                "{} costs {cost} on one row and {other} on another",
                group.name
            ),
        );
    }
    let Some(minor) = cents(cost).filter(|minor| *minor > 0) else {
        return fault(
            "unit_cost",
            format!("{cost} is no cost: an amount above zero"),
        );
    };
    let lines = there
        .iter()
        .map(|place| json!({"location": place["location"], "sku": group.name, "quantity": place["quantity"], "unit_cost": money(minor)}))
        .collect();
    let mut plan = opened(lines, false, mapping.fixed.get("effective_at"));
    if !all_seen {
        plan.note =
            Some("a cost is one for the whole business: who sees every shop applies this".into());
    }
    plan
}

async fn places(
    tx: &mut sqlx::Transaction<'static, sqlx::Postgres>,
) -> Result<Value, ledger_api::ErrorBody> {
    sqlx::query_scalar("select mod_stock.places()")
        .fetch_one(&mut **tx)
        .await
        .map_err(database)
}

pub(crate) struct Levels;

impl ImportColumns for Levels {
    fn targets<'a>(
        &'a self,
        _tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
        _business: &'a str,
        targets: &'a mut Vec<ImportTarget>,
    ) -> Boxed<'a, ()> {
        *targets = vec![
            target("location", InputKind::Text, true),
            target("on_hand", InputKind::Text, true),
            target("committed", InputKind::Text, false),
            target("unit_cost", InputKind::Decimal, false),
            target("effective_at", InputKind::Time, false),
        ];
        targets.splice(0..0, naming());
        Box::pin(async { Ok(()) })
    }

    fn file_only(&self, field: &str) -> bool {
        field == "effective_at" || field == "source"
    }

    fn mapped(&self, mapping: &ImportMapping) -> Option<String> {
        names_nothing(mapping)
    }

    fn row(
        &self,
        _: &ImportMapping,
        _: &str,
        _: &mut Map<String, Value>,
        _: &mut BTreeSet<String>,
    ) {
    }

    /// The product file of a shop with one place, brought in by its SKUs: a further picture has none, and no quantity.
    fn nameless(&self, _kind: &str, values: &BTreeMap<String, String>) -> Option<String> {
        picture(values).then(|| PICTURE.to_string())
    }

    fn groups<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        batch: &'a str,
        mapping: &'a ImportMapping,
        groups: &'a [ImportGroup],
    ) -> Boxed<'a, Vec<ImportGroupPlan>> {
        Box::pin(async move {
            let ours = ours(tx, batch, mapping, groups).await?;
            // what nobody knows keeps its place in the question; no SKU of ours is empty
            let skus: Vec<&str> = ours
                .iter()
                .map(|group| group.as_ref().map_or("", |group| group.name.as_str()))
                .collect();
            let known: Value = sqlx::query_scalar("select mod_stock.levels_known($1)")
                .bind(json!({"skus": skus}))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            let places = places(tx).await?;
            Ok(groups
                .iter()
                .enumerate()
                .map(|(n, group)| match &ours[n] {
                    Some(ours) => levels(ours, mapping, &places, &known[n]),
                    None => unknown(group),
                })
                .collect())
        })
    }
}

pub(crate) struct Costs;

impl ImportColumns for Costs {
    fn targets<'a>(
        &'a self,
        _tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
        _business: &'a str,
        targets: &'a mut Vec<ImportTarget>,
    ) -> Boxed<'a, ()> {
        *targets = vec![
            target("unit_cost", InputKind::Decimal, true),
            target("effective_at", InputKind::Time, false),
        ];
        targets.splice(0..0, naming());
        Box::pin(async { Ok(()) })
    }

    fn file_only(&self, field: &str) -> bool {
        field == "effective_at" || field == "source"
    }

    fn mapped(&self, mapping: &ImportMapping) -> Option<String> {
        names_nothing(mapping)
    }

    fn row(
        &self,
        _: &ImportMapping,
        _: &str,
        _: &mut Map<String, Value>,
        _: &mut BTreeSet<String>,
    ) {
    }

    /// A product file has rows for its further pictures: no SKU, and no cost.
    fn nameless(&self, _kind: &str, values: &BTreeMap<String, String>) -> Option<String> {
        (!values.contains_key("unit_cost"))
            .then(|| "no SKU and no cost: a further picture of a product".to_string())
    }

    fn groups<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        batch: &'a str,
        mapping: &'a ImportMapping,
        groups: &'a [ImportGroup],
    ) -> Boxed<'a, Vec<ImportGroupPlan>> {
        Box::pin(async move {
            let ours = ours(tx, batch, mapping, groups).await?;
            // what nobody knows keeps its place in the question; no SKU of ours is empty
            let skus: Vec<&str> = ours
                .iter()
                .map(|group| group.as_ref().map_or("", |group| group.name.as_str()))
                .collect();
            let known: Value = sqlx::query_scalar("select mod_stock.costs_known($1)")
                .bind(json!({"skus": skus}))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            let all_seen = places(tx).await?["all_seen"] != false;
            Ok(groups
                .iter()
                .enumerate()
                .map(|(n, group)| match &ours[n] {
                    Some(ours) => costs(ours, mapping, &known[n], all_seen),
                    None => unknown(group),
                })
                .collect())
        })
    }
}
