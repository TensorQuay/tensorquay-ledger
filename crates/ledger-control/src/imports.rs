//! Imports, the part that reads and writes nothing (milestone M7, task 6b; design `m7-shared-services.md`, "Task 6b
//! in detail"): the targets a column may fill, the proposal that matches a file's headers to them, and the check of a
//! mapping. The gate reads the batch and writes the mapping; this module decides.

use ledger_api::{InputKind, InputSpec, Registry};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// A field of the record a column may fill: an input of the command a row becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub field: String,
    pub kind: InputKind,
    pub required: bool,
    pub choices: Vec<String>,
    /// A field of the business's own.
    pub custom: bool,
    /// The list it is a field of (`variants` for an item's SKU, barcode and attributes); none for an input of the
    /// command itself (task 6c).
    pub within: Option<String>,
}

/// One column of the file, and the target proposed for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    /// The column's number, from 1.
    pub column: usize,
    pub header: String,
    pub proposed: Option<String>,
    /// How it was matched: by the field's `name`, or by a `synonym`.
    pub by: Option<&'static str>,
}

/// A mapping: which target each column fills, and the values every row takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapping {
    pub columns: BTreeMap<usize, String>,
    pub fixed: BTreeMap<String, String>,
    /// What apply does with a code the business already holds: `skip` or `update`.
    pub on_duplicate: String,
}

/// A kind of import (M8, task 2c): what a row of it becomes, how its record is found, and what its headers may be
/// called. The core's three are [`CORE_IMPORT_KINDS`]; a module hands over its own, and the gate looks a batch's kind up
/// among the core's and its modules'.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportKind {
    /// Its word, as `control.import_kind` holds it: `parties`.
    pub kind: &'static str,
    /// The command a row becomes: `party.add`.
    pub command: &'static str,
    /// The record it adds, in the words of a fault: `party`.
    pub record: &'static str,
    /// The field that says which record a row is: a party's code, a variant's SKU. None: a row is never a duplicate
    /// of a record.
    pub key_target: Option<&'static str>,
    /// The command that updates a record the business already holds. None: a duplicate is skipped.
    pub update: Option<&'static str>,
    /// What a header may be called instead of its field's name: (field, words). Plain data: a header is compared in
    /// lower case, with everything but letters and digits taken out.
    pub synonyms: &'static [(&'static str, &'static [&'static str])],
    /// The field whose value makes one group of rows, wherever they stand in the file: an order's name. A group is one
    /// command and one event. None: a row is one command (M8, task 9a).
    pub group_by: Option<&'static str>,
    /// The fields that name a row's article outside, its handle first (`linen-shirt - S / Blue`): when the file's `source` is given and the
    /// first of them is a column, they make the group in place of `group_by`. Empty for most (M8, section 32).
    pub outside_by: &'static [&'static str],
    /// A prefix whose fields any word may follow, always a value for every row: `method.` says which way to pay of the
    /// business a platform's word is.
    pub open: Option<&'static str>,
    /// Whether the kind is part of its rows' keys: of every kind since task 9a. The older kinds keep the keys they had, else
    /// a file applied before would be applied again.
    pub keyed: bool,
    /// Whether its file holds people's names, addresses or numbers, whatever record it makes: its samples, and the reasons that may
    /// quote a cell, are given to who holds the class `personal`, and each such read is logged (M8, task 9a: a file of orders does).
    pub personal: bool,
}

/// The core's kinds of import, in the order of migration 0060's backfill.
pub const CORE_IMPORT_KINDS: [ImportKind; 3] = [
    ImportKind {
        kind: "parties",
        command: "party.add",
        record: "party",
        key_target: Some("code"),
        update: Some("party.update"),
        synonyms: PARTY_SYNONYMS,
        group_by: None,
        outside_by: &[],
        open: None,
        keyed: false,
        personal: true,
    },
    ImportKind {
        kind: "items",
        command: "item.add",
        record: "item",
        key_target: Some("sku"),
        update: None,
        synonyms: ITEM_SYNONYMS,
        group_by: None,
        outside_by: &[],
        open: None,
        keyed: false,
        personal: false,
    },
    // a row is one posting of two lines, out of the set-up's opening accounts (M7, task 7b)
    ImportKind {
        kind: "opening_balances",
        command: "journal.post",
        record: "opening",
        key_target: None,
        update: None,
        synonyms: OPENING_SYNONYMS,
        group_by: None,
        outside_by: &[],
        open: None,
        keyed: false,
        personal: false,
    },
];

/// A kind of import among `kinds`, by its word.
pub fn kind_in<'a>(kinds: &'a [ImportKind], kind: &str) -> Option<&'a ImportKind> {
    kinds.iter().find(|known| known.kind == kind)
}

/// The command a row of one of the core's kinds becomes, and the record it adds. None for a kind the core does not
/// map: a module's is looked up among the gate's kinds.
pub fn command_of(kind: &str) -> Option<(&'static str, &'static str)> {
    kind_in(&CORE_IMPORT_KINDS, kind).map(|known| (known.command, known.record))
}

const PARTY_SYNONYMS: &[(&str, &[&str])] = &[
    (
        "code",
        &[
            "customer no",
            "customer number",
            "customer id",
            "customer code",
            "supplier no",
            "supplier code",
            "account no",
            "no",
            "id",
        ],
    ),
    (
        "name",
        &[
            "full name",
            "customer name",
            "company name",
            "company",
            "customer",
            "supplier",
        ],
    ),
    ("kind", &["type"]),
    (
        "phone",
        &[
            "mobile",
            "tel",
            "telephone",
            "contact no",
            "phone no",
            "phone number",
            "handphone",
        ],
    ),
    ("email", &["mail", "email address"]),
];

const ITEM_SYNONYMS: &[(&str, &[&str])] = &[
    (
        "code",
        &[
            "item code",
            "item no",
            "product code",
            "product no",
            "article",
        ],
    ),
    (
        "name",
        &[
            "item name",
            "product name",
            "product",
            "description",
            "item",
        ],
    ),
    ("sku", &["stock code", "variant"]),
    ("barcode", &["ean", "upc", "gtin"]),
    ("unit", &["uom", "unit of measure"]),
];

const OPENING_SYNONYMS: &[(&str, &[&str])] = &[
    ("account", &["account code", "location", "store", "place"]),
    ("sku", &["stock code", "variant", "item code"]),
    ("quantity", &["qty", "on hand", "count", "stock", "units"]),
    ("amount", &["balance", "value", "cash"]),
];

/// The targets of an opening: the account, and its SKU and quantity (things) or its amount (money), and when it takes
/// effect. Not a command's inputs: a row becomes two lines of `journal.post` (M7, task 7b).
fn opening_targets() -> Vec<Target> {
    let target = |field: &str, kind: InputKind, required: bool| Target {
        field: field.into(),
        kind,
        required,
        choices: Vec::new(),
        custom: false,
        within: None,
    };
    vec![
        target("account", InputKind::Code, true),
        target("sku", InputKind::Code, false),
        target("quantity", InputKind::Decimal, false),
        target("amount", InputKind::Decimal, false),
        target("effective_at", InputKind::Time, true),
    ]
}

/// A header or a name as it is compared: lower case, letters and digits only.
pub fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn target_from(spec: &InputSpec, required: bool) -> Target {
    Target {
        field: spec.name.clone(),
        kind: spec.kind,
        required,
        choices: spec.choices.clone(),
        custom: spec.custom,
        within: None,
    }
}

/// The targets of a kind, from the registry as the business has it now (its own fields among the inputs). A list of
/// records, an item's variants, gives its own fields: a row is the record and one of them. When it takes effect is
/// not a target: an imported record holds from the moment it is applied.
pub fn targets(kind: &ImportKind, registry: &Registry) -> Result<Vec<Target>, String> {
    if kind.kind == "opening_balances" {
        return Ok(opening_targets());
    }
    let command = kind.command;
    let info = registry
        .command(command)
        .ok_or_else(|| format!("the registry has no command {command}"))?;
    let mut targets = Vec::new();
    for spec in &info.inputs {
        match spec.kind {
            InputKind::Time | InputKind::Pairs | InputKind::Texts => {}
            InputKind::Records => targets.extend(
                spec.fields
                    .iter()
                    .filter(|field| {
                        !matches!(
                            field.kind,
                            InputKind::Pairs | InputKind::Records | InputKind::Texts
                        )
                    })
                    .map(|field| Target {
                        within: Some(spec.name.clone()),
                        ..target_from(field, spec.required && field.required)
                    }),
            ),
            _ => targets.push(target_from(spec, spec.required)),
        }
    }
    Ok(targets)
}

/// The target of a name: one of the list, or an attribute of an item's variant (`attribute.<name>`).
pub fn target_of(kind: &ImportKind, targets: &[Target], field: &str) -> Option<Target> {
    if let Some(found) = targets.iter().find(|target| target.field == field) {
        return Some(found.clone());
    }
    if let Some(prefix) = kind.open
        && field
            .strip_prefix(prefix)
            .is_some_and(|word| !plain(word).is_empty())
    {
        return Some(Target {
            field: field.to_string(),
            kind: InputKind::Code,
            required: false,
            choices: Vec::new(),
            custom: false,
            within: None,
        });
    }
    let name = field
        .strip_prefix("attribute.")
        .filter(|_| kind.kind == "items")?;
    let mut chars = name.chars();
    let named = chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    named.then(|| Target {
        field: field.to_string(),
        kind: InputKind::Text,
        required: false,
        choices: Vec::new(),
        custom: false,
        within: Some("variants".into()),
    })
}

