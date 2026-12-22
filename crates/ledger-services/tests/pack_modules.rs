//! A pack's module-scoped sections and a module's domain pack, without the database (milestone M8, task 2c; design
//! `m8-shop-track.md`, section 17.2.4): case MOD-002 and `pack.no-module`. Written before the code.
//!
//! As these tests use them: a manifest files a module's content under the module's name (`[[stock.places]]` is the
//! section `stock.places`); its header may name a module (`module = "stock"`), only a domain pack's whose code is the
//! module's. `Plan::for_install(manifest, installed, registry, sections)` takes the gate's sections
//! (`ledger_gate::packs::Sections`): it loads a module's sections only where the module is installed, installed by the
//! same plan or required by it, and says what it skipped, one line per module, in `Plan::skipped`.

use ledger_gate::packs::{Part, Section, SectionDef, Sections};
use ledger_services::packs::{Fault, Installed, InstalledPack, Manifest, Plan};

/// The core's sections and a module `stock` with one of its own: places, each an account.
fn with_stock() -> Sections {
    let mut sections = Sections::core();
    sections.list.push(Section {
        owner: "stock",
        def: SectionDef {
            name: "places",
            kind: "place",
            command: "account.add",
            checked_as: "account.add",
            business: "account.add",
            identity: &[Part::Input("code")],
            references: &[],
            expressions: &[],
            groupings: false,
        },
    });
    sections.modules.push("stock");
    sections
}

const COUNTRY: &str = r#"
[pack]
code = "ref-sg"
kind = "country"
version = "1.0"
publisher = "TensorQuay"

[[accounts]]
code = "GST-OUT"
name = "GST collected"
kind = "quantity"

[[stock.places]]
code = "SHOP"
name = "The shop"
kind = "quantity"

[[stock.places]]
code = "BACK"
name = "The stockroom"
kind = "quantity"
"#;

const STOCK_PACK: &str = r#"
[pack]
code = "stock"
kind = "domain"
version = "1.0"
publisher = "TensorQuay"
module = "stock"
"#;

fn plan(text: &str, installed: &Installed, sections: &Sections) -> Result<Plan, Vec<Fault>> {
    let manifest = Manifest::parse(text)?;
    Plan::for_install(&manifest, installed, &ledger_gate::registry(), sections)
}

fn stock_installed() -> Installed {
    Installed {
        packs: vec![InstalledPack {
            code: "stock".into(),
            version: "1.0".into(),
            state: "installed".into(),
            digest: String::new(),
            requires: Vec::new(),
        }],
        objects: Vec::new(),
        accounts: Vec::new(),
    }
}

fn codes(plan: &Plan) -> Vec<String> {
    plan.steps
        .iter()
        .map(|step| format!("{} {}", step.kind, step.code))
        .collect()
}

/// A module's content is filed under its name, and read as its own sections.
#[test]
fn a_module_s_content_is_filed_under_its_name() {
    let manifest = Manifest::parse(COUNTRY).unwrap();
    let names: Vec<&str> = manifest.sections.iter().map(|s| s.name.as_str()).collect();
    assert!(
        names.contains(&"stock.places") && names.contains(&"accounts"),
        "{names:?}"
    );
    let places = manifest
        .sections
        .iter()
        .find(|s| s.name == "stock.places")
        .unwrap();
    assert_eq!(places.entries.len(), 2);
    // under a module, still a list of entries
    let faults = Manifest::parse(&format!("{COUNTRY}\n[stock]\nnote = \"x\"\n")).unwrap_err();
    assert!(
        faults
            .iter()
            .any(|f| f.section == "stock.note" && f.what.contains("[[stock.note]]")),
        "{faults:#?}"
    );
}

