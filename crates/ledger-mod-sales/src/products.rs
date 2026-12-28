//! A platform's products (milestone M8; design `m8-shop-track.md`, section 32). The rows of one product stand under one handle; together
//! they become one `item.add`, each size a variant, or one `variant.add` when the product is here and has new sizes. A shop that never gave
//! its goods a SKU gets codes made of their names, and each article keeps what the platform calls it, so that the orders and the shelf
//! find it without a question.
//!
//! Nothing stops for what an owner can't help: two names that read alike as codes are told apart by a digest, a barcode on all sizes is
//! left out and said.

use crate::cells::{Cells, fault};
use ledger_gate::module::{
    Boxed, ImportColumns, ImportGroup, ImportGroupPlan, ImportKind, ImportMapping, ImportTarget,
    InputKind, RowCommand, RowPlan, database, plain_word,
};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const KIND: ImportKind = ImportKind {
    kind: "products",
    command: "item.add",
    record: "item",
    key_target: None,
    update: None,
    synonyms: &[
        ("handle", &["url handle"]),
        ("title", &["title"]),
        ("option1", &["option1 value"]),
        ("option2", &["option2 value"]),
        ("option3", &["option3 value"]),
        ("sku", &["variant sku"]),
        ("barcode", &["barcodes", "variant barcode"]),
        ("gift_card", &["gift card"]),
        (
            "shipped",
            &["requires shipping", "variant requires shipping"],
        ),
    ],
    group_by: Some("handle"),
    outside_by: &[],
    open: None,
    keyed: true,
    personal: false,
};

/// The options of a product: the column of its name and the one of its value.
const OPTIONS: [(&str, &str); 3] = [
    ("option1_name", "option1"),
    ("option2_name", "option2"),
    ("option3_name", "option3"),
];

/// The columns the database reads itself.
const COLUMNS: [&str; 9] = [
    "handle",
    "title",
    "option1",
    "option2",
    "option3",
    "sku",
    "barcode",
    "gift_card",
    "shipped",
];

const LONGEST: usize = 64;

/// The way to say no, for the whole file.
const NOT_RENAMED: &str =
    "Are they other goods? Then map the file again with --fixed \"renamed:no\"";

/// A text as a part of a code, in capitals, and whether it lost anything by which two names may differ: `42½` and `42` do.
fn as_code(text: &str) -> (String, bool) {
    let (mut code, mut lost) = (String::new(), false);
    for c in text.trim().chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_') {
            code.push(c.to_ascii_uppercase());
        } else {
            lost |= !matches!(c, ' ' | '-' | '/' | ',' | '(' | ')' | '\'');
            if !code.ends_with('-') {
                code.push('-');
            }
        }
    }
    let code = code
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_string();
    let lost = lost || code.is_empty();
    (code, lost)
}

/// The code of these parts, and whether it says all they say.
fn code_of(parts: &[&str]) -> (String, bool) {
    let (mut codes, mut lost) = (Vec::new(), false);
    for part in parts {
        let (code, less) = as_code(part);
        lost |= less;
        if !code.is_empty() {
            codes.push(code);
        }
    }
    let code = codes.join("-");
    let whole = !lost && !code.is_empty() && code.len() <= LONGEST;
    (code, whole)
}

/// A code with the signs that tell it from every other.
fn signed(code: &str, sign: &str) -> String {
    let room = LONGEST - sign.len() - 1;
    let short: String = code.chars().take(room).collect();
    let short = short.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
    if short.is_empty() {
        format!("P-{sign}")
    } else {
        format!("{short}-{sign}")
    }
}

/// The name an option's value is kept under: the business's own field of that name, `colour` for `Color` when there is one, else the
/// option's name as a code.
fn attribute(name: &str, fields: &[&str], n: usize) -> String {
    let word = plain_word(name);
    let field = |word: &str| fields.iter().find(|field| plain_word(field) == word);
    if let Some(field) = field(&word).or_else(|| {
        ["color", "colour"]
            .contains(&word.as_str())
            .then(|| field("colour").or_else(|| field("color")))
            .flatten()
    }) {
        return (*field).to_string();
    }
    let mut code = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_') {
            code.push(c);
        } else if !code.ends_with('-') {
            code.push('-');
        }
    }
    let code: String = code
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .chars()
        .take(LONGEST)
        .collect();
    if code.is_empty() {
        format!("option-{n}")
    } else {
        code
    }
}

