//! The commands of master data (group `master-data`): accounts, items and their variants, parties, outside ids. Each
//! is one call of a kernel function (milestones M1 and M2).

use super::*;

/// The group a permission may name instead of each command.
const GROUP: &str = "master-data";

pub(super) fn account_add() -> Call {
    Call::new(info_account_add, GROUP, "select kernel.add_account($1)")
        .checked(values_stock_checked)
        // the example's kind is money, which needs one
        .showing(&["currency"])
}

/// Task 2b's flag, in words before the kernel's check (0059): only a money account values stock, against a cost
/// account, and a cost account goes only with the flag.
fn values_stock_checked(request: &CommandRequest) -> Result<(), String> {
    let inputs = &request.inputs;
    let code = inputs
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or("the account");
    let flag = inputs
        .get("values_stock")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let kind = inputs
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let cost = inputs.get("cost_account");
    if flag && kind != "money" {
        return Err(format!(
            "account {code}: only a money account values stock; this is a {kind} account"
        ));
    }
    if flag && cost.is_none() {
        return Err(format!(
            "account {code}: values_stock needs cost_account, the money account its cost goes to"
        ));
    }
    if !flag && cost.is_some() {
        return Err(format!(
            "account {code}: cost_account goes with values_stock"
        ));
    }
    Ok(())
}

pub(super) fn item_add() -> Call {
    Call::new(info_item_add, GROUP, "select kernel.add_item($1)").dating(super::Dates::Record)
}

pub(super) fn item_update() -> Call {
    Call::new(
        info_item_update,
        GROUP,
        "select kernel.update_record('item', $1)",
    )
    .reading(|inputs| the_record("item", inputs))
    .dating(super::Dates::Record)
}

pub(super) fn variant_add() -> Call {
    Call::new(info_variant_add, GROUP, "select kernel.add_variants($1)")
}

pub(super) fn variant_close() -> Call {
    Call::new(
        info_variant_close,
        GROUP,
        "select kernel.close_variant($1::jsonb ->> 'sku')",
    )
}

pub(super) fn externalid_map() -> Call {
    Call::new(
        info_externalid_map,
        GROUP,
        "select kernel.answer_external_id($1)",
    )
    .knowing((REPLACES, replaces))
}

/// Whether an answer that somebody gave gives way (M8): from then on every file is read by the new one.
const REPLACES: Fact = Fact {
    name: "replaces_answer",
    is: "1 where what the id was mapped to gives way to another record, as asked with replace; else 0",
    says: "it takes the place of an answer that is there already",
    warns: None,
    class: None,
};

fn replaces<'a>(_step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Value> {
    let asked = inputs["replace"] == true;
    Box::pin(async move { Ok(json!({REPLACES.name: if asked { "1" } else { "0" }})) })
}

pub(super) fn party_add() -> Call {
    Call::new(
        info_party_add,
        GROUP,
        "select kernel.add_record('party', $1)",
    )
    .keeping(without_personal)
    .warning(an_employee)
    .dating(super::Dates::Record)
}

pub(super) fn party_update() -> Call {
    Call::new(
        info_party_update,
        GROUP,
        "select kernel.update_record('party', $1)",
    )
    .keeping(without_personal)
    .reading(|inputs| the_record("party", inputs))
    .dating(super::Dates::Record)
}

/// A party with the role `employee`: its phone and e-mail are read by every role that serves customers, as a customer's
/// are, until the People module gives employees a sight of their own (M8).
fn an_employee(inputs: &Value, _catalogue: &super::Catalogue) -> Option<Value> {
    inputs["roles"]
        .as_array()?
        .iter()
        .any(|role| role == "employee")
        .then(|| {
            json!({
                "warning": "party.employee-is-not-private",
                "message": "don't keep employees' personal data here yet (a phone number, an address, leave, pay): \
                            every role that serves customers can read it",
            })
        })
}

/// The record a new version is of, for the state token.
fn the_record(kind: &str, inputs: &Value) -> ReadSet {
    let mut reads = ReadSet::default();
    if let Some(code) = inputs["code"].as_str() {
        reads.record(kind, code);
    }
    reads
}

pub(super) fn party_merge() -> Call {
    Call::new(info_party_merge, GROUP, "select kernel.merge_party($1)")
}

/// The inputs an event keeps: personal values (a party's name, phone and email) are left out; the record's id and
/// which personal fields were given are kept instead (EVT-005).
fn without_personal(inputs: &Value, result: &Value) -> Value {
    let mut kept = inputs.clone();
    let mut given = Vec::new();
    if let Some(map) = kept.as_object_mut() {
        for field in ["name", "phone", "email"] {
            if map.remove(field).is_some() {
                given.push(field);
            }
        }
        map.insert("party_id".into(), result["id"].clone());
        map.insert("personal_fields_given".into(), json!(given));
    }
    kept
}

fn info_account_add() -> CommandInfo {
    CommandInfo {
        name: "account.add".into(),
        summary: "Add an account: a place that holds money or things".into(),
        inputs: vec![
            code("code", true, "The account's code, unique whatever its case"),
            text("name", true, "The account's name"),
            InputSpec::new("kind", InputKind::Choice, true, "What it holds")
                .choices(&["money", "quantity", "boundary"]),
            code(
                "currency",
                false,
                "For a money account: its currency, three letters",
            ),
            InputSpec::new(
                "allow_negative",
                InputKind::Flag,
                false,
                "Whether it may go below zero",
            ),
            code(
                "unit",
                false,
                "For a location (a quantity account): its unit; the root when not given",
            ),
            InputSpec::new(
                "values_stock",
                InputKind::Flag,
                false,
                "For a money account: it values stock, by variant (task 2b)",
            ),
            code(
                "cost_account",
                false,
                "With values_stock: the money account a sale's cost goes to",
            ),
        ],
    }
}

