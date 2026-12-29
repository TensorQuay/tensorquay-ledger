//! The small door for agents (milestone M8, task T14a): `POST /mcp/compact`, the pure parts. A tool for each command told every
//! agent some 170 tools, about 200,000 characters, before its first question. Here are three that stay the same whatever a
//! business has installed: which commands there are, what one asks for, and run it. The route in `serve` runs a command by the
//! same call as every other door.

use crate::mcp::{SETTINGS, Settings, split, tool_name};
use ledger_api::Registry;
use ledger_control::MayDo;
use serde_json::{Map, Value, json};

pub const COMMANDS: &str = "ledger_commands";
pub const DESCRIBE: &str = "ledger_describe";
pub const RUN: &str = "ledger_run";

/// How many commands one answer lists at most.
const MOST: usize = 60;

/// The areas of a business's work, what is in each, and the first words of the commands that belong there. A test holds that
/// every command and read of this build has one.
const AREAS: [(&str, &str, &[&str]); 7] = [
    (
        "selling",
        "sales, quotes, invoices, payments, refunds, exchanges and their papers",
        &[
            "sale", "quote", "invoice", "payment", "refund", "exchange", "payout", "document",
        ],
    ),
    (
        "goods",
        "items, stock received, moved, lost and counted, what runs short",
        &[
            "item",
            "variant",
            "stock",
            "stockcount",
            "reorder",
            "uncosted",
            "transfer",
            "hold",
        ],
    ),
    (
        "customers",
        "customers and other parties, contacts, follow-ups, consent",
        &[
            "customer",
            "party",
            "contact",
            "contactreason",
            "followup",
            "consent",
            "note",
            "subject",
        ],
    ),
    (
        "money",
        "accounts, balances, journals, taxes and rates, the record and its check",
        &[
            "account",
            "balance",
            "entry",
            "journal",
            "event",
            "calculation",
            "ratetable",
            "raterow",
            "taxcode",
            "taxreturn",
            "reconcile",
            "audit",
        ],
    ),
    (
        "reports",
        "reports, records, files in and out",
        &[
            "report",
            "measure",
            "record",
            "export",
            "import",
            "externalid",
        ],
    ),
    (
        "people",
        "who may do what, keys, approvals, tasks",
        &[
            "actor",
            "role",
            "permission",
            "grant",
            "credential",
            "key",
            "signin",
            "approval",
            "rule",
            "task",
        ],
    ),
    (
        "business",
        "the business itself, its shops, settings, fields and set-up",
        &[
            "business",
            "status",
            "state",
            "unit",
            "location",
            "channel",
            "setting",
            "setup",
            "profile",
            "pack",
            "field",
            "dimension",
            "dimvalue",
            "doctype",
            "linkkind",
            "template",
        ],
    ),
];

/// What a shop's day asks for most: a fixed list, not counted from what people do here, which is no agent's business.
const OFTEN: [&str; 11] = [
    "business.describe",
    "sale.record",
    "refund.record",
    "invoice.issue",
    "payment.record",
    "document.get",
    "customer.get",
    "stock.list",
    "stock.low",
    "approval.list",
    "task.list",
];

/// The area of a command or a read; none for a first word no area has.
fn area_of(name: &str) -> Option<&'static str> {
    let first = name.split('.').next().unwrap_or_default();
    AREAS
        .iter()
        .find(|(_, _, words)| words.contains(&first))
        .map(|(area, _, _)| *area)
}