/// The header may name a module: only a domain pack does, and its code is the module's name.
#[test]
fn only_a_module_s_domain_pack_names_it() {
    let manifest = Manifest::parse(STOCK_PACK).unwrap();
    assert_eq!(manifest.header.module.as_deref(), Some("stock"));
    assert_eq!(Manifest::parse(COUNTRY).unwrap().header.module, None);
    for wrong in [
        STOCK_PACK.replace("module = \"stock\"", "module = \"sales\""),
        STOCK_PACK.replace("kind = \"domain\"", "kind = \"country\""),
        STOCK_PACK.replace("module = \"stock\"", "module = 3"),
    ] {
        let faults = Manifest::parse(&wrong).unwrap_err();
        assert!(
            faults
                .iter()
                .any(|f| f.section == "pack" && f.what.starts_with("module:")),
            "{wrong}: {faults:#?}"
        );
    }
}

/// `pack.no-module`: a domain pack of a module this program does not carry is refused, naming it.
#[test]
fn a_domain_pack_of_a_module_not_carried_is_refused() {
    let faults = plan(STOCK_PACK, &Installed::default(), &Sections::core()).unwrap_err();
    assert_eq!(faults.len(), 1, "{faults:#?}");
    assert!(
        faults[0].what.contains("pack.no-module") && faults[0].what.contains("module stock"),
        "{faults:#?}"
    );
    let planned = plan(STOCK_PACK, &Installed::default(), &with_stock()).unwrap();
    assert!(planned.steps.is_empty() && planned.skipped.is_empty());
}

/// MOD-002: a module's sections load only where the module is installed; elsewhere they are skipped, and the plan says
/// so, one line per module. The core's load either way.
#[test]
fn mod_002_a_module_s_sections_load_only_where_it_is_installed() {
    let skipped = plan(COUNTRY, &Installed::default(), &with_stock()).unwrap();
    assert_eq!(codes(&skipped), ["account GST-OUT"]);
    assert_eq!(
        skipped.skipped,
        ["skipped: stock is not installed here (2 places)"]
    );

    let loaded = plan(COUNTRY, &stock_installed(), &with_stock()).unwrap();
    assert_eq!(
        codes(&loaded),
        ["account GST-OUT", "place SHOP", "place BACK"]
    );
    assert!(loaded.skipped.is_empty());
    assert_eq!(loaded.steps[1].key, "pack:ref-sg@1.0:place:SHOP");
    assert_eq!(loaded.steps[1].command, "account.add");

    // required by the pack: loaded, as the requirement makes it installed first
    let requiring = COUNTRY.replace(
        "publisher = \"TensorQuay\"\n",
        "publisher = \"TensorQuay\"\nrequires = [{ code = \"stock\", version = \"1.x\" }]\n",
    );
    let loaded = plan(&requiring, &stock_installed(), &with_stock()).unwrap();
    assert_eq!(codes(&loaded).len(), 3);

    // a module this program does not carry is not installed either: skipped, not a fault
    let core_only = plan(COUNTRY, &Installed::default(), &Sections::core()).unwrap();
    assert_eq!(codes(&core_only), ["account GST-OUT"]);
    assert_eq!(
        core_only.skipped,
        ["skipped: stock is not installed here (2 of stock.places)"]
    );

    // a section the module does not have is a fault, naming the sections there are
    let wrong = COUNTRY.replace("[[stock.places]]", "[[stock.shelves]]");
    let faults = plan(&wrong, &stock_installed(), &with_stock()).unwrap_err();
    assert!(
        faults
            .iter()
            .any(|f| f.section == "stock.shelves" && f.what.contains("stock.places")),
        "{faults:#?}"
    );
}

/// The faults of a module's entry name its section as the manifest files it.
#[test]
fn a_module_s_fault_names_its_section_as_filed() {
    let wrong = COUNTRY.replace(
        "kind = \"quantity\"\n\n[[stock.places]]\ncode = \"BACK\"",
        "kind = \"nonesuch\"\n\n[[stock.places]]\ncode = \"BACK\"",
    );
    let faults = plan(&wrong, &stock_installed(), &with_stock()).unwrap_err();
    assert!(
        faults
            .iter()
            .any(|f| f.section == "stock.places" && f.entry == "SHOP"),
        "{faults:#?}"
    );
}
