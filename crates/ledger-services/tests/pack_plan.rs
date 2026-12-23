//! A pack's manifest and its plan, without the database (milestone M7, task 1). Written before the code, from
//! `docs/design/m7-shared-services.md`, "Task 1 in detail"; cases PCK-001 and PCK-002 of
//! `docs/design/test-cases/phase-1-first-shop.md`.
//!
//! As these tests use it:
//!   `Manifest::parse(text)` reads one TOML file into a manifest, or faults. `Plan::for_install(manifest, installed,
//!   registry)` gives the ordered steps, each an ordinary command with its inputs, its key
//!   `pack:<code>@<version>:<kind>:<object>` and what it needs of its own pack; or every fault found, each naming its
//!   section and entry.

use ledger_services::packs::{Fault, Installed, InstalledObject, InstalledPack, Manifest, Plan};
use serde_json::json;

const DOMAIN: &str = include_str!("../../../packs/reference/ref-domain-1.0.toml");
const DOMAIN_1_1: &str = include_str!("../../../packs/reference/ref-domain-1.1.toml");
const COUNTRY: &str = include_str!("../../../packs/reference/ref-country-1.0.toml");
const TRADE: &str = include_str!("../../../packs/reference/ref-trade-1.0.toml");
const TRADE_LOOSE: &str = include_str!("../../../packs/reference/ref-trade-loose-1.0.toml");
const COST: &str = include_str!("../../../packs/reference/ref-cost-1.0.toml");
const COST_1_1: &str = include_str!("../../../packs/reference/ref-cost-1.1.toml");
const REPORTS: &str = include_str!("../../../packs/reference/ref-reports-1.0.toml");
const STOCK: &str = include_str!("../../../packs/reference/ref-stock-1.0.toml");
const STOCK_1_1: &str = include_str!("../../../packs/reference/ref-stock-1.1.toml");
const VARIANTS: &str = include_str!("../../../packs/reference/ref-variants-1.0.toml");