/// The proposal: each header matched to a target by its name, or else by a synonym; a target is proposed once, for
/// the first column that matches. Nothing is guessed from the values.
pub fn propose(kind: &ImportKind, headers: &[String], targets: &[Target]) -> Vec<Proposed> {
    // Another import of the same record keeps the core's names for its columns.
    let inherited = CORE_IMPORT_KINDS
        .iter()
        .filter(|core| core.record == kind.record && core.kind != kind.kind)
        .flat_map(|core| core.synonyms);
    let synonyms = kind.synonyms.iter().chain(inherited);
    let mut proposal: Vec<Proposed> = headers
        .iter()
        .enumerate()
        .map(|(index, header)| Proposed {
            column: index + 1,
            header: header.clone(),
            proposed: None,
            by: None,
        })
        .collect();
    let mut taken: Vec<String> = Vec::new();
    // names first: a column that says the field's own name has it before one that says a synonym
    for by in ["name", "synonym"] {
        for column in proposal
            .iter_mut()
            .filter(|column| column.proposed.is_none())
        {
            let header = plain(&column.header);
            if header.is_empty() {
                continue;
            }
            let found = targets.iter().find(|target| {
                !taken.contains(&target.field)
                    && match by {
                        "name" => plain(&target.field) == header,
                        _ => synonyms.clone().any(|(field, words)| {
                            *field == target.field && words.iter().any(|word| plain(word) == header)
                        }),
                    }
            });
            // an attribute of an item's variant, as the export names its column (M7, task 8b): the word in any case,
            // the attribute's name as written
            let attribute = (by == "name")
                .then(|| attribute_of(kind, targets, &column.header))
                .flatten()
                .filter(|target| !taken.contains(&target.field));
            if let Some(target) = found.cloned().or(attribute) {
                taken.push(target.field.clone());
                column.proposed = Some(target.field.clone());
                column.by = Some(by);
            }
        }
    }
    proposal
}

/// The target of a header that names an attribute: `attribute.<name>`, the word in any case.
fn attribute_of(kind: &ImportKind, targets: &[Target], header: &str) -> Option<Target> {
    let header = header.trim();
    let (word, name) = header.split_once('.')?;
    if !word.eq_ignore_ascii_case("attribute") {
        return None;
    }
    target_of(kind, targets, &format!("attribute.{name}"))
}

/// The required targets no column of the proposal fills.
pub fn missing(proposal: &[Proposed], targets: &[Target]) -> Vec<String> {
    targets
        .iter()
        .filter(|target| target.required)
        .filter(|target| {
            !proposal
                .iter()
                .any(|column| column.proposed.as_deref() == Some(&target.field))
        })
        .map(|target| target.field.clone())
        .collect()
}

impl Mapping {
    /// From the inputs of `import.map`: `columns` (a column's number to its target, `-` for none), `proposed` (take
    /// the proposal for the columns not named), `fixed` (a target to the value every row takes), `on_duplicate`.
    pub fn parse(inputs: &Map<String, Value>, proposal: &[Proposed]) -> Result<Self, Vec<String>> {
        let mut faults = Vec::new();
        let mut columns = BTreeMap::new();
        if inputs.get("proposed").and_then(Value::as_bool) == Some(true) {
            for column in proposal {
                if let Some(field) = &column.proposed {
                    columns.insert(column.column, field.clone());
                }
            }
        }
        for (number, field) in inputs
            .get("columns")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let field = field.as_str().unwrap_or_default();
            match number.parse::<usize>() {
                Ok(column) if column >= 1 => {
                    if field == "-" {
                        columns.remove(&column);
                    } else {
                        columns.insert(column, field.to_string());
                    }
                }
                _ => faults.push(format!(
                    "columns: {number} is not a column's number (columns are numbered from 1)"
                )),
            }
        }
        let fixed: BTreeMap<String, String> = inputs
            .get("fixed")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(field, value)| {
                (
                    field.clone(),
                    value.as_str().unwrap_or_default().to_string(),
                )
            })
            .collect();
        let on_duplicate = inputs
            .get("on_duplicate")
            .and_then(Value::as_str)
            .unwrap_or("skip");
        if !matches!(on_duplicate, "skip" | "update") {
            faults.push(format!(
                "on_duplicate: {on_duplicate} is not skip or update"
            ));
        }
        if columns.is_empty() && faults.is_empty() {
            faults.push("the mapping maps nothing: name the columns, or take the proposal".into());
        }
        if !faults.is_empty() {
            return Err(faults);
        }
        Ok(Self {
            columns,
            fixed,
            on_duplicate: on_duplicate.to_string(),
        })
    }

    /// The mapping as it is kept.
    pub fn to_json(&self) -> Value {
        let columns: Map<String, Value> = self
            .columns
            .iter()
            .map(|(column, field)| (column.to_string(), json!(field)))
            .collect();
        json!({"columns": columns, "fixed": self.fixed, "on_duplicate": self.on_duplicate})
    }

    /// A mapping as it was kept.
    pub fn from_json(kept: &Value) -> Option<Self> {
        let mut columns = BTreeMap::new();
        for (number, field) in kept.get("columns")?.as_object()? {
            columns.insert(number.parse::<usize>().ok()?, field.as_str()?.to_string());
        }
        let mut fixed = BTreeMap::new();
        for (field, value) in kept
            .get("fixed")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            fixed.insert(field.clone(), value.as_str()?.to_string());
        }
        Some(Self {
            columns,
            fixed,
            on_duplicate: kept
                .get("on_duplicate")
                .and_then(Value::as_str)
                .unwrap_or("skip")
                .to_string(),
        })
    }
}

/// What a target takes, in words.
fn takes(target: &Target) -> String {
    match target.kind {
        InputKind::Integer => "a whole number".into(),
        InputKind::Decimal => "a decimal number".into(),
        InputKind::Date => "a day, such as 2027-01-31".into(),
        InputKind::Choice => format!("one of {}", target.choices.join(", ")),
        InputKind::Flag => "yes or no".into(),
        InputKind::Code => "a code".into(),
        InputKind::Codes => "a list of codes".into(),
        _ => "text".into(),
    }
}

