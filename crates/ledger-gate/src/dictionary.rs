//! The business's own fields, as the gate uses them (milestone M5, task 4; design "Task 4 in detail").
//!
//! The gate speaks names, the store speaks slots. A record command's inputs are its own plus the live fields of its
//! record type, by name; the gate checks them with the other inputs, turns them into slots, and writes them beside the
//! version or the lines the command made, in its transaction. Reads turn slots back into the names they have now.

use crate::database;
use ledger_api::{CommandInfo, ErrorBody, InputKind, InputSpec};
use serde_json::{Map, Value, json};
use sqlx::{PgPool, Postgres, Row, Transaction};
use std::collections::BTreeSet;

/// One field of the dictionary: a core field (a column of the record itself, no slot) or one of the business's own.
#[derive(Debug, Clone)]
pub struct Field {
    pub slot: Option<String>,
    pub record_type: String,
    pub name: String,
    pub data_type: String,
    pub scale: Option<i32>,
    pub currency: Option<String>,
    pub required: bool,
    pub default: Option<Value>,
    pub allowed: Vec<String>,
    pub origin: String,
    pub status: String,
    /// The names it had before, oldest first.
    pub old_names: Vec<String>,
    /// Who sees its values: public, internal, personal, cost or bank (M5, task 5).
    pub field_class: String,
    /// The roles that may set it; anyone who may change the record when empty (M5, task 5).
    pub editable_by: Vec<String>,
}

impl Field {
    fn is_custom(&self) -> bool {
        self.origin != "core"
    }

    fn is_live(&self) -> bool {
        self.status == "active"
    }

    /// The field as an input of a command.
    fn spec(&self, required: bool) -> InputSpec {
        let kind = match self.data_type.as_str() {
            "whole" => InputKind::Integer,
            "decimal" | "money" => InputKind::Decimal,
            "date" => InputKind::Date,
            "yes_no" => InputKind::Flag,
            "choice" => InputKind::Choice,
            _ => InputKind::Text,
        };
        let what = match self.data_type.as_str() {
            "money" => format!(
                "an amount of {}",
                self.currency.as_deref().unwrap_or("money")
            ),
            "decimal" => format!("a decimal number, up to {} places", self.scale.unwrap_or(2)),
            other => other.replace('_', " or "),
        };
        let mut spec = InputSpec::new(
            &self.name,
            kind,
            required,
            &format!(
                "A field of the business's own ({what}; slot {})",
                self.slot.as_deref().unwrap_or("")
            ),
        );
        spec.choices = self.allowed.clone();
        spec.custom = true;
        spec
    }
}

/// The dictionary of a business, as read at one epoch.
#[derive(Debug, Clone, Default)]
pub struct Dictionary {
    pub epoch: i64,
    pub fields: Vec<Field>,
}

impl Dictionary {
    /// The epoch of the business's dictionary: every `field.*` command moves it.
    pub async fn epoch(pool: &PgPool, business: &str) -> Result<i64, ErrorBody> {
        sqlx::query_scalar(
            "select coalesce((select value from foundation.dictionary_epoch where business_id = $1::uuid), 0)",
        )
        .bind(business)
        .fetch_one(pool)
        .await
        .map_err(database)
    }

    /// Every field of the business, core ones included, with the names each had.
    pub async fn load(pool: &PgPool, business: &str) -> Result<Self, ErrorBody> {
        let epoch = Self::epoch(pool, business).await?;
        let fields = Self::fields(pool, business).await?;
        Ok(Self { epoch, fields })
    }

    /// The fields as a command's own transaction sees them (M7, task 6b): a mapping is checked against the fields
    /// that are there when it is written.
    pub async fn load_in(
        tx: &mut Transaction<'_, Postgres>,
        business: &str,
    ) -> Result<Self, ErrorBody> {
        let fields = Self::fields(&mut **tx, business).await?;
        Ok(Self { epoch: 0, fields })
    }