/// What the database is asked about a file: its columns, numbered from 1.
fn asked(batch: &str, mapping: &ImportMapping) -> Value {
    let mut asked =
        json!({"batch": batch, "source": mapping.fixed.get("source").map(|source| source.trim())});
    for (column, field) in &mapping.columns {
        if COLUMNS.contains(&field.as_str()) || field == "status" {
            asked[field.as_str()] = json!(column);
        }
    }
    if let Some(word) = mapping.fixed.get("renamed") {
        asked["renamed"] = json!(word.trim());
    }
    asked
}

/// One article of a product: its row, its values, and what the books know of it.
struct Article<'a> {
    row: i64,
    values: &'a BTreeMap<String, String>,
    of: &'a Value,
}

impl Article<'_> {
    fn text(&self, field: &str) -> Option<&str> {
        self.of[field].as_str()
    }

    fn is(&self, field: &str) -> bool {
        self.of[field] == true
    }

    /// The values that tell it from the other sizes.
    fn options(&self) -> Vec<&str> {
        OPTIONS
            .iter()
            .filter_map(|(_, value)| self.values.get(*value))
            .map(|value| value.trim())
            .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("default title"))
            .collect()
    }

    /// The code its name makes, and whether that is all of its name.
    fn made(&self, handle: &str) -> (String, bool) {
        let mut parts = vec![handle];
        parts.extend(self.options());
        code_of(&parts)
    }
}

/// The articles of a group, in the file's order.
fn articles<'a>(group: &'a ImportGroup, known: &'a Value) -> Vec<Article<'a>> {
    group
        .rows
        .iter()
        .filter_map(|(row, values)| {
            let of = &known["rows"][row.to_string()];
            of.is_object().then_some(Article {
                row: *row,
                values,
                of,
            })
        })
        .collect()
}

/// A product as it is planned: what is taken so far on the page is remembered, as the next product must not take it again.
struct Product<'a> {
    cells: Cells<'a>,
    group: &'a ImportGroup,
    articles: Vec<Article<'a>>,
    fields: Vec<&'a str>,
    /// The codes of this page's items that are items here already.
    held: BTreeSet<String>,
}