/// The faults of a mapping, each named by its column and its field. `fits` says whether a text is a value of a
/// target, as the command itself would judge it. Whether a column's values fit is the gate's to read (`misfit`).
pub fn check(
    kind: &ImportKind,
    mapping: &Mapping,
    targets: &[Target],
    headers: &[String],
    fits: &dyn Fn(&Target, &str) -> bool,
) -> Vec<String> {
    let what = kind.record;
    let there_are = targets
        .iter()
        .map(|target| target.field.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let named = |column: usize| match headers.get(column - 1) {
        Some(header) if !header.is_empty() => format!("column {column} ({header})"),
        _ => format!("column {column}"),
    };
    let mut faults = Vec::new();
    // which column fills each target, in the columns' order
    let mut filled: BTreeMap<&str, usize> = BTreeMap::new();
    for (column, field) in &mapping.columns {
        if *column > headers.len() {
            faults.push(format!(
                "column {column}: the file has {} columns",
                headers.len()
            ));
            continue;
        }
        if target_of(kind, targets, field).is_none() {
            faults.push(format!(
                "{}: there is no field {field} on {what}; the fields are {there_are}",
                named(*column)
            ));
            continue;
        }
        match filled.get(field.as_str()) {
            Some(first) => faults.push(format!(
                "{}: {field} is already filled by {}",
                named(*column),
                named(*first)
            )),
            None => {
                filled.insert(field, *column);
            }
        }
    }
    if let Some(prefix) = kind.open {
        for (column, field) in &mapping.columns {
            if field.starts_with(prefix) {
                faults.push(format!(
                    "{}: {field} is one value for the whole file, not a column's",
                    named(*column)
                ));
            }
        }
    }
    for (field, value) in &mapping.fixed {
        let Some(target) = target_of(kind, targets, field) else {
            faults.push(format!(
                "{field}: there is no field {field} on {what}; the fields are {there_are}"
            ));
            continue;
        };
        if let Some(column) = filled.get(field.as_str()) {
            faults.push(format!(
                "{field}: it is set for every row and also filled by {}",
                named(*column)
            ));
        }
        if !fits(&target, value) {
            faults.push(format!(
                "{field}: every row would take \"{value}\", which is not {}",
                takes(&target)
            ));
        }
    }
    if mapping.on_duplicate == "update" && kind.update.is_none() {
        faults.push(if kind.kind == "opening_balances" {
            format!(
                "on_duplicate: an opening has no record to update: an import of {} takes skip",
                kind.kind
            )
        } else if kind.kind == "items" {
            format!(
                "on_duplicate: a {what}'s variant has no update: an import of {} takes skip",
                kind.kind
            )
        } else {
            format!("on_duplicate: an import of {} takes skip", kind.kind)
        });
    }
    for target in targets.iter().filter(|target| target.required) {
        if !filled.contains_key(target.field.as_str()) && !mapping.fixed.contains_key(&target.field)
        {
            faults.push(format!(
                "{}: required, and nothing fills it: map a column to it, or set it for every row",
                target.field
            ));
        }
    }
    faults
}

/// The fault of a column none of whose values fits its target, with the first value it holds; or, for who may not read it, with that
/// value's row and the class that keeps it (M8).
pub fn misfit(
    column: usize,
    header: &str,
    target: &Target,
    row: i32,
    first: Result<&str, &str>,
) -> String {
    let first = match first {
        Ok(value) => format!("the first is \"{value}\""),
        Err(class) => {
            format!("the first, in row {row}, is of the class {class}, which you do not hold")
        }
    };
    format!(
        "column {column} ({header}): none of its values is {} ({first}): it cannot fill {}",
        takes(target),
        target.field
    )
}

/// A text of a file as the value of a target, as the command takes it: a whole number, yes or no, a list of codes,
/// or the text itself, with the guard an export put before it taken off (M7, task 8b): a file Ledger wrote comes
/// back as it was. A code never starts as a formula does, so it is never guarded.
pub fn value_of(target: &Target, text: &str) -> Result<Value, String> {
    match target.kind {
        InputKind::Integer => text
            .trim()
            .parse::<i64>()
            .map(Value::from)
            .map_err(|_| format!("\"{text}\" is not a whole number")),
        InputKind::Flag => match text.trim().to_lowercase().as_str() {
            "yes" | "y" | "true" | "1" => Ok(Value::Bool(true)),
            "no" | "n" | "false" | "0" => Ok(Value::Bool(false)),
            _ => Err(format!("\"{text}\" is not yes or no")),
        },
        InputKind::Codes => Ok(Value::Array(
            text.split([',', ';', '|'])
                .map(str::trim)
                .filter(|code| !code.is_empty())
                .map(|code| Value::String(code.to_string()))
                .collect(),
        )),
        _ => Ok(Value::String(ledger_api::file::unguarded(text).to_string())),
    }
}

/// A target as an input of its command.
pub fn spec_of(target: &Target) -> InputSpec {
    let mut spec = InputSpec::new(&target.field, target.kind, target.required, &target.field);
    spec.choices = target.choices.clone();
    spec
}

// ---- M7, task 6c: the preview (design "Task 6c in detail").

/// The key of a row's command: the same file with the same mapping gives the same keys, so that applying a file
/// twice is all replays. A digest is 128 digits; 32 of each keep the key well within its 200 characters.
pub fn row_key(file_digest: &str, mapping_digest: &str, row: i64) -> String {
    let short = |digest: &str| digest.chars().take(32).collect::<String>();
    format!(
        "import:{}:{}:{row}",
        short(file_digest),
        short(mapping_digest)
    )
}

/// Whether a key is one of these: a row of a file is brought in again after what stood in its way is gone, so no refusal is kept under it
/// (M8).
pub fn is_row_key(key: &str) -> bool {
    let parts: Vec<&str> = key.split(':').collect();
    // a row asked again after its request ended has the number of the try behind its key (`control.row_tries`)
    let of_a_try =
        |last: &&str, before: &[&str]| last.parse::<i64>().is_ok() && names_a_row(before);
    names_a_row(&parts)
        || parts
            .split_last()
            .is_some_and(|(last, before)| of_a_try(last, before))
}

/// `import:<file>:<mapping>:<row>`, or with its kind before the file.
fn names_a_row(parts: &[&str]) -> bool {
    let digest = |part: &&str| part.len() == 32 && part.chars().all(|c| c.is_ascii_hexdigit());
    let [first, .., file, mapping, row] = parts else {
        return false;
    };
    *first == "import" && digest(file) && digest(mapping) && row.parse::<i64>().is_ok()
}

/// The key of a row's command, or of a group's, whose key is its first row's.
pub fn key_of(kind: &ImportKind, file_digest: &str, mapping_digest: &str, row: i64) -> String {
    let key = row_key(file_digest, mapping_digest, row);
    if kind.keyed {
        key.replacen("import:", &format!("import:{}:", kind.kind), 1)
    } else {
        key
    }
}

/// What the gate found about a row, in the batch and in the record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Situation {
    /// An event holds the row's key: the same file with the same mapping was applied before.
    pub done: bool,
    /// An earlier row with the same key: the first of them.
    pub first_row: Option<i64>,
    /// The key as the business holds it, when it does.
    pub record: Option<String>,
    /// The item's code as the business holds it, when it does (an items file).
    pub item_held: Option<String>,
    /// The row that adds the item, with its cells, when it is an earlier row of the file.
    pub item_row: Option<(i64, Vec<String>)>,
    /// The number of the request that holds the row's command for approval, while it is pending (task 6d).
    pub held: Option<String>,
    /// How the row's request ended, in words, when that is the last word: a person said no, or it was taken back (M8).
    pub ended: Option<String>,
}

/// A command a row becomes.
#[derive(Debug, Clone, PartialEq)]
pub struct RowCommand {
    pub command: String,
    pub inputs: Map<String, Value>,
    /// The earlier row that adds this variant's item.
    pub item_of_row: Option<i64>,
    /// How the preview checks it when it cannot be run as it will be applied: the item with this variant alone.
    pub check_as: Option<(String, Map<String, Value>)>,
}

/// A fault of a row itself, named by its column, its header and its field when it is in a cell of the row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowFault {
    pub column: Option<usize>,
    pub header: Option<String>,
    pub field: Option<String>,
    pub why: String,
}

/// What a row is.
#[derive(Debug, Clone, PartialEq)]
pub enum RowPlan {
    Done,
    /// Its command is held for approval: the request's number (task 6d).
    Held(String),
    DuplicateOfRow(i64),
    DuplicateOfRecord(String),
    Fault(RowFault),
    Command(RowCommand),
    /// Nothing to book, and nothing wrong: why (M8, task 9a). It is settled, as a duplicate is.
    Skipped(String),
}

/// A group of rows as a module plans it: the values of its rows, each by its field, an empty cell left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// Its first row, whose key is the group's.
    pub row: i64,
    pub name: String,
    pub rows: Vec<(i64, BTreeMap<String, String>)>,
    /// Its command was committed before: the module says what is left to ask.
    pub done: bool,
}

/// What came of a group.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupPlan {
    pub plan: RowPlan,
    /// Said beside its outcome: that a known order was shipped, or has another total now.
    pub note: Option<String>,
    /// What the module writes of it when the page is recorded: its own to read.
    pub settle: Option<Value>,
}

impl GroupPlan {
    pub fn of(plan: RowPlan) -> Self {
        Self {
            plan,
            note: None,
            settle: None,
        }
    }
}

/// An account as the business holds it: what it holds (`quantity`, `money`, `boundary`) and, for money, its currency.
/// An opening row is checked as its account is (M7, task 7b).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldAccount {
    pub kind: String,
    pub currency: Option<String>,
}

/// What decides a row: the batch's kind and mapping, the targets of the command that adds, the inputs of the command
/// that updates, the header row, how the command judges a value, and the business's accounts (for opening balances;
/// empty for every other kind).
#[derive(Clone, Copy)]
pub struct Planner<'a> {
    pub kind: &'a ImportKind,
    pub mapping: &'a Mapping,
    pub targets: &'a [Target],
    pub update: &'a [String],
    pub headers: &'a [String],
    pub fits: &'a dyn Fn(&Target, &str) -> bool,
    pub accounts: &'a BTreeMap<String, HeldAccount>,
}

/// A value a row gives: the column it is in (none for a value every row takes), its target, the text.
struct Given {
    column: Option<usize>,
    target: Target,
    text: String,
}

impl Given {
    fn empty(&self) -> bool {
        self.text.trim().is_empty()
    }
}

