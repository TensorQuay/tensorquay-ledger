//! The plan of a pack's install: its manifest and what is installed, into ordered steps, each an ordinary command of
//! the gate; or every fault found. Nothing here touches the database.
//!
//! What the planner knows about a section is one row of the gate's sections (`ledger_gate::packs`, M8 task 2c): its
//! command, what names an entry, and what an entry refers to. The core's come first; a module hands over its own, filed
//! in a manifest under the module's name. This file names no module.

use super::manifest::{Fault, Manifest, Version};
use super::rights::{self, Stays};
use ledger_api::{CommandInfo, InputKind, InputSpec, Registry};
use ledger_gate::packs::{Part, Section, SectionDef, Sections};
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
    /// The accounts the business has, whoever made them: one a pack kept is no pack's, and may be named all the same (M8).
    pub accounts: Vec<String>,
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
    /// A module's sections not loaded, one line per module (M8, task 2c, MOD-002): "skipped: stock is not installed
    /// here (2 location kinds)".
    pub skipped: Vec<String>,
    /// What the gate warned of when the steps were looked at, one line each (M8).
    pub warnings: Vec<String>,
    /// What is there already and is taken as it is, one line each (M8). It stays the business's: no pack owns it.
    pub kept: Vec<String>,
    /// Of what is kept, the permissions that give more than the pack's: a task each, opened as the pack is finished (M8).
    pub wider: Vec<super::Wider>,
    /// The permissions of an upgrade that are as the pack has them already: nothing to do, but a question about one may be open (M8).
    pub same: Vec<Step>,
    /// Of those, the ones that are still wider than the pack's: their question stays open.
    pub still: Vec<String>,
}

/// What a plan is laid beside a business for: what is looked for first differs (M8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Laid {
    Install,
    Upgrade,
    Profile,
}