impl Product<'_> {
    fn source(&self) -> &str {
        self.cells.whole("source").unwrap_or_default()
    }

    /// What an option is kept under, for each of the three; one name is not given to two of them.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (n, (named, _)) in OPTIONS.iter().enumerate() {
            let said = self.cells.of(named).unwrap_or_default();
            let taken = |name: &String, names: &[String]| {
                names
                    .iter()
                    .any(|other| plain_word(other) == plain_word(name))
            };
            let mut name = attribute(said, &self.fields, n + 1);
            if taken(&name, &names) {
                name = attribute(said, &[], n + 1);
            }
            if taken(&name, &names) {
                name = format!("option-{}", n + 1);
            }
            names.push(name);
        }
        names
    }

    /// The names an article is known by outside, as a new variant takes them.
    fn known_as(&self, article: &Article, made: Option<&str>) -> Map<String, Value> {
        let source = self.source();
        let mut known = Map::new();
        if let Some(key) = article.text("key") {
            known.insert(format!("{source}.variant"), json!(key));
        }
        if let Some(line) = article
            .text("line")
            .filter(|_| !article.is("twin") && !article.is("worded"))
        {
            known.insert(format!("{source}.words"), json!(line));
        }
        if let Some(made) = made {
            known.insert(format!("{source}.made"), json!(made));
        }
        known
    }

    /// What is written of it when its page is recorded: what stood on two articles, and the names of articles that are here.
    fn settle(&self) -> Option<Value> {
        let (mut twice, mut known) = (Vec::new(), Vec::new());
        for article in &self.articles {
            for (what, flag, said) in [
                ("words", "twin", "line"),
                ("sku", "sku_twice", "sku_said"),
                ("barcode", "barcode_twice", "barcode_said"),
            ] {
                if let Some(value) = article.text(said).filter(|_| article.is(flag)) {
                    twice.push(json!({"what": what, "value": value}));
                }
            }
            if let Some(sku) = article.of["known"]["sku"].as_str()
                && (!article.is("named") || !article.is("worded"))
            {
                let line = article
                    .text("line")
                    .filter(|_| !article.is("twin") && !article.is("worded"));
                known.push(json!({"sku": sku, "key": article.text("key"), "line": line}));
            }
        }
        (!twice.is_empty() || !known.is_empty()).then(|| json!({"twice": twice, "known": known}))
    }

    /// The command the product is, or why it is none. `taken`: the codes that are.
    fn planned(&self, taken: &mut BTreeSet<String>) -> ImportGroupPlan {
        let mut plan = self.command(taken);
        if !matches!(plan.plan, RowPlan::Fault(_)) && !self.voucher() {
            plan.settle = self.settle();
        }
        plan
    }

    /// The item's code: the handle in capitals.
    fn code(&self) -> String {
        let (code, whole) = code_of(&[&self.group.name]);
        let sign = self
            .articles
            .first()
            .and_then(|article| article.text("handle_sign"));
        if whole {
            code
        } else {
            signed(&code, sign.unwrap_or_default())
        }
    }

    fn voucher(&self) -> bool {
        self.articles.iter().any(|article| article.is("gift"))
    }

    fn command(&self, taken: &mut BTreeSet<String>) -> ImportGroupPlan {
        let handle = self.group.name.as_str();
        let stop = |field: &str, why: String| ImportGroupPlan::of(fault(field, why));
        if self.voucher() {
            return ImportGroupPlan::of(RowPlan::Skipped(
                "a voucher is no goods, and Ledger can't record vouchers yet".into(),
            ));
        }
        let Some(title) = self
            .articles
            .iter()
            .find_map(|article| article.text("title"))
        else {
            return stop("title", format!("{handle} has no title on any row"));
        };
        // the same size twice: which of them the shelf holds is a guess
        let mut keys: BTreeMap<String, i64> = BTreeMap::new();
        for article in &self.articles {
            let key = article.text("key").unwrap_or_default().to_uppercase();
            if let Some(first) = keys.insert(key, article.row) {
                return stop(
                    "option1",
                    format!(
                        "rows {first} and {} are one size of {handle}: nothing tells them apart",
                        article.row
                    ),
                );
            }
        }
        if let Some(article) = self.articles.iter().find(|one| one.text("moved").is_some()) {
            let was = article.text("moved").unwrap_or_default();
            return stop(
                "handle",
                format!(
                    "row {}: \"{}\" is here already, from the handle {was}: was the handle changed on the platform? Say which article it is, the other sizes follow: \
                     tql externalid map --source {source}.variant --external-id \"{key}\" --type variant --code <your SKU>. {NOT_RENAMED}",
                    article.row,
                    article.text("words").unwrap_or_default(),
                    source = self.source(),
                    key = article.text("key").unwrap_or_default(),
                ),
            );
        }
        let items: BTreeSet<&str> = self
            .articles
            .iter()
            .filter_map(|article| article.of["known"]["item"].as_str())
            .collect();
        if items.len() > 1 {
            let items: Vec<&str> = items.into_iter().collect();
            return stop(
                "handle",
                format!(
                    "{handle} is one product there and {} here: which of them a new size belongs to is yours to say",
                    items.join(" and ")
                ),
            );
        }
        // none of these sizes is here, but others of the handle are: a file of the new ones alone, or a product that had no sizes
        let item = items
            .into_iter()
            .next()
            .or_else(|| self.articles.iter().find_map(|article| article.text("kin")));
        let mut notes = Vec::new();
        let named = self
            .articles
            .iter()
            .find_map(|article| article.of["known"]["name"].as_str());
        if let Some(named) = named.filter(|named| *named != title) {
            notes.push(format!(
                "it is called \"{title}\" there and stays \"{named}\" here"
            ));
        }
        let new: Vec<&Article> = self
            .articles
            .iter()
            .filter(|article| article.of["known"].is_null())
            .collect();
        if new.is_empty() {
            let mut plan = ImportGroupPlan::of(RowPlan::Skipped("it is here already".into()));
            plan.note = (!notes.is_empty()).then(|| notes.join("; "));
            return plan;
        }
        // a size renamed looks like a new one, and its stock would be opened a second time. Two SKUs of the platform's own are two sizes
        if let Some(lost) = new.iter().find_map(|article| article.of["lost"].as_array())
            && new
                .iter()
                .any(|article| article.is("lost_made") || article.text("sku").is_none())
        {
            let list = |all: Vec<&str>| all.join(", ");
            return stop(
                "option1",
                format!(
                    "{handle}: {} are here and not in the file any more, and \"{}\" are new: the same goods under another name? Say it of each: \
                     tql externalid map --source {}.variant --external-id \"{}\" --type variant --code <your SKU>. {NOT_RENAMED}",
                    list(lost.iter().filter_map(Value::as_str).collect()),
                    list(
                        new.iter()
                            .filter_map(|article| article.text("key"))
                            .collect()
                    ),
                    self.source(),
                    new[0].text("key").unwrap_or_default()
                ),
            );
        }
        let code = self.code();
        if item.is_none() && self.held.contains(&code) {
            return stop(
                "handle",
                format!(
                    "there is an article {code} here already, and none of these sizes is known as one of its: give them your SKUs on the \
                     platform, or say which is which: tql externalid map --source {}.variant --external-id \"{}\" --type variant --code <your SKU>",
                    self.source(),
                    new[0].text("key").unwrap_or_default()
                ),
            );
        }
        let variants = self.variants(&new, taken, &mut notes);
        let (command, inputs) = match item {
            Some(item) => {
                notes.push(format!("{} sizes are new", variants.len()));
                ("variant.add", json!({"item": item, "variants": variants}))
            }
            None => {
                let mut inputs =
                    json!({"code": code, "name": title, "kind": "good", "variants": variants});
                // the business's own fields of an item, as the mapping fills them
                for (field, value) in self.group.rows.iter().flat_map(|(_, values)| values) {
                    if !ours(field) && inputs.get(field).is_none() {
                        inputs[field] = json!(value);
                    }
                }
                ("item.add", inputs)
            }
        };
        let mut plan = ImportGroupPlan::of(RowPlan::Command(RowCommand {
            command: command.into(),
            inputs: inputs.as_object().cloned().unwrap_or_default(),
            item_of_row: None,
            check_as: None,
        }));
        plan.note = (!notes.is_empty()).then(|| notes.join("; "));
        plan
    }

    /// The new variants, with what is said of them.
    fn variants(
        &self,
        new: &[&Article],
        taken: &mut BTreeSet<String>,
        notes: &mut Vec<String>,
    ) -> Vec<Value> {
        let names = self.names();
        let (mut variants, mut made) = (Vec::new(), Vec::new());
        let (mut left, mut more, mut twins) = (0, 0, Vec::new());
        for article in new {
            // its own SKU is free, or the books would have said so; a code we make gives way to every SKU of the file
            let own = article.text("sku").map(str::to_string);
            let code = own.clone().unwrap_or_else(|| {
                let (code, whole) = article.made(&self.group.name);
                if whole && !taken.contains(&code) {
                    code
                } else {
                    signed(&code, article.text("sign").unwrap_or_default())
                }
            });
            taken.insert(code.clone());
            let mut variant = json!({"sku": code});
            let mut attributes = Map::new();
            for ((_, value), name) in OPTIONS.iter().zip(&names) {
                if let Some(value) =
                    article
                        .values
                        .get(*value)
                        .map(|value| value.trim())
                        .filter(|value| {
                            !value.is_empty() && !value.eq_ignore_ascii_case("default title")
                        })
                {
                    attributes.insert(name.clone(), json!(value));
                }
            }
            if !attributes.is_empty() {
                variant["attributes"] = Value::Object(attributes);
            }
            match article.text("barcode") {
                Some(barcode) => variant["barcode"] = json!(barcode),
                None if article.text("barcode_said").is_some() => left += 1,
                None => {}
            }
            more += i32::from(article.is("more_barcodes"));
            if article.is("twin") {
                twins.push(article.text("words").unwrap_or_default());
            }
            let made_code = own.is_none().then_some(code.as_str());
            variant["known_as"] = Value::Object(self.known_as(article, made_code));
            if made_code.is_some() {
                made.push(code.clone());
            }
            variants.push(variant);
        }
        if !made.is_empty() {
            let shown: Vec<&str> = made.iter().take(3).map(String::as_str).collect();
            let rest = if made.len() > 3 { ", ..." } else { "" };
            notes.push(format!(
                "no SKU of its own: Ledger makes {} ({}{rest})",
                made.len(),
                shown.join(", ")
            ));
        }
        if left > 0 {
            notes.push(format!(
                "{left} barcodes are left out: on more than one article, or no code"
            ));
        }
        if more > 0 {
            notes.push("of several barcodes the first is kept".into());
        }
        if let Some(words) = twins.first() {
            notes.push(format!(
                "\"{words}\" is what another product is called too: an order by its words finds neither. Give one another title, or give them SKUs"
            ));
        }
        variants
    }
}

