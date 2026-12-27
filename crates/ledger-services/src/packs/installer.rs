//! The installer of a pack (M7, task 2; design `m7-shared-services.md`, "Task 2 in detail"; decision 0012). It knows only
//! the gate: it reads what is installed with the read `pack.list`, previews each step it can as a dry run, and runs
//! the plan as ordinary commands, as the built-in actor `installer`, each with its key. The gate must have been opened
//! as the installer's (`Gate::open_as_installer`): on any other, every step is refused.

use super::manifest::{FOR_TESTS, Kind, Manifest, Version};
use super::plan::{Installed, InstalledObject, InstalledPack, Laid, Plan, Step};
use ledger_api::{CommandRequest, Reply, Source};
use ledger_gate::{Gate, Principal};
use serde_json::{Map, Value, json};

/// How an install ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// This version, from this file, is installed: nothing was written.
    AlreadyInstalled { pack: String, version: String },
    /// A dry run: the plan as the business would receive it. Nothing was written.
    Planned(Plan),
    /// Installed: how many objects this run made, and how many were already there (an install run again).
    Installed {
        pack: String,
        version: String,
        made: usize,
        already: usize,
        /// A module's sections not loaded, one line per module (M8, task 2c, MOD-002).
        skipped: Vec<String>,
        /// What was there already and stays the business's own (M8).
        kept: Vec<String>,
    },
    /// Upgraded (task 4b): from which version, how many objects this run made or set again, and how many it retired.
    Upgraded {
        pack: String,
        from: String,
        version: String,
        made: usize,
        retired: usize,
        /// A module's sections not loaded, one line per module (M8, task 2c, MOD-002).
        skipped: Vec<String>,
        /// What was there already and stays the business's own (M8).
        kept: Vec<String>,
    },
    /// Removed (task 4): how many objects were retired, and how many were kept as they are, no longer the pack's.
    Removed {
        pack: String,
        version: String,
        retired: usize,
        kept: usize,
    },
    /// The pack was removed before: nothing was written.
    AlreadyRemoved { pack: String },
    /// Not installed, and why, line by line. Before the first step, nothing was written; after it, the pack is left
    /// installing, and the last line says so.
    Refused(Vec<String>),
    /// The service or its database did not answer as they should.
    Failed(String),
}

/// What is installed, as the read `pack.list` gives it.
pub async fn installed(gate: &Gate) -> Result<Installed, String> {
    let reply = gate.read("pack.list", &Map::new()).await;
    let Some(result) = reply.result_value() else {
        return Err(said(&reply));
    };
    let text = |value: &Value, name: &str| value[name].as_str().unwrap_or_default().to_string();
    let accounts = gate.read("account.list", &Map::new()).await;
    let mut all = Installed {
        accounts: accounts
            .result_value()
            .and_then(|result| result["accounts"].as_array())
            .into_iter()
            .flatten()
            .map(|account| text(account, "code"))
            .collect(),
        ..Installed::default()
    };
    for pack in result["packs"].as_array().into_iter().flatten() {
        let code = text(pack, "code");
        for object in pack["objects"].as_array().into_iter().flatten() {
            all.objects.push(InstalledObject {
                pack: code.clone(),
                kind: text(object, "kind"),
                code: text(object, "code"),
                used: object["used"].as_str().map(str::to_string),
                inputs: object["inputs"].as_object().cloned(),
            });
        }
        all.packs.push(InstalledPack {
            code,
            version: text(pack, "version"),
            state: text(pack, "state"),
            digest: text(pack, "digest"),
            requires: pack["requires"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|needed| (text(needed, "code"), text(needed, "version")))
                .collect(),
        });
    }
    Ok(all)
}

/// A plan beside what the business has already (M8): what is the same is kept, what differs refuses the plan.
pub async fn beside(gate: &Gate, plan: Plan, laid: Laid) -> Result<Plan, Box<Outcome>> {
    let failed = |error: ledger_api::ErrorBody| Box::new(Outcome::Failed(error.message));
    let keys: Vec<&str> = plan
        .steps
        .iter()
        .chain(&plan.same)
        .map(|step| step.key.as_str())
        .collect();
    let made = gate.recorded_keys(&keys).await.map_err(failed)?;
    let there = gate
        .there(&plan.to_look_for(laid, &made))
        .await
        .map_err(failed)?;
    plan.beside(&there, laid, &made).map_err(|faults| {
        Box::new(Outcome::Refused(
            faults.iter().map(ToString::to_string).collect(),
        ))
    })
}