/// How an object of a kind is retired when its pack is removed (task 4): the command the gate already has, with its
/// inputs from the object's code; or `None` for a kind that has no retiring command yet, which is kept as it is and
/// released from the pack.
fn retiring(kind: &str, code: &str) -> Option<(&'static str, Value)> {
    let two = |by: char| code.split_once(by);
    Some(match kind {
        "rule" => ("rule.uninstall", serde_json::json!({"code": code})),
        "measure" => ("measure.uninstall", serde_json::json!({"code": code})),
        "subject" => ("subject.retire", serde_json::json!({"code": code})),
        "report" => ("report.retire", serde_json::json!({"code": code})),
        "calculation" => ("calculation.retire", serde_json::json!({"code": code})),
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
        // the five sections of task 3 (M8)
        "doc_type" => ("doctype.retire", serde_json::json!({"doc_type": code})),
        "link_kind" => {
            let mut parts = code.splitn(3, '/');
            let (kind, from, to) = (parts.next()?, parts.next()?, parts.next()?);
            (
                "linkkind.retire",
                serde_json::json!({"kind": kind, "from": from, "to": to}),
            )
        }
        "tax_code" => ("taxcode.retire", serde_json::json!({"code": code})),
        "template" => ("template.retire", serde_json::json!({"code": code})),
        "tax_return" => ("taxreturn.retire", serde_json::json!({"code": code})),
        "setting" => ("setting.retire", serde_json::json!({"code": code})),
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

/// The kinds of the installer's sections of tasks 3 and 7a (M8): an upgrade drops one by its retiring command.
const SECTIONS_OF_TASK_3: [&str; 6] = [
    "doc_type",
    "link_kind",
    "tax_code",
    "template",
    "tax_return",
    "setting",
];
/// Those an upgrade changes in place: a document type (its counter never), a tax code, a template, a tax
/// return, a setting (a business's own value stays). A link kind is only its identity: added or dropped.
const CHANGED_IN_PLACE: [&str; 5] = ["doc_type", "tax_code", "template", "tax_return", "setting"];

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

/// The codes an input names: a text, or a list of texts; `lines.codes` those of each entry of `lines`, each once.
fn named(entry: &Table, input: &str) -> Vec<String> {
    if let Some((list, inner)) = input.split_once('.') {
        let mut codes: Vec<String> = Vec::new();
        for line in entry
            .get(list)
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
        {
            for code in line
                .as_table()
                .map(|line| named(line, inner))
                .unwrap_or_default()
            {
                if !codes.contains(&code) {
                    codes.push(code);
                }
            }
        }
        return codes;
    }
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
        known: &Sections,
    ) -> Result<Self, Vec<Fault>> {
        let header = &manifest.header;
        module_carried(header, known)?;
        let (steps, skipped) = steps_of(
            &For::Pack(header),
            &header.requires,
            &manifest.sections,
            installed,
            registry,
            known,
        )?;
        Ok(Self {
            pack: header.code.clone(),
            version: header.version.to_string(),
            digest: manifest.digest.clone(),
            steps,
            skipped,
            warnings: Vec::new(),
            kept: Vec::new(),
            wider: Vec::new(),
            same: Vec::new(),
            still: Vec::new(),
        })
    }

    /// The steps that apply a company profile in a business that holds `installed`, for the business's own layer:
    /// each entry made by the business's own command, by the person applying it (task 7a).
    pub fn for_profile(
        profile: &crate::profiles::Profile,
        installed: &Installed,
        registry: &Registry,
        known: &Sections,
    ) -> Result<Self, Vec<Fault>> {
        let (mut steps, skipped) = steps_of(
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
            known,
        )?;
        // a value may name what any other section makes, a module's too: last
        steps.sort_by_key(|step| step.kind == "setting_value");
        Ok(Self {
            pack: "profile".into(),
            version: String::new(),
            digest: profile.digest.clone(),
            steps,
            skipped,
            warnings: Vec::new(),
            kept: Vec::new(),
            wider: Vec::new(),
            same: Vec::new(),
            still: Vec::new(),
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
    known: &Sections,
) -> Result<(Vec<Step>, Vec<String>), Vec<Fault>> {
    let mut faults = Vec::new();
    // a section without an installer's command is a profile's only
    let known = &Sections {
        list: known
            .list
            .iter()
            .filter(|section| {
                matches!(mode, For::Profile { .. }) || !section.def.command.is_empty()
            })
            .cloned()
            .collect(),
        modules: known.modules.clone(),
        printed: known.printed.clone(),
    };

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

    let required: Vec<&str> = requires
        .iter()
        .map(|requirement| requirement.code.as_str())
        .collect();
    // a module's sections load where the module is installed (M8, task 2c, MOD-002): its domain pack installed in the
    // business, installed by this same plan, or required by it; or not at all, and the plan says so
    let loads = |module: &str| {
        module == "core"
            || matches!(mode, For::Pack(header) if header.code == module)
            || required.contains(&module)
            || installed
                .packs
                .iter()
                .any(|pack| pack.code == module && pack.state == "installed")
    };
    let mut skipped: Vec<(String, Vec<String>)> = Vec::new();
    let mut skip = |module: &str, what: String| match skipped.iter_mut().find(|(m, _)| m == module)
    {
        Some((_, list)) => list.push(what),
        None => skipped.push((module.to_string(), vec![what])),
    };
    for section in sections {
        if known.list.iter().any(|def| def.name() == section.name) {
            continue;
        }
        // a module this program does not carry is not installed either: its sections are skipped, not faults
        if let Some((module, _)) = section.name.split_once('.')
            && !known.modules.contains(&module)
        {
            skip(
                module,
                format!("{} of {}", section.entries.len(), section.name),
            );
            continue;
        }
        let names: Vec<String> = known.list.iter().map(Section::name).collect();
        faults.push(Fault::new(
            &section.name,
            "",
            format!(
                "there is no section of that name: a {} has {}",
                mode.what(),
                names.join(", ")
            ),
        ));
    }
    // the sections that load here
    let loaded: Vec<(String, &Section)> = known
        .list
        .iter()
        .filter_map(|def| {
            let name = def.name();
            let given: usize = sections
                .iter()
                .filter(|section| section.name == name)
                .map(|section| section.entries.len())
                .sum();
            if loads(def.owner) {
                Some((name, def))
            } else {
                if given > 0 {
                    skip(def.owner, format!("{given} {}s", words(def.def.kind)));
                }
                None
            }
        })
        .collect();
    // every object the pack defines, to resolve what refers to them
    let mut own: Vec<(&str, String)> = Vec::new();
    for (name, section) in &loaded {
        let def = &section.def;
        for given in sections.iter().filter(|given| &given.name == name) {
            for entry in &given.entries {
                if let Some(code) = identity(def.identity, entry) {
                    own.push((def.kind, code));
                }
            }
        }
    }

    let mut steps = Vec::new();
    // the objects named so far, of every section: one code is one object of its kind, whichever section makes it
    let mut seen: Vec<(&str, String)> = Vec::new();
    for (name, section) in &loaded {
        let def = &section.def;
        // the command that makes an entry, and the one it is checked against
        let (command, checked) = match mode {
            For::Pack(_) => (def.command, def.checked_as),
            For::Profile { .. } => (def.business, def.business),
        };
        let Some(info) = registry.command(checked) else {
            faults.push(Fault::new(
                name,
                "",
                format!("the service has no command {checked}"),
            ));
            continue;
        };
        for section in sections.iter().filter(|section| &section.name == name) {
            for (place, entry) in section.entries.iter().enumerate() {
                let code = identity(def.identity, entry);
                let label = code.clone().unwrap_or_else(|| format!("#{}", place + 1));
                let before = faults.len();
                check_entry(name, def, info, entry, &known.printed, &label, &mut faults);
                if let Some(code) = &code {
                    if seen.contains(&(def.kind, code.clone())) {
                        faults.push(Fault::new(
                            name,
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
                            && !(reference.kind == "account"
                                && installed.accounts.contains(&target))
                        {
                            faults.push(Fault::new(name, &label, format!(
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
                    // a code made of values (a rate row's) has any length, and a key has not. A profile's key may carry a
                    // digest instead; a pack's names the object it made
                    let long = key.chars().count() > ledger_gate::LONGEST_KEY;
                    if long && matches!(mode, For::Pack(_)) {
                        faults.push(Fault::new(
                            name,
                            &label,
                            format!(
                                "its key has {} characters, and a key at most {}: shorten what names it",
                                key.chars().count(),
                                ledger_gate::LONGEST_KEY
                            ),
                        ));
                        continue;
                    }
                    let key = match mode {
                        For::Profile { prefix } if long => format!(
                            "{prefix}:{}:sha512:{}",
                            def.kind,
                            &super::digest(code.as_bytes())[..32]
                        ),
                        _ => key,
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
        let skipped = skipped
            .into_iter()
            .map(|(module, what)| {
                format!(
                    "skipped: {module} is not installed here ({})",
                    what.join(", ")
                )
            })
            .collect();
        Ok((steps, skipped))
    } else {
        Err(faults)
    }
}

/// The kinds a plan looks for before its first step. A setting is looked for by a profile only; a permission by an upgrade
/// too, where what somebody decided stays. The first installation sets its own in its place.
fn looked_for(step: &Step, laid: Laid) -> bool {
    match step.kind.as_str() {
        "account" | "unit" | "role" | "location" => true,
        // what a business saved or defined itself under a pack's code: its report stays, its measure stops the pack (M8)
        "report" | "measure" => laid != Laid::Profile,
        // its field of the same type and class is taken as it is, with its values
        "field" => laid != Laid::Profile,
        "permission" => laid != Laid::Install,
        "setting_value" => laid == Laid::Profile,
        _ => false,
    }
}

/// The groups a plan gives, each with the permissions of its role that somebody decided on and that are of the group (M8).
fn groups_given<'a>(
    steps: impl Iterator<Item = &'a Step>,
    there: &[Value],
) -> Vec<(Step, Vec<String>)> {
    steps
        .filter(|step| step.kind == "permission")
        .filter(|step| step.inputs.get("remove") != Some(&Value::Bool(true)))
        .filter_map(|step| {
            let (role, _) = step.code.split_once('/')?;
            let found = there.iter().find(|found| {
                found["kind"] == "permission" && found["code"] == step.code.as_str()
            })?;
            let parts = found["parts"].as_array()?.iter();
            let codes =
                parts.filter_map(|part| Some(format!("{role}/{}", part["resource"].as_str()?)));
            Some((step.clone(), codes.collect()))
        })
        .collect()
}

/// The one of these groups that a step's permission is of.
fn group_of<'a>(groups: &'a [(Step, Vec<String>)], step: &Step) -> Option<&'a Step> {
    let of = |(_, codes): &&(Step, Vec<String>)| codes.contains(&step.code);
    groups.iter().find(of).map(|(group, _)| group)
}

/// What is wider than somebody would have it stands before the rest of what is said (M8).
fn said_first(
    kept: &mut Vec<String>,
    wider: &mut Vec<super::Wider>,
    line: String,
    one: super::Wider,
) {
    kept.insert(wider.len(), line);
    wider.push(one);
}

/// A report the business saved itself under the pack's code stays (M8): said by its name, with the command that takes the pack's.
fn own_report(step: &Step, own: &Value) -> String {
    let name = own["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .unwrap_or(&step.code);
    let given: Vec<String> = step
        .inputs
        .iter()
        .filter(|(input, _)| input.as_str() != "code")
        .map(|(input, value)| {
            let said = match value {
                Value::Array(codes) => codes
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(","),
                value => shown(value),
            };
            // in quotes a shell takes nothing out of
            let said = if said
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.,:".contains(c))
            {
                said
            } else {
                format!("'{}'", said.replace('\'', "'\\''"))
            };
            format!("--{} {said}", input.replace('_', "-"))
        })
        .collect();
    format!(
        "report {code}: your own \"{name}\" is kept, the pack's new one is not installed. To take the pack's: tql report save --code \
         {code} {}",
        given.join(" "),
        code = step.code,
    )
}

/// What a step would make, as `there` names what must agree.
fn wanted(step: &Step, name: &str) -> Value {
    let given = step.inputs.get(name).cloned().unwrap_or(Value::Null);
    match name {
        // a currency and a code have no case; what is left out is the command's own default
        "under" if given.is_null() => Value::String("ROOT".into()),
        "for_kind" if given.is_null() => Value::String("any".into()),
        "field_class" if given.is_null() => Value::String("public".into()),
        "allowed_values" if given.is_null() => Value::Array(Vec::new()),
        "currency" | "cost_account" | "under" => given
            .as_str()
            .map_or(Value::Null, |text| Value::String(text.to_uppercase())),
        "values_stock" | "propose" | "allow_negative" | "back_orders" => {
            Value::Bool(given == Value::Bool(true))
        }
        _ => given,
    }
}

fn shown(value: &Value) -> String {
    match value {
        Value::Null => "nothing".into(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

impl Plan {
    /// What a look at the business must ask: the kind and code of each step that may be there already and was not made
    /// under its own key before.
    pub fn to_look_for(
        &self,
        laid: Laid,
        made: &std::collections::HashSet<String>,
    ) -> Vec<(String, String)> {
        let same = self
            .same
            .iter()
            .map(|step| (step.kind.clone(), step.code.clone()));
        self.steps
            .iter()
            .filter(|step| step.kind == "permission" || !step.key.contains(":remove:"))
            .filter(|step| !made.contains(&step.key))
            .filter(|step| looked_for(step, laid))
            .map(|step| (step.kind.clone(), step.code.clone()))
            .chain(same)
            .collect()
    }

    /// The plan, with what is there taken out of its steps: the same is kept, and said; what differs where it must agree is
    /// a fault, every one of them at once, before anything is made (M8).
    pub fn beside(
        mut self,
        there: &[Value],
        laid: Laid,
        made: &std::collections::HashSet<String>,
    ) -> Result<Self, Vec<Fault>> {
        let asked = self.to_look_for(laid, made);
        let (mut faults, mut gone) = (Vec::new(), Vec::new());
        let mut steps = Vec::new();
        let whose = if laid == Laid::Profile {
            "profile"
        } else {
            "pack"
        };
        let groups = groups_given(self.steps.iter().chain(&self.same), there);
        for step in self.steps {
            let found = asked
                .contains(&(step.kind.clone(), step.code.clone()))
                .then(|| {
                    there.iter().find(|found| {
                        found["kind"] == step.kind.as_str()
                            && found["code"]
                                .as_str()
                                .is_some_and(|code| code.eq_ignore_ascii_case(&step.code))
                    })
                });
            let Some(Some(found)) = found else {
                steps.push(step);
                continue;
            };
            if let Some(why) = found["refuse"].as_str() {
                faults.push(Fault::new(&step.kind, &step.code, why.to_string()));
                continue;
            }
            if step.kind == "permission"
                && found["decided"].is_null()
                && (laid == Laid::Upgrade || found["own"].is_null())
            {
                // nobody decided on it; a group may still bring back a command of it that somebody did
                if let Some((line, wider)) = rights::brings_back(&step, found, whose, false) {
                    said_first(&mut self.kept, &mut self.wider, line, wider);
                }
                steps.push(step);
                continue;
            }
            // what somebody decided stays; a profile says the rest of what is there below, as it always did
            if !found["decided"].is_null() && (laid == Laid::Upgrade || found["own"].is_null()) {
                match rights::beside(&step, found, whose, group_of(&groups, &step)) {
                    Stays::Same => {}
                    Stays::Kept(line) => self.kept.push(line),
                    Stays::Wider(line, wider) => {
                        said_first(&mut self.kept, &mut self.wider, line, wider);
                    }
                }
                gone.push((step.kind, step.code));
                continue;
            }
            if step.kind == "report" {
                self.kept.push(own_report(&step, &found["own"]));
                gone.push((step.kind, step.code));
                continue;
            }
            let differs: Vec<String> = found["must"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(name, has)| {
                    let wants = wanted(&step, name);
                    (wants != *has).then(|| {
                        format!(
                            "its {} is {}, not {}",
                            words(name),
                            shown(has),
                            shown(&wants)
                        )
                    })
                })
                .collect();
            if !differs.is_empty() {
                let way = if step.kind == "field" {
                    ". Give yours another name first (tql field rename), then run this again"
                } else {
                    ""
                };
                faults.push(Fault::new(
                    &step.kind,
                    &step.code,
                    format!("it is there already, and {}{way}", differs.join(", and ")),
                ));
                continue;
            }
            // what stays the business's own, where the step says otherwise
            let own: Vec<String> = found["own"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(name, _)| name.as_str() != "name")
                .filter_map(|(name, has)| {
                    let wants = wanted(&step, name);
                    let left_out = step.inputs.get(name.as_str()).is_none() && !wants.is_boolean();
                    (wants != *has && !left_out).then(|| match (name.as_str(), has) {
                        ("allow_negative" | "back_orders", Value::Bool(may)) => {
                            let (its, the) = if *may {
                                ("may", "may not")
                            } else {
                                ("may not", "may")
                            };
                            format!("it {its} go below zero, where this one {the}")
                        }
                        _ => format!(
                            "its {} stays {}, not {}",
                            words(name),
                            shown(has),
                            shown(&wants)
                        ),
                    })
                })
                .collect();
            self.kept.push(format!(
                "{} {}: there already, kept{}",
                words(&step.kind),
                step.code,
                if own.is_empty() {
                    String::new()
                } else {
                    format!("; {}", own.join("; "))
                }
            ));
            gone.push((step.kind.clone(), step.code.clone()));
        }
        // what is as the pack has it: a question about it stays while it is wider. A group given before this same upgrade was stopped is said
        // and asked about now
        for step in &self.same {
            let Some(found) = there
                .iter()
                .find(|found| found["kind"] == "permission" && found["code"] == step.code.as_str())
            else {
                continue;
            };
            if !found["decided"].is_null() {
                if matches!(rights::beside(step, found, whose, None), Stays::Wider(..)) {
                    self.still.push(step.code.clone());
                }
            } else if let Some((line, wider)) = rights::brings_back(step, found, whose, true) {
                if made.contains(&step.key) {
                    said_first(&mut self.kept, &mut self.wider, line, wider);
                } else {
                    self.still.push(step.code.clone());
                }
            }
        }
        // an account that is a location is looked for as one: what needs a kept object needs nothing more
        for step in &mut steps {
            step.needs.retain(|need| !gone.contains(need));
        }
        self.steps = steps;
        if faults.is_empty() {
            Ok(self)
        } else {
            Err(faults)
        }
    }
}

/// A domain pack names its module (M8, task 2c): one this program carries, or the install is refused, `pack.no-module`.
fn module_carried(header: &super::manifest::Header, known: &Sections) -> Result<(), Vec<Fault>> {
    match &header.module {
        Some(module) if !known.modules.iter().any(|carried| carried == module) => {
            Err(vec![Fault::new(
                "pack",
                "",
                format!(
                    "pack.no-module: {} is the domain pack of the module {module}, which this program does not carry",
                    header.code
                ),
            )])
        }
        _ => Ok(()),
    }
}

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
                skipped: Vec::new(),
                warnings: Vec::new(),
                kept: Vec::new(),
                wider: Vec::new(),
                same: Vec::new(),
                still: Vec::new(),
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
        known: &Sections,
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
        let fresh = match Self::for_install(manifest, installed, registry, known) {
            Ok(fresh) => fresh,
            Err(mut more) => {
                faults.append(&mut more);
                return Err(faults);
            }
        };
        let fresh_skipped = fresh.skipped.clone();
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
        let (mut steps, mut same) = (Vec::new(), Vec::new());
        for step in fresh.steps {
            match own
                .iter()
                .find(|held| held.kind == step.kind && held.code == step.code)
            {
                None => steps.push(step),
                Some(held) if held.inputs.as_ref() == Some(&step.inputs) => {
                    if step.kind == "permission" {
                        same.push(step);
                    }
                }
                Some(_)
                    if matches!(
                        step.kind.as_str(),
                        "rule" | "calculation" | "permission" | "measure" | "report" | "subject"
                    ) =>
                {
                    steps.push(step)
                }
                // task 3: a type's prefix or moves, a tax code, a template, a setting's label or default
                Some(_) if CHANGED_IN_PLACE.contains(&step.kind.as_str()) => steps.push(step),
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
                // a module's report subject (task 6b)
                "subject" => retiring(&held.kind, &held.code),
                kind if SECTIONS_OF_TASK_3.contains(&kind) => retiring(&held.kind, &held.code),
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
                skipped: fresh_skipped,
                warnings: Vec::new(),
                kept: Vec::new(),
                wider: Vec::new(),
                same,
                still: Vec::new(),
            })
        } else {
            Err(faults)
        }
    }
}

/// An entry against its command: no input the command does not take, none required missing, each of its kind, each
/// expression one that parses.
fn check_entry(
    name: &str,
    def: &SectionDef,
    info: &CommandInfo,
    entry: &Table,
    printed: &[(&'static str, &'static str)],
    label: &str,
    faults: &mut Vec<Fault>,
) {
    let mut fault = |what: String| faults.push(Fault::new(name, label, what));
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
    // task 3: a template names only what the core and the modules know; a setting keeps off the core's names and the set-up's answers
    match def.kind {
        "template" => {
            let given: Value = Value::Object(
                entry
                    .iter()
                    .map(|(name, value)| (name.clone(), json(value)))
                    .collect(),
            );
            for unknown in ledger_control::templates::unknown_names(&given, printed) {
                fault(unknown);
            }
        }
        "tax_return" => {
            let given = json(&toml::Value::Table(entry.clone()));
            for wrong in ledger_control::tax_returns::faults(&given) {
                fault(wrong);
            }
        }
        "setting" => {
            if let Some(why) = entry
                .get("code")
                .and_then(toml::Value::as_str)
                .and_then(ledger_gate::packs::setting_refused)
            {
                fault(why);
            }
        }
        _ => {}
    }
}