/// The three tools, the same for everybody.
pub fn tools() -> Value {
    let areas: Vec<&str> = AREAS.iter().map(|(area, _, _)| *area).collect();
    let text = |what: &str| json!({"type": "string", "description": what});
    let mut run = json!({
        "name": text("Its name, as ledger_commands gives it: sale.record"),
        "inputs": {"type": "object", "description": "What ledger_describe lists under inputs"},
    });
    for (setting, schema) in SETTINGS.into_iter().zip([
        json!({"type": "boolean", "description": "Check it and show the outcome; record nothing"}),
        text("This change's own key: sent again, it is not made twice"),
        text("Why, in your words; kept with the change"),
        text("The token a dry run gave, to commit what it showed"),
    ]) {
        run[setting] = schema;
    }
    let tool = |name: &str, what: &str, properties: Value, required: Value, hints: Value| {
        json!({"name": name, "description": what, "annotations": hints,
               "inputSchema": {"type": "object", "properties": properties, "required": required,
                               "additionalProperties": false}})
    };
    json!([
        tool(
            COMMANDS,
            "Which commands and reads you may use: by area, or those with these words. With neither, the areas and what is used most.",
            json!({"area": {"type": "string", "enum": areas}, "find": text("Words of its name or of what it does")}),
            json!([]),
            json!({"readOnlyHint": true}),
        ),
        tool(
            DESCRIBE,
            "What one command or read asks for: its inputs, the rules that hold it, an example.",
            json!({"name": text("sale.record")}),
            json!(["name"]),
            json!({"readOnlyHint": true}),
        ),
        tool(
            RUN,
            "Run a command or a read. A change first with dry_run true and a key; compare the answer with what was asked; \
             then the same call with the same key and dry_run false. Undo is a reversal, never an edit.",
            run,
            json!(["name"]),
            json!({"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true}),
        ),
    ])
}

/// How to begin here, after what every agent is told.
pub const HOW: &str = " Here: ledger_commands says what you may use, ledger_describe what one asks for, ledger_run runs it.";

/// The answer of `ledger_commands`: of what is shown to this key, the areas and what is used most; or those of an area, or with
/// these words.
pub fn commands(
    registry: &Registry,
    shown: &[MayDo],
    asked: &Map<String, Value>,
) -> Result<Value, String> {
    let word = |name: &str| -> Result<Option<String>, String> {
        match asked.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => {
                Ok(Some(text.trim().to_lowercase()).filter(|t| !t.is_empty()))
            }
            Some(other) => Err(format!("{name} is text, not {other}")),
        }
    };
    if let Some(other) = asked
        .keys()
        .find(|name| !["area", "find"].contains(&name.as_str()))
    {
        return Err(format!("{COMMANDS} takes area and find, not {other:?}"));
    }
    let (area, find) = (word("area")?, word("find")?);
    if let Some(area) = &area
        && !AREAS.iter().any(|(name, _, _)| name == area)
    {
        let names: Vec<&str> = AREAS.iter().map(|(name, _, _)| *name).collect();
        return Err(format!("there is no area {area:?}: {}", names.join(", ")));
    }
    let line = |one: &MayDo| {
        let command = registry.command(&one.name);
        let info = command.or(registry.read(&one.name))?;
        let mut line =
            json!({"name": info.name, "does": info.summary, "changes": command.is_some()});
        if let Some(only) = &one.only {
            line["only"] = only.clone();
        }
        if one.propose {
            line["propose"] = json!(true);
        }
        Some(line)
    };
    if area.is_none() && find.is_none() {
        let often: Vec<Value> = OFTEN
            .iter()
            .filter_map(|name| shown.iter().find(|one| one.name == *name))
            .filter_map(line)
            .collect();
        return Ok(json!({"areas": areas_of(shown), "often": often}));
    }
    // a name as the other door writes it is looked for as this one does
    let find = find.unwrap_or_default().replace('_', ".");
    let words: Vec<&str> = find.split_whitespace().collect();
    let mut lines: Vec<Value> = shown
        .iter()
        .filter(|one| {
            area.as_deref()
                .is_none_or(|area| area_of(&one.name) == Some(area))
        })
        .filter_map(line)
        .filter(|line| {
            let said = format!("{} {}", line["name"], line["does"]).to_lowercase();
            words.iter().all(|word| said.contains(word))
        })
        .collect();
    if lines.is_empty() {
        // not found is not "there is none": the words may be others here, or it is not this key's to use
        return Ok(json!({"commands": [], "areas": areas_of(shown),
                         "note": "Nothing with these words among what you may use: other words, or an area, may show it."}));
    }
    let more = lines.len().saturating_sub(MOST);
    lines.truncate(MOST);
    let mut answer = json!({"commands": lines});
    if more > 0 {
        answer["more"] = json!(more);
        answer["note"] = json!("Not all are here: narrow it with find.");
    }
    Ok(answer)
}

/// The areas in which something is shown, and how much.
fn areas_of(shown: &[MayDo]) -> Vec<Value> {
    AREAS
        .iter()
        .map(|(name, what, _)| {
            let here = shown.iter().filter(|one| area_of(&one.name) == Some(name));
            json!({"area": name, "what": what, "commands": here.count()})
        })
        .filter(|area| area["commands"] != json!(0))
        .collect()
}

/// The name a call gives, as the registry has it: both ways of writing one are taken, `sale.record` and `sale_record`.
pub fn name_of(registry: &Registry, arguments: &Map<String, Value>) -> Result<String, String> {
    let Some(name) = arguments.get("name").and_then(Value::as_str) else {
        return Err(format!(
            "name is missing: the command or the read, as {COMMANDS} gives it"
        ));
    };
    let known = registry
        .commands
        .iter()
        .chain(&registry.reads)
        .find(|info| info.name == name || tool_name(&info.name) == name);
    Ok(known.map_or(name, |info| &info.name).to_string())
}

/// What `ledger_describe` answers for a name this key isn't shown: the same, with that said in front. A whole recipe reads like
/// a yes.
pub fn not_yours(mut described: Value) -> Value {
    described["yours"] = json!(false);
    described["note"] =
        json!("This key may not use it: tell your person what you would have done with it.");
    described
}

/// The arguments of `ledger_run`: the inputs of what it runs, and the request's settings.
pub fn run_of(arguments: &Map<String, Value>) -> Result<(Map<String, Value>, Settings), String> {
    let inputs = match arguments.get("inputs") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(inputs)) => inputs.clone(),
        Some(_) => return Err("inputs is an object: what ledger_describe lists, by name".into()),
    };
    let mut rest = arguments.clone();
    rest.remove("name");
    rest.remove("inputs");
    let (unknown, settings) = split(&rest)?;
    if let Some(name) = unknown.keys().next() {
        return Err(format!(
            "{RUN} has no {name:?}: what the command asks for goes into inputs"
        ));
    }
    Ok((inputs, settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wired() -> Registry {
        crate::modules::wired().unwrap().catalogue().registry()
    }

    fn all(registry: &Registry) -> Vec<MayDo> {
        registry
            .commands
            .iter()
            .chain(&registry.reads)
            .map(|info| MayDo {
                name: info.name.clone(),
                only: None,
                propose: false,
            })
            .collect()
    }

    #[test]
    fn every_command_has_an_area_and_no_word_two() {
        let registry = wired();
        for info in registry.commands.iter().chain(&registry.reads) {
            assert!(area_of(&info.name).is_some(), "{}: in no area", info.name);
        }
        let mut words: Vec<&str> = AREAS
            .iter()
            .flat_map(|(_, _, words)| words.iter().copied())
            .collect();
        let count = words.len();
        words.sort_unstable();
        words.dedup();
        assert_eq!(words.len(), count, "a word stands in two areas");
        for name in OFTEN {
            #[cfg(all(
                feature = "mod-sales",
                feature = "mod-stock",
                feature = "mod-customers"
            ))]
            assert!(
                registry.command(name).or(registry.read(name)).is_some(),
                "{name}"
            );
            assert!(area_of(name).is_some(), "{name}");
        }
    }

    #[test]
    fn the_tools_are_short_and_fixed() {
        let said = tools().to_string();
        assert!(said.len() < 2500, "{} characters", said.len());
        for name in [COMMANDS, DESCRIBE, RUN] {
            assert!(!name.contains('.'), "some model servers refuse a dot");
        }
    }

    #[test]
    fn a_list_is_cut_and_says_so() {
        let registry = wired();
        let shown = all(&registry);
        let found = commands(&registry, &shown, json!({"find": "a"}).as_object().unwrap()).unwrap();
        assert_eq!(found["commands"].as_array().unwrap().len(), MOST);
        assert!(found["more"].as_u64().unwrap() > 0);
        for wrong in [
            json!({"find": 7}),
            json!({"area": "x"}),
            json!({"name": "sale"}),
        ] {
            assert!(
                commands(&registry, &shown, wrong.as_object().unwrap()).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn both_ways_of_writing_a_name_are_taken() {
        let registry = wired();
        for (given, name) in [
            ("journal.post", "journal.post"),
            ("journal_post", "journal.post"),
            ("no.such", "no.such"),
        ] {
            assert_eq!(
                name_of(&registry, json!({"name": given}).as_object().unwrap()).unwrap(),
                name
            );
        }
    }
}
