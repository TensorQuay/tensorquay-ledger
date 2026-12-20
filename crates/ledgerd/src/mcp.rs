//! The commands and reads as tools over the Model Context Protocol (M7, task 9c; design m7-shared-services.md, "Task
//! 9c in detail"): the pure parts. A tool is made from what `describe` says of a command or a read; a call's arguments
//! are split into the inputs and the request's settings; the route in `serve` runs them through the same calls as the
//! HTTP paths.

use ledger_api::{InputKind, InputSpec, Registry};
use serde_json::{Map, Value, json};

/// The versions of the protocol the service speaks, the newest first.
pub const VERSIONS: [&str; 2] = ["2025-06-18", "2025-03-26"];

/// The request's own settings on a command's tool. No input of the registry may take one of these names.
pub const SETTINGS: [&str; 4] = ["dry_run", "key", "change_reason", "state_token"];

/// The request's settings, as a call gave them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settings {
    pub dry_run: bool,
    pub key: Option<String>,
    pub change_reason: Option<String>,
    pub state_token: Option<String>,
}

/// The version to answer `initialize` with: the one asked for when the service knows it, else its newest.
pub fn version_for(asked: Option<&str>) -> &'static str {
    asked
        .and_then(|asked| VERSIONS.iter().find(|known| **known == asked))
        .copied()
        .unwrap_or(VERSIONS[0])
}

/// A tool's name: the registry's, with `_` for `.` (some model servers refuse a `.` in a function's name).
pub fn tool_name(name: &str) -> String {
    name.replace('.', "_")
}

/// The registry's name of a tool, if it names one.
pub fn named(registry: &Registry, tool: &str) -> Option<String> {
    registry
        .commands
        .iter()
        .chain(&registry.reads)
        .find(|info| tool_name(&info.name) == tool)
        .map(|info| info.name.clone())
}

/// The JSON Schema of one input.
pub fn schema_of(spec: &InputSpec) -> Value {
    let mut schema = match spec.kind {
        InputKind::Text | InputKind::Code | InputKind::Decimal => json!({"type": "string"}),
        InputKind::Integer => json!({"type": "integer"}),
        InputKind::Time => json!({"type": "string", "format": "date-time"}),
        InputKind::Date => json!({"type": "string", "format": "date"}),
        InputKind::Flag => json!({"type": "boolean"}),
        InputKind::Choice => json!({"type": "string", "enum": spec.choices}),
        InputKind::Codes | InputKind::Texts => {
            json!({"type": "array", "items": {"type": "string"}})
        }
        InputKind::Pairs => json!({"type": "object", "additionalProperties": {"type": "string"}}),
        InputKind::Records => json!({"type": "array", "items": object_of(&spec.fields, &[])}),
    };
    schema["description"] = Value::String(spec.summary.clone());
    schema
}