fn plan(text: &str, installed: &Installed) -> Result<Plan, Vec<Fault>> {
    let manifest = Manifest::parse(text)?;
    Plan::for_install(
        &manifest,
        installed,
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
}

fn planned(text: &str, installed: &Installed) -> Plan {
    plan(text, installed).unwrap_or_else(|faults| panic!("{faults:#?}"))
}

fn faults(text: &str, installed: &Installed) -> Vec<Fault> {
    match plan(text, installed) {
        Ok(plan) => panic!("no fault: {} steps", plan.steps.len()),
        Err(faults) => faults,
    }
}

/// One fault of that section and entry, whose words hold each of `words`.
fn has(faults: &[Fault], section: &str, entry: &str, words: &[&str]) {
    assert!(
        faults.iter().any(|f| f.section == section
            && f.entry == entry
            && words.iter().all(|w| f.what.contains(w))),
        "no fault of {section} [{entry}] saying {words:?} among {faults:#?}"
    );
}

/// What the database holds once these packs are Installed: each pack and the objects of its plan.
fn installed(packs: &[&str]) -> Installed {
    let mut all = Installed::default();
    for text in packs {
        let plan = planned(text, &all);
        all.packs.push(InstalledPack {
            code: plan.pack.clone(),
            version: plan.version.clone(),
            state: "installed".into(),
            digest: plan.digest.clone(),
            requires: Manifest::parse(text)
                .unwrap()
                .header
                .requires
                .iter()
                .map(|needed| (needed.code.clone(), needed.range()))
                .collect(),
        });
        for step in &plan.steps {
            all.objects.push(InstalledObject {
                pack: plan.pack.clone(),
                kind: step.kind.clone(),
                code: step.code.clone(),
                used: None,
                inputs: None,
            });
        }
    }
    all
}

/// The reference domain pack with one piece of text put in the place of another.
fn domain_with(from: &str, to: &str) -> String {
    assert!(DOMAIN.contains(from), "the reference pack has no {from:?}");
    DOMAIN.replacen(from, to, 1)
}

#[test]
fn pck_001_a_manifest_is_read_into_a_plan() {
    let plan = planned(DOMAIN, &Installed::default());
    assert_eq!(
        (plan.pack.as_str(), plan.version.as_str()),
        ("ref-domain", "1.0")
    );
    let steps: Vec<(&str, &str, &str)> = plan
        .steps
        .iter()
        .map(|s| (s.kind.as_str(), s.code.as_str(), s.command.as_str()))
        .collect();
    assert_eq!(
        steps,
        vec![
            ("role", "people-clerk", "role.add"),
            ("permission", "people-clerk/group:party", "permission.set"),
            ("account", "LEAVE-ANNUAL", "account.add"),
            ("account", "BND-ENTITLEMENT", "account.add"),
            ("field", "party.grade", "field.add"),
            ("field", "party.joined", "field.add"),
            ("rate_table", "leave_days", "ratetable.define"),
            ("rate_row", "leave_days/grade=G2/2026-01-01", "raterow.set"),
            ("rate_row", "leave_days/grade=G3/2026-01-01", "raterow.set"),
            ("calculation", "leave_entitlement", "calculation.define"),
            ("rule", "ref.journal.lines", "rule.install"),
        ],
        "every object, in the order that makes each after what it refers to"
    );
    for step in &plan.steps {
        assert_eq!(
            step.key,
            format!("pack:ref-domain@1.0:{}:{}", step.kind, step.code)
        );
    }
    let step = |kind: &str, code: &str| {
        plan.steps
            .iter()
            .find(|s| s.kind == kind && s.code == code)
            .unwrap()
    };
    // the inputs are the entry's, as the command takes them
    assert_eq!(
        serde_json::Value::Object(step("field", "party.grade").inputs.clone()),
        json!({"record_type": "party", "name": "grade", "data_type": "choice", "allowed_values": ["G1", "G2", "G3"]})
    );
    assert_eq!(
        step("rate_table", "leave_days").inputs["keys"],
        json!({"grade": "text"})
    );
    assert_eq!(
        step("calculation", "leave_entitlement").inputs["output_scale"],
        json!(1)
    );
    // a rule takes the layer of its pack's kind
    assert_eq!(
        step("rule", "ref.journal.lines").inputs["layer"],
        json!("module")
    );
    // what each needs of its own pack
    let needs = |kind: &str, code: &str| step(kind, code).needs.clone();
    assert_eq!(
        needs("permission", "people-clerk/group:party"),
        vec![("role".to_string(), "people-clerk".to_string())]
    );
    assert_eq!(
        needs("rate_row", "leave_days/grade=G2/2026-01-01"),
        vec![("rate_table".to_string(), "leave_days".to_string())]
    );
    assert_eq!(
        needs("calculation", "leave_entitlement"),
        vec![("rate_table".to_string(), "leave_days".to_string())]
    );
    assert!(needs("account", "LEAVE-ANNUAL").is_empty());
    assert!(needs("rule", "ref.journal.lines").is_empty());
    // the digest: SHA-512 of the file's bytes
    assert_eq!(plan.digest.len(), 128);
    assert!(plan.digest.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(plan.digest, planned(DOMAIN, &Installed::default()).digest);
    assert_ne!(
        plan.digest,
        planned(&format!("{DOMAIN}\n"), &Installed::default()).digest
    );
}

#[test]
fn pck_002_a_faulty_manifest_is_named_not_half_read() {
    let none = Installed::default();
    // not TOML: with its line
    has(
        &faults("[pack\ncode = 1", &none),
        "the file",
        "",
        &["line 1"],
    );
    // the header
    has(
        &faults(&domain_with("kind = \"domain\"", "kind = \"hobby\""), &none),
        "pack",
        "",
        &["kind", "domain, country or trade"],
    );
    has(
        &faults(
            &domain_with("version = \"1.0\"", "version = \"one\""),
            &none,
        ),
        "pack",
        "",
        &["version", "major.minor"],
    );
    has(
        &faults(&domain_with("publisher = \"TensorQuay\"\n", ""), &none),
        "pack",
        "",
        &["publisher"],
    );
    has(
        &faults(
            &domain_with(
                "publisher = \"TensorQuay\"",
                "publisher = \"TensorQuay\"\ncolour = \"red\"",
            ),
            &none,
        ),
        "pack",
        "",
        &["colour"],
    );
    has(
        &faults(
            &domain_with("code = \"ref-domain\"", "code = \"Ref Domain\""),
            &none,
        ),
        "pack",
        "",
        &["code", "lower-case"],
    );
    // a section nobody knows
    has(
        &faults(&format!("{DOMAIN}\n[[colours]]\ncode = \"red\"\n"), &none),
        "colours",
        "",
        &["no section"],
    );
    // an entry: an input the command does not take, one missing, a wrong kind, a choice not offered
    has(
        &faults(
            &domain_with(
                "kind = \"quantity\"",
                "kind = \"quantity\"\nshade = \"dark\"",
            ),
            &none,
        ),
        "accounts",
        "LEAVE-ANNUAL",
        &["shade", "account.add"],
    );
    has(
        &faults(&domain_with("name = \"Annual leave\"\n", ""), &none),
        "accounts",
        "LEAVE-ANNUAL",
        &["name", "required"],
    );
    has(
        &faults(
            &domain_with("output_scale = 1", "output_scale = \"one\""),
            &none,
        ),
        "calculations",
        "leave_entitlement",
        &["output_scale", "whole number"],
    );
    has(
        &faults(
            &domain_with("kind = \"quantity\"", "kind = \"liquid\""),
            &none,
        ),
        "accounts",
        "LEAVE-ANNUAL",
        &["kind", "liquid", "quantity"],
    );
    has(
        &faults(
            &domain_with(
                "allowed_values = [\"G1\", \"G2\", \"G3\"]",
                "allowed_values = \"G1\"",
            ),
            &none,
        ),
        "fields",
        "party.grade",
        &["allowed_values", "list"],
    );
    has(
        &faults(
            &domain_with("keys = { grade = \"text\" }", "keys = \"grade\""),
            &none,
        ),
        "rate_tables",
        "leave_days",
        &["keys", "pairs"],
    );
    // an entry without what names it is named by its place
    has(
        &faults(&domain_with("code = \"BND-ENTITLEMENT\"\n", ""), &none),
        "accounts",
        "#2",
        &["code"],
    );
    // twice
    has(
        &faults(
            &domain_with("code = \"BND-ENTITLEMENT\"", "code = \"LEAVE-ANNUAL\""),
            &none,
        ),
        "accounts",
        "LEAVE-ANNUAL",
        &["twice"],
    );
    // a reference to something defined nowhere
    has(
        &faults(
            &domain_with(
                "table = \"leave_days\"\nkeys = { grade = \"G3\" }",
                "table = \"sick_days\"\nkeys = { grade = \"G3\" }",
            ),
            &none,
        ),
        "rate_rows",
        "sick_days/grade=G3/2026-01-01",
        &["sick_days", "rate table"],
    );
    has(
        &faults(
            &domain_with(
                "tables = [\"leave_days\"]",
                "tables = [\"leave_days\", \"bonus_days\"]",
            ),
            &none,
        ),
        "calculations",
        "leave_entitlement",
        &["bonus_days", "rate table"],
    );
    has(
        &faults(
            &domain_with("role = \"people-clerk\"", "role = \"nobody\""),
            &none,
        ),
        "permissions",
        "nobody/group:party",
        &["nobody", "role"],
    );
    // an expression that does not parse, with its place
    has(
        &faults(
            &domain_with(
                "condition = \"lines.count() > 50\"",
                "condition = \"lines.count( > 50\"",
            ),
            &none,
        ),
        "rules",
        "ref.journal.lines",
        &["condition", "line 1"],
    );
    has(
        &faults(
            &domain_with(
                "years_between(record.joined, period.start), 18)",
                "years_between(record.joined, period.start), 18",
            ),
            &none,
        ),
        "calculations",
        "leave_entitlement",
        &["formula"],
    );
    // a rule's layer is its pack's
    has(
        &faults(
            &domain_with(
                "effect = \"refuse\"",
                "effect = \"refuse\"\nlayer = \"country\"",
            ),
            &none,
        ),
        "rules",
        "ref.journal.lines",
        &["layer", "pack"],
    );
    // every fault is returned, not only the first
    let two = domain_with("kind = \"quantity\"", "kind = \"liquid\"").replacen(
        "output_scale = 1",
        "output_scale = \"one\"",
        1,
    );
    assert_eq!(faults(&two, &none).len(), 2);
}

#[test]
fn a_requirement_is_met_by_a_pack_installed_in_its_range() {
    // nothing installed
    has(
        &faults(COUNTRY, &Installed::default()),
        "pack",
        "",
        &["requires", "ref-domain", "1.x", "not installed"],
    );
    // installed, any minor of the major
    assert_eq!(planned(COUNTRY, &installed(&[DOMAIN])).steps.len(), 1);
    assert_eq!(planned(COUNTRY, &installed(&[DOMAIN_1_1])).steps.len(), 1);
    // still installing: not yet
    let mut installing = installed(&[DOMAIN]);
    installing.packs[0].state = "installing".into();
    has(
        &faults(COUNTRY, &installing),
        "pack",
        "",
        &["ref-domain", "installing"],
    );
    // another major
    let mut next = installed(&[DOMAIN]);
    next.packs[0].version = "2.0".into();
    has(
        &faults(COUNTRY, &next),
        "pack",
        "",
        &["ref-domain", "1.x", "2.0"],
    );
    // an exact version
    let exact = COUNTRY.replace("version = \"1.x\"", "version = \"1.1\"");
    has(
        &faults(&exact, &installed(&[DOMAIN])),
        "pack",
        "",
        &["ref-domain", "1.1", "1.0"],
    );
    assert_eq!(planned(&exact, &installed(&[DOMAIN_1_1])).steps.len(), 1);
}

#[test]
fn a_reference_resolves_to_its_pack_a_required_pack_or_the_core() {
    // the core: a role and the root unit; no need of the pack's own
    let core = format!(
        "{DOMAIN}\n[[permissions]]\nrole = \"manager\"\nresource = \"group:party\"\n\n[[accounts]]\ncode = \"LEAVE-SICK\"\nname = \"Sick leave\"\nkind = \"quantity\"\nunit = \"ROOT\"\n"
    );
    let plan = planned(&core, &Installed::default());
    let step = |kind: &str, code: &str| {
        plan.steps
            .iter()
            .find(|s| s.kind == kind && s.code == code)
            .unwrap()
    };
    assert!(step("permission", "manager/group:party").needs.is_empty());
    assert!(step("account", "LEAVE-SICK").needs.is_empty());
    // a unit defined nowhere
    let nowhere = core.replace("unit = \"ROOT\"", "unit = \"NOWHERE\"");
    has(
        &faults(&nowhere, &Installed::default()),
        "accounts",
        "LEAVE-SICK",
        &["NOWHERE", "unit"],
    );
    // a required pack's object, as installed: resolved, and nothing of this pack to wait for
    let leaning = format!(
        "{COUNTRY}\n[[permissions]]\nrole = \"people-clerk\"\nresource = \"group:journal\"\n"
    );
    let plan = planned(&leaning, &installed(&[DOMAIN]));
    assert!(
        plan.steps
            .iter()
            .find(|s| s.kind == "permission")
            .unwrap()
            .needs
            .is_empty()
    );
    // the same without the pack that defines it: a fault, beside the missing requirement
    has(
        &faults(&leaning, &Installed::default()),
        "permissions",
        "people-clerk/group:journal",
        &["people-clerk", "role"],
    );
    // a pack that is installed but not required does not count
    let stranger = leaning.replace(
        "requires = [{ code = \"ref-domain\", version = \"1.x\" }]\n",
        "",
    );
    has(
        &faults(&stranger, &installed(&[DOMAIN])),
        "permissions",
        "people-clerk/group:journal",
        &["people-clerk", "role"],
    );
}

#[test]
fn every_reference_pack_plans_and_takes_the_layer_of_its_kind() {
    let registry = ledger_gate::registry();
    for (text, before, layer, steps) in [
        (DOMAIN, vec![], "module", 11),
        (DOMAIN_1_1, vec![], "module", 14),
        (COUNTRY, vec![DOMAIN], "country", 1),
        (TRADE, vec![DOMAIN, COUNTRY], "trade", 1),
        // it plans: that it may not take the country rule's code is the rule command's own check (task 1a)
        (TRADE_LOOSE, vec![DOMAIN, COUNTRY], "trade", 1),
    ] {
        let plan = planned(text, &installed(&before));
        assert_eq!(plan.steps.len(), steps, "{}", plan.pack);
        for step in &plan.steps {
            if step.kind == "rule" {
                assert_eq!(
                    step.inputs["layer"],
                    json!(layer),
                    "{} {}",
                    plan.pack,
                    step.code
                );
            }
            // every input is one the command takes: a rule's are rule.set's, with the layer
            let command = if step.command == "rule.install" {
                "rule.set"
            } else {
                step.command.as_str()
            };
            let info = registry
                .command(command)
                .unwrap_or_else(|| panic!("no command {command}"));
            for name in step.inputs.keys() {
                assert!(
                    info.inputs.iter().any(|spec| &spec.name == name),
                    "{command} takes no {name}"
                );
            }
        }
    }
}

/// What the database holds once these packs are Installed, with each object's inputs as they were sent (task 4b).
fn installed_with_inputs(packs: &[&str]) -> Installed {
    let mut all = installed(packs);
    let mut done = Installed::default();
    for text in packs {
        let plan = planned(text, &done);
        for step in &plan.steps {
            let object = all
                .objects
                .iter_mut()
                .find(|object| {
                    object.pack == plan.pack && object.kind == step.kind && object.code == step.code
                })
                .unwrap();
            object.inputs = Some(step.inputs.clone());
        }
        done = installed(&packs[..=packs.iter().position(|p| p == text).unwrap()]);
    }
    all
}

fn upgrade(text: &str, installed: &Installed) -> Result<Plan, Vec<Fault>> {
    let manifest = Manifest::parse(text)?;
    Plan::for_upgrade(
        &manifest,
        installed,
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
}

fn steps_of(plan: &Plan) -> Vec<(String, String)> {
    plan.steps
        .iter()
        .map(|s| (s.command.clone(), s.key.clone()))
        .collect()
}

#[test]
fn an_upgrade_is_the_difference_and_adds_under_the_new_version_s_keys() {
    let holds = installed_with_inputs(&[DOMAIN]);
    let plan = upgrade(DOMAIN_1_1, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        (plan.pack.as_str(), plan.version.as_str()),
        ("ref-domain", "1.1")
    );
    // what is the same is not sent again; what is new is, under the new version's keys
    assert_eq!(
        steps_of(&plan),
        vec![
            (
                "field.add".to_string(),
                "pack:ref-domain@1.1:field:party.contract_end".to_string()
            ),
            (
                "raterow.set".to_string(),
                // later than today: the row's date as the pack's version 1.1 has it
                "pack:ref-domain@1.1:rate_row:leave_days/grade=G2/2027-01-01".to_string()
            ),
            (
                "rule.install".to_string(),
                "pack:ref-domain@1.1:rule:ref.journal.warn".to_string()
            ),
        ]
    );
    // the same version, or a lower one, is not an upgrade
    has(
        &upgrade(DOMAIN, &holds).unwrap_err(),
        "pack",
        "",
        &["1.0", "not higher"],
    );
    // a pack that is not installed is not upgraded
    has(
        &upgrade(DOMAIN_1_1, &Installed::default()).unwrap_err(),
        "pack",
        "",
        &["not installed"],
    );
}

#[test]
fn an_upgrade_changes_a_rule_a_calculation_or_a_permission_and_nothing_else_in_place() {
    let holds = installed_with_inputs(&[DOMAIN]);
    let next = DOMAIN.replacen("version = \"1.0\"", "version = \"1.1\"", 1);
    // a rule's condition, a permission's scope: the same command again
    let changed = next
        .replacen(
            "condition = \"lines.count() > 50\"",
            "condition = \"lines.count() > 40\"",
            1,
        )
        .replacen("scope = \"all\"", "scope = \"unit\"", 1);
    let plan = upgrade(&changed, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&plan),
        vec![
            (
                "permission.set".to_string(),
                "pack:ref-domain@1.1:permission:people-clerk/group:party".to_string()
            ),
            (
                "rule.install".to_string(),
                "pack:ref-domain@1.1:rule:ref.journal.lines".to_string()
            ),
        ]
    );
    // a calculation: defined again, from a later day
    let later = next.replacen(
        "valid_from = \"2026-01-01\"\n\n[[rules]]",
        "valid_from = \"2083-01-01\"\n\n[[rules]]",
        1,
    );
    let plan = upgrade(&later, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&plan),
        vec![(
            "calculation.define".to_string(),
            "pack:ref-domain@1.1:calculation:leave_entitlement".to_string()
        )]
    );
    // a field, an account, a rate table: not in place
    for (from, to, section, entry) in [
        (
            "data_type = \"choice\"",
            "data_type = \"text\"",
            "field",
            "party.grade",
        ),
        (
            "name = \"Annual leave\"",
            "name = \"Leave\"",
            "account",
            "LEAVE-ANNUAL",
        ),
        (
            "values = { days = \"number\" }",
            "values = { days = \"text\" }",
            "rate_table",
            "leave_days",
        ),
        (
            "name = \"People clerk\"",
            "name = \"Clerk\"",
            "role",
            "people-clerk",
        ),
    ] {
        assert!(next.contains(from), "{from}");
        has(
            &upgrade(&next.replacen(from, to, 1), &holds).unwrap_err(),
            section,
            entry,
            &["does not change", "in place"],
        );
    }
}

#[test]
fn an_upgrade_drops_a_rule_a_permission_or_an_unused_field_and_nothing_else() {
    let holds = installed_with_inputs(&[DOMAIN]);
    let next = DOMAIN.replacen("version = \"1.0\"", "version = \"1.1\"", 1);
    let block = |text: &str, start: &str, end: &str| -> String {
        let from = text.find(start).unwrap_or_else(|| panic!("no {start}"));
        let to = from + text[from..].find(end).unwrap_or(text.len() - from);
        format!("{}{}", &text[..from], &text[to..])
    };
    // the rule and the permission gone: retired, under the new version's keys
    let without = block(
        &block(&next, "[[rules]]", "\u{0}"),
        "[[permissions]]",
        "[[accounts]]",
    );
    let plan = upgrade(&without, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&plan),
        vec![
            (
                "rule.uninstall".to_string(),
                "pack:ref-domain@1.1:remove:rule:ref.journal.lines".to_string()
            ),
            (
                "permission.set".to_string(),
                "pack:ref-domain@1.1:remove:permission:people-clerk/group:party".to_string()
            ),
        ]
    );
    assert_eq!(plan.steps[1].inputs["remove"], json!(true));
    // a field gone: retired when it holds nothing; a fault when it holds values, saying how many
    let no_joined = block(
        &next,
        "[[fields]]\nrecord_type = \"party\"\nname = \"joined\"",
        "[[rate_tables]]",
    );
    let plan = upgrade(&no_joined, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&plan),
        vec![(
            "field.retire".to_string(),
            "pack:ref-domain@1.1:remove:field:party.joined".to_string()
        )]
    );
    let mut used = holds.clone();
    used.objects
        .iter_mut()
        .find(|o| o.kind == "field" && o.code == "party.joined")
        .unwrap()
        .used = Some("it holds values in 3 parties".into());
    has(
        &upgrade(&no_joined, &used).unwrap_err(),
        "field",
        "party.joined",
        &["drop", "3 parties"],
    );
    // an account gone: an upgrade does not drop it
    let no_account = block(
        &next,
        "[[accounts]]\ncode = \"BND-ENTITLEMENT\"",
        "[[fields]]",
    );
    has(
        &upgrade(&no_account, &holds).unwrap_err(),
        "account",
        "BND-ENTITLEMENT",
        &["does not drop"],
    );
}