    async fn fields<'e, E>(executor: E, business: &str) -> Result<Vec<Field>, ErrorBody>
    where
        E: sqlx::Executor<'e, Database = Postgres>,
    {
        let rows = sqlx::query(
            "select f.slot, f.record_type, f.name, f.data_type, f.scale, f.currency, f.required, f.default_value, \
                    f.allowed_values, f.origin, f.status, \
                    coalesce((select jsonb_agg(n.name order by n.from_event_id) from foundation.field_name n \
                               where n.business_id = f.business_id and n.field_id = f.id and n.name <> f.name), '[]'), \
                    f.field_class, f.editable_by \
               from foundation.field_def f where f.business_id = $1::uuid \
              order by f.record_type, f.origin, f.name",
        )
        .bind(business)
        .fetch_all(executor)
        .await
        .map_err(database)?;
        let texts = |value: Value| -> Vec<String> {
            value
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        Ok(rows
            .iter()
            .map(|row| Field {
                slot: row.get(0),
                record_type: row.get(1),
                name: row.get(2),
                data_type: row.get(3),
                scale: row.get(4),
                currency: row.get(5),
                required: row.get(6),
                default: row.get(7),
                allowed: texts(row.get(8)),
                origin: row.get(9),
                status: row.get(10),
                old_names: texts(row.get(11)),
                field_class: row.get(12),
                editable_by: texts(row.get(13)),
            })
            .collect())
    }

    /// The live fields of the business's own on a record type.
    fn live(&self, record_type: &str) -> impl Iterator<Item = &Field> {
        self.fields
            .iter()
            .filter(move |f| f.record_type == record_type && f.is_custom() && f.is_live())
    }

    /// The class that keeps a field's values from who holds these classes: of a field of the business's own that has this name or had
    /// it. None: its values may be told.
    pub(crate) fn kept_by(
        &self,
        record_type: &str,
        name: &str,
        classes: &BTreeSet<String>,
    ) -> Option<String> {
        self.kept(record_type, classes)
            .find(|f| f.name == name || f.old_names.iter().any(|before| before == name))
            .map(|f| f.field_class.clone())
    }

    /// The fields of a record type, retired ones too, whose class is none of these.
    pub(crate) fn kept<'a>(
        &'a self,
        record_type: &'a str,
        classes: &'a BTreeSet<String>,
    ) -> impl Iterator<Item = &'a Field> {
        self.fields.iter().filter(move |f| {
            f.record_type == record_type
                && f.is_custom()
                && f.field_class != "public"
                && !classes.contains(&f.field_class)
        })
    }

    /// Why a name that is no input is not one: a field's old name, or a retired field's.
    fn why_not(&self, record_type: &str, name: &str) -> Option<String> {
        let mine = || {
            self.fields
                .iter()
                .filter(move |f| f.record_type == record_type && f.is_custom())
        };
        if mine().any(|f| f.name == name && f.is_live()) {
            return None;
        }
        if let Some(renamed) = mine().find(|f| f.old_names.iter().any(|old| old == name)) {
            return Some(format!(
                "{name} is now called {}: use the new name",
                renamed.name
            ));
        }
        if mine().any(|f| f.name == name && !f.is_live()) {
            return Some(format!("{name} is retired: it takes no new value"));
        }
        None
    }

    /// The fields as `field.list` gives them.
    pub fn listed(&self, record_type: Option<&str>) -> Value {
        let fields: Vec<Value> = self
            .fields
            .iter()
            .filter(|f| record_type.is_none_or(|wanted| f.record_type == wanted))
            .map(|f| {
                json!({
                    "record_type": f.record_type, "name": f.name, "slot": f.slot, "data_type": f.data_type,
                    "scale": f.scale, "currency": f.currency, "required": f.required, "default": f.default,
                    "allowed_values": f.allowed, "origin": f.origin, "status": f.status, "old_names": f.old_names,
                    "field_class": f.field_class, "editable_by": f.editable_by,
                })
            })
            .collect();
        json!({"fields": fields, "epoch": self.epoch})
    }
}

/// What a command writes that the dictionary reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A version of an item or a party; `adds` when the command adds the record.
    Record {
        record_type: &'static str,
        adds: bool,
    },
    /// The lines of a journal.
    Lines,
}

pub fn target(command: &str) -> Option<Target> {
    Some(match command {
        "item.add" => Target::Record {
            record_type: "item",
            adds: true,
        },
        "item.update" => Target::Record {
            record_type: "item",
            adds: false,
        },
        "party.add" => Target::Record {
            record_type: "party",
            adds: true,
        },
        "party.update" => Target::Record {
            record_type: "party",
            adds: false,
        },
        "journal.post" => Target::Lines,
        _ => return None,
    })
}

/// A command's definition with the live fields of its record type: required only where a new record must give them
/// and no default fills them.
pub fn extend(mut info: CommandInfo, target: Target, dictionary: &Dictionary) -> CommandInfo {
    match target {
        Target::Record { record_type, adds } => {
            for field in dictionary.live(record_type) {
                info.inputs
                    .push(field.spec(adds && field.required && field.default.is_none()));
            }
        }
        Target::Lines => {
            if let Some(lines) = info.inputs.iter_mut().find(|spec| spec.name == "lines") {
                for field in dictionary.live("line") {
                    lines
                        .fields
                        .push(field.spec(field.required && field.default.is_none()));
                }
            }
        }
    }
    info
}

