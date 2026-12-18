//! The plan of a pack's install: its manifest and what is installed, into ordered steps, each an ordinary command of
//! the gate; or every fault found. Nothing here touches the database.
//!
//! What the planner knows about a section is one row of `SECTIONS`: its command, what names an entry, and what an entry
//! refers to. A later package adds a row; nothing else here changes.

use super::manifest::{Fault, Manifest, Version};
use ledger_api::{CommandInfo, InputKind, InputSpec, Registry};
use serde_json::{Map, Value};
use toml::Table;

/// A pack the database holds, as the installer reads it: its code, its version and its state (`installing`,
/// `installed`, `upgrading`, `removing`, `removed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPack {
    pub code: String,
    pub version: String,
    pub state: String,
    /// The SHA-512 of the manifest it was installed from, in hexadecimal.
    pub digest: String,
    /// The packs it requires: each code with its range, `1.x` or an exact version.
    pub requires: Vec<(String, String)>,
}

/// An object a pack made: the pack, the object's kind and its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledObject {
    pub pack: String,
    pub kind: String,
    pub code: String,
    /// What uses it, in words, when something does (task 4): an account with entry lines, a field that holds values.
    pub used: Option<String>,
    /// The inputs it was made with, as its event keeps them (task 4b): an upgrade compares them with the new manifest's.
    pub inputs: Option<Map<String, Value>>,
}

/// What is installed, as plain data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    pub packs: Vec<InstalledPack>,
    pub objects: Vec<InstalledObject>,
}

/// One step of a plan: an object, and the command that makes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The object's kind (`field`, `rule`, ...) and its code within the pack.
    pub kind: String,
    pub code: String,
    pub command: String,
    pub inputs: Map<String, Value>,
    /// `pack:<code>@<version>:<kind>:<object code>`: the same step sent again makes nothing twice.
    pub key: String,
    /// The objects of this same pack it refers to (kind, code): it cannot be tried before they exist.
    pub needs: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub pack: String,
    pub version: String,
    pub digest: String,
    pub steps: Vec<Step>,
}

