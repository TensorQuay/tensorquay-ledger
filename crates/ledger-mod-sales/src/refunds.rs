//! The import of refunds, in Ledger's own documented shape (milestone M8, task 9b; design `m8-shop-track.md`, section 30): for a shop
//! that keeps a list of what came back. The rows of one refund stand under its id; together they are one `refund.record`.

use crate::cells::{Cells, Stop};
use crate::payouts::planned;
use ledger_gate::module::cells::money;
use ledger_gate::module::{
    Boxed, ImportColumns, ImportGroup, ImportGroupPlan, ImportKind, ImportMapping, ImportTarget,
    InputKind, RowCommand, RowPlan, database, plain_word,
};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const KIND: ImportKind = ImportKind {
    kind: "refunds",
    command: "refund.record",
    record: "refund",
    key_target: Some("refund"),
    update: None,
    synonyms: &[],
    group_by: Some("refund"),
    outside_by: &[],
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

fn fields() -> Vec<ImportTarget> {
    use InputKind::{Code, Decimal, Flag, Integer, Text};
    let mut fields = vec![
        target("refund", Text, true),
        target("order", Text, true),
        target("refunded_at", Text, true),
        target("sku", Code, true),
        target("quantity", Decimal, true),
        // a charge, such as shipping, by its line on the sale: it has no SKU
        target("line", Integer, false),
        target("restock", Flag, true),
        target("method", Code, true),
        target("amount", Decimal, true),
        target("source", Text, true),
    ];
    let mut reversed = target("reversed", InputKind::Choice, false);
    reversed.choices = vec!["skip".into(), "again".into()];
    fields.push(reversed);
    fields
}

fn plan(cells: Cells, known: &Value) -> Result<ImportGroupPlan, Stop> {
    let number = known["refund"].as_str().unwrap_or("a refund");
    let undone = known["undone"] == true;
    let of_the_file = cells.same("order").ok().flatten().unwrap_or("no order");
    let total: Option<i64> = (0..cells.group.rows.len())
        .map(|n| cells.cell_cents(n, "amount").ok())
        .sum();
    if known["known"] == true && !undone {
        // a list that begins at R1 every month, or in each shop: another refund under an id that is taken is not that refund
        let booked = known["total_minor"].as_i64();
        if known["same_sale"] == false || total.is_some_and(|total| booked != Some(total)) {
            return Err(Stop::Fault(
                "refund",
                format!(
                    "{} is {number} already, {} of {}; this is {} of {of_the_file}: give it an id of its own",
                    cells.group.name,
                    money(booked.unwrap_or_default()),
                    known["its_sale"].as_str().unwrap_or("another sale"),
                    total.map_or("an amount nobody can read".into(), money),
                ),
            ));
        }
        return Ok(ImportGroupPlan::of(RowPlan::DuplicateOfRecord(
            number.into(),
        )));
    }
    if undone && cells.whole("reversed") != Some("again") {
        return Err(Stop::Skip(format!(
            "{number} was reversed: not booked again"
        )));
    }
    let order = cells
        .same("order")?
        .ok_or_else(|| Stop::Fault("order", "it names no order".into()))?;
    let of = known["of"]
        .as_str()
        .ok_or_else(|| Stop::Fault("order", format!("there is no sale {order}")))?;
    if known["left_minor"].as_i64() == Some(0) {
        let by = known["last"].as_str().unwrap_or("an earlier refund");
        return Err(Stop::Skip(format!("given back already by {by}")));
    }
    // given back beside this list, by hand or by another's: of the same amount it is most likely this one
    let beside = known["beside"].as_array().cloned().unwrap_or_default();
    let named = |other: &Value| other["refund"].as_str().unwrap_or("a refund").to_string();
    if let Some(other) = beside
        .iter()
        .find(|other| total.is_some() && other["total_minor"].as_i64() == total)
    {
        return Err(Stop::Fault(
            "refund",
            format!(
                "{} gave {} of {of} back already, without this id. If this is another refund of it, record it by hand: tql refund record \
                 --source {}-refunds --outside-ref {}",
                named(other),
                money(total.unwrap_or_default()),
                cells.whole("source").unwrap_or_default(),
                cells.group.name
            ),
        ));
    }
    cells.same("refunded_at")?;
    let at = cells
        .moment("refunded_at")?
        .ok_or_else(|| Stop::Fault("refunded_at", "it has no time".into()))?;
    // goods kept and goods put back are two refunds: one answer a refund
    let mut restock = None;
    let (mut lines, mut paid) = (Vec::new(), BTreeMap::<String, i64>::new());
    for (n, (row, values)) in cells.group.rows.iter().enumerate() {
        // another word than yes or no is a fault of its row before it comes here: the field is a flag
        let back = matches!(
            plain_word(cells.cell(n, "restock")?).as_str(),
            "yes" | "y" | "true" | "1"
        );
        if restock.is_some_and(|first| first != back) {
            return Err(Stop::Fault(
                "restock",
                format!(
                    "row {row}: some of it goes back on the shelf and some doesn't: that is two refunds, each with its own id"
                ),
            ));
        }
        restock = Some(back);
        let mut line = json!({});
        if let Some(number) = values.get("line").and_then(|text| text.parse::<i64>().ok()) {
            line["line"] = json!(number);
        }
        match values.get("sku") {
            Some(sku) => {
                line["sku"] = json!(sku);
                line["quantity"] = json!(cells.cell(n, "quantity")?);
            }
            None if line.get("line").is_some() => {}
            None => {
                return Err(Stop::Fault(
                    "sku",
                    format!(
                        "row {row}: required, and the cell is empty (a charge is named by its line)"
                    ),
                ));
            }
        }
        lines.push(line);
        *paid
            .entry(cells.cell(n, "method")?.to_string())
            .or_default() += cells.cell_cents(n, "amount")?;
    }
    let payments: Vec<Value> = paid
        .iter()
        .filter(|(_, amount)| **amount != 0)
        .map(|(method, amount)| json!({"method": method, "amount": money(*amount)}))
        .collect();
    let mut inputs = json!({"of": of, "lines": lines, "restock": restock.unwrap_or(false), "payments": payments, "effective_at": at,
                            "source": cells.whole("source"), "outside_ref": cells.group.name});
    let mut notes: Vec<String> = beside
        .iter()
        .map(|other| {
            let gave = money(other["total_minor"].as_i64().unwrap_or_default());
            format!("{} gave {gave} of {of} back already", named(other))
        })
        .collect();
    if undone {
        inputs["again"] = json!(number);
        notes.push(format!("once more, for {number}"));
    }
    let mut plan = ImportGroupPlan::of(RowPlan::Command(RowCommand {
        command: "refund.record".into(),
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        item_of_row: None,
        check_as: None,
    }));
    if !notes.is_empty() {
        plan.note = Some(notes.join("; "));
    }
    Ok(plan)
}

pub(crate) struct Refunds;

impl ImportColumns for Refunds {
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
        matches!(field, "source" | "reversed")
    }

    fn row(
        &self,
        _: &ImportMapping,
        _: &str,
        _: &mut Map<String, Value>,
        _: &mut BTreeSet<String>,
    ) {
    }

    fn groups<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        _batch: &'a str,
        mapping: &'a ImportMapping,
        groups: &'a [ImportGroup],
    ) -> Boxed<'a, Vec<ImportGroupPlan>> {
        Box::pin(async move {
            let asked: Vec<Value> = groups
                .iter()
                .map(|group| json!({"id": group.name, "order": Cells { group, mapping }.of("order")}))
                .collect();
            let held: Value = sqlx::query_scalar("select mod_sales.refunds_known($1)")
                .bind(json!({"source": mapping.fixed.get("source"), "refunds": asked}))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            Ok(groups
                .iter()
                .enumerate()
                .map(|(n, group)| planned(plan(Cells { group, mapping }, &held[n])))
                .collect())
        })
    }
}
