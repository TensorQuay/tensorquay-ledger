//! A company profile and its plan, without the database (milestone M7, task 7a). Written before the code, from
//! `docs/design/m7-shared-services.md`, "Task 7 in detail".
//!
//! As these tests use it:
//!   `Profile::parse(text)` reads one TOML file with a `[profile]` header into a profile, or faults; its digest is of
//!   everything but `exported_at`. `Plan::for_profile(profile, installed, registry)` gives the ordered steps for the
//!   business's own layer: each the business's own command (`rule.set`, `measure.define`), with the key
//!   `profile:<digest, 32 digits>:<kind>:<code>`; or every fault found.

use ledger_services::packs::{Fault, Installed, InstalledObject, InstalledPack, Manifest, Plan};
use ledger_services::profiles::Profile;
use serde_json::json;

const DOMAIN: &str = include_str!("../../../packs/reference/ref-domain-1.0.toml");

const PROFILE: &str = r#"
[profile]
name = "Bugis Shoes"
exported_at = "2026-12-07T10:00:00Z"
format = 1

[[requires]]
pack = "ref-domain"
version = "1.0"

[[units]]
code = "SHOP-1"
name = "Bugis shop"
under = "ROOT"

[[roles]]
code = "cashier"
name = "Cashier"
for_kind = "person"

[[permissions]]
role = "cashier"
resource = "group:journal"
scope = "unit"

[[permissions]]
role = "people-clerk"
resource = "group:master-data"
scope = "all"

[[fields]]
record_type = "party"
name = "loyalty_tier"
data_type = "choice"
allowed_values = ["gold", "silver"]

[[measures]]
code = "net_in"
expression = "amount_in - amount_out"
places = 2

[[rules]]
code = "big.discount"
applies_to = "command:journal.post"
effect = "approval"
condition = "amount > 500.00"
currency = "SGD"
roles = ["manager"]
"#;

/// What the database holds once the reference domain pack is installed.
fn with_the_domain_pack() -> Installed {
    let manifest = Manifest::parse(DOMAIN).unwrap();
    let plan = Plan::for_install(
        &manifest,
        &Installed::default(),
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
    .unwrap();
    Installed {
        packs: vec![InstalledPack {
            code: plan.pack.clone(),
            version: plan.version.clone(),
            state: "installed".into(),
            digest: plan.digest.clone(),
            requires: vec![],
        }],
        objects: plan
            .steps
            .iter()
            .map(|step| InstalledObject {
                pack: plan.pack.clone(),
                kind: step.kind.clone(),
                code: step.code.clone(),
                used: None,
                inputs: None,
            })
            .collect(),
        accounts: Vec::new(),
    }
}

fn has(faults: &[Fault], section: &str, words: &[&str]) {
    assert!(
        faults
            .iter()
            .any(|f| f.section == section && words.iter().all(|w| f.to_string().contains(w))),
        "no fault of {section} saying {words:?} among {faults:#?}"
    );
}

#[test]
fn set_001_a_profile_is_read_with_what_it_requires() {
    let profile = Profile::parse(PROFILE).unwrap();
    assert_eq!(
        (
            profile.name.as_str(),
            profile.format,
            profile.exported_at.as_str()
        ),
        ("Bugis Shoes", 1, "2026-12-07T10:00:00Z")
    );
    assert_eq!(
        profile.requires,
        vec![("ref-domain".to_string(), "1.0".to_string())]
    );
    assert_eq!(profile.digest.len(), 128);
    // the same set-up exported at another time is the same profile; another set-up is another
    let later =
        Profile::parse(&PROFILE.replace("2026-12-07T10:00:00Z", "2027-01-01T00:00:00Z")).unwrap();
    assert_eq!(later.digest, profile.digest);
    let other = Profile::parse(&PROFILE.replace("Bugis shop", "Bugis outlet")).unwrap();
    assert_ne!(other.digest, profile.digest);
    // a pack's manifest is not a profile; a format this build does not know is refused
    let pack = Profile::parse(DOMAIN).unwrap_err();
    has(&pack, "profile", &["[profile]"]);
    let unknown = Profile::parse(&PROFILE.replace("format = 1", "format = 2")).unwrap_err();
    has(&unknown, "profile", &["format", "2"]);
}

#[test]
fn set_002_a_profile_is_planned_for_the_business_s_own_layer() {
    let profile = Profile::parse(PROFILE).unwrap();
    let plan = Plan::for_profile(
        &profile,
        &with_the_domain_pack(),
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
    .unwrap_or_else(|faults| panic!("{faults:#?}"));
    let steps: Vec<(&str, &str, &str)> = plan
        .steps
        .iter()
        .map(|step| {
            (
                step.kind.as_str(),
                step.code.as_str(),
                step.command.as_str(),
            )
        })
        .collect();
    assert_eq!(
        steps,
        vec![
            ("unit", "SHOP-1", "unit.add"),
            ("role", "cashier", "role.add"),
            ("permission", "cashier/group:journal", "permission.set"),
            (
                "permission",
                "people-clerk/group:master-data",
                "permission.set"
            ),
            ("field", "party.loyalty_tier", "field.add"),
            ("measure", "net_in", "measure.define"),
            ("rule", "big.discount", "rule.set"),
        ]
    );
    let short = &profile.digest[..32];
    for step in &plan.steps {
        assert_eq!(
            step.key,
            format!("profile:{short}:{}:{}", step.kind, step.code),
            "{step:?}"
        );
    }
    // a rule of the business's own layer: no layer of a pack is given
    let rule = plan.steps.iter().find(|step| step.kind == "rule").unwrap();
    assert!(!rule.inputs.contains_key("layer"), "{rule:?}");
    assert_eq!(rule.inputs["condition"], json!("amount > 500.00"));
    let measure = plan
        .steps
        .iter()
        .find(|step| step.kind == "measure")
        .unwrap();
    assert_eq!(
        measure.inputs["expression"],
        json!("amount_in - amount_out")
    );
}

#[test]
fn set_003_a_profile_whose_packs_are_not_there_or_whose_references_are_not_is_refused() {
    let profile = Profile::parse(PROFILE).unwrap();
    // its pack is not installed
    let faults = Plan::for_profile(
        &profile,
        &Installed::default(),
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
    .unwrap_err();
    has(&faults, "requires", &["ref-domain", "1.0", "not installed"]);
    // a role that is neither the profile's, a required pack's, nor the core's
    let lost =
        Profile::parse(&PROFILE.replace("role = \"people-clerk\"", "role = \"nobody\"")).unwrap();
    let faults = Plan::for_profile(
        &lost,
        &with_the_domain_pack(),
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
    .unwrap_err();
    has(&faults, "permissions", &["nobody"]);
    // an entry its command would not take
    let wrong =
        Profile::parse(&PROFILE.replace("data_type = \"choice\"", "data_type = \"colour\""))
            .unwrap();
    let faults = Plan::for_profile(
        &wrong,
        &with_the_domain_pack(),
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
    .unwrap_err();
    has(&faults, "fields", &["data_type"]);
}