/// A piece of what names an entry.
enum Part {
    /// The text of an input.
    Input(&'static str),
    /// The pairs of an input, as `key=value`, in the order of their keys.
    Pairs(&'static str),
    Text(&'static str),
}

/// What an entry refers to: the input that names it (a text or a list of texts), the kind of object, and the names the
/// core itself ships.
struct Reference {
    input: &'static str,
    kind: &'static str,
    core: &'static [&'static str],
}

struct SectionDef {
    name: &'static str,
    /// The kind of object an entry makes.
    kind: &'static str,
    command: &'static str,
    /// The command whose inputs an entry is checked against, when it is not `command` itself.
    checked_as: &'static str,
    /// The business's own command for an entry of a company profile (task 7a): a rule by `rule.set`, a measure of the
    /// business's own by `measure.define`.
    business: &'static str,
    identity: &'static [Part],
    references: &'static [Reference],
    /// The inputs that hold an expression of the M5 language.
    expressions: &'static [&'static str],
    /// Whether the entry is a question of the reporting model (`group_by`, `where`): a field of the pack itself that it
    /// groups by or filters on is one of its needs, so it is tried only once that field is made.
    groupings: bool,
}

const CORE_ROLES: &[&str] = &[
    "owner",
    "manager",
    "staff",
    "accountant",
    "assistant-agent",
    "back-office-agent",
];
const CORE_UNITS: &[&str] = &["ROOT"];
/// The measures the core ships for the journal (migration 0041): a pack's report may ask for them.
const CORE_MEASURES: &[&str] = &[
    "amount_total",
    "amount_in",
    "amount_out",
    "quantity_total",
    "quantity_in",
    "quantity_out",
    "line_count",
];

/// The sections of a manifest, in the order their objects are made: each after what it refers to.
const SECTIONS: &[SectionDef] = &[
    SectionDef {
        name: "units",
        kind: "unit",
        command: "unit.add",
        checked_as: "unit.add",
        business: "unit.add",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "under",
            kind: "unit",
            core: CORE_UNITS,
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "dimensions",
        kind: "dimension",
        command: "dimension.define",
        checked_as: "dimension.define",
        business: "dimension.define",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "dimension_values",
        kind: "dimension_value",
        command: "dimvalue.add",
        checked_as: "dimvalue.add",
        business: "dimvalue.add",
        identity: &[
            Part::Input("dimension"),
            Part::Text("/"),
            Part::Input("code"),
        ],
        references: &[Reference {
            input: "dimension",
            kind: "dimension",
            core: &[],
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "roles",
        kind: "role",
        command: "role.add",
        checked_as: "role.add",
        business: "role.add",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "permissions",
        kind: "permission",
        command: "permission.set",
        checked_as: "permission.set",
        business: "permission.set",
        identity: &[
            Part::Input("role"),
            Part::Text("/"),
            Part::Input("resource"),
        ],
        references: &[Reference {
            input: "role",
            kind: "role",
            core: CORE_ROLES,
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "accounts",
        kind: "account",
        command: "account.add",
        checked_as: "account.add",
        business: "account.add",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "unit",
            kind: "unit",
            core: CORE_UNITS,
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "fields",
        kind: "field",
        command: "field.add",
        checked_as: "field.add",
        business: "field.add",
        identity: &[
            Part::Input("record_type"),
            Part::Text("."),
            Part::Input("name"),
        ],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    // a base measure of the pack: the installer's command (task 5e). After the fields: it may read one of a line.
    SectionDef {
        name: "measures",
        kind: "measure",
        command: "measure.install",
        checked_as: "measure.install",
        business: "measure.define", // a profile's measure is the business's own
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "field",
            kind: "field",
            core: &[],
        }],
        expressions: &[],
        groupings: false,
    },
    // a business measure of the pack (M8, task 8b-1): measure.define, run by the installer, which keeps it as the
    // pack's; after the measures its expression reads
    SectionDef {
        name: "business_measures",
        kind: "measure",
        command: "measure.define",
        checked_as: "measure.define",
        business: "measure.define",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "expression",
            kind: "measure",
            core: CORE_MEASURES,
        }],
        expressions: &["expression"],
        groupings: false,
    },
    // a saved report of the pack (task 5f): after the measures it asks for
    SectionDef {
        name: "reports",
        kind: "report",
        command: "report.save",
        checked_as: "report.save",
        business: "report.save",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "measures",
            kind: "measure",
            core: CORE_MEASURES, // a report may ask for the core's measures
        }],
        expressions: &[],
        groupings: true,
    },
    SectionDef {
        name: "rate_tables",
        kind: "rate_table",
        command: "ratetable.define",
        checked_as: "ratetable.define",
        business: "ratetable.define",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "rate_rows",
        kind: "rate_row",
        command: "raterow.set",
        checked_as: "raterow.set",
        business: "raterow.set",
        identity: &[
            Part::Input("table"),
            Part::Text("/"),
            Part::Pairs("keys"),
            Part::Text("/"),
            Part::Input("valid_from"),
        ],
        references: &[Reference {
            input: "table",
            kind: "rate_table",
            core: &[],
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "calculations",
        kind: "calculation",
        command: "calculation.define",
        checked_as: "calculation.define",
        business: "calculation.define",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "tables",
            kind: "rate_table",
            core: &[],
        }],
        expressions: &["formula"],
        groupings: false,
    },
    // a rule in the pack's layer: the installer's command (task 2), with rule.set's inputs; the layer is the pack's
    SectionDef {
        name: "rules",
        kind: "rule",
        command: "rule.install",
        checked_as: "rule.set",
        business: "rule.set",
        identity: &[Part::Input("code")],
        references: &[
            Reference {
                input: "roles",
                kind: "role",
                core: CORE_ROLES,
            },
            Reference {
                input: "unit",
                kind: "unit",
                core: CORE_UNITS,
            },
        ],
        expressions: &["condition"],
        groupings: false,
    },
];