#[test]
fn an_upgrade_keeps_the_packs_that_require_it_satisfied() {
    let mut holds = installed_with_inputs(&[DOMAIN, COUNTRY]);
    // the country pack requires ref-domain 1.x: 1.1 keeps it satisfied, 2.0 does not
    upgrade(DOMAIN_1_1, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
    let two = DOMAIN.replacen("version = \"1.0\"", "version = \"2.0\"", 1);
    has(
        &upgrade(&two, &holds).unwrap_err(),
        "pack",
        "",
        &["ref-country", "requires", "1.x"],
    );
    // once the country pack is removed, nothing holds it back
    holds
        .packs
        .iter_mut()
        .find(|p| p.code == "ref-country")
        .unwrap()
        .state = "removed".into();
    upgrade(&two, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
}

/// A pack's measure with its own filter and window (M8, task 8a; decision 0017): data of the manifest, given to the
/// installer's command as they are written (the command checks them when it runs).
#[test]
fn a_pack_s_measure_carries_its_filter_and_window_as_data() {
    let text = format!(
        "{COST}\n[[measures]]\ncode = \"on_hand_start\"\nsubject = \"journal_line\"\naggregate = \"sum\"\n\
         column = \"quantity\"\nvalue_kind = \"quantity\"\nfilter = \"account_kind = quantity\"\n\
         window = \"before_period\"\n"
    );
    let plan = planned(&text, &Installed::default());
    let step = plan
        .steps
        .iter()
        .find(|step| step.inputs.get("code") == Some(&json!("on_hand_start")))
        .unwrap_or_else(|| panic!("{:#?}", steps_of(&plan)));
    assert_eq!(
        (&step.inputs["filter"], &step.inputs["window"]),
        (&json!("account_kind = quantity"), &json!("before_period"))
    );
}

/// A pack's measures (M7, task 5e): a base measure is installed by the installer's own command, after the field it
/// reads; removed, it is uninstalled before its field is retired; upgraded, a changed one is installed again.
#[test]
fn a_pack_s_measure_is_installed_after_its_field_and_uninstalled_before_it() {
    let plan = planned(COST, &Installed::default());
    assert_eq!(
        steps_of(&plan),
        vec![
            (
                "field.add".to_string(),
                "pack:ref-cost@1.0:field:line.unit_cost".to_string()
            ),
            (
                "measure.install".to_string(),
                "pack:ref-cost@1.0:measure:cost_total".to_string()
            ),
        ]
    );
    assert_eq!(
        plan.steps[1].needs,
        vec![("field".to_string(), "line.unit_cost".to_string())]
    );
    assert_eq!(plan.steps[1].inputs["field"], json!("line.unit_cost"));
    // what a measure must be: checked against the installer's command, and against the pack's own fields
    let wrong = |from: &str, to: &str| {
        assert!(COST.contains(from), "{from}");
        faults(&COST.replacen(from, to, 1), &Installed::default())
    };
    has(
        &wrong("field = \"line.unit_cost\"", "field = \"line.colour\""),
        "measures",
        "cost_total",
        &["field", "line.colour"],
    );
    has(
        &wrong("aggregate = \"sum\"\n", ""),
        "measures",
        "cost_total",
        &["aggregate"],
    );
    has(
        &wrong("aggregate = \"sum\"", "aggregate = \"median\""),
        "measures",
        "cost_total",
        &["aggregate", "median"],
    );
    has(
        &wrong(
            "value_kind = \"number\"",
            "value_kind = \"number\"\nexpression = \"1 + 1\"",
        ),
        "measures",
        "cost_total",
        &["expression"],
    );

    // removed: in the reverse of the order they were made
    let removal = Plan::for_remove("ref-cost", &installed(&[COST]))
        .unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&removal),
        vec![
            (
                "measure.uninstall".to_string(),
                "pack:ref-cost@1.0:remove:measure:cost_total".to_string()
            ),
            (
                "field.retire".to_string(),
                "pack:ref-cost@1.0:remove:field:line.unit_cost".to_string()
            ),
        ]
    );
    assert_eq!(
        removal.steps[0].inputs,
        json!({"code": "cost_total"}).as_object().unwrap().clone()
    );

    // upgraded: the changed measure is installed again, the new one is installed; the field is the same and is left
    let holds = installed_with_inputs(&[COST]);
    let upgraded = upgrade(COST_1_1, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&upgraded),
        vec![
            (
                "measure.install".to_string(),
                "pack:ref-cost@1.1:measure:cost_total".to_string()
            ),
            (
                "measure.install".to_string(),
                "pack:ref-cost@1.1:measure:costed_lines".to_string()
            ),
        ]
    );
    // a version that drops the measure: it is uninstalled
    let from = COST.find("[[measures]]").unwrap();
    let without = COST[..from].replacen("version = \"1.0\"", "version = \"1.2\"", 1);
    let dropped = upgrade(&without, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&dropped),
        vec![(
            "measure.uninstall".to_string(),
            "pack:ref-cost@1.2:remove:measure:cost_total".to_string()
        )]
    );
}