/// A country's own pack refused where a pack for tests is: what that one made stays its own, so the way is a new business.
fn beside_tests(mut lines: Vec<String>, manifest: &Manifest, holds: &Installed) -> Vec<String> {
    let header = &manifest.header;
    let test = holds
        .packs
        .iter()
        .find(|pack| pack.code.starts_with(FOR_TESTS) && pack.state != "removed");
    if let (Kind::Country, false, Some(test)) = (header.kind, header.for_tests, test) {
        lines.push(format!(
            "this business has a pack for tests, {}: what it made can't be handed over to {}. A real shop starts as a new \
             business, with its country's pack",
            test.code, header.code
        ));
    }
    lines
}

/// What a reply that is not a success says.
fn said(reply: &Reply) -> String {
    reply
        .error_body()
        .map(|error| error.message.clone())
        .unwrap_or_else(|| "the gate gave no answer".to_string())
}

/// One step of a pack, as the installer sends it: its inputs, and the pack as its source.
fn request(inputs: Map<String, Value>, reference: &str) -> CommandRequest {
    CommandRequest {
        inputs,
        reason: Some(format!("the pack {reference}")),
        source: Some(Source {
            kind: "pack".into(),
            reference: reference.to_string(),
        }),
        state_token: None,
    }
}

/// Why a pack that the business already holds cannot be installed from this manifest; `None` when it can (this same
/// install is under way). `Err` when there is nothing to do: it is installed already.
fn standing(pack: &InstalledPack, manifest: &Manifest) -> Result<Option<String>, ()> {
    let (code, version) = (&manifest.header.code, manifest.header.version.to_string());
    let same_file = pack.version == version && pack.digest == manifest.digest;
    let short: String = pack.digest.chars().take(12).collect();
    Ok(match pack.state.as_str() {
        "installed" if same_file => return Err(()),
        "installed" if pack.version == version => Some(format!(
            "{code} {version} is installed from another file (digest {short}...): a changed pack takes a new version"
        )),
        "installed" => Some(match Version::parse(&pack.version) {
            Some(held) if held < manifest.header.version => format!(
                "{code}: {} is installed: a higher version is installed with ledgerd pack upgrade",
                pack.version
            ),
            _ => format!(
                "{code}: {} is installed: a pack's version does not step back",
                pack.version
            ),
        }),
        "installing" if same_file => None,
        "installing" => Some(format!(
            "{code} {} is installing from another file (digest {short}...): run that install again to finish it, or take it back with ledgerd pack remove",
            pack.version
        )),
        // its kept objects and its retired fields are still there, and its steps' keys were used: the same install
        // would answer from the record and make nothing (task 4)
        "removed" => Some(format!(
            "{code} was removed: a removed pack is not installed again"
        )),
        other => Some(format!("{code} {} is {other}", pack.version)),
    })
}