/// Before the inputs are checked against the command's: an old name or a retired field's is named as such; a decimal
/// with more places than its field keeps is refused; and a new record (or line) takes the defaults it does not give.
pub fn screen(
    target: Target,
    inputs: &mut Map<String, Value>,
    dictionary: &Dictionary,
) -> Result<(), String> {
    match target {
        Target::Record { record_type, adds } => {
            screen_one(record_type, inputs, "", adds, dictionary)
        }
        Target::Lines => {
            if let Some(lines) = inputs.get_mut("lines").and_then(Value::as_array_mut) {
                for (index, line) in lines.iter_mut().enumerate() {
                    if let Some(line) = line.as_object_mut() {
                        screen_one(
                            "line",
                            line,
                            &format!("lines[{}].", index + 1),
                            true,
                            dictionary,
                        )?;
                    }
                }
            }
            Ok(())
        }
    }
}

fn screen_one(
    record_type: &str,
    inputs: &mut Map<String, Value>,
    prefix: &str,
    adds: bool,
    dictionary: &Dictionary,
) -> Result<(), String> {
    for name in inputs.keys() {
        if let Some(why) = dictionary.why_not(record_type, name) {
            return Err(format!("{prefix}{name}: {why}"));
        }
    }
    for field in dictionary.live(record_type) {
        if let (Some(text), "decimal" | "money") = (
            inputs.get(&field.name).and_then(Value::as_str),
            field.data_type.as_str(),
        ) {
            let places = text.split_once('.').map_or(0, |(_, after)| after.len());
            let scale = field.scale.unwrap_or(2);
            if places > usize::try_from(scale).unwrap_or(0) {
                return Err(format!(
                    "{prefix}{}: takes at most {scale} decimal places, not {text}",
                    field.name
                ));
            }
        }
        if adds
            && !inputs.contains_key(&field.name)
            && let Some(default) = &field.default
        {
            inputs.insert(field.name.clone(), default.clone());
        }
    }
    Ok(())
}

/// The values of the live fields a map of inputs gives, by slot: the personal ones, or the others.
fn by_slot(
    record_type: &str,
    inputs: &Value,
    dictionary: &Dictionary,
    personal: bool,
) -> Map<String, Value> {
    let mut custom = Map::new();
    for field in dictionary
        .live(record_type)
        .filter(|field| (field.field_class == "personal") == personal)
    {
        if let (Some(value), Some(slot)) = (
            inputs.get(&field.name).filter(|value| !value.is_null()),
            &field.slot,
        ) {
            custom.insert(slot.clone(), value.clone());
        }
    }
    custom
}

/// Write the values the command gave beside what it made, in its transaction. The kernel checks them again.
pub async fn write(
    tx: &mut Transaction<'static, Postgres>,
    target: Target,
    inputs: &Value,
    result: &Value,
    dictionary: &Dictionary,
) -> Result<(), ErrorBody> {
    match target {
        Target::Record { record_type, adds } => {
            // a party's personal values are kept apart (M5, task 5); a new record with no values has none to keep,
            // and a new version keeps those of the one before
            for (personal, sql) in [
                (false, "select kernel.set_custom($1)"),
                (true, "select kernel.set_custom_personal($1)"),
            ] {
                if personal && record_type != "party" {
                    continue;
                }
                let custom = by_slot(record_type, inputs, dictionary, personal);
                if adds && custom.is_empty() {
                    continue;
                }
                crate::kernel_call(
                    tx,
                    sql,
                    json!({"kind": record_type, "code": inputs["code"], "custom": custom}),
                )
                .await?;
            }
        }
        Target::Lines => {
            let lines = inputs["lines"].as_array().cloned().unwrap_or_default();
            for (index, line) in lines.iter().enumerate() {
                let custom = by_slot("line", line, dictionary, false);
                if custom.is_empty() {
                    continue;
                }
                let Some(document) = result.get("document").and_then(Value::as_str) else {
                    return Err(ErrorBody::new(
                        ledger_api::ErrorCode::Invalid,
                        "the values of a line's fields are kept on a posted journal: this command made no document"
                            .to_string(),
                    ));
                };
                crate::kernel_call(
                    tx,
                    "select kernel.set_line_custom($1)",
                    json!({"document": document, "line_no": index + 1, "custom": custom}),
                )
                .await?;
            }
        }
    }
    Ok(())
}

/// The fields a command gives that name the roles that may set them: each field's name and its roles (M5, task 5).
pub fn restricted(
    target: Target,
    inputs: &Value,
    dictionary: &Dictionary,
) -> Vec<(String, Vec<String>)> {
    let given = |record_type: &str, map: &Value| -> Vec<(String, Vec<String>)> {
        dictionary
            .live(record_type)
            .filter(|field| !field.editable_by.is_empty())
            .filter(|field| map.get(&field.name).is_some_and(|value| !value.is_null()))
            .map(|field| (field.name.clone(), field.editable_by.clone()))
            .collect()
    };
    match target {
        Target::Record { record_type, .. } => given(record_type, inputs),
        Target::Lines => {
            let mut found: Vec<(String, Vec<String>)> = Vec::new();
            for line in inputs["lines"].as_array().into_iter().flatten() {
                for one in given("line", line) {
                    if !found.contains(&one) {
                        found.push(one);
                    }
                }
            }
            found
        }
    }
}