/// A pack's saved reports (M7, task 5f): saved by `report.save`, retired on removal, saved again when changed.
#[test]
fn a_pack_s_report_is_saved_and_retired_with_its_pack() {
    let plan = planned(REPORTS, &Installed::default());
    assert_eq!(
        steps_of(&plan),
        vec![(
            "report.save".to_string(),
            "pack:ref-reports@1.0:report:money-by-account".to_string()
        )]
    );
    assert_eq!(
        plan.steps[0].inputs["measures"],
        json!(["amount_total", "line_count"])
    );
    // the measures it asks for are the core's, this pack's, or a required pack's
    let unknown = REPORTS.replacen(
        "\"amount_total\", \"line_count\"",
        "\"amount_total\", \"cost_total\"",
        1,
    );
    has(
        &faults(&unknown, &Installed::default()),
        "reports",
        "money-by-account",
        &["measures", "cost_total"],
    );
    // a pack that brings the measure may report on it
    let with_cost = format!(
        "{COST}\n[[reports]]\ncode = \"cost-by-account\"\nmeasures = [\"cost_total\"]\ngroup_by = [\"account\"]\n"
    );
    let both = planned(&with_cost, &Installed::default());
    assert_eq!(steps_of(&both).last().unwrap().0, "report.save");
    assert_eq!(
        both.steps.last().unwrap().needs,
        vec![("measure".to_string(), "cost_total".to_string())]
    );
    // an input report.save does not take, and a report with no measures
    has(
        &faults(
            &REPORTS.replacen("group_by = [\"account\"]", "sql = \"select 1\"", 1),
            &Installed::default(),
        ),
        "reports",
        "money-by-account",
        &["sql"],
    );
    has(
        &faults(
            &REPORTS.replacen("measures = [\"amount_total\", \"line_count\"]\n", "", 1),
            &Installed::default(),
        ),
        "reports",
        "money-by-account",
        &["measures"],
    );

    // removed: retired; upgraded with a change: saved again; dropped: retired
    let removal = Plan::for_remove("ref-reports", &installed(&[REPORTS]))
        .unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&removal),
        vec![(
            "report.retire".to_string(),
            "pack:ref-reports@1.0:remove:report:money-by-account".to_string()
        )]
    );
    let holds = installed_with_inputs(&[REPORTS]);
    let changed = REPORTS
        .replacen("version = \"1.0\"", "version = \"1.1\"", 1)
        .replacen(
            "group_by = [\"account\"]",
            "group_by = [\"account\", \"month\"]",
            1,
        );
    assert_eq!(
        steps_of(&upgrade(&changed, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"))),
        vec![(
            "report.save".to_string(),
            "pack:ref-reports@1.1:report:money-by-account".to_string()
        )]
    );
    let from = REPORTS.find("[[reports]]").unwrap();
    let without = REPORTS[..from].replacen("version = \"1.0\"", "version = \"1.1\"", 1);
    assert_eq!(
        steps_of(&upgrade(&without, &holds).unwrap_or_else(|faults| panic!("{faults:#?}"))),
        vec![(
            "report.retire".to_string(),
            "pack:ref-reports@1.1:remove:report:money-by-account".to_string()
        )]
    );
}

/// A pack whose saved reports group by, and filter on, a field the same pack adds.
const CHANNELS: &str = r#"
[pack]
code = "ref-channels"
kind = "trade"
version = "1.0"
publisher = "TensorQuay"

[[fields]]
record_type = "party"
name = "channel"
data_type = "choice"
allowed_values = ["website", "stall"]

[[reports]]
code = "takings-by-channel"
name = "Takings, by channel"
measures = ["amount_in"]
group_by = ["party.channel"]

[[reports]]
code = "website-takings"
name = "Website takings"
measures = ["amount_in"]
where = "party.channel = website"

[[reports]]
code = "money-by-grade"
name = "Money, by grade"
measures = ["amount_in"]
group_by = ["account", "party.grade"]
"#;

/// A saved report that groups by, or filters on, a field of its own pack needs that field: it comes after the field,
/// and the installer's preview tries it only once the field is made (else the preview, a dry run of each step on its
/// own, finds no such grouping and refuses the pack). A grouping of the core, or a field of no pack of this one, is no
/// need: the gate's own check says whether it exists.
#[test]
fn a_pack_s_report_over_its_own_field_needs_the_field() {
    let plan = planned(CHANNELS, &Installed::default());
    let needs = |code: &str| {
        plan.steps
            .iter()
            .find(|step| step.kind == "report" && step.code == code)
            .unwrap_or_else(|| panic!("no step for the report {code}: {:?}", steps_of(&plan)))
            .needs
            .clone()
    };
    let field = vec![("field".to_string(), "party.channel".to_string())];
    assert_eq!(
        needs("takings-by-channel"),
        field,
        "grouped by the pack's field"
    );
    assert_eq!(
        needs("website-takings"),
        field,
        "filtered on the pack's field"
    );
    assert!(
        needs("money-by-grade").is_empty(),
        "a core grouping and a field of no pack of this one are not needs"
    );
}

/// A pack's business measures (M8, task 8b-1): the section `business_measures`, each entry the inputs of
/// `measure.define`, run by the installer after the measures its expression reads, and removed by the installer's
/// `measure.uninstall` before them.
#[test]
fn a_pack_s_business_measure_is_installed_after_the_measures_it_reads() {
    let plan = planned(STOCK, &Installed::default());
    let at = |code: &str| {
        plan.steps
            .iter()
            .position(|step| step.code == code)
            .unwrap_or_else(|| panic!("{code}: {:#?}", steps_of(&plan)))
    };
    for (business, reads) in [
        ("on_hand_end", vec!["on_hand_start", "on_hand_change"]),
        ("sell_through", vec!["units_sold", "on_hand_start"]),
    ] {
        let step = &plan.steps[at(business)];
        assert_eq!(
            (step.kind.as_str(), step.command.as_str(), step.key.clone()),
            (
                "measure",
                "measure.define",
                format!("pack:ref-stock@1.0:measure:{business}")
            )
        );
        let mut needs: Vec<String> = step
            .needs
            .iter()
            .map(|(kind, code)| format!("{kind}:{code}"))
            .collect();
        needs.sort();
        let mut wanted: Vec<String> = reads.iter().map(|code| format!("measure:{code}")).collect();
        wanted.sort();
        assert_eq!(needs, wanted, "{business}");
        for read in reads {
            assert!(at(read) < at(business), "{read} before {business}");
        }
    }
    let sell_through = &plan.steps[at("sell_through")];
    assert_eq!(
        (
            &sell_through.inputs["expression"],
            &sell_through.inputs["places"],
            &sell_through.inputs["empty_note"]
        ),
        (
            &json!("units_sold / on_hand_start"),
            &json!(4),
            &json!("No stock in the period")
        )
    );
    // a measure of the core is read without a need: it is there before any pack
    let core = planned(STOCK_1_1, &Installed::default());
    let lines = core
        .steps
        .iter()
        .find(|step| step.code == "lines_per_unit")
        .unwrap();
    assert!(lines.needs.is_empty(), "{:?}", lines.needs);

    // removed: the business measures first, each by the installer's measure.uninstall
    let held = installed(&[STOCK]);
    let removal =
        Plan::for_remove("ref-stock", &held).unwrap_or_else(|faults| panic!("{faults:#?}"));
    let gone: Vec<&str> = removal
        .steps
        .iter()
        .map(|step| step.code.as_str())
        .collect();
    assert_eq!(
        gone,
        vec![
            "sell_through",
            "on_hand_end",
            "on_hand_change",
            "on_hand_start",
            "units_sold"
        ]
    );
    assert!(
        removal
            .steps
            .iter()
            .all(|step| step.command == "measure.uninstall")
    );
}

#[test]
fn a_pack_s_business_measure_is_checked_before_anything_is_written() {
    let wrong = |from: &str, to: &str| {
        assert!(STOCK.contains(from), "{from}");
        faults(&STOCK.replacen(from, to, 1), &Installed::default())
    };
    // it reads a measure that is not of the pack, of a pack it requires, or of the core
    has(
        &wrong(
            "expression = \"units_sold / on_hand_start\"",
            "expression = \"units_sold / stock_level\"",
        ),
        "business_measures",
        "sell_through",
        &["stock_level", "no measure"],
    );
    // a business measure takes measure.define's inputs: no aggregate, no column, no filter
    has(
        &wrong("places = 0\n", "places = 0\naggregate = \"sum\"\n"),
        "business_measures",
        "on_hand_end",
        &["aggregate", "no such input"],
    );
    has(
        &wrong("expression = \"on_hand_start + on_hand_change\"\n", ""),
        "business_measures",
        "on_hand_end",
        &["expression", "required"],
    );
    has(
        &wrong(
            "on_hand_start + on_hand_change",
            "on_hand_start + * on_hand_change",
        ),
        "business_measures",
        "on_hand_end",
        &["expression", "line 1"],
    );
    has(
        &wrong("places = 4", "places = \"4\""),
        "business_measures",
        "sell_through",
        &["places", "whole number"],
    );
    // one code, one measure: a business measure may not take a base measure's code in the pack
    has(
        &wrong("code = \"on_hand_end\"", "code = \"units_sold\""),
        "business_measures",
        "units_sold",
        &["twice"],
    );
}

#[test]
fn an_upgrade_changes_a_pack_s_business_measure_in_place_and_adds_one() {
    let held = installed_with_inputs(&[STOCK]);
    let plan = upgrade(STOCK_1_1, &held).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&plan),
        vec![
            (
                "measure.define".to_string(),
                "pack:ref-stock@1.1:measure:sell_through".to_string()
            ),
            (
                "measure.define".to_string(),
                "pack:ref-stock@1.1:measure:lines_per_unit".to_string()
            ),
        ]
    );
    // dropped in an upgrade: retired by the installer
    let back = STOCK_1_1
        .replace("version = \"1.1\"", "version = \"1.2\"")
        .replace(
            "[[business_measures]]\ncode = \"on_hand_end\"",
            "[[business_measures]]\ncode = \"on_hand_end_2\"",
        );
    let held = installed_with_inputs(&[STOCK]);
    let plan = upgrade(&back, &held).unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert!(
        plan.steps
            .iter()
            .any(|step| step.command == "measure.uninstall" && step.code == "on_hand_end"),
        "{:#?}",
        steps_of(&plan)
    );
}

