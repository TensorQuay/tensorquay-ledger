//! A company profile (milestone M7, task 7a; design `m7-shared-services.md`, "Task 7 in detail"): a business's set-up
//! as a manifest of its own objects, exported from one business and applied to another. It is read here; it is
//! planned by the packs' planner, for the business's own layer (`Plan::for_profile`).

use crate::packs::{Fault, Requirement, Section, Version, digest};
use toml::{Table, Value};

/// The formats of a profile this build reads.
const FORMAT: i64 = 1;

/// A profile as it is read.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub format: u32,
    pub exported_at: String,
    /// The packs it needs installed: each code with the version it was exported with.
    pub requires: Vec<(String, String)>,
    /// The SHA-512 of everything but `exported_at`, in hexadecimal: the same set-up exported twice is one profile.
    pub digest: String,
    pub sections: Vec<Section>,
    /// The settings the exporting business had and the file does not carry, by code (M8): whoever applies it gives their own.
    pub left_out: Vec<String>,
}

impl Profile {
    /// Read a profile: the file as TOML, its header and its requirements checked, its sections kept for the planner.
    /// Every fault of the header is given, not only the first.
    pub fn parse(text: &str) -> Result<Self, Vec<Fault>> {
        let table: Table = text.parse().map_err(|problem: toml::de::Error| {
            vec![Fault::new(
                "the file",
                "",
                format!("it is not TOML: {}", problem.message()),
            )]
        })?;
        let Some(Value::Table(head)) = table.get("profile") else {
            return Err(vec![Fault::new(
                "profile",
                "",
                "there is no [profile]: a profile begins with its header (a pack's manifest begins with [pack])",
            )]);
        };
        let mut faults = Vec::new();
        for key in head.keys() {
            if !["name", "format", "exported_at", "left_out"].contains(&key.as_str()) {
                faults.push(Fault::new(
                    "profile",
                    "",
                    format!(
                        "{key}: the header has name, format, exported_at and left_out, nothing else"
                    ),
                ));
            }
        }
        let text_of = |key: &str| head.get(key).and_then(Value::as_str).map(str::to_string);
        let name = text_of("name").filter(|name| !name.trim().is_empty());
        if name.is_none() {
            faults.push(Fault::new(
                "profile",
                "",
                "name: a profile names its business",
            ));
        }
        let left_out: Option<Vec<String>> = match head.get("left_out") {
            None => Some(Vec::new()),
            Some(Value::Array(codes)) => codes
                .iter()
                .map(|code| code.as_str().map(str::to_string))
                .collect(),
            Some(_) => None,
        };
        if left_out.is_none() {
            faults.push(Fault::new(
                "profile",
                "",
                "left_out: a list of settings' codes",
            ));
        }
        let exported_at = text_of("exported_at").unwrap_or_default();
        let format = head.get("format").and_then(Value::as_integer);
        if format != Some(FORMAT) {
            faults.push(Fault::new(
                "profile",
                "",
                format!(
                    "format: {} is not a format this build reads ({FORMAT})",
                    format.map_or("nothing".to_string(), |format| format.to_string())
                ),
            ));
        }
        let mut requires = Vec::new();
        for (place, entry) in table
            .get("requires")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let pack = entry.get("pack").and_then(Value::as_str);
            let version = entry.get("version").and_then(Value::as_str);
            match (pack, version.and_then(Version::parse)) {
                (Some(pack), Some(_)) => {
                    requires.push((pack.to_string(), version.unwrap_or_default().to_string()))
                }
                _ => faults.push(Fault::new(
                    "requires",
                    &format!("#{}", place + 1),
                    "a requirement names a pack and its version, such as pack = \"sg-gst\", version = \"1.2\"",
                )),
            }
        }
        let mut sections: Vec<Section> = Vec::new();
        // a module's sections are filed under its name, as a pack's are: [[stock.locations]] is `stock.locations` (M8)
        let filed: Vec<(String, &Value)> = table
            .iter()
            .flat_map(|(name, value)| match value {
                Value::Table(module) if name != "profile" => module
                    .iter()
                    .map(|(inner, value)| (format!("{name}.{inner}"), value))
                    .collect(),
                _ => vec![(name.clone(), value)],
            })
            .collect();
        for (section, value) in &filed {
            if section == "profile" || section == "requires" {
                continue;
            }
            let entries: Option<Vec<Table>> = value
                .as_array()
                .and_then(|items| items.iter().map(|item| item.as_table().cloned()).collect());
            match entries {
                Some(entries) => sections.push(Section {
                    name: section.clone(),
                    entries,
                }),
                None => faults.push(Fault::new(
                    section,
                    "",
                    format!("a section is a list of entries: write [[{section}]]"),
                )),
            }
        }
        locations_apart(&mut sections);
        if !faults.is_empty() {
            return Err(faults);
        }
        // the digest of everything but when it was exported, written in one order whatever the file's
        let mut kept = table.clone();
        if let Some(Value::Table(head)) = kept.get_mut("profile") {
            head.remove("exported_at");
        }
        let canonical = toml::to_string(&kept).unwrap_or_default();
        Ok(Self {
            name: name.unwrap_or_default(),
            format: FORMAT as u32,
            exported_at,
            requires,
            digest: digest(canonical.as_bytes()),
            sections,
            left_out: left_out.unwrap_or_default(),
        })
    }

    /// What it requires, as the planner checks a pack's: each pack at the version it was exported with.
    pub fn requirements(&self) -> Vec<Requirement> {
        self.requires
            .iter()
            .filter_map(|(pack, version)| {
                let version = Version::parse(version)?;
                Some(Requirement {
                    code: pack.clone(),
                    major: version.major,
                    minor: Some(version.minor),
                })
            })
            .collect()
    }
}