/// Install a manifest: where the pack stands, the plan, the preview, and (unless `dry_run`) the steps. `after_step` is
/// called after each step is recorded, with its number from 1: a test build's fault point stops the process there
/// (task 3); anyone else gives `None`.
pub async fn install(
    gate: &Gate,
    manifest: &Manifest,
    dry_run: bool,
    after_step: Option<fn(usize)>,
) -> Outcome {
    let header = &manifest.header;
    let (code, version) = (header.code.clone(), header.version.to_string());
    let reference = format!("{code}@{version}");
    let holds = match installed(gate).await {
        Ok(holds) => holds,
        Err(problem) => return Outcome::Failed(problem),
    };
    if let Some(pack) = holds.packs.iter().find(|pack| pack.code == code) {
        match standing(pack, manifest) {
            Err(()) => {
                return Outcome::AlreadyInstalled {
                    pack: code,
                    version,
                };
            }
            Ok(Some(refusal)) => return Outcome::Refused(vec![refusal]),
            Ok(None) => {}
        }
    }

    let plan = match Plan::for_install(manifest, &holds, gate.registry(), &gate.sections()) {
        Ok(plan) => plan,
        Err(faults) => {
            return Outcome::Refused(faults.iter().map(ToString::to_string).collect());
        }
    };
    let plan = match beside(gate, plan, Laid::Install).await {
        Ok(plan) => plan,
        Err(stopped) => {
            return match *stopped {
                Outcome::Refused(lines) => Outcome::Refused(beside_tests(lines, manifest, &holds)),
                other => other,
            };
        }
    };
    let made_by_this_pack = |kind: &str, object: &str| {
        holds
            .objects
            .iter()
            .any(|held| held.pack == code && held.kind == kind && held.code == object)
    };

    // the preview: each step not yet made whose needs are met, as a dry run of the gate
    let tried = plan.steps.iter().filter(|step| {
        !made_by_this_pack(&step.kind, &step.code)
            && step
                .needs
                .iter()
                .all(|(kind, needed)| made_by_this_pack(kind, needed))
    });
    let (refusals, warnings) = previewed(gate, tried, &reference).await;
    if !refusals.is_empty() {
        return Outcome::Refused(beside_tests(refusals, manifest, &holds));
    }
    if dry_run {
        return Outcome::Planned(Plan { warnings, ..plan });
    }

    // the install: begin, each step, finish. Each is a command with its key: sent again, it makes nothing twice.
    let requires: Vec<Value> = header
        .requires
        .iter()
        .map(|requirement| json!({"code": requirement.code, "version": requirement.range()}))
        .collect();
    let mut begin = json!({"code": code, "kind": header.kind.as_str(), "version": version, "digest": manifest.digest});
    if !requires.is_empty() {
        begin["requires"] = Value::Array(requires);
    }
    if let Some(review) = &manifest.review {
        begin["review"] = json!([{"by": review.by, "on": review.on, "scope": review.scope}]);
    }
    let round = Round {
        begin: own_step(
            &code,
            "pack.begin",
            begin,
            format!("pack:{reference}:begin"),
        ),
        finish: own_step(
            &code,
            "pack.finish",
            json!({"code": code}),
            format!("pack:{reference}:finish"),
        ),
        left: format!(
            "{code} {version} is left installing: run the install again to finish it, or take it back with ledgerd pack remove"
        ),
    };
    match carried_out(gate, &round, &plan.steps, &reference, after_step).await {
        Err(lines) => Outcome::Refused(lines),
        Ok(replayed) => {
            let already = replayed.iter().filter(|replayed| **replayed).count();
            Outcome::Installed {
                pack: code,
                version,
                made: replayed.len() - already,
                already,
                skipped: plan.skipped.clone(),
                kept: plan.kept.clone(),
            }
        }
    }
}

/// Upgrade an installed pack to a manifest of a higher version (task 4b): where it stands, the difference as a plan, the
/// preview, then `pack.begin` with the new version, the steps, `pack.finish`. Run again after a stop, it finishes.
pub async fn upgrade(
    gate: &Gate,
    manifest: &Manifest,
    dry_run: bool,
    after_step: Option<fn(usize)>,
) -> Outcome {
    let header = &manifest.header;
    let (code, version) = (header.code.clone(), header.version.to_string());
    let reference = format!("{code}@{version}");
    let holds = match installed(gate).await {
        Ok(holds) => holds,
        Err(problem) => return Outcome::Failed(problem),
    };
    let Some(pack) = holds
        .packs
        .iter()
        .find(|pack| pack.code == code && pack.state != "removed")
    else {
        return Outcome::Refused(vec![format!(
            "{code} is not installed: install it with ledgerd pack install"
        )]);
    };
    let same_file = pack.version == version && pack.digest == manifest.digest;
    let short: String = pack.digest.chars().take(12).collect();
    match pack.state.as_str() {
        "installed" if same_file => {
            return Outcome::AlreadyInstalled {
                pack: code,
                version,
            };
        }
        "installed" if pack.version == version => {
            return Outcome::Refused(vec![format!(
                "{code} {version} is installed from another file (digest {short}...): a changed pack takes a new version"
            )]);
        }
        // a higher version, or not: the plan says
        "installed" => {}
        "upgrading" if same_file => {}
        "upgrading" => {
            return Outcome::Refused(vec![format!(
                "{code} is upgrading to {} from another file (digest {short}...): run that upgrade again to finish it",
                pack.version
            )]);
        }
        other => {
            return Outcome::Refused(vec![format!(
                "{code} {} is {other}: finish that first",
                pack.version
            )]);
        }
    }
    let from = pack.version.clone();
    let plan = match Plan::for_upgrade(manifest, &holds, gate.registry(), &gate.sections()) {
        Ok(plan) => plan,
        Err(faults) => {
            return Outcome::Refused(faults.iter().map(ToString::to_string).collect());
        }
    };
    let plan = match beside(gate, plan, Laid::Upgrade).await {
        Ok(plan) => plan,
        Err(stopped) => return *stopped,
    };

    // the preview: each step whose needs are met by what the pack has already made
    let tried = plan.steps.iter().filter(|step| {
        step.needs.iter().all(|(kind, needed)| {
            holds
                .objects
                .iter()
                .any(|held| held.pack == code && &held.kind == kind && &held.code == needed)
        })
    });
    let (refusals, warnings) = previewed(gate, tried, &reference).await;
    if !refusals.is_empty() {
        return Outcome::Refused(refusals);
    }
    if dry_run {
        return Outcome::Planned(Plan { warnings, ..plan });
    }

    let requires: Vec<Value> = header
        .requires
        .iter()
        .map(|requirement| json!({"code": requirement.code, "version": requirement.range()}))
        .collect();
    let mut begin = json!({"code": code, "kind": header.kind.as_str(), "version": version, "digest": manifest.digest});
    if !requires.is_empty() {
        begin["requires"] = Value::Array(requires);
    }
    if let Some(review) = &manifest.review {
        begin["review"] = json!([{"by": review.by, "on": review.on, "scope": review.scope}]);
    }
    let round = Round {
        begin: own_step(
            &code,
            "pack.begin",
            begin,
            format!("pack:{reference}:begin"),
        ),
        finish: own_step(
            &code,
            "pack.finish",
            finishing(&code, &plan),
            format!("pack:{reference}:finish"),
        ),
        left: format!("{code} is left upgrading to {version}: run the upgrade again to finish it"),
    };
    match carried_out(gate, &round, &plan.steps, &reference, after_step).await {
        Err(lines) => Outcome::Refused(lines),
        Ok(_) => {
            let retired = plan
                .steps
                .iter()
                .filter(|step| step.key.contains(":remove:"))
                .count();
            Outcome::Upgraded {
                pack: code,
                from,
                version,
                made: plan.steps.len() - retired,
                retired,
                skipped: plan.skipped.clone(),
                kept: plan.kept.clone(),
            }
        }
    }
}