impl Planner<'_> {
    /// What a row is, found in this order: done; held for approval; not wanted, by who decided it; a duplicate of an earlier row; a duplicate of the record (unless the
    /// mapping updates it); a fault of its own; else the command it becomes, with its inputs.
    pub fn row(&self, cells: &[String], situation: &Situation) -> RowPlan {
        if situation.done {
            return RowPlan::Done;
        }
        if let Some(request) = &situation.held {
            return RowPlan::Held(request.clone());
        }
        if let Some(why) = &situation.ended {
            return RowPlan::Skipped(why.clone());
        }
        if let Some(first) = situation.first_row {
            return RowPlan::DuplicateOfRow(first);
        }
        if let Some(held) = &situation.record {
            return match self.kind.update {
                Some(command) if self.mapping.on_duplicate == "update" => {
                    self.update(command, cells, held)
                }
                _ => RowPlan::DuplicateOfRecord(held.clone()),
            };
        }
        match self.kind.kind {
            "items" => self.item(cells, situation),
            "opening_balances" => self.opening(cells),
            _ => self.add(cells),
        }
    }

    /// The values of a row: the mapped cells in the order of their columns, then the values every row takes.
    fn given(&self, cells: &[String]) -> Vec<Given> {
        let mut given = Vec::new();
        for (column, field) in &self.mapping.columns {
            if let Some(target) = target_of(self.kind, self.targets, field) {
                let text = cells.get(column - 1).cloned().unwrap_or_default();
                given.push(Given {
                    column: Some(*column),
                    target,
                    text,
                });
            }
        }
        for (field, text) in &self.mapping.fixed {
            if let Some(target) = target_of(self.kind, self.targets, field) {
                given.push(Given {
                    column: None,
                    target,
                    text: text.clone(),
                });
            }
        }
        given
    }

    /// The values of a row of a group, by field: its first value that doesn't fit is its fault, which names the row.
    pub fn values(&self, row: i64, cells: &[String]) -> Result<BTreeMap<String, String>, RowFault> {
        let given = self.given(cells);
        if let Some(mut fault) = self.fault(&given, &|_| true, &|_| false) {
            fault.why = format!("row {row}: {}", fault.why);
            return Err(fault);
        }
        Ok(given
            .into_iter()
            .filter(|one| !one.empty())
            .map(|one| {
                let text = ledger_api::file::unguarded(one.text.trim()).to_string();
                (one.target.field, text)
            })
            .collect())
    }

    /// The header of a column, counted from 1, as the file has it: what a row's fault names (task 6c), for any kind.
    fn header_of(&self, column: Option<usize>) -> Option<String> {
        column.and_then(|column| self.headers.get(column - 1).cloned())
    }

    /// The row's first fault among the values looked at, in the order of its columns: one its command requires that
    /// is empty, or one its field does not take. What is required is the command's: an update requires nothing but
    /// its key.
    fn fault(
        &self,
        given: &[Given],
        looked_at: &dyn Fn(&Target) -> bool,
        required: &dyn Fn(&Target) -> bool,
    ) -> Option<RowFault> {
        let named = |one: &Given, why: String| RowFault {
            column: one.column,
            header: self.header_of(one.column),
            field: Some(one.target.field.clone()),
            why,
        };
        for one in given.iter().filter(|one| looked_at(&one.target)) {
            if one.empty() {
                if required(&one.target) {
                    return Some(named(one, "required, and the cell is empty".into()));
                }
            } else if !(self.fits)(&one.target, &one.text) {
                return Some(named(
                    one,
                    format!("\"{}\" is not {}", one.text, takes(&one.target)),
                ));
            }
        }
        None
    }

    /// The inputs of the values taken: an empty one gives no input.
    fn inputs(given: &[Given], taken: &dyn Fn(&Target) -> bool) -> Map<String, Value> {
        given
            .iter()
            .filter(|one| taken(&one.target) && !one.empty())
            .map(|one| {
                let value = value_of(&one.target, &one.text).unwrap_or_else(|_| json!(one.text));
                (one.target.field.clone(), value)
            })
            .collect()
    }

    /// An opening (M7, task 7b): checked as its account is, then one `journal.post` of two lines: things out of
    /// `BND-OPENING` into a location, or money out of `OPENING` into where it is kept, in the account's currency.
    fn opening(&self, cells: &[String]) -> RowPlan {
        let given = self.given(cells);
        if let Some(fault) = self.fault(&given, &|_| true, &|target| target.required) {
            return RowPlan::Fault(fault);
        }
        let find = |field: &str| given.iter().find(|one| one.target.field == field);
        let value = |field: &str| find(field).filter(|one| !one.empty());
        let fault = |field: &str, why: String| {
            let one = find(field);
            RowPlan::Fault(RowFault {
                column: one.and_then(|one| one.column),
                header: self.header_of(one.and_then(|one| one.column)),
                field: Some(field.to_string()),
                why,
            })
        };
        let asked = value("account").map_or("", |one| one.text.trim());
        let Some((code, held)) = self
            .accounts
            .iter()
            .find(|(code, _)| code.eq_ignore_ascii_case(asked))
        else {
            return fault("account", format!("there is no account {asked}"));
        };
        let at = value("effective_at").map_or("", |one| one.text.trim());
        let above_zero = |text: &str| {
            ledger_expr::Decimal::parse(text).is_ok_and(|n| !n.is_negative() && !n.is_zero())
        };
        let (kind, lines) = match held.kind.as_str() {
            "quantity" => {
                if value("amount").is_some() {
                    return fault(
                        "amount",
                        format!("{code} holds things: a quantity and its SKU, not an amount"),
                    );
                }
                let Some(sku) = value("sku") else {
                    return fault(
                        "sku",
                        format!("{code} holds things: the SKU counted is required"),
                    );
                };
                let Some(quantity) = value("quantity") else {
                    return fault(
                        "quantity",
                        format!("{code} holds things: the quantity is required"),
                    );
                };
                let quantity = quantity.text.trim();
                if !above_zero(quantity) {
                    return fault("quantity", format!("{quantity}: an opening is above zero"));
                }
                let sku = sku.text.trim();
                (
                    "quantity",
                    json!([
                        {"account": "BND-OPENING", "sku": sku, "quantity": format!("-{quantity}")},
                        {"account": code, "sku": sku, "quantity": quantity},
                    ]),
                )
            }
            "money" => {
                let currency = held.currency.clone().unwrap_or_default();
                for counted in ["quantity", "sku"] {
                    if value(counted).is_some() {
                        return fault(
                            counted,
                            format!("{code} holds money ({currency}): an amount, not a quantity"),
                        );
                    }
                }
                let Some(amount) = value("amount") else {
                    return fault(
                        "amount",
                        format!("{code} holds money ({currency}): the amount is required"),
                    );
                };
                let minor = match crate::currencies::minor_of(&amount.text, &currency) {
                    Ok(minor) if minor > 0 => minor,
                    Ok(_) => {
                        return fault(
                            "amount",
                            format!("{}: an opening is above zero", amount.text.trim()),
                        );
                    }
                    Err(why) => return fault("amount", why),
                };
                (
                    "money",
                    json!([
                        {"account": "OPENING", "amount_minor": -minor, "currency": currency},
                        {"account": code, "amount_minor": minor, "currency": currency},
                    ]),
                )
            }
            other => {
                return fault(
                    "account",
                    format!(
                        "{code} is a {other} account: an opening is of a place that holds things or money"
                    ),
                );
            }
        };
        RowPlan::Command(RowCommand {
            command: "journal.post".into(),
            inputs: Map::from_iter([
                ("kind".to_string(), json!(kind)),
                ("effective_at".to_string(), json!(at)),
                ("lines".to_string(), lines),
            ]),
            item_of_row: None,
            check_as: None,
        })
    }

    /// A record of the command that adds: every value of the row.
    fn add(&self, cells: &[String]) -> RowPlan {
        let given = self.given(cells);
        if let Some(fault) = self.fault(&given, &|_| true, &|target| target.required) {
            return RowPlan::Fault(fault);
        }
        let command = self.kind.command;
        RowPlan::Command(RowCommand {
            command: command.into(),
            inputs: Self::inputs(&given, &|_| true),
            item_of_row: None,
            check_as: None,
        })
    }

    /// A record the business holds, updated: the values its update takes, the code as the business holds it. An empty
    /// cell keeps what the record holds.
    fn update(&self, command: &str, cells: &[String], held: &str) -> RowPlan {
        let given = self.given(cells);
        let key = self.kind.key_target.unwrap_or("code");
        let taken = |target: &Target| target.field != key && self.update.contains(&target.field);
        if let Some(fault) = self.fault(&given, &taken, &|_| false) {
            return RowPlan::Fault(fault);
        }
        let mut inputs = Self::inputs(&given, &taken);
        inputs.insert(key.into(), json!(held));
        RowPlan::Command(RowCommand {
            command: command.into(),
            inputs,
            item_of_row: None,
            check_as: None,
        })
    }

    /// A row of an items file: the item with its one variant; or a variant of an item the business holds; or a
    /// variant of the item an earlier row adds.
    fn item(&self, cells: &[String], situation: &Situation) -> RowPlan {
        let of_variant = |target: &Target| target.within.is_some();
        if let Some(item) = &situation.item_held {
            let given = self.given(cells);
            if let Some(fault) = self.fault(&given, &of_variant, &|target| target.required) {
                return RowPlan::Fault(fault);
            }
            let mut inputs = Self::variant(&given);
            inputs.insert("item".into(), json!(item));
            return RowPlan::Command(RowCommand {
                command: "variant.add".into(),
                inputs,
                item_of_row: None,
                check_as: None,
            });
        }
        let Some((row, item_cells)) = &situation.item_row else {
            return self.add_item(cells);
        };
        // the item as its row adds it: a fault there is this variant's too, as the item will not be there for it
        let RowPlan::Command(adds) = self.add_item(item_cells) else {
            return RowPlan::Fault(RowFault {
                column: None,
                header: None,
                field: None,
                why: format!(
                    "the row that adds its item, row {row}, has a fault of its own: correct row {row} first"
                ),
            });
        };
        let given = self.given(cells);
        if let Some(fault) = self.fault(&given, &of_variant, &|target| target.required) {
            return RowPlan::Fault(fault);
        }
        let variant = Self::variant(&given);
        let mut item = adds.inputs;
        let code = item.get("code").cloned().unwrap_or(Value::Null);
        item.insert("variants".into(), json!([variant.clone()]));
        let mut inputs = variant;
        inputs.insert("item".into(), code);
        RowPlan::Command(RowCommand {
            command: "variant.add".into(),
            inputs,
            item_of_row: Some(*row),
            check_as: Some(("item.add".into(), item)),
        })
    }

    /// The row that adds an item: the item's values, and the row's own variant as its one variant.
    fn add_item(&self, cells: &[String]) -> RowPlan {
        let given = self.given(cells);
        if let Some(fault) = self.fault(&given, &|_| true, &|target| target.required) {
            return RowPlan::Fault(fault);
        }
        let mut inputs = Self::inputs(&given, &|target| target.within.is_none());
        inputs.insert("variants".into(), json!([Self::variant(&given)]));
        RowPlan::Command(RowCommand {
            command: "item.add".into(),
            inputs,
            item_of_row: None,
            check_as: None,
        })
    }

    /// A variant's own values: its SKU, its barcode, its attributes by name.
    fn variant(given: &[Given]) -> Map<String, Value> {
        let mut variant = Self::inputs(given, &|target| {
            target.within.is_some() && !target.field.starts_with("attribute.")
        });
        let attributes: Map<String, Value> = given
            .iter()
            .filter(|one| !one.empty())
            .filter_map(|one| {
                let name = one.target.field.strip_prefix("attribute.")?;
                Some((name.to_string(), json!(one.text)))
            })
            .collect();
        if !attributes.is_empty() {
            variant.insert("attributes".into(), Value::Object(attributes));
        }
        variant
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledger_api::CommandInfo;

    const PARTIES: &ImportKind = &CORE_IMPORT_KINDS[0];
    const ITEMS: &ImportKind = &CORE_IMPORT_KINDS[1];
    const OPENINGS: &ImportKind = &CORE_IMPORT_KINDS[2];

    fn spec(name: &str, kind: InputKind, required: bool) -> InputSpec {
        InputSpec::new(name, kind, required, name)
    }

    /// The registry as a business has it: `party.add` with the business's field `visits`, `item.add` with `colour`.
    fn registry() -> Registry {
        let mut visits = spec("visits", InputKind::Integer, false);
        visits.custom = true;
        let mut tier = spec("tier", InputKind::Choice, false).choices(&["gold", "silver"]);
        tier.custom = true;
        let mut colour = spec("colour", InputKind::Text, true);
        colour.custom = true;
        Registry {
            version: "test".into(),
            commands: vec![
                CommandInfo {
                    name: "party.add".into(),
                    summary: "Add a party".into(),
                    inputs: vec![
                        spec("code", InputKind::Code, true),
                        spec("kind", InputKind::Choice, true).choices(&["person", "organisation"]),
                        spec("name", InputKind::Text, true),
                        spec("roles", InputKind::Codes, true),
                        spec("phone", InputKind::Text, false),
                        spec("email", InputKind::Text, false),
                        spec("effective_at", InputKind::Time, false),
                        visits,
                        tier,
                    ],
                },
                CommandInfo {
                    name: "item.add".into(),
                    summary: "Add an item".into(),
                    inputs: vec![
                        spec("code", InputKind::Code, true),
                        spec("name", InputKind::Text, true),
                        spec("kind", InputKind::Code, false),
                        spec("variants", InputKind::Records, true).fields(vec![
                            spec("sku", InputKind::Code, true),
                            spec("barcode", InputKind::Code, false),
                            spec("attributes", InputKind::Pairs, false),
                        ]),
                        spec("unit", InputKind::Code, false),
                        spec("effective_at", InputKind::Time, false),
                        colour,
                    ],
                },
            ],
            reads: vec![],
        }
    }

    fn names(targets: &[Target]) -> Vec<(&str, bool)> {
        targets
            .iter()
            .map(|t| (t.field.as_str(), t.required))
            .collect()
    }

    fn headers(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn the_targets_are_the_inputs_of_the_command_a_row_becomes() {
        assert_eq!(command_of("parties"), Some(("party.add", "party")));
        assert_eq!(command_of("items"), Some(("item.add", "item")));
        let parties = targets(PARTIES, &registry()).unwrap();
        assert_eq!(
            names(&parties),
            [
                ("code", true),
                ("kind", true),
                ("name", true),
                ("roles", true),
                ("phone", false),
                ("email", false),
                ("visits", false),
                ("tier", false)
            ]
        );
        assert!(parties[6].custom && !parties[0].custom);
        assert_eq!(parties[1].choices, ["person", "organisation"]);
        // an item's row is the item and its one variant: the variant's fields are targets of their own
        let items = targets(ITEMS, &registry()).unwrap();
        assert_eq!(
            names(&items),
            [
                ("code", true),
                ("name", true),
                ("kind", false),
                ("sku", true),
                ("barcode", false),
                ("unit", false),
                ("colour", true)
            ]
        );
        // an attribute of the variant is a target by its name, whatever the name
        let size = target_of(ITEMS, &items, "attribute.size").unwrap();
        assert_eq!((size.kind, size.required), (InputKind::Text, false));
        assert!(target_of(ITEMS, &items, "attribute.").is_none());
        assert!(target_of(ITEMS, &items, "attribute.Shoe Size").is_none());
        assert!(target_of(PARTIES, &parties, "attribute.size").is_none());
        assert!(target_of(PARTIES, &parties, "effective_at").is_none());
        assert_eq!(
            target_of(PARTIES, &parties, "phone").unwrap().field,
            "phone"
        );
        assert!(kind_in(&CORE_IMPORT_KINDS, "payroll").is_none());
    }

    /// IMP-002: each header matched to a field by its name or a synonym; an unmatched header is left for the person.
    #[test]
    fn imp_002_a_mapping_is_proposed() {
        let parties = targets(PARTIES, &registry()).unwrap();
        let proposal = propose(
            PARTIES,
            &headers(&[
                "Customer no.",
                "Full name",
                "Type",
                "Phone",
                "E-mail",
                "Grade",
                "VISITS",
                "",
                "Mobile",
            ]),
            &parties,
        );
        let found: Vec<(usize, Option<&str>, Option<&str>)> = proposal
            .iter()
            .map(|p| (p.column, p.proposed.as_deref(), p.by))
            .collect();
        assert_eq!(
            found,
            [
                (1, Some("code"), Some("synonym")),
                (2, Some("name"), Some("synonym")),
                (3, Some("kind"), Some("synonym")),
                (4, Some("phone"), Some("name")),
                (5, Some("email"), Some("name")),
                // no such field: left for the person
                (6, None, None),
                // a field of the business's own, by its name, whatever the case
                (7, Some("visits"), Some("name")),
                (8, None, None),
                // phone is proposed once: the first column that matches has it
                (9, None, None),
            ]
        );
        assert_eq!(proposal[0].header, "Customer no.");
        // the required targets the proposal does not fill
        assert_eq!(missing(&proposal, &parties), ["roles"]);
        // the clean file's headers are the fields' own names
        let clean = propose(
            PARTIES,
            &headers(&["code", "name", "kind", "phone", "email", "grade"]),
            &parties,
        );
        assert_eq!(
            clean
                .iter()
                .map(|p| (p.proposed.as_deref(), p.by))
                .collect::<Vec<_>>(),
            [
                (Some("code"), Some("name")),
                (Some("name"), Some("name")),
                (Some("kind"), Some("name")),
                (Some("phone"), Some("name")),
                (Some("email"), Some("name")),
                (None, None)
            ]
        );
        // an items file: the synonyms are the kind's own ("Description" is an item's name, "Type" is nothing here)
        let items = targets(ITEMS, &registry()).unwrap();
        let proposal = propose(
            ITEMS,
            &headers(&[
                "Item code",
                "Description",
                "SKU",
                "EAN",
                "UOM",
                "Colour",
                "Type",
                "Customer no.",
            ]),
            &items,
        );
        assert_eq!(
            proposal
                .iter()
                .map(|p| p.proposed.as_deref())
                .collect::<Vec<_>>(),
            [
                Some("code"),
                Some("name"),
                Some("sku"),
                Some("barcode"),
                Some("unit"),
                Some("colour"),
                None,
                None
            ]
        );
        assert_eq!(missing(&proposal, &items), Vec::<String>::new());
    }

    fn inputs(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn a_mapping_is_read_from_its_inputs_and_the_proposal() {
        let parties = targets(PARTIES, &registry()).unwrap();
        let proposal = propose(
            PARTIES,
            &headers(&["Customer no.", "Full name", "Type", "Notes", "Phone"]),
            &parties,
        );
        // the columns named, and nothing else
        let named = Mapping::parse(
            &inputs(json!({"columns": {"1": "code", "4": "name"}})),
            &proposal,
        )
        .unwrap();
        assert_eq!(
            named.columns,
            BTreeMap::from([(1, "code".to_string()), (4, "name".to_string())])
        );
        assert_eq!(
            (named.fixed.len(), named.on_duplicate.as_str()),
            (0, "skip")
        );
        // the proposal taken, a column named over it, a column ignored, and fixed values
        let taken = Mapping::parse(
            &inputs(json!({"proposed": true, "columns": {"2": "-", "4": "name"}, "fixed": {"roles": "customer,supplier"},
                           "on_duplicate": "update"})),
            &proposal,
        )
        .unwrap();
        assert_eq!(
            taken.columns,
            BTreeMap::from([
                (1, "code".to_string()),
                (3, "kind".to_string()),
                (4, "name".to_string()),
                (5, "phone".to_string())
            ])
        );
        assert_eq!(
            taken.fixed,
            BTreeMap::from([("roles".to_string(), "customer,supplier".to_string())])
        );
        assert_eq!(taken.on_duplicate, "update");
        // as it is kept, and read back
        assert_eq!(
            taken.to_json(),
            json!({"columns": {"1": "code", "3": "kind", "4": "name", "5": "phone"}, "fixed": {"roles": "customer,supplier"},
                   "on_duplicate": "update"})
        );
        assert_eq!(Mapping::from_json(&taken.to_json()), Some(taken.clone()));
        assert_eq!(Mapping::from_json(&json!({"columns": {"x": "code"}})), None);
        // what is not a mapping
        for (given, word) in [
            (json!({"columns": {"first": "code"}}), "first"),
            (json!({"columns": {"0": "code"}}), "0"),
            (
                json!({"on_duplicate": "merge", "columns": {"1": "code"}}),
                "merge",
            ),
            (json!({}), "nothing"),
            (json!({"fixed": {"roles": "customer"}}), "nothing"),
        ] {
            let faults = Mapping::parse(&inputs(given.clone()), &proposal).unwrap_err();
            assert!(
                faults.iter().any(|fault| fault.contains(word)),
                "{given}: {faults:?}"
            );
        }
    }

    /// IMP-003: a mapping is checked against the targets; each fault names its column and its field.
    #[test]
    fn imp_003_a_mapping_s_faults_are_named_by_column_and_field() {
        let parties = targets(PARTIES, &registry()).unwrap();
        let heads = headers(&[
            "Customer no.",
            "Full name",
            "Type",
            "Phone",
            "E-mail",
            "Joined",
        ]);
        let fits = |target: &Target, text: &str| match target.kind {
            InputKind::Choice => target.choices.iter().any(|choice| choice == text),
            InputKind::Codes | InputKind::Code => !text.contains(' '),
            _ => true,
        };
        let faults = |given: Value| {
            let proposal = propose(PARTIES, &heads, &parties);
            let mapping = Mapping::parse(&inputs(given), &proposal).unwrap();
            check(PARTIES, &mapping, &parties, &heads, &fits)
        };
        // a mapping that stands
        assert_eq!(
            faults(json!({"proposed": true, "fixed": {"roles": "customer"}})),
            Vec::<String>::new()
        );
        let all = faults(json!({
            "columns": {"1": "code", "2": "nme", "4": "email", "5": "email", "6": "effective_at", "9": "phone", "3": "roles"},
            "fixed": {"roles": "two words", "kind": "company", "shoe_size": "38"}
        }));
        let has = |words: &[&str]| {
            assert!(
                all.iter()
                    .any(|fault| words.iter().all(|word| fault.contains(word))),
                "no fault says {words:?}: {all:#?}"
            );
        };
        // a target that is not one, with the targets there are
        has(&[
            "column 2",
            "Full name",
            "nme",
            "code, kind, name, roles, phone, email, visits, tier",
        ]);
        has(&["column 6", "Joined", "effective_at"]);
        has(&["shoe_size", "there is no field"]);
        // a target filled twice: by two columns, and by a column and a fixed value
        has(&["column 5", "E-mail", "email", "column 4", "Phone"]);
        has(&["roles", "column 3", "Type", "every row"]);
        // a column that is not in the file
        has(&["column 9", "6 columns"]);
        // a required target nothing fills
        has(&["name", "required", "nothing fills"]);
        // a fixed value that is not one of its target
        has(&["kind", "company", "person, organisation"]);
        has(&["roles", "two words"]);
        assert_eq!(all.len(), 9, "{all:#?}");
        // an attribute is a target of items only
        let items = targets(ITEMS, &registry()).unwrap();
        let heads = headers(&["code", "name", "sku", "size"]);
        let proposal = propose(ITEMS, &heads, &items);
        let mapping =
            Mapping::parse(&inputs(json!({"proposed": true, "columns": {"4": "attribute.size"}, "fixed": {"colour": "black"}})), &proposal)
                .unwrap();
        assert_eq!(
            check(ITEMS, &mapping, &items, &heads, &fits),
            Vec::<String>::new()
        );
        // the fault of a column none of whose values fits
        let visits = target_of(PARTIES, &parties, "visits").unwrap();
        let said = misfit(6, "Joined", &visits, 3, Ok("2026-01-05"));
        for word in ["column 6", "Joined", "whole number", "2026-01-05", "visits"] {
            assert!(said.contains(word), "{said}");
        }
        let kept = misfit(6, "Joined", &visits, 3, Err("internal"));
        for word in [
            "column 6",
            "Joined",
            "whole number",
            "row 3",
            "internal",
            "visits",
        ] {
            assert!(kept.contains(word), "{kept}");
        }
    }

    #[test]
    fn a_text_of_a_file_as_the_value_its_command_takes() {
        let parties = targets(PARTIES, &registry()).unwrap();
        let of =
            |field: &str, text: &str| value_of(&target_of(PARTIES, &parties, field).unwrap(), text);
        assert_eq!(
            of("name", "=cmd|' /C calc'!A0"),
            Ok(json!("=cmd|' /C calc'!A0"))
        );
        assert_eq!(of("code", "00123"), Ok(json!("00123")));
        assert_eq!(of("visits", "12"), Ok(json!(12)));
        assert_eq!(of("visits", " 12 "), Ok(json!(12)));
        assert!(
            of("visits", "2026-01-05")
                .unwrap_err()
                .contains("whole number")
        );
        assert!(of("visits", "1.5").is_err());
        assert_eq!(of("roles", "customer"), Ok(json!(["customer"])));
        assert_eq!(
            of("roles", "customer, supplier;agent"),
            Ok(json!(["customer", "supplier", "agent"]))
        );
        assert_eq!(of("tier", "gold"), Ok(json!("gold")));
        let mut flag = target_of(PARTIES, &parties, "phone").unwrap();
        flag.kind = InputKind::Flag;
        for (text, value) in [
            ("yes", true),
            ("Y", true),
            ("TRUE", true),
            ("1", true),
            ("no", false),
            ("n", false),
            ("false", false),
            ("0", false),
        ] {
            assert_eq!(value_of(&flag, text), Ok(json!(value)), "{text}");
        }
        assert!(value_of(&flag, "maybe").unwrap_err().contains("yes or no"));
    }

    // M7, task 6c: the preview. A row's command, from its cells, the mapping and what the gate found about the row.

    fn fits(target: &Target, text: &str) -> bool {
        value_of(target, text).is_ok()
            && match target.kind {
                InputKind::Choice => target.choices.iter().any(|choice| choice == text),
                InputKind::Code | InputKind::Codes => !text.contains(' '),
                _ => true,
            }
    }

    fn mapped(kind: &ImportKind, heads: &[String], given: Value) -> (Vec<Target>, Mapping) {
        let all = targets(kind, &registry()).unwrap();
        let proposal = propose(kind, heads, &all);
        let mapping = Mapping::parse(&inputs(given), &proposal).unwrap();
        (all, mapping)
    }

    #[test]
    fn imp_005_the_key_of_a_row_is_made_in_one_place() {
        let (file, mapping) = ("a".repeat(128), "b".repeat(128));
        assert_eq!(
            row_key(&file, &mapping, 7),
            format!("import:{}:{}:7", "a".repeat(32), "b".repeat(32))
        );
        assert!(row_key(&file, &mapping, 100_000).len() <= 200);
        assert_ne!(
            row_key(&file, &mapping, 1),
            row_key(&file, &"c".repeat(128), 1),
            "another mapping, another key"
        );
        // and it is known by its digests: a key somebody chose is none
        assert!(is_row_key(&row_key(&file, &mapping, 7)));
        assert!(is_row_key(&key_of(
            &ImportKind {
                keyed: true,
                ..*PARTIES
            },
            &file,
            &mapping,
            7
        )));
        // so is the key of a row asked again
        assert!(is_row_key(&format!("{}:2", row_key(&file, &mapping, 7))));
        for chosen in [
            "hand",
            "import:by:hand:1",
            "import:by:hand:1:2",
            "import:1",
            "",
        ] {
            assert!(!is_row_key(chosen), "{chosen}");
        }
        assert_eq!(PARTIES.key_target, Some("code"));
        assert_eq!(ITEMS.key_target, Some("sku"));
        assert_eq!(OPENINGS.key_target, None);
        assert_eq!(PARTIES.update, Some("party.update"));
        assert_eq!(ITEMS.update, None, "a variant has no update");
        // a variant's own fields are within its list; the item's are not
        let items = targets(ITEMS, &registry()).unwrap();
        let within = |field: &str| target_of(ITEMS, &items, field).unwrap().within;
        assert_eq!(within("sku").as_deref(), Some("variants"));
        assert_eq!(within("barcode").as_deref(), Some("variants"));
        assert_eq!(within("attribute.size").as_deref(), Some("variants"));
        assert_eq!(within("name"), None);
        assert_eq!(within("colour"), None);
    }

    #[test]
    fn imp_005_a_party_s_row_becomes_party_add_or_party_update() {
        let heads = headers(&["code", "name", "kind", "phone", "email", "visits"]);
        let (parties, mapping) = mapped(
            PARTIES,
            &heads,
            json!({"proposed": true, "fixed": {"roles": "customer"}}),
        );
        let update = headers(&["code", "name", "phone", "email", "visits", "tier"]);
        let planner = Planner {
            kind: PARTIES,
            mapping: &mapping,
            targets: &parties,
            update: &update,
            headers: &heads,
            fits: &fits,
            accounts: &BTreeMap::new(),
        };
        let row = headers(&[
            "C-0001",
            "Aisha Rahman",
            "person",
            "+65 8000 0001",
            "",
            "12",
        ]);
        // a code the business does not hold: party.add with every cell and the fixed value; an empty cell gives no input
        let RowPlan::Command(added) = planner.row(&row, &Situation::default()) else {
            panic!("{:?}", planner.row(&row, &Situation::default()))
        };
        assert_eq!(added.command, "party.add");
        assert_eq!(
            Value::Object(added.inputs),
            json!({"code": "C-0001", "name": "Aisha Rahman", "kind": "person", "phone": "+65 8000 0001",
                   "visits": 12, "roles": ["customer"]})
        );
        assert_eq!((added.item_of_row, added.check_as), (None, None));
        // a code it holds, whatever its case: a duplicate of the record, named as the business holds it
        let held = Situation {
            record: Some("c-0001".into()),
            ..Situation::default()
        };
        assert_eq!(
            planner.row(&row, &held),
            RowPlan::DuplicateOfRecord("c-0001".into())
        );
        // the mapping says update: party.update of that record, with what party.update takes; kind and roles left out
        let mut updating = mapping.clone();
        updating.on_duplicate = "update".into();
        let updater = Planner {
            mapping: &updating,
            ..planner
        };
        let RowPlan::Command(updated) = updater.row(&row, &held) else {
            panic!("{:?}", updater.row(&row, &held))
        };
        assert_eq!(updated.command, "party.update");
        assert_eq!(
            Value::Object(updated.inputs),
            json!({"code": "c-0001", "name": "Aisha Rahman", "phone": "+65 8000 0001", "visits": 12})
        );
        // an earlier row with the same key: a duplicate of that row, whatever on_duplicate says
        let twice = Situation {
            first_row: Some(1),
            record: Some("C-0001".into()),
            ..Situation::default()
        };
        assert_eq!(planner.row(&row, &twice), RowPlan::DuplicateOfRow(1));
        assert_eq!(updater.row(&row, &twice), RowPlan::DuplicateOfRow(1));
        // done already comes first: nothing else is looked at
        let done = Situation {
            done: true,
            first_row: Some(1),
            ..Situation::default()
        };
        assert_eq!(planner.row(&row, &done), RowPlan::Done);
        let empty_name = headers(&["C-0001", "", "person", "", "", ""]);
        assert_eq!(planner.row(&empty_name, &done), RowPlan::Done);
        // what a person said no to is passed over, and says so; one that was done all the same is done
        let refused = Situation {
            ended: Some("APR-000001 was rejected by mei: not brought in".into()),
            ..Situation::default()
        };
        assert_eq!(
            planner.row(&row, &refused),
            RowPlan::Skipped("APR-000001 was rejected by mei: not brought in".into())
        );
        let done_since = Situation {
            done: true,
            ..refused
        };
        assert_eq!(planner.row(&row, &done_since), RowPlan::Done);
        // with update, an empty cell keeps what the record holds: it is no input, and not a fault
        let RowPlan::Command(kept) = updater.row(&empty_name, &held) else {
            panic!("{:?}", updater.row(&empty_name, &held))
        };
        assert_eq!(Value::Object(kept.inputs), json!({"code": "c-0001"}));
    }

    #[test]
    fn imp_005_a_row_s_own_faults_are_named_by_its_column() {
        let heads = headers(&["Customer no.", "Full name", "Type", "Phone", "Visits"]);
        let (parties, mapping) = mapped(
            PARTIES,
            &heads,
            json!({"proposed": true, "columns": {"5": "visits"}, "fixed": {"roles": "customer"}}),
        );
        let planner = Planner {
            kind: PARTIES,
            mapping: &mapping,
            targets: &parties,
            update: &[],
            headers: &heads,
            fits: &fits,
            accounts: &BTreeMap::new(),
        };
        let fault = |cells: &[&str]| match planner.row(&headers(cells), &Situation::default()) {
            RowPlan::Fault(fault) => fault,
            other => panic!("{cells:?}: {other:?}"),
        };
        // a required field whose cell is empty
        assert_eq!(
            fault(&["C-0001", "", "person", "", "3"]),
            RowFault {
                column: Some(2),
                header: Some("Full name".into()),
                field: Some("name".into()),
                why: "required, and the cell is empty".into(),
            }
        );
        assert_eq!(fault(&["", "Aisha", "person", "", "3"]).column, Some(1));
        // a value its field does not take: the row's first fault, in the order of its columns
        let kind = fault(&["C-0001", "Aisha", "company", "", "many"]);
        assert_eq!(
            (kind.column, kind.header.as_deref(), kind.field.as_deref()),
            (Some(3), Some("Type"), Some("kind"))
        );
        assert!(
            kind.why.contains("\"company\"") && kind.why.contains("person, organisation"),
            "{}",
            kind.why
        );
        let visits = fault(&["C-0001", "Aisha", "person", "", "many"]);
        assert_eq!(
            (visits.column, visits.field.as_deref()),
            (Some(5), Some("visits"))
        );
        assert!(visits.why.contains("whole number"), "{}", visits.why);
        // a row without a fault
        assert!(matches!(
            planner.row(
                &headers(&["C-0001", "Aisha", "person", "", ""]),
                &Situation::default()
            ),
            RowPlan::Command(_)
        ));
    }

    #[test]
    fn imp_005_an_item_s_row_becomes_item_add_or_variant_add() {
        let heads = headers(&["code", "name", "sku", "barcode", "size", "colour"]);
        let (items, mapping) = mapped(
            ITEMS,
            &heads,
            json!({"proposed": true, "columns": {"5": "attribute.size"}, "fixed": {"unit": "pair"}}),
        );
        let planner = Planner {
            kind: ITEMS,
            mapping: &mapping,
            targets: &items,
            update: &[],
            headers: &heads,
            fits: &fits,
            accounts: &BTreeMap::new(),
        };
        let first = headers(&[
            "SH-RUN",
            "Runner",
            "SH-RUN-40-BLK",
            "9550000000001",
            "40",
            "black",
        ]);
        // an item code neither the record nor an earlier row has: item.add, with the row's one variant
        let RowPlan::Command(added) = planner.row(&first, &Situation::default()) else {
            panic!("{:?}", planner.row(&first, &Situation::default()))
        };
        assert_eq!(added.command, "item.add");
        assert_eq!(
            Value::Object(added.inputs),
            json!({"code": "SH-RUN", "name": "Runner", "colour": "black", "unit": "pair",
                   "variants": [{"sku": "SH-RUN-40-BLK", "barcode": "9550000000001", "attributes": {"size": "40"}}]})
        );
        // an item the record holds: variant.add to it, with the variant's own cells; the item's are not looked at
        let second = headers(&["sh-run", "", "SH-RUN-41-BLK", "", "41", ""]);
        let held = Situation {
            item_held: Some("SH-RUN".into()),
            ..Situation::default()
        };
        let RowPlan::Command(variant) = planner.row(&second, &held) else {
            panic!("{:?}", planner.row(&second, &held))
        };
        assert_eq!(
            (variant.command.as_str(), Value::Object(variant.inputs)),
            (
                "variant.add",
                json!({"item": "SH-RUN", "sku": "SH-RUN-41-BLK", "attributes": {"size": "41"}})
            )
        );
        assert_eq!((variant.item_of_row, variant.check_as), (None, None));
        // an item an earlier row adds: variant.add when applied; checked now as that item with this variant alone
        let later = Situation {
            item_row: Some((1, first.clone())),
            ..Situation::default()
        };
        let RowPlan::Command(variant) = planner.row(&second, &later) else {
            panic!("{:?}", planner.row(&second, &later))
        };
        assert_eq!(variant.command, "variant.add");
        assert_eq!(
            Value::Object(variant.inputs),
            json!({"item": "SH-RUN", "sku": "SH-RUN-41-BLK", "attributes": {"size": "41"}})
        );
        assert_eq!(variant.item_of_row, Some(1));
        let (command, inputs) = variant.check_as.unwrap();
        assert_eq!(
            (command.as_str(), Value::Object(inputs)),
            (
                "item.add",
                json!({"code": "SH-RUN", "name": "Runner", "colour": "black", "unit": "pair",
                       "variants": [{"sku": "SH-RUN-41-BLK", "attributes": {"size": "41"}}]})
            )
        );
        // a variant whose item's row has a fault of its own: invalid, saying which row to correct first
        let broken = headers(&["SH-RUN", "", "SH-RUN-40-BLK", "", "40", "black"]);
        let after_broken = Situation {
            item_row: Some((1, broken)),
            ..Situation::default()
        };
        let RowPlan::Fault(fault) = planner.row(&second, &after_broken) else {
            panic!("{:?}", planner.row(&second, &after_broken))
        };
        assert_eq!((fault.column, fault.field), (None, None));
        assert!(fault.why.contains("row 1"), "{}", fault.why);
        // a variant's own fault is its own, with its column
        let no_sku = headers(&["SH-RUN", "", "", "", "41", ""]);
        let RowPlan::Fault(fault) = planner.row(&no_sku, &held) else {
            panic!("{:?}", planner.row(&no_sku, &held))
        };
        assert_eq!(
            (fault.column, fault.field.as_deref()),
            (Some(3), Some("sku"))
        );
        // a SKU the business holds: a duplicate of the record
        let sku_held = Situation {
            record: Some("sh-run-41-blk".into()),
            item_held: Some("SH-RUN".into()),
            ..Situation::default()
        };
        assert_eq!(
            planner.row(&second, &sku_held),
            RowPlan::DuplicateOfRecord("sh-run-41-blk".into())
        );
    }

    #[test]
    fn imp_005_an_items_mapping_that_says_update_is_a_fault() {
        let heads = headers(&["code", "name", "sku", "colour"]);
        let items = targets(ITEMS, &registry()).unwrap();
        let proposal = propose(ITEMS, &heads, &items);
        let mapping = Mapping::parse(
            &inputs(json!({"proposed": true, "on_duplicate": "update"})),
            &proposal,
        )
        .unwrap();
        let faults = check(ITEMS, &mapping, &items, &heads, &fits);
        assert_eq!(faults.len(), 1, "{faults:#?}");
        assert!(
            faults[0].contains("on_duplicate") && faults[0].contains("variant has no update"),
            "{faults:#?}"
        );
        // a parties mapping may say update
        let heads = headers(&["code", "name", "kind"]);
        let parties = targets(PARTIES, &registry()).unwrap();
        let proposal = propose(PARTIES, &heads, &parties);
        let mapping = Mapping::parse(
            &inputs(
                json!({"proposed": true, "on_duplicate": "update", "fixed": {"roles": "customer"}}),
            ),
            &proposal,
        )
        .unwrap();
        assert_eq!(
            check(PARTIES, &mapping, &parties, &heads, &fits),
            Vec::<String>::new()
        );
    }

    // M7, task 6d: a row whose command is held for approval.

    #[test]
    fn imp_006_a_row_held_for_approval_is_held_after_done_and_before_a_duplicate() {
        let heads = headers(&["code", "name", "kind"]);
        let (parties, mapping) = mapped(
            PARTIES,
            &heads,
            json!({"proposed": true, "fixed": {"roles": "customer"}}),
        );
        let planner = Planner {
            kind: PARTIES,
            mapping: &mapping,
            targets: &parties,
            update: &[],
            headers: &heads,
            fits: &fits,
            accounts: &BTreeMap::new(),
        };
        let row = headers(&["C-0003", "Ben Koh", "person"]);
        let held = Situation {
            held: Some("APR-000001".into()),
            first_row: Some(1),
            record: Some("C-0003".into()),
            ..Situation::default()
        };
        assert_eq!(planner.row(&row, &held), RowPlan::Held("APR-000001".into()));
        let done = Situation {
            done: true,
            ..held.clone()
        };
        assert_eq!(planner.row(&row, &done), RowPlan::Done);
    }

    /// SET-019 and SET-020 without the database (M7, task 7b): an opening row becomes one `journal.post` of two lines,
    /// out of the opening accounts, as its account holds things or money; a row of the wrong shape for its account is
    /// a fault of its column; an opening has no update.
    #[test]
    fn set_019_an_opening_row_becomes_two_lines_out_of_the_opening_accounts() {
        assert_eq!(
            command_of("opening_balances"),
            Some(("journal.post", "opening"))
        );
        let all = targets(OPENINGS, &registry()).unwrap();
        assert_eq!(
            names(&all),
            [
                ("account", true),
                ("sku", false),
                ("quantity", false),
                ("amount", false),
                ("effective_at", true)
            ]
        );
        let heads = headers(&["Account", "Stock code", "Qty", "Balance"]);
        let proposal = propose(OPENINGS, &heads, &all);
        let fields: Vec<Option<&str>> = proposal
            .iter()
            .map(|proposed| proposed.proposed.as_deref())
            .collect();
        assert_eq!(
            fields,
            [
                Some("account"),
                Some("sku"),
                Some("quantity"),
                Some("amount")
            ]
        );
        let at = "2026-12-13T00:00:00+08:00";
        let (openings, mapping) = mapped(
            OPENINGS,
            &heads,
            json!({"proposed": true, "fixed": {"effective_at": at}}),
        );
        assert_eq!(
            check(OPENINGS, &mapping, &openings, &heads, &fits),
            Vec::<String>::new()
        );
        // when it takes effect is required
        let (_, undated) = mapped(OPENINGS, &heads, json!({"proposed": true}));
        let faults = check(OPENINGS, &undated, &openings, &heads, &fits);
        assert!(
            faults
                .iter()
                .any(|fault| fault.starts_with("effective_at: required")),
            "{faults:?}"
        );
        // SET-020: an opening has no update, in an opening's words
        let mut updating = mapping.clone();
        updating.on_duplicate = "update".into();
        let faults = check(OPENINGS, &updating, &openings, &heads, &fits);
        assert!(
            faults.iter().any(|fault| fault.starts_with("on_duplicate:")
                && fault.contains("opening")
                && fault.contains("skip")
                && !fault.contains("variant")),
            "{faults:?}"
        );
        let held = |kind: &str, currency: Option<&str>| HeldAccount {
            kind: kind.into(),
            currency: currency.map(str::to_string),
        };
        let accounts = BTreeMap::from([
            ("LOC-BUGIS".to_string(), held("quantity", None)),
            ("CASH".to_string(), held("money", Some("SGD"))),
            ("TILL-HN".to_string(), held("money", Some("VND"))),
            ("BND-CUSTOMERS".to_string(), held("boundary", None)),
        ]);
        let planner = Planner {
            kind: OPENINGS,
            mapping: &mapping,
            targets: &openings,
            update: &[],
            headers: &heads,
            fits: &fits,
            accounts: &accounts,
        };
        let command = |row: &[&str]| match planner.row(&headers(row), &Situation::default()) {
            RowPlan::Command(command) => command,
            other => panic!("{row:?}: {other:?}"),
        };
        let stock = command(&["LOC-BUGIS", "SHOE-38-BLK", "5", ""]);
        assert_eq!(stock.command, "journal.post");
        assert_eq!(
            Value::Object(stock.inputs),
            json!({"kind": "quantity", "effective_at": at, "lines": [
                {"account": "BND-OPENING", "sku": "SHOE-38-BLK", "quantity": "-5"},
                {"account": "LOC-BUGIS", "sku": "SHOE-38-BLK", "quantity": "5"},
            ]})
        );
        let cash = command(&["CASH", "", "", "200.50"]);
        assert_eq!(
            Value::Object(cash.inputs),
            json!({"kind": "money", "effective_at": at, "lines": [
                {"account": "OPENING", "amount_minor": -20050, "currency": "SGD"},
                {"account": "CASH", "amount_minor": 20050, "currency": "SGD"},
            ]})
        );
        // a currency without minor digits
        let till = command(&["TILL-HN", "", "", "5000000"]);
        assert_eq!(till.inputs["lines"][1]["amount_minor"], json!(5000000));
        // the wrong shape for its account: a fault of its column, by its header and its field
        let fault = |row: &[&str]| match planner.row(&headers(row), &Situation::default()) {
            RowPlan::Fault(fault) => fault,
            other => panic!("{row:?}: {other:?}"),
        };
        let at_column = |fault: &RowFault| (fault.column, fault.field.clone());
        let money_counted = fault(&["CASH", "", "3", ""]);
        assert_eq!(
            at_column(&money_counted),
            (Some(3), Some("quantity".into()))
        );
        assert_eq!(money_counted.header.as_deref(), Some("Qty"));
        assert!(
            money_counted.why.contains("CASH") && money_counted.why.contains("money"),
            "{money_counted:?}"
        );
        let things_paid = fault(&["LOC-BUGIS", "SHOE-38-BLK", "", "40.00"]);
        assert_eq!(at_column(&things_paid), (Some(4), Some("amount".into())));
        let no_sku = fault(&["LOC-BUGIS", "", "5", ""]);
        assert_eq!(at_column(&no_sku), (Some(2), Some("sku".into())));
        let nowhere = fault(&["LOC-NONE", "SHOE-38-BLK", "5", ""]);
        assert_eq!(at_column(&nowhere), (Some(1), Some("account".into())));
        assert!(nowhere.why.contains("LOC-NONE"), "{nowhere:?}");
        let boundary = fault(&["BND-CUSTOMERS", "SHOE-38-BLK", "5", ""]);
        assert_eq!(at_column(&boundary), (Some(1), Some("account".into())));
        let fine = fault(&["CASH", "", "", "12.345"]);
        assert_eq!(at_column(&fine), (Some(4), Some("amount".into())));
        assert!(fine.why.contains("SGD"), "{fine:?}");
        let below = fault(&["LOC-BUGIS", "SHOE-38-BLK", "-2", ""]);
        assert_eq!(at_column(&below), (Some(3), Some("quantity".into())));
        let nothing = fault(&["CASH", "", "", ""]);
        assert_eq!(at_column(&nothing), (Some(4), Some("amount".into())));
        // money of 0 is no opening (found by the first break run: no row of 0 was tried)
        let none_kept = fault(&["CASH", "", "", "0"]);
        assert_eq!(at_column(&none_kept), (Some(4), Some("amount".into())));
        assert!(none_kept.why.contains("above zero"), "{none_kept:?}");
    }

    // ---- M7, task 8b: a file the export wrote comes back as it was (design "Task 8b: what reading the code settled")

    /// EXD-004: a text the export guarded loses the guard's apostrophe where it meets its field, once; a text that
    /// was not guarded, a code and a number are taken as they are.
    #[test]
    fn exd_004_the_import_takes_the_export_s_guard_off() {
        let parties = targets(PARTIES, &registry()).unwrap();
        let of =
            |field: &str, text: &str| value_of(&target_of(PARTIES, &parties, field).unwrap(), text);
        assert_eq!(
            of("name", "'=HYPERLINK(\"x\")"),
            Ok(json!("=HYPERLINK(\"x\")"))
        );
        assert_eq!(of("name", "'+65 8000 0001"), Ok(json!("+65 8000 0001")));
        assert_eq!(of("name", "''=x"), Ok(json!("'=x")), "one apostrophe, once");
        assert_eq!(of("name", "'Brien"), Ok(json!("'Brien")), "not a guard");
        assert_eq!(
            of("name", "=cmd|' /C calc'!A0"),
            Ok(json!("=cmd|' /C calc'!A0")),
            "a text never guarded stays as it is (IMP-011)"
        );
        assert_eq!(
            of("roles", "customer;supplier"),
            Ok(json!(["customer", "supplier"]))
        );
        assert_eq!(
            of("visits", "-3"),
            Ok(json!(-3)),
            "a number is never guarded"
        );
    }

    /// EXD-005: the export names an attribute's column `attribute.<name>`, and the proposal takes it by that name, so
    /// an exported items file is imported with no column named by hand. The word `attribute` in any case; the
    /// attribute's own name as written, as the export wrote it. Only items have attributes.
    #[test]
    fn exd_005_an_attribute_s_column_is_proposed_by_its_name() {
        let items = targets(ITEMS, &registry()).unwrap();
        let headers: Vec<String> = [
            "code",
            "name",
            "sku",
            "attribute.size",
            "Attribute.Colour",
            "attribute.",
        ]
        .iter()
        .map(|header| header.to_string())
        .collect();
        let proposal = propose(ITEMS, &headers, &items);
        let proposed: Vec<(Option<&str>, Option<&str>)> = proposal
            .iter()
            .map(|column| (column.proposed.as_deref(), column.by))
            .collect();
        assert_eq!(
            proposed,
            vec![
                (Some("code"), Some("name")),
                (Some("name"), Some("name")),
                (Some("sku"), Some("name")),
                (Some("attribute.size"), Some("name")),
                (Some("attribute.Colour"), Some("name")),
                (None, None),
            ]
        );
        let parties = targets(PARTIES, &registry()).unwrap();
        let proposal = propose(PARTIES, &headers[3..4], &parties);
        assert_eq!(proposal[0].proposed, None, "a party has no attributes");
    }
}