/// What is said of a variant, alone or in a list.
fn variant_fields() -> Vec<InputSpec> {
    vec![
        code("sku", true, "The variant's SKU"),
        code("barcode", false, "Its barcode, used once in the business"),
        InputSpec::new(
            "attributes",
            InputKind::Pairs,
            false,
            "Such as size and colour",
        ),
        InputSpec::new(
            "known_as",
            InputKind::Pairs,
            false,
            "Its ids outside the business, by their source, as externalid.map maps them",
        ),
    ]
}

fn info_item_add() -> CommandInfo {
    CommandInfo {
        name: "item.add".into(),
        summary: "Add an item and the variants that are counted".into(),
        inputs: vec![
            code("code", true, "The item's code"),
            text("name", true, "The item's name"),
            code(
                "kind",
                false,
                "good, day, hour: data, not a kind of the kernel",
            ),
            InputSpec::new(
                "variants",
                InputKind::Records,
                true,
                "The variants, at least one",
            )
            .fields(variant_fields()),
            code("unit", false, "The unit it is counted in, such as pair"),
            InputSpec::new(
                "effective_at",
                InputKind::Time,
                false,
                "From when it holds; now when not given",
            ),
        ],
    }
}

fn info_item_update() -> CommandInfo {
    CommandInfo {
        name: "item.update".into(),
        summary: "A new version of an item: what is given replaces, what is not is kept".into(),
        inputs: vec![
            code("code", true, "The item's code"),
            text("name", false, "The item's name"),
            code("unit", false, "The unit it is counted in"),
            InputSpec::new(
                "effective_at",
                InputKind::Time,
                false,
                "From when it holds; now when not given",
            ),
        ],
    }
}

fn info_variant_add() -> CommandInfo {
    CommandInfo {
        name: "variant.add".into(),
        summary: "Add a variant to an item".into(),
        inputs: {
            let mut inputs = vec![code("item", true, "The item's code")];
            inputs.extend(variant_fields().into_iter().map(|mut field| {
                field.required = false;
                field
            }));
            inputs.push(
                InputSpec::new(
                    "variants",
                    InputKind::Records,
                    false,
                    "Several variants in place of one: all are added, or none",
                )
                .fields(variant_fields()),
            );
            inputs
        },
    }
}

fn info_variant_close() -> CommandInfo {
    CommandInfo {
        name: "variant.close".into(),
        summary: "Close a variant that holds nothing: no new entry may name it".into(),
        inputs: vec![code("sku", true, "The variant's SKU")],
    }
}

fn info_externalid_map() -> CommandInfo {
    CommandInfo {
        name: "externalid.map".into(),
        summary: "Map an id from outside the business to one record, once".into(),
        inputs: vec![
            code("source", true, "Where the id comes from"),
            text("external_id", true, "The id there"),
            InputSpec::new("type", InputKind::Choice, true, "The kind of record")
                .choices(&["variant", "item", "party", "account"]),
            code("code", true, "The record's code or SKU"),
            InputSpec::new(
                "replace",
                InputKind::Flag,
                false,
                "Whether it takes the place of what the id was mapped to: a wrong answer put right. What was booked stays",
            ),
        ],
    }
}

fn info_party_add() -> CommandInfo {
    CommandInfo {
        name: "party.add".into(),
        summary: "Add a party: a person or an organisation the business deals with".into(),
        inputs: vec![
            code("code", true, "The party's code"),
            InputSpec::new(
                "kind",
                InputKind::Choice,
                true,
                "A person or an organisation",
            )
            .choices(&["person", "organisation"]),
            text(
                "name",
                true,
                "The name (personal: kept only in the party's versions)",
            ),
            InputSpec::new(
                "roles",
                InputKind::Codes,
                true,
                "Its roles, such as customer or supplier",
            ),
            text("phone", false, "A phone number (personal)"),
            text("email", false, "An email address (personal)"),
            InputSpec::new(
                "effective_at",
                InputKind::Time,
                false,
                "From when it holds; now when not given",
            ),
        ],
    }
}

fn info_party_update() -> CommandInfo {
    CommandInfo {
        name: "party.update".into(),
        summary: "A new version of a party: what is given replaces, what is not is kept".into(),
        inputs: vec![
            code("code", true, "The party's code"),
            text("name", false, "The name (personal)"),
            text("phone", false, "A phone number (personal)"),
            text("email", false, "An email address (personal)"),
            InputSpec::new(
                "effective_at",
                InputKind::Time,
                false,
                "From when it holds; now when not given",
            ),
        ],
    }
}

fn info_party_merge() -> CommandInfo {
    CommandInfo {
        name: "party.merge".into(),
        summary: "Merge two parties who are one: what the duplicate holds moves to the survivor"
            .into(),
        inputs: vec![
            code("survivor", true, "The party that remains"),
            code(
                "duplicate",
                true,
                "The party merged into it; its code leads to the survivor",
            ),
        ],
    }
}