/// Remove a pack (task 4): where it stands, what stops it, the preview of each retiring command, then `pack.retire`,
/// each object retired or released, `pack.finish`. Run again after a stop, it finishes.
pub async fn remove(gate: &Gate, code: &str, after_step: Option<fn(usize)>) -> Outcome {
    let holds = match installed(gate).await {
        Ok(holds) => holds,
        Err(problem) => return Outcome::Failed(problem),
    };
    let Some(pack) = holds.packs.iter().find(|pack| pack.code == code) else {
        return Outcome::Refused(vec![format!("there is no pack {code}")]);
    };
    match pack.state.as_str() {
        "removed" => {
            return Outcome::AlreadyRemoved {
                pack: code.to_string(),
            };
        }
        "installed" | "installing" | "removing" => {}
        other => {
            return Outcome::Refused(vec![format!(
                "{code} {} is {other}: finish that first",
                pack.version
            )]);
        }
    }
    // a module's domain pack stays while the business holds the module's data (M8, task 2c; section 17.6, question 10):
    // its document types and settings are what that data names
    if let Some(module) = gate
        .modules()
        .list()
        .iter()
        .find(|module| module.name() == code)
    {
        match module.held(gate).await {
            Ok(held) if held.is_empty() => {}
            Ok(held) => {
                return Outcome::Refused(vec![format!(
                    "{code} is the domain pack of the module {code}, and the business holds {}: it stays while they do",
                    held.join(", ")
                )]);
            }
            Err(error) => return Outcome::Failed(error.message),
        }
    }
    let plan = match Plan::for_remove(code, &holds) {
        Ok(plan) => plan,
        Err(faults) => {
            return Outcome::Refused(faults.iter().map(ToString::to_string).collect());
        }
    };
    let version = plan.version.clone();
    let reference = format!("{code}@{version}");

    // the preview: each retiring command, as a dry run. A release retires nothing, and has nothing to try.
    let retiring = plan
        .steps
        .iter()
        .filter(|step| step.command != "pack.release");
    let (refusals, _) = previewed(gate, retiring, &reference).await;
    if !refusals.is_empty() {
        return Outcome::Refused(refusals);
    }

    let named = json!({"code": code});
    let round = Round {
        begin: own_step(
            code,
            "pack.retire",
            named.clone(),
            format!("pack:{reference}:remove:begin"),
        ),
        finish: own_step(
            code,
            "pack.finish",
            named,
            format!("pack:{reference}:remove:finish"),
        ),
        left: format!("{code} {version} is left removing: run the removal again to finish it"),
    };
    match carried_out(gate, &round, &plan.steps, &reference, after_step).await {
        Err(lines) => Outcome::Refused(lines),
        Ok(_) => {
            let kept = plan
                .steps
                .iter()
                .filter(|step| step.command == "pack.release")
                .count();
            Outcome::Removed {
                pack: code.to_string(),
                version,
                retired: plan.steps.len() - kept,
                kept,
            }
        }
    }
}