/// A field this kind reads itself; any other is the business's own field of an item.
fn ours(field: &str) -> bool {
    COLUMNS.contains(&field)
        || ["status", "source", "renamed"].contains(&field)
        || OPTIONS.iter().any(|(name, _)| *name == field)
}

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

/// The products kind's columns.
pub(crate) struct Products;

impl ImportColumns for Products {
    fn targets<'a>(
        &'a self,
        _tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
        _business: &'a str,
        targets: &'a mut Vec<ImportTarget>,
    ) -> Boxed<'a, ()> {
        // the business's own fields of an item stay, those whose value is a text
        targets.retain(|target| {
            target.custom
                && target.within.is_none()
                && !ours(&target.field)
                && matches!(target.kind, InputKind::Text | InputKind::Choice)
        });
        let mut fields = vec![
            target("handle", InputKind::Text, true),
            target("title", InputKind::Text, true),
        ];
        for (name, value) in OPTIONS {
            fields.push(target(name, InputKind::Text, false));
            fields.push(target(value, InputKind::Text, false));
        }
        fields.extend(
            ["sku", "barcode", "gift_card", "status", "shipped"]
                .map(|field| target(field, InputKind::Text, false)),
        );
        fields.push(target("source", InputKind::Code, true));
        let mut renamed = target("renamed", InputKind::Choice, false);
        renamed.choices = vec!["no".into()];
        fields.push(renamed);
        fields.append(targets);
        *targets = fields;
        Box::pin(async { Ok(()) })
    }

    fn file_only(&self, field: &str) -> bool {
        field == "source" || field == "renamed"
    }

    fn column_only(&self, field: &str) -> bool {
        field == "handle" || field == "title"
    }

    fn of_a_variant(&self, field: &str) -> bool {
        OPTIONS.iter().any(|(_, value)| *value == field)
    }

    fn mapped(&self, mapping: &ImportMapping) -> Option<String> {
        let source = mapping.fixed.get("source")?;
        // `<source>.variant` is a code too
        (source.trim().len() > LONGEST - ".variant".len())
            .then(|| format!("source: {} letters at most", LONGEST - ".variant".len()))
    }

    fn row(
        &self,
        _mapping: &ImportMapping,
        _uploaded_at: &str,
        _inputs: &mut Map<String, Value>,
        _warnings: &mut BTreeSet<String>,
    ) {
    }

    fn groups<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        batch: &'a str,
        mapping: &'a ImportMapping,
        groups: &'a [ImportGroup],
    ) -> Boxed<'a, Vec<ImportGroupPlan>> {
        Box::pin(async move {
            let mut ask = asked(batch, mapping);
            let rows: Vec<i64> = groups
                .iter()
                .flat_map(|group| group.rows.iter().map(|(row, _)| *row))
                .collect();
            ask["rows"] = json!(rows);
            let known: Value = sqlx::query_scalar("select mod_sales.products_known($1)")
                .bind(&ask)
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            let fields: Vec<&str> = known["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let mut products: Vec<Product> = groups
                .iter()
                .map(|group| Product {
                    cells: Cells { group, mapping },
                    group,
                    articles: articles(group, &known),
                    fields: fields.clone(),
                    held: BTreeSet::new(),
                })
                .collect();
            let items: Vec<String> = products.iter().map(Product::code).collect();
            let held: Vec<String> = sqlx::query_scalar("select mod_sales.items_held($1)")
                .bind(&items)
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            for (product, code) in products.iter_mut().zip(items) {
                product.held = held.iter().filter(|held| **held == code).cloned().collect();
            }
            let codes: Vec<String> = products
                .iter()
                .flat_map(|product| {
                    product
                        .articles
                        .iter()
                        .map(|article| article.made(&product.group.name).0)
                })
                .filter(|code| !code.is_empty())
                .collect();
            ask["codes"] = json!(codes);
            let taken: Value = sqlx::query_scalar("select mod_sales.codes_taken($1)")
                .bind(&ask)
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            let mut taken: BTreeSet<String> = taken
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|code| code.as_str().map(str::to_string))
                .collect();
            Ok(products
                .iter()
                .map(|product| product.planned(&mut taken))
                .collect())
        })
    }

    fn asks<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        batch: &'a str,
        mapping: &'a ImportMapping,
    ) -> Boxed<'a, Vec<(&'static str, Value)>> {
        Box::pin(async move {
            let said: Option<Value> = sqlx::query_scalar("select mod_sales.products_said($1)")
                .bind(asked(batch, mapping))
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            Ok(said.map(|said| ("products", said)).into_iter().collect())
        })
    }

    fn settled<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        mapping: &'a ImportMapping,
        settle: Vec<Value>,
    ) -> Boxed<'a, ()> {
        Box::pin(async move {
            if settle.is_empty() {
                return Ok(());
            }
            let all = |field: &str| -> Vec<Value> {
                settle
                    .iter()
                    .filter_map(|one| one[field].as_array())
                    .flatten()
                    .cloned()
                    .collect()
            };
            sqlx::query("select mod_sales.settle_products($1)")
                .bind(
                    json!({"source": mapping.fixed.get("source").map(|source| source.trim()),
                             "twice": all("twice"), "known": all("known")}),
                )
                .execute(&mut **tx)
                .await
                .map_err(database)?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_as_a_code() {
        for (parts, code, whole) in [
            (vec!["linen-shirt", "S", "Blue"], "LINEN-SHIRT-S-BLUE", true),
            (vec!["linen-shirt", "S / M"], "LINEN-SHIRT-S-M", true),
            (vec!["shoe", "42½"], "SHOE-42", false),
            (vec!["红茶"], "", false),
            (vec!["mug", "红"], "MUG", false),
        ] {
            assert_eq!(code_of(&parts), (code.to_string(), whole), "{parts:?}");
        }
        assert!(!code_of(&[&"a".repeat(65)]).1, "too long for a code");
    }

    #[test]
    fn a_code_with_its_signs_fits() {
        assert_eq!(signed("SHOE-42", "1F3A90BC"), "SHOE-42-1F3A90BC");
        assert_eq!(signed("", "1F3A90BC"), "P-1F3A90BC");
        assert_eq!(signed(&"A".repeat(90), "1F3A90BC").len(), LONGEST);
    }

    #[test]
    fn an_option_is_the_business_s_field() {
        let fields = ["size", "colour"];
        for (said, name) in [
            ("Size", "size"),
            ("Color", "colour"),
            ("Colour", "colour"),
            ("Shoe size", "Shoe-size"),
            ("尺码", "option-1"),
            ("", "option-1"),
        ] {
            assert_eq!(attribute(said, &fields, 1), name);
        }
        assert_eq!(attribute("Color", &[], 1), "Color");
    }
}