/// An object of these inputs, with more properties of its own (a command's settings).
fn object_of(inputs: &[InputSpec], more: &[(&str, Value)]) -> Value {
    let mut properties = Map::new();
    for spec in inputs {
        properties.insert(spec.name.clone(), schema_of(spec));
    }
    for (name, schema) in more {
        properties.insert((*name).to_string(), schema.clone());
    }
    let required: Vec<&str> = inputs
        .iter()
        .filter(|spec| spec.required)
        .map(|spec| spec.name.as_str())
        .collect();
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

/// A tool, from what `describe` says of a command or a read: its inputs (the business's own fields among them), the
/// live rules in words, and an example.
pub fn tool_of(described: &Value) -> Value {
    let name = described["name"].as_str().unwrap_or_default();
    let command = described["kind"] == "command";
    let inputs: Vec<InputSpec> =
        serde_json::from_value(described["inputs"].clone()).unwrap_or_default();
    let mut description = described["summary"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let rules: Vec<&str> = described["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|rule| rule["words"].as_str())
        .collect();
    if !rules.is_empty() {
        description.push_str("\nRules that apply: ");
        description.push_str(&rules.join("; "));
        description.push('.');
    }
    if let Some(example) = described["example"]
        .as_str()
        .filter(|example| !example.is_empty())
    {
        description.push_str("\nThe same in tql: ");
        description.push_str(example);
    }
    if command {
        description.push_str(
            "\nPropose it first with dry_run true and a key; compare the answer with what was asked; then send \
             the same call with the same key and dry_run false. Undo is a reversal, never an edit.",
        );
    }
    // the request's own settings, in the order of SETTINGS
    let settings: Vec<(&str, Value)> = if command {
        SETTINGS
            .into_iter()
            .zip([
                json!({"type": "boolean", "description": "Check it and show the outcome; record nothing"}),
                json!({"type": "string", "description": "This change's own key: sent again, it is not made twice"}),
                json!({"type": "string", "description": "Why, in your words; kept with the change"}),
                json!({"type": "string", "description": "The token a dry run gave, to commit what it showed"}),
            ])
            .collect()
    } else {
        Vec::new()
    };
    let annotations = if command {
        json!({"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true})
    } else {
        json!({"readOnlyHint": true})
    };
    json!({
        "name": tool_name(name),
        "description": description,
        "inputSchema": object_of(&inputs, &settings),
        "annotations": annotations,
    })
}

/// A call's arguments, split into the inputs and the request's settings.
pub fn split(arguments: &Map<String, Value>) -> Result<(Map<String, Value>, Settings), String> {
    let mut inputs = Map::new();
    let mut settings = Settings::default();
    let text = |name: &str, value: &Value| -> Result<String, String> {
        value
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("{name} is text, not {value}"))
    };
    for (name, value) in arguments {
        match name.as_str() {
            "dry_run" => {
                settings.dry_run = value
                    .as_bool()
                    .ok_or_else(|| format!("dry_run is true or false, not {value}"))?;
            }
            "key" => settings.key = Some(text(name, value)?),
            "change_reason" => settings.change_reason = Some(text(name, value)?),
            "state_token" => settings.state_token = Some(text(name, value)?),
            _ => {
                inputs.insert(name.clone(), value.clone());
            }
        }
    }
    Ok((inputs, settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &str, kind: InputKind, required: bool) -> InputSpec {
        InputSpec::new(name, kind, required, "an input")
    }

    #[test]
    fn each_kind_has_its_schema() {
        let cases = [
            (InputKind::Text, json!({"type": "string"})),
            (InputKind::Code, json!({"type": "string"})),
            (InputKind::Decimal, json!({"type": "string"})),
            (InputKind::Integer, json!({"type": "integer"})),
            (
                InputKind::Time,
                json!({"type": "string", "format": "date-time"}),
            ),
            (InputKind::Date, json!({"type": "string", "format": "date"})),
            (InputKind::Flag, json!({"type": "boolean"})),
            (
                InputKind::Codes,
                json!({"type": "array", "items": {"type": "string"}}),
            ),
            (
                InputKind::Texts,
                json!({"type": "array", "items": {"type": "string"}}),
            ),
            (
                InputKind::Pairs,
                json!({"type": "object", "additionalProperties": {"type": "string"}}),
            ),
        ];
        for (kind, expected) in cases {
            let mut schema = schema_of(&spec("x", kind, true));
            let described = schema
                .as_object_mut()
                .and_then(|object| object.remove("description"));
            assert_eq!(
                described,
                Some(json!("an input")),
                "{kind:?} carries its summary"
            );
            assert_eq!(schema, expected, "{kind:?}");
        }
        let choice = spec("kind", InputKind::Choice, true).choices(&["money", "quantity"]);
        assert_eq!(schema_of(&choice)["enum"], json!(["money", "quantity"]));
        assert_eq!(schema_of(&choice)["type"], json!("string"));
    }

    #[test]
    fn a_list_of_records_has_its_fields_and_their_requirements() {
        let lines = spec("lines", InputKind::Records, true).fields(vec![
            spec("account", InputKind::Code, true),
            spec("amount_minor", InputKind::Integer, false),
        ]);
        let schema = schema_of(&lines);
        assert_eq!(schema["type"], "array");
        let item = &schema["items"];
        assert_eq!(item["type"], "object");
        assert_eq!(item["properties"]["account"]["type"], "string");
        assert_eq!(item["properties"]["amount_minor"]["type"], "integer");
        assert_eq!(item["required"], json!(["account"]));
        assert_eq!(item["additionalProperties"], json!(false));
    }

    fn described_command() -> Value {
        json!({
            "name": "journal.post", "summary": "Post an entry that balances", "kind": "command",
            "inputs": [
                {"name": "kind", "kind": "choice", "required": true, "summary": "What it moves",
                 "choices": ["money", "quantity"]},
                {"name": "unit", "kind": "code", "required": false, "summary": "The unit"}
            ],
            "rules": [{"code": "sale.big", "layer": "business", "effect": "approval",
                       "words": "a quantity over 2 waits for a manager"}],
            "example": "tql journal post --kind money --line account=CASH",
            "errors": []
        })
    }

    #[test]
    fn a_commands_tool_has_its_inputs_settings_rules_and_annotations() {
        let tool = tool_of(&described_command());
        assert_eq!(tool["name"], "journal_post");
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], json!(false));
        assert_eq!(schema["required"], json!(["kind"]));
        assert_eq!(
            schema["properties"]["kind"]["enum"],
            json!(["money", "quantity"])
        );
        assert_eq!(schema["properties"]["dry_run"]["type"], "boolean");
        for setting in ["key", "change_reason", "state_token"] {
            assert_eq!(schema["properties"][setting]["type"], "string", "{setting}");
        }
        let description = tool["description"].as_str().unwrap_or_default();
        assert!(
            description.contains("Post an entry that balances"),
            "{description}"
        );
        assert!(
            description.contains("a quantity over 2 waits for a manager"),
            "the live rule: {description}"
        );
        assert!(
            description.contains("tql journal post --kind money"),
            "the example: {description}"
        );
        assert!(
            description.contains("Propose it first with dry_run true"),
            "how to use it: propose first: {description}"
        );
        assert_eq!(tool["annotations"]["readOnlyHint"], json!(false));
        assert_eq!(tool["annotations"]["destructiveHint"], json!(false));
        assert_eq!(tool["annotations"]["idempotentHint"], json!(true));
    }

    #[test]
    fn a_reads_tool_has_no_settings_and_reads_only() {
        let tool = tool_of(&json!({
            "name": "balance.list", "summary": "The balances", "kind": "read",
            "inputs": [{"name": "account", "kind": "code", "required": false, "summary": "Only this account"}],
            "rules": [], "example": "tql balance list", "errors": []
        }));
        assert_eq!(tool["name"], "balance_list");
        let properties = tool["inputSchema"]["properties"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            properties.keys().collect::<Vec<_>>(),
            vec!["account"],
            "no settings on a read"
        );
        assert_eq!(tool["inputSchema"]["required"], json!([]));
        assert_eq!(tool["annotations"]["readOnlyHint"], json!(true));
    }

    /// The registry this build serves: the core's catalogue and its modules' (M8, task 4; design section 18.2.12), so a
    /// module's command cannot take a name a tool already has.
    fn wired_registry() -> ledger_api::Registry {
        crate::modules::wired().unwrap().catalogue().registry()
    }

    #[test]
    fn tool_names_are_one_to_one_with_the_registry() {
        let registry = wired_registry();
        let all: Vec<&str> = registry
            .commands
            .iter()
            .chain(&registry.reads)
            .map(|info| info.name.as_str())
            .collect();
        let mut seen = std::collections::HashSet::new();
        for name in &all {
            let tool = tool_name(name);
            assert!(!tool.contains('.'), "{tool}: no dot");
            assert!(seen.insert(tool.clone()), "{tool}: named twice");
            assert_eq!(
                named(&registry, &tool).as_deref(),
                Some(*name),
                "{tool} names {name}"
            );
        }
        assert_eq!(named(&registry, "no_such"), None);
        // the stock module's commands and its read are tools of their own
        #[cfg(feature = "mod-stock")]
        for name in ["stock.receive", "stockcount.post", "stock.low"] {
            assert!(all.contains(&name), "{name} is in the wired registry");
            assert_eq!(named(&registry, &tool_name(name)).as_deref(), Some(name));
        }
    }

    #[test]
    fn no_input_of_the_registry_takes_a_settings_name() {
        let registry = wired_registry();
        for info in &registry.commands {
            for input in &info.inputs {
                assert!(
                    !SETTINGS.contains(&input.name.as_str()),
                    "{}: its input {} has the name of a setting",
                    info.name,
                    input.name
                );
            }
        }
    }

    #[test]
    fn a_calls_arguments_split_into_inputs_and_settings() {
        let arguments = json!({"kind": "money", "dry_run": true, "key": "sale-1", "change_reason": "a sale",
                               "state_token": "t1"});
        let (inputs, settings) = split(arguments.as_object().unwrap()).unwrap();
        assert_eq!(Value::Object(inputs), json!({"kind": "money"}));
        assert_eq!(
            settings,
            Settings {
                dry_run: true,
                key: Some("sale-1".into()),
                change_reason: Some("a sale".into()),
                state_token: Some("t1".into())
            }
        );
        let (_, plain) = split(json!({"kind": "money"}).as_object().unwrap()).unwrap();
        assert_eq!(
            plain,
            Settings::default(),
            "no settings: not a dry run, no key"
        );
        for wrong in [
            json!({"dry_run": "yes"}),
            json!({"key": 7}),
            json!({"change_reason": false}),
        ] {
            assert!(
                split(wrong.as_object().unwrap()).is_err(),
                "{wrong} is refused"
            );
        }
    }

    #[test]
    fn initialize_names_the_version_asked_for_when_known() {
        assert_eq!(version_for(Some("2025-06-18")), "2025-06-18");
        assert_eq!(version_for(Some("2025-03-26")), "2025-03-26");
        assert_eq!(version_for(Some("2099-01-01")), VERSIONS[0]);
        assert_eq!(version_for(None), VERSIONS[0]);
    }
}