/// How an object of a kind is retired when its pack is removed (task 4): the command the gate already has, with its
/// inputs from the object's code; or `None` for a kind that has no retiring command yet, which is kept as it is and
/// released from the pack.
fn retiring(kind: &str, code: &str) -> Option<(&'static str, Value)> {
    let two = |by: char| code.split_once(by);
    Some(match kind {
        "rule" => ("rule.uninstall", serde_json::json!({"code": code})),
        "measure" => ("measure.uninstall", serde_json::json!({"code": code})),
        "report" => ("report.retire", serde_json::json!({"code": code})),
        "field" => {
            let (record_type, name) = two('.')?;
            (
                "field.retire",
                serde_json::json!({"record_type": record_type, "name": name}),
            )
        }
        "permission" => {
            let (role, resource) = two('/')?;
            (
                "permission.set",
                serde_json::json!({"role": role, "resource": resource, "remove": true}),
            )
        }
        "unit" => ("unit.close", serde_json::json!({"unit": code})),
        "dimension" => ("dimension.retire", serde_json::json!({"dimension": code})),
        "dimension_value" => {
            let (dimension, value) = two('/')?;
            (
                "dimvalue.close",
                serde_json::json!({"dimension": dimension, "code": value}),
            )
        }
        _ => return None,
    })
}

/// An object's kind, in words.
fn words(kind: &str) -> String {
    kind.replace('_', " ")
}

/// What names an entry, or `None` when an input it is made of is missing or is not what it must be.
fn identity(parts: &[Part], entry: &Table) -> Option<String> {
    let mut name = String::new();
    for part in parts {
        match part {
            Part::Text(text) => name.push_str(text),
            Part::Input(input) => name.push_str(entry.get(*input)?.as_str()?),
            Part::Pairs(input) => {
                let pairs = entry.get(*input)?.as_table()?;
                let mut written = Vec::new();
                for (key, value) in pairs {
                    written.push(format!("{key}={}", value.as_str()?));
                }
                name.push_str(&written.join(","));
            }
        }
    }
    Some(name)
}

/// A TOML value as the JSON a command takes.
fn json(value: &toml::Value) -> Value {
    match value {
        toml::Value::String(text) => Value::String(text.clone()),
        toml::Value::Integer(number) => Value::from(*number),
        toml::Value::Float(number) => {
            serde_json::Number::from_f64(*number).map_or(Value::Null, Value::Number)
        }
        toml::Value::Boolean(flag) => Value::Bool(*flag),
        toml::Value::Datetime(when) => Value::String(when.to_string()),
        toml::Value::Array(items) => Value::Array(items.iter().map(json).collect()),
        toml::Value::Table(table) => Value::Object(
            table
                .iter()
                .map(|(key, value)| (key.clone(), json(value)))
                .collect(),
        ),
    }
}

/// Why a value is not what the command's input takes, or `None` when it is.
fn misfit(spec: &InputSpec, value: &toml::Value) -> Option<String> {
    let texts = |items: &[toml::Value]| items.iter().all(toml::Value::is_str);
    match spec.kind {
        InputKind::Text
        | InputKind::Code
        | InputKind::Decimal
        | InputKind::Time
        | InputKind::Date => (!value.is_str()).then(|| "it takes a text, in quotes".to_string()),
        InputKind::Choice => match value.as_str() {
            Some(chosen)
                if spec.choices.is_empty()
                    || spec.choices.iter().any(|choice| choice == chosen) =>
            {
                None
            }
            Some(chosen) => Some(format!(
                "{chosen} is not one of {}",
                spec.choices.join(", ")
            )),
            None => Some(format!(
                "it takes one of {}, in quotes",
                spec.choices.join(", ")
            )),
        },
        InputKind::Integer => {
            (!value.is_integer()).then(|| "it takes a whole number, without quotes".to_string())
        }
        InputKind::Flag => {
            (!value.is_bool()).then(|| "it takes true or false, without quotes".to_string())
        }
        InputKind::Codes | InputKind::Texts => match value.as_array() {
            Some(items) if texts(items) => None,
            _ => Some("it takes a list of texts, such as [\"a\", \"b\"]".to_string()),
        },
        InputKind::Pairs => match value.as_table() {
            Some(pairs) if pairs.values().all(toml::Value::is_str) => None,
            _ => Some("it takes pairs of texts, such as { name = \"value\" }".to_string()),
        },
        InputKind::Records => match value.as_array() {
            Some(items) if items.iter().all(toml::Value::is_table) => None,
            _ => Some("it takes a list of entries".to_string()),
        },
    }
}