/// What the event keeps of a party command's inputs: no personal value of the business's fields, only the names of
/// those given, beside the name, phone and email (EVT-005; M5, task 5).
pub fn without_personal(target: Target, recorded: &mut Value, dictionary: &Dictionary) {
    let Target::Record {
        record_type: "party",
        ..
    } = target
    else {
        return;
    };
    let Some(map) = recorded.as_object_mut() else {
        return;
    };
    let mut given = Vec::new();
    for field in dictionary
        .live("party")
        .filter(|field| field.field_class == "personal")
    {
        if map.remove(&field.name).is_some() {
            given.push(json!(field.name));
        }
    }
    if given.is_empty() {
        return;
    }
    match map.get_mut("personal_fields_given") {
        Some(Value::Array(list)) => list.extend(given),
        _ => {
            map.insert("personal_fields_given".into(), Value::Array(given));
        }
    }
}

/// A command's inputs without the values of the business's own fields that who holds these classes may not read: an item's or a
/// party's, a line's, a variant's attributes, and those a mapping gives a whole file. The names of what was left out, as a file's
/// columns have them.
pub(crate) fn without_kept(
    modules: &crate::module::Modules,
    command: &str,
    target: Option<Target>,
    inputs: &mut Value,
    dictionary: &Dictionary,
    classes: &BTreeSet<String>,
) -> BTreeSet<String> {
    let mut left_out = BTreeSet::new();
    let mut leave_out = |record_types: &[&str], before: &str, map: &mut Value| {
        let Some(map) = map.as_object_mut() else {
            return;
        };
        map.retain(|name, _| {
            // in a mapping an attribute stands among the item's fields, under the column's name
            let kept = match name.strip_prefix("attribute.") {
                Some(name) => dictionary.kept_by("variant", name, classes).is_some(),
                None => record_types
                    .iter()
                    .any(|of| dictionary.kept_by(of, name, classes).is_some()),
            };
            if kept {
                left_out.insert(format!("{before}{name}"));
            }
            !kept
        });
    };
    match target {
        Some(Target::Record { record_type, .. }) => leave_out(&[record_type], "", inputs),
        Some(Target::Lines) => {
            for line in records(inputs, "lines") {
                leave_out(&["line"], "", line);
            }
        }
        None => {}
    }
    match command {
        "variant.add" => {
            if let Some(attributes) = inputs.get_mut("attributes") {
                leave_out(&["variant"], "attribute.", attributes);
            }
        }
        "item.add" => {
            for variant in records(inputs, "variants") {
                if let Some(attributes) = variant.get_mut("attributes") {
                    leave_out(&["variant"], "attribute.", attributes);
                }
            }
        }
        // of which kind its file is stands in the batch: a name counts for every record a file may hold
        "import.map" => {
            if let Some(fixed) = inputs.get_mut("fixed") {
                leave_out(&["item", "party", "line"], "", fixed);
                // and what a module's file makes an attribute of a variant, under a name of its own
                if let Some(fixed) = fixed.as_object_mut() {
                    fixed.retain(|name, _| {
                        let kept = modules.import_kinds().iter().find_map(|kind| {
                            crate::imports::kept_by(modules, kind, dictionary, classes, name)
                        });
                        if kept.is_some() {
                            left_out.insert(name.clone());
                        }
                        kept.is_none()
                    });
                }
            }
        }
        _ => {}
    }
    left_out
}

/// The records of a list among the inputs, where there is one.
fn records<'a>(inputs: &'a mut Value, name: &str) -> impl Iterator<Item = &'a mut Value> {
    inputs
        .get_mut(name)
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
}

/// An event as its reader may read it: what is stored, and its hash, stay as they are.
pub(crate) fn event_for(
    modules: &crate::module::Modules,
    mut event: Value,
    dictionary: &Dictionary,
    classes: &BTreeSet<String>,
) -> Value {
    // a request is of the command it holds: its inputs are that one's
    let command = match event["command"].as_str() {
        Some("approval.request") => &event["result"]["command"],
        _ => &event["command"],
    };
    let command = command.as_str().unwrap_or_default().to_string();
    let target = modules.catalogue().dictionary_target(&command);
    let inputs = &mut event["inputs"];
    without_kept(modules, &command, target, inputs, dictionary, classes);
    // a mapping stands in its event twice: as it was asked, and as it was kept
    if command == "import.map"
        && let Some(mapping) = event["result"].get_mut("mapping")
    {
        without_kept(modules, &command, None, mapping, dictionary, classes);
    }
    event
}
