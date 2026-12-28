//! The installer's five new sections at the plan, without the database (milestone M8, task 3; design
//! `m8-shop-track.md`, section 20). Written before the code.
//!
//! `numbering` (a document type's whole definition: `doctype.define`), `link_kinds` (`linkkind.define`), `tax_codes`
//! (`taxcode.define`), `templates` (`template.define`) and `settings` (`setting.define`). The plan orders them by what
//! each reads, refuses a template's unknown field, and keeps a pack's settings off the set-up's answers.

use ledger_services::packs::{Fault, Installed, Manifest, Plan};

fn plan(text: &str) -> Result<Plan, Vec<Fault>> {
    let manifest = Manifest::parse(text)?;
    Plan::for_install(
        &manifest,
        &Installed::default(),
        &ledger_gate::registry(),
        &ledger_gate::packs::Sections::core(),
    )
}

fn faults(text: &str) -> Vec<Fault> {
    match plan(text) {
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

const HEADER: &str = r#"
[pack]
code = "ref-sections"
kind = "domain"
version = "1.0"
publisher = "TensorQuay"
"#;

/// The five sections, written in the reverse of the order they must run in.
const ALL_FIVE: &str = r#"
[[settings]]
code = "stock.inventory_account"
label = "Stock is valued in"
shape = "account:money"
default = "INVENTORY"

[[templates]]
code = "receipt"
doc_types = ["stock_receipt"]
condition = "true"
order = 1
title = "Goods received"
header = ["number", "date"]
columns = ["description", "quantity", "line_total"]
totals = ["before_tax", "tax_by_rate", "total"]

[[tax_codes]]
code = "SR"
name = "Standard-rated supply"
applies_to = "sale"
rate_table = "gst"
rate_keys = { band = "standard" }
rate_value = "rate"

[[link_kinds]]
kind = "return_of"
from = "stock_return"
to = "stock_receipt"

[[numbering]]
doc_type = "stock_return"
prefix = "RT-"
first = "posted"

[[numbering]]
doc_type = "stock_receipt"
prefix = "GR-"
first = "posted"
moves = [{ from = "posted", to = "reversed", by_kernel = true }]

[[rate_rows]]
table = "gst"
keys = { band = "standard" }
values = { rate = "9" }
valid_from = "2024-01-01"

[[rate_tables]]
code = "gst"
name = "GST"
keys = { band = "text" }
values = { rate = "number" }

[[accounts]]
code = "INVENTORY"
name = "Inventory"
kind = "money"
currency = "SGD"
"#;

fn pack(body: &str) -> String {
    format!("{HEADER}{body}")
}

/// 20.2: each section is its installer command; a link kind runs after both its types, a tax code after its rate
/// rows, a template after its types, a setting after the account it names. The steps' kinds and codes.
#[test]
fn sections_in_plan_order() {
    let plan = plan(&pack(ALL_FIVE)).unwrap_or_else(|faults| panic!("{faults:#?}"));
    let at = |kind: &str, code: &str| {
        plan.steps
            .iter()
            .position(|step| step.kind == kind && step.code == code)
            .unwrap_or_else(|| panic!("no step {kind} {code} in {:#?}", plan.steps))
    };
    let command = |kind: &str| {
        plan.steps
            .iter()
            .find(|step| step.kind == kind)
            .map(|step| step.command.clone())
            .unwrap()
    };
    assert_eq!(command("doc_type"), "doctype.define");
    assert_eq!(command("link_kind"), "linkkind.define");
    assert_eq!(command("tax_code"), "taxcode.define");
    assert_eq!(command("template"), "template.define");
    assert_eq!(command("setting"), "setting.define");
    let link = at("link_kind", "return_of/stock_return/stock_receipt");
    assert!(at("doc_type", "stock_receipt") < link);
    assert!(at("doc_type", "stock_return") < link);
    assert!(at("rate_row", "gst/band=standard/2024-01-01") < at("tax_code", "SR"));
    assert!(at("doc_type", "stock_receipt") < at("template", "receipt"));
    assert!(at("account", "INVENTORY") < at("setting", "stock.inventory_account"));
}

/// 20.2.4: a template names only fields the core knows; `cost` is not one. Refused at the plan, naming it.
#[test]
fn template_names_only_known_fields() {
    let text = pack(&ALL_FIVE.replace(
        r#"columns = ["description", "quantity", "line_total"]"#,
        r#"columns = ["description", "cost"]"#,
    ));
    has(&faults(&text), "templates", "receipt", &["cost"]);
}

/// Answer 4: the prefix `business.` is the core's: a pack's `business.vat` is refused at the plan, naming it.
#[test]
fn a_pack_cannot_define_a_business_setting() {
    let text = pack(&format!(
        "{ALL_FIVE}\n[[settings]]\ncode = \"business.vat\"\nlabel = \"VAT\"\nshape = \"text\"\n"
    ));
    has(
        &faults(&text),
        "settings",
        "business.vat",
        &["business.vat", "business."],
    );
}

/// Answer 4: a pack's setting may not repeat a set-up answer under another name, wherever the pack puts it.
#[test]
fn a_pack_cannot_repeat_a_setup_answer() {
    let text = pack(&format!(
        "{ALL_FIVE}\n[[settings]]\ncode = \"stock.currency\"\nlabel = \"Currency\"\nshape = \"text\"\n\
         \n[[settings]]\ncode = \"timezone\"\nlabel = \"Time zone\"\nshape = \"text\"\n"
    ));
    let found = faults(&text);
    has(&found, "settings", "stock.currency", &["currency"]);
    has(&found, "settings", "timezone", &["time zone"]);
}

const A_RETURN: &str = r#"
[[tax_returns]]
code = "vat"
name = "Tax return"
tax_name = "VAT"
currency = "SGD"
left_out = []
lines = [
  { box = "1", words = "Sold", side = "sale", take = "value", codes = ["SR"] },
  { box = "2", words = "All", sum_of = ["1"] },
]
"#;

/// A tax return (M8, task 7a) runs after the codes its lines name; a code nobody has, in a line or left out, is refused at the plan, and
/// so is a return that doesn't hold together.
#[test]
fn a_tax_return_is_checked_at_the_plan() {
    let made = plan(&pack(&format!("{A_RETURN}{ALL_FIVE}"))).unwrap_or_else(|f| panic!("{f:#?}"));
    let at = |kind: &str| {
        made.steps
            .iter()
            .position(|step| step.kind == kind)
            .unwrap()
    };
    assert!(at("tax_code") < at("tax_return"));
    assert_eq!(made.steps[at("tax_return")].command, "taxreturn.define");
    for (from, to, words) in [
        (r#"codes = ["SR"]"#, r#"codes = ["SR", "QQ"]"#, "QQ"),
        ("left_out = []", r#"left_out = ["QX"]"#, "QX"),
        ("left_out = []", r#"left_out = ["SR"]"#, "SR is in box 1"),
        (r#"sum_of = ["1"]"#, r#"sum_of = ["3"]"#, "adds box 3"),
    ] {
        let text = pack(&format!("{ALL_FIVE}{}", A_RETURN.replace(from, to)));
        has(&faults(&text), "tax_returns", "vat", &[words]);
    }
}