/// The codes an input names: a text, or a list of texts.
fn named(entry: &Table, input: &str) -> Vec<String> {
    match entry.get(input) {
        Some(toml::Value::String(code)) => vec![code.clone()],
        Some(toml::Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

/// The groupings a question of the reporting model names: those it groups by and those it filters on. A question that
/// does not parse names none here; the gate's own check of the step says what is wrong with it.
fn groupings_named(entry: &Table) -> Vec<String> {
    let inputs: Map<String, Value> = entry
        .iter()
        .map(|(name, value)| (name.clone(), json(value)))
        .collect();
    match ledger_control::reports::Question::parse(&inputs) {
        Ok(question) => question
            .group_by
            .into_iter()
            .chain(question.filters.into_iter().map(|filter| filter.grouping))
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// What a plan is for: a pack, installed by the installer in its own layer; or a company profile, applied by a person
/// in the business's own layer (task 7a).
enum For<'a> {
    Pack(&'a super::manifest::Header),
    Profile { prefix: String },
}

impl For<'_> {
    /// What the plan's entries are written in, in words.
    fn what(&self) -> &'static str {
        match self {
            For::Pack(_) => "pack",
            For::Profile { .. } => "profile",
        }
    }
}

impl Plan {
    /// The steps that install a manifest in a business that holds `installed`, checked against the commands of
    /// `registry`; or every fault found.
    pub fn for_install(
        manifest: &Manifest,
        installed: &Installed,
        registry: &Registry,
    ) -> Result<Self, Vec<Fault>> {
        let header = &manifest.header;
        let steps = steps_of(
            &For::Pack(header),
            &header.requires,
            &manifest.sections,
            installed,
            registry,
        )?;
        Ok(Self {
            pack: header.code.clone(),
            version: header.version.to_string(),
            digest: manifest.digest.clone(),
            steps,
        })
    }

    /// The steps that apply a company profile in a business that holds `installed`, for the business's own layer:
    /// each entry made by the business's own command, by the person applying it (task 7a).
    pub fn for_profile(
        profile: &crate::profiles::Profile,
        installed: &Installed,
        registry: &Registry,
    ) -> Result<Self, Vec<Fault>> {
        let steps = steps_of(
            &For::Profile {
                prefix: format!(
                    "profile:{}",
                    &profile.digest[..32.min(profile.digest.len())]
                ),
            },
            &profile.requirements(),
            &profile.sections,
            installed,
            registry,
        )?;
        Ok(Self {
            pack: "profile".into(),
            version: String::new(),
            digest: profile.digest.clone(),
            steps,
        })
    }
}

/// The steps of a plan's sections, each after what it refers to, checked against the commands of `registry`; or every
/// fault found. A pack's steps are the installer's commands in the pack's layer; a profile's, the business's own.
fn steps_of(
    mode: &For<'_>,
    requires: &[super::manifest::Requirement],
    sections: &[super::manifest::Section],
    installed: &Installed,
    registry: &Registry,
) -> Result<Vec<Step>, Vec<Fault>> {
    let mut faults = Vec::new();

    // what it requires: installed, and in the range
    for requirement in requires {
        let range = requirement.range();
        let what = match installed
            .packs
            .iter()
            .find(|pack| pack.code == requirement.code)
        {
            None => Some("it is not installed".to_string()),
            Some(pack) if pack.state != "installed" => {
                Some(format!("it is {}, not yet installed", pack.state))
            }
            Some(pack) => match Version::parse(&pack.version) {
                Some(version) if requirement.is_met_by(version) => None,
                _ => Some(format!("{} is installed", pack.version)),
            },
        };
        if let Some(what) = what {
            faults.push(Fault::new(
                if matches!(mode, For::Pack(_)) {
                    "pack"
                } else {
                    "requires"
                },
                "",
                format!("it requires {} {range}: {what}", requirement.code),
            ));
        }
    }

    for section in sections {
        if !SECTIONS.iter().any(|def| def.name == section.name) {
            let known: Vec<&str> = SECTIONS.iter().map(|def| def.name).collect();
            faults.push(Fault::new(
                &section.name,
                "",
                format!(
                    "there is no section of that name: a {} has {}",
                    mode.what(),
                    known.join(", ")
                ),
            ));
        }
    }

    // every object the pack defines, to resolve what refers to them
    let mut own: Vec<(&str, String)> = Vec::new();
    for def in SECTIONS {
        for section in sections.iter().filter(|section| section.name == def.name) {
            for entry in &section.entries {
                if let Some(code) = identity(def.identity, entry) {
                    own.push((def.kind, code));
                }
            }
        }
    }
    let required: Vec<&str> = requires
        .iter()
        .map(|requirement| requirement.code.as_str())
        .collect();

    let mut steps = Vec::new();
    // the objects named so far, of every section: one code is one object of its kind, whichever section makes it
    let mut seen: Vec<(&str, String)> = Vec::new();
    for def in SECTIONS {
        // the command that makes an entry, and the one it is checked against
        let (command, checked) = match mode {
            For::Pack(_) => (def.command, def.checked_as),
            For::Profile { .. } => (def.business, def.business),
        };
        let Some(info) = registry.command(checked) else {
            faults.push(Fault::new(
                def.name,
                "",
                format!("the service has no command {checked}"),
            ));
            continue;
        };
        for section in sections.iter().filter(|section| section.name == def.name) {
            for (place, entry) in section.entries.iter().enumerate() {
                let code = identity(def.identity, entry);
                let label = code.clone().unwrap_or_else(|| format!("#{}", place + 1));
                let before = faults.len();
                check_entry(def, info, entry, &label, &mut faults);
                if let Some(code) = &code {
                    if seen.contains(&(def.kind, code.clone())) {
                        faults.push(Fault::new(
                            def.name,
                            &label,
                            format!("this {} is in the {} twice", words(def.kind), mode.what()),
                        ));
                    }
                    seen.push((def.kind, code.clone()));
                }
                let mut needs = Vec::new();
                for reference in def.references {
                    let targets = if def.expressions.contains(&reference.input) {
                        entry
                            .get(reference.input)
                            .and_then(toml::Value::as_str)
                            .map(ledger_control::expressions::names)
                            .unwrap_or_default()
                    } else {
                        named(entry, reference.input)
                    };
                    for target in targets {
                        if own
                            .iter()
                            .any(|(kind, code)| *kind == reference.kind && *code == target)
                        {
                            let need = (reference.kind.to_string(), target);
                            if !needs.contains(&need) {
                                needs.push(need);
                            }
                        } else if !reference.core.contains(&target.as_str())
                            && !installed.objects.iter().any(|object| {
                                object.kind == reference.kind
                                    && object.code == target
                                    && required.contains(&object.pack.as_str())
                            })
                        {
                            faults.push(Fault::new(def.name, &label, format!(
                                    "{}: there is no {} {target} in this {}, in a pack it requires, or in the core",
                                    reference.input, words(reference.kind), mode.what()
                                )));
                        }
                    }
                }
                if def.groupings {
                    for grouping in groupings_named(entry) {
                        let need = ("field".to_string(), grouping);
                        let of_this_pack = own
                            .iter()
                            .any(|(kind, code)| *kind == need.0 && *code == need.1);
                        if of_this_pack && !needs.contains(&need) {
                            needs.push(need);
                        }
                    }
                }
                if let (Some(code), true) = (code, faults.len() == before) {
                    let mut inputs: Map<String, Value> = entry
                        .iter()
                        .map(|(name, value)| (name.clone(), json(value)))
                        .collect();
                    // a pack's rule is written in its pack's layer; a profile's in the business's own
                    let key = match mode {
                        For::Pack(header) => {
                            if def.kind == "rule" {
                                inputs.insert(
                                    "layer".into(),
                                    Value::String(header.kind.layer().into()),
                                );
                            }
                            format!(
                                "pack:{}@{}:{}:{code}",
                                header.code, header.version, def.kind
                            )
                        }
                        For::Profile { prefix } => format!("{prefix}:{}:{code}", def.kind),
                    };
                    steps.push(Step {
                        key,
                        kind: def.kind.to_string(),
                        code,
                        command: command.to_string(),
                        inputs,
                        needs,
                    });
                }
            }
        }
    }

    if faults.is_empty() {
        Ok(steps)
    } else {
        Err(faults)
    }
}

impl Plan {}

impl Plan {
    /// The steps that remove a pack (task 4), in the reverse of the order its objects were made: each object retired
    /// by the command its kind has, or released from the pack where its kind has none. Or every reason it cannot be
    /// removed: another pack requires it, or something uses what it made.
    pub fn for_remove(code: &str, installed: &Installed) -> Result<Self, Vec<Fault>> {
        let Some(pack) = installed.packs.iter().find(|pack| pack.code == code) else {
            return Err(vec![Fault::new(
                "pack",
                "",
                format!("there is no pack {code}"),
            )]);
        };
        let mut faults = Vec::new();
        for other in &installed.packs {
            if other.code != code
                && other.state != "removed"
                && other.requires.iter().any(|(needed, _)| needed == code)
            {
                faults.push(Fault::new(
                    "pack",
                    "",
                    format!("{} requires it: remove {} first", other.code, other.code),
                ));
            }
        }
        let mut steps = Vec::new();
        for object in installed
            .objects
            .iter()
            .filter(|object| object.pack == code)
            .rev()
        {
            if let Some(used) = &object.used {
                faults.push(Fault::new(&object.kind, &object.code, used.clone()));
            }
            let (command, inputs) = retiring(&object.kind, &object.code).unwrap_or((
                "pack.release",
                serde_json::json!({"code": code, "kind": object.kind, "object": object.code}),
            ));
            steps.push(Step {
                key: format!(
                    "pack:{code}@{}:remove:{}:{}",
                    pack.version, object.kind, object.code
                ),
                kind: object.kind.clone(),
                code: object.code.clone(),
                command: command.to_string(),
                inputs: inputs.as_object().cloned().unwrap_or_default(),
                needs: Vec::new(),
            });
        }
        if faults.is_empty() {
            Ok(Self {
                pack: code.to_string(),
                version: pack.version.clone(),
                digest: pack.digest.clone(),
                steps,
            })
        } else {
            Err(faults)
        }
    }
}

/// Whether a version is in a requirement's range as it is written: `1.x`, or an exact version.
fn in_range(range: &str, version: Version) -> bool {
    match range.split_once('.') {
        Some((major, "x")) => major.parse() == Ok(version.major),
        _ => Version::parse(range) == Some(version),
    }
}

impl Plan {
    /// The steps that upgrade an installed pack to a manifest of a higher version (task 4b): the difference between
    /// the manifest and what the pack made, object by object.
    /// - A new object is made, as an install makes it.
    /// - One that is the same is left alone.
    /// - A rule, a calculation or a permission that changed is set again, by its own command.
    /// - A rule or a permission that is gone is retired; a field that is gone is retired if it holds nothing.
    ///
    /// Anything else is a fault: an upgrade adds; it does not change or drop a field in use, an account, a role, a
    /// table or a row in place.
    pub fn for_upgrade(
        manifest: &Manifest,
        installed: &Installed,
        registry: &Registry,
    ) -> Result<Self, Vec<Fault>> {
        let header = &manifest.header;
        let code = &header.code;
        let Some(pack) = installed
            .packs
            .iter()
            .find(|pack| &pack.code == code && pack.state != "removed")
        else {
            return Err(vec![Fault::new(
                "pack",
                "",
                format!("{code} is not installed: install it with ledgerd pack install"),
            )]);
        };
        let mut faults = Vec::new();
        // a higher version; or this same upgrade, stopped part-way and run again
        let under_way = pack.state == "upgrading" && pack.version == header.version.to_string();
        if !under_way && !Version::parse(&pack.version).is_some_and(|held| held < header.version) {
            faults.push(Fault::new("pack", "", format!(
                "{} is not higher than {}, which is installed: an upgrade is to a higher version",
                header.version, pack.version
            )));
        }
        // the packs that require this one stay satisfied
        for other in installed
            .packs
            .iter()
            .filter(|other| &other.code != code && other.state != "removed")
        {
            for (needed, range) in &other.requires {
                if needed == code && !in_range(range, header.version) {
                    faults.push(Fault::new(
                        "pack",
                        "",
                        format!(
                            "{} requires {code} {range}: {} would not satisfy it",
                            other.code, header.version
                        ),
                    ));
                }
            }
        }
        let fresh = match Self::for_install(manifest, installed, registry) {
            Ok(fresh) => fresh,
            Err(mut more) => {
                faults.append(&mut more);
                return Err(faults);
            }
        };
        let own: Vec<&InstalledObject> = installed
            .objects
            .iter()
            .filter(|object| &object.pack == code)
            .collect();
        let stays: Vec<(String, String)> = fresh
            .steps
            .iter()
            .map(|step| (step.kind.clone(), step.code.clone()))
            .collect();
        let mut steps = Vec::new();
        for step in fresh.steps {
            match own
                .iter()
                .find(|held| held.kind == step.kind && held.code == step.code)
            {
                None => steps.push(step),
                Some(held) if held.inputs.as_ref() == Some(&step.inputs) => {}
                Some(_)
                    if matches!(
                        step.kind.as_str(),
                        "rule" | "calculation" | "permission" | "measure" | "report"
                    ) =>
                {
                    steps.push(step)
                }
                Some(_) => {
                    let instead = if step.kind == "rate_row" {
                        "a later rate is a new row from a later day"
                    } else {
                        "add a new one under another code"
                    };
                    faults.push(Fault::new(
                        &step.kind,
                        &step.code,
                        format!(
                            "an upgrade does not change a {} in place: {instead}",
                            words(&step.kind)
                        ),
                    ));
                }
            }
        }
        // what the pack made and the new manifest no longer has, in the reverse of the order it was made
        for held in own.iter().rev() {
            if stays
                .iter()
                .any(|(kind, object)| kind == &held.kind && object == &held.code)
            {
                continue;
            }
            let retired = match held.kind.as_str() {
                "rule" | "permission" | "measure" | "report" => retiring(&held.kind, &held.code),
                "field" => match &held.used {
                    None => retiring(&held.kind, &held.code),
                    Some(used) => {
                        faults.push(Fault::new(
                            "field",
                            &held.code,
                            format!("an upgrade would drop it, and {used}"),
                        ));
                        continue;
                    }
                },
                _ => None,
            };
            match retired {
                Some((command, inputs)) => steps.push(Step {
                    key: format!(
                        "pack:{code}@{}:remove:{}:{}",
                        header.version, held.kind, held.code
                    ),
                    kind: held.kind.clone(),
                    code: held.code.clone(),
                    command: command.to_string(),
                    inputs: inputs.as_object().cloned().unwrap_or_default(),
                    needs: Vec::new(),
                }),
                None => faults.push(Fault::new(
                    &held.kind,
                    &held.code,
                    format!(
                        "an upgrade does not drop a {}: remove the pack to take it back",
                        words(&held.kind)
                    ),
                )),
            }
        }
        if faults.is_empty() {
            Ok(Self {
                pack: code.clone(),
                version: header.version.to_string(),
                digest: manifest.digest.clone(),
                steps,
            })
        } else {
            Err(faults)
        }
    }
}

/// An entry against its command: no input the command does not take, none required missing, each of its kind, each
/// expression one that parses.
fn check_entry(
    def: &SectionDef,
    info: &CommandInfo,
    entry: &Table,
    label: &str,
    faults: &mut Vec<Fault>,
) {
    let mut fault = |what: String| faults.push(Fault::new(def.name, label, what));
    // a rule's layer is its pack's, never the entry's
    let is_rule = def.kind == "rule";
    for (name, value) in entry {
        if is_rule && name == "layer" {
            fault("layer: a rule's layer is its pack's: a domain pack writes module rules, a country pack country rules, a trade pack trade rules".into());
            continue;
        }
        match info.inputs.iter().find(|spec| &spec.name == name) {
            None => fault(format!("{name}: {} takes no such input", def.command)),
            Some(spec) => {
                if let Some(wanted) = misfit(spec, value) {
                    fault(format!("{name}: {wanted}"));
                }
            }
        }
    }
    for spec in info.inputs.iter().filter(|spec| spec.required) {
        if !entry.contains_key(&spec.name) {
            fault(format!("{}: required by {}", spec.name, def.command));
        }
    }
    for input in def.expressions {
        if let Some(text) = entry.get(*input).and_then(toml::Value::as_str)
            && let Err(problem) = ledger_control::expressions::parses(text)
        {
            fault(format!("{input}: {problem}"));
        }
    }
}