/// A round of the installer's work on a pack: the command that begins it, the one that ends it, and what to say when
/// it stops between the two.
struct Round {
    begin: Step,
    finish: Step,
    left: String,
}

/// A step of the pack itself (its beginning or its end), which makes no object.
fn own_step(pack: &str, command: &str, inputs: Value, key: String) -> Step {
    Step {
        kind: "pack".into(),
        code: pack.to_string(),
        command: command.into(),
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        key,
        needs: Vec::new(),
    }
}

/// What finishes an upgrade: the pack; each permission that stays wider than its own, a task each; and those whose task, if one is open,
/// stays open. The question about any other is closed (M8).
fn finishing(code: &str, plan: &Plan) -> Value {
    let wider: Vec<Value> = plan
        .wider
        .iter()
        .map(|one| {
            json!({"role": one.role, "resource": one.resource, "stands": one.stands, "gives": one.gives,
                   "sentence": one.sentence})
        })
        .collect();
    let mut inputs = json!({"code": code});
    if !wider.is_empty() {
        inputs["wider"] = Value::Array(wider);
    }
    if !plan.still.is_empty() {
        inputs["still"] = json!(plan.still);
    }
    inputs
}

/// The steps tried before anything is written, each as a dry run of the gate: what each one refused says.
async fn previewed(
    gate: &Gate,
    steps: impl Iterator<Item = &Step>,
    reference: &str,
) -> (Vec<String>, Vec<String>) {
    let installer = Principal::built_in("installer");
    let (mut refusals, mut warnings) = (Vec::new(), Vec::new());
    for step in steps {
        let reply = send(gate, &installer, step, reference, true).await;
        if !reply.is_ok() {
            refusals.push(format!("{} [{}]: {}", step.kind, step.code, said(&reply)));
        }
        // a command's own warnings; those of the business's rules are not the pack's
        let own = reply
            .warnings()
            .iter()
            .filter(|warning| warning["warning"].is_string());
        warnings.extend(own.filter_map(|warning| warning["message"].as_str().map(str::to_string)));
    }
    (refusals, warnings)
}

/// A round carried out: its beginning, each step under its key, its end. For each step, whether it was a replay (it
/// was recorded before: a round run again). Or why it stopped, and what is left.
async fn carried_out(
    gate: &Gate,
    round: &Round,
    steps: &[Step],
    reference: &str,
    after_step: Option<fn(usize)>,
) -> Result<Vec<bool>, Vec<String>> {
    let installer = Principal::built_in("installer");
    let begun = send(gate, &installer, &round.begin, reference, false).await;
    if !begun.is_ok() {
        return Err(vec![format!(
            "pack [{}]: {}",
            round.begin.code,
            said(&begun)
        )]);
    }
    let mut replayed = Vec::new();
    for (number, step) in steps.iter().enumerate() {
        let reply = send(gate, &installer, step, reference, false).await;
        if !reply.is_ok() {
            return Err(vec![
                format!("{} [{}]: {}", step.kind, step.code, said(&reply)),
                round.left.clone(),
            ]);
        }
        replayed.push(reply.is_replayed());
        if let Some(after_step) = after_step {
            after_step(number + 1);
        }
    }
    let finished = send(gate, &installer, &round.finish, reference, false).await;
    if !finished.is_ok() {
        return Err(vec![
            format!("pack [{}]: {}", round.finish.code, said(&finished)),
            round.left.clone(),
        ]);
    }
    Ok(replayed)
}

/// One step through the gate, as the installer, under the step's key.
async fn send(
    gate: &Gate,
    installer: &Principal,
    step: &Step,
    reference: &str,
    dry_run: bool,
) -> Reply {
    gate.run_as(
        installer,
        &step.command,
        &request(step.inputs.clone(), reference),
        Some(&step.key),
        dry_run,
    )
    .await
}