/// The kinds of location a file of before has among its accounts: `account.add` never took them, so it could not be applied.
const LOCATION_KINDS: [&str; 3] = ["shop", "stockroom", "in-transit"];

/// A file exported before locations had a section of their own (M8): what its accounts say of a location is one.
fn locations_apart(sections: &mut Vec<Section>) {
    let mut found = Vec::new();
    for section in sections
        .iter_mut()
        .filter(|section| section.name == "accounts")
    {
        section.entries.retain(|entry| {
            let place = entry
                .get("kind")
                .and_then(Value::as_str)
                .is_some_and(|kind| LOCATION_KINDS.contains(&kind));
            if place {
                found.push(entry.clone());
            }
            !place
        });
    }
    if !found.is_empty() {
        sections.push(Section {
            name: "stock.locations".into(),
            entries: found,
        });
    }
}

/// `profile.apply` (task 7a): a company profile applied to this business. It is read and planned for the business's
/// own layer, with the packs installed; then each step is the person's own command, in order, with the step's key and
/// the profile as its source. A step refused stops the apply, naming the step; the steps before it are made, and the
/// same profile applied again goes on from there (they are replays). Then the gate's own `profile.apply` records it,
/// with the caller's key.
///
/// - **A dry run** checks and plans the profile and makes nothing: the steps depend on each other, so they are not run.
/// - **The key is asked for before any step is run:** steps commit before the profile is recorded.
pub async fn apply(
    gate: &ledger_gate::Gate,
    principal: &ledger_gate::Principal,
    request: &ledger_api::CommandRequest,
    key: Option<&str>,
    dry_run: bool,
) -> ledger_api::Reply {
    use ledger_api::{CommandRequest, ErrorBody, ErrorCode, Reply, Source};
    use serde_json::json;

    let correlation = correlation_id();
    let refused = |code: ErrorCode, message: String| {
        Reply::error(&correlation, ErrorBody::new(code, message))
    };
    // asked before the file is read, in a dry run too: what is wrong with it is for who may apply it (M8)
    if let Err(error) = gate
        .may_begin(principal, "profile.apply", &request.inputs)
        .await
    {
        return Reply::error(&correlation, error);
    }
    let text = request
        .inputs
        .get("profile")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let profile = match Profile::parse(text) {
        Ok(profile) => profile,
        Err(faults) => return refused(ErrorCode::Invalid, words(&faults)),
    };
    let installed = match crate::packs::installed(gate).await {
        Ok(installed) => installed,
        Err(why) => return refused(ErrorCode::Error, why),
    };
    let registry = match gate.registry_now().await {
        Ok(registry) => registry,
        Err(error) => return Reply::error(&correlation, error),
    };
    let plan =
        match crate::packs::Plan::for_profile(&profile, &installed, &registry, &gate.sections()) {
            Ok(plan) => plan,
            Err(faults) => return refused(ErrorCode::Invalid, words(&faults)),
        };
    // beside what the business has: the same is kept, what differs is refused, before anything is made (M8)
    let beside = crate::packs::beside(gate, plan, crate::packs::Laid::Profile).await;
    let plan = match beside.map_err(|stopped| *stopped) {
        Ok(plan) => plan,
        Err(crate::packs::Outcome::Refused(lines)) => {
            let why = format!("nothing was made: {}", lines.join("; "));
            return refused(ErrorCode::Refused, why);
        }
        Err(crate::packs::Outcome::Failed(why)) => return refused(ErrorCode::Error, why),
        Err(_) => return refused(ErrorCode::Error, "the plan could not be looked at".into()),
    };
    // and each step that hangs on no other of the plan, tried: most of what would stop it part-way is said now. A step that
    // needs another is not: its need is not made yet
    let keys: Vec<&str> = plan.steps.iter().map(|step| step.key.as_str()).collect();
    let made_before = match gate.recorded_keys(&keys).await {
        Ok(keys) => keys,
        Err(error) => return Reply::error(&correlation, error),
    };
    let mut stops: Vec<ErrorBody> = Vec::new();
    for step in plan
        .steps
        .iter()
        .filter(|step| step.needs.is_empty() && !made_before.contains(&step.key))
        // a value names an account of this same plan, which is no need of it: tried when it is set
        .filter(|step| step.kind != "setting_value")
    {
        let tried = CommandRequest {
            inputs: step.inputs.clone(),
            reason: None,
            source: None,
            state_token: None,
        };
        let shown = gate
            .run_as(principal, &step.command, &tried, None, true)
            .await;
        if let Some(error) = shown.error_body() {
            let mut error = error.clone();
            error.message = format!(
                "{} {}: {}",
                step.kind.replace('_', " "),
                step.code,
                error.message
            );
            stops.push(error);
        }
    }
    if let Some(first) = stops.first() {
        let said: Vec<&str> = stops.iter().map(|stop| stop.message.as_str()).collect();
        let mut stopped = first.clone();
        stopped.message = format!("nothing was made: {}", said.join("; "));
        return Reply::error(&correlation, stopped);
    }
    let kept = plan.kept.clone();
    // what the file does not carry and this business has not given: said, in tql's words
    let own: Vec<(String, String)> = profile
        .left_out
        .iter()
        .map(|code| ("setting_value".to_string(), code.clone()))
        .collect();
    let given = match gate.there(&own).await {
        Ok(given) => given,
        Err(error) => return Reply::error(&correlation, error),
    };
    let labels = match gate.setting_labels(&profile.left_out).await {
        Ok(labels) => labels,
        Err(error) => return Reply::error(&correlation, error),
    };
    let next: Vec<String> = profile
        .left_out
        .iter()
        .filter(|code| !given.iter().any(|there| there["code"] == code.as_str()))
        .map(|code| {
            format!(
                "{}: give this business's own, tql setting set --code {code} --value <value> (and --valid-from <day> \
                 where it changes from a date)",
                // as a shop owner knows it; its code, where no pack here defines it
                labels[code.as_str()].as_str().unwrap_or(code)
            )
        })
        .collect();
    let total = plan.steps.len();
    if dry_run {
        let steps: Vec<serde_json::Value> = plan
            .steps
            .iter()
            .map(|step| json!({"kind": step.kind, "code": step.code, "command": step.command}))
            .collect();
        return Reply::preview(
            &correlation,
            json!({"name": profile.name, "digest": profile.digest, "steps": total, "plan": steps, "kept": kept, "next": next}),
        );
    }
    let Some(key) = key.filter(|key| !key.is_empty()) else {
        return refused(
            ErrorCode::Invalid,
            "a command needs an Idempotency-Key: a profile's steps commit before it is recorded"
                .into(),
        );
    };
    let (mut made, mut replayed) = (0_usize, 0_usize);
    for (place, step) in plan.steps.iter().enumerate() {
        let sent = CommandRequest {
            inputs: step.inputs.clone(),
            reason: request.reason.clone(),
            source: Some(Source {
                kind: "profile".into(),
                reference: profile.digest[..32].to_string(),
            }),
            state_token: None,
        };
        let ran = gate
            .run_as(principal, &step.command, &sent, Some(&step.key), false)
            .await;
        match ran.error_body() {
            None if ran.is_replayed() => replayed += 1,
            None => made += 1,
            Some(error) => {
                let mut stopped = error.clone();
                stopped.message = format!(
                    "step {} of {total}, {} {}: {}",
                    place + 1,
                    step.kind.replace('_', " "),
                    step.code,
                    error.message
                );
                return Reply::error(&correlation, stopped);
            }
        }
    }
    let mut inputs = request.inputs.clone();
    inputs.insert("name".into(), json!(profile.name));
    inputs.insert("digest".into(), json!(profile.digest));
    let record = CommandRequest {
        inputs,
        reason: request.reason.clone(),
        source: request.source.clone(),
        state_token: None,
    };
    let recorded = gate
        .run_as(principal, "profile.apply", &record, Some(key), false)
        .await;
    if recorded.error_body().is_some() {
        return recorded;
    }
    let reply = Reply::result(
        &correlation,
        json!({"name": profile.name, "digest": profile.digest, "steps": total, "made": made, "replayed": replayed, "kept": kept, "next": next}),
    )
    .with_key(key);
    if recorded.is_replayed() {
        reply.replayed()
    } else {
        reply
    }
}

/// The faults of a profile, in words.
fn words(faults: &[Fault]) -> String {
    faults
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

/// An id for one request, unique enough to follow it through the logs.
fn correlation_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or(0);
    format!("profile.apply-{nanos:x}")
}