/// A pack's variant fields (M8, task 8b-2): `field.add` with `record_type` variant, named `variant.<name>`, checked as
/// the command takes them before anything is written, and retired on removal, in the reverse order.
#[test]
fn a_pack_s_variant_field_is_a_field_of_the_dictionary() {
    let plan = planned(VARIANTS, &Installed::default());
    assert_eq!(
        steps_of(&plan),
        vec![
            (
                "field.add".to_string(),
                "pack:ref-variants@1.0:field:item.season".to_string()
            ),
            (
                "field.add".to_string(),
                "pack:ref-variants@1.0:field:variant.size".to_string()
            ),
            (
                "field.add".to_string(),
                "pack:ref-variants@1.0:field:variant.colour".to_string()
            ),
        ]
    );
    assert_eq!(plan.steps[1].inputs["record_type"], json!("variant"));
    assert_eq!(
        plan.steps[1].inputs["allowed_values"],
        json!(["38", "39", "40", "41", "42"])
    );
    // a record type the dictionary does not have is a fault of the plan, before anything is written
    let wrong = VARIANTS.replacen("record_type = \"variant\"", "record_type = \"shelf\"", 1);
    has(
        &faults(&wrong, &Installed::default()),
        "fields",
        "shelf.size",
        &["record_type"],
    );

    let removal = Plan::for_remove("ref-variants", &installed(&[VARIANTS]))
        .unwrap_or_else(|faults| panic!("{faults:#?}"));
    assert_eq!(
        steps_of(&removal),
        vec![
            (
                "field.retire".to_string(),
                "pack:ref-variants@1.0:remove:field:variant.colour".to_string()
            ),
            (
                "field.retire".to_string(),
                "pack:ref-variants@1.0:remove:field:variant.size".to_string()
            ),
            (
                "field.retire".to_string(),
                "pack:ref-variants@1.0:remove:field:item.season".to_string()
            ),
        ]
    );
    assert_eq!(
        removal.steps[1].inputs,
        json!({"record_type": "variant", "name": "size"})
            .as_object()
            .unwrap()
            .clone()
    );
}
