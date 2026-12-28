//! The installer's five new sections (milestone M8, task 3; design `m8-shop-track.md`, section 20; migration 0061).
//!
//! Each section's entry is one command the installer runs as a step of its pack, and each kind has the command that
//! retires it when the pack is removed or an upgrade drops it. The business's own: `setting.set`, and the reads
//! `setting.get` and `setting.list`. `document.render` chooses a template (in `reads`).

use super::reads::Read;
use super::*;

/// The installer's commands are configuration; only the installer may run them (`packs::INSTALLER_ONLY`).
const GROUP: &str = "configuration";
/// A business's settings: the owner's (`group:*`) and the managers' by default (0061).
const SETTINGS: &str = "settings";
const SETTINGS_READ: &str = "master-data-read";

pub(super) fn doctype_define() -> Call {
    Call::new(
        info_doctype_define,
        GROUP,
        "select kernel.define_doc_type($1)",
    )
}

pub(super) fn doctype_retire() -> Call {
    Call::new(
        info_doctype_retire,
        GROUP,
        "select kernel.retire_doc_type($1)",
    )
}

pub(super) fn linkkind_define() -> Call {
    Call::new(
        info_linkkind_define,
        GROUP,
        "select kernel.define_link_kind($1)",
    )
}

pub(super) fn linkkind_retire() -> Call {
    Call::new(
        info_linkkind_retire,
        GROUP,
        "select kernel.retire_link_kind($1)",
    )
}

pub(super) fn taxcode_define() -> Call {
    Call::new(
        info_taxcode_define,
        GROUP,
        "select kernel.define_tax_code($1)",
    )
}

pub(super) fn taxcode_retire() -> Call {
    Call::new(
        info_taxcode_retire,
        GROUP,
        "select kernel.retire_tax_code($1)",
    )
}

/// A template's names are the core's or a module's, and its condition is true or false over a document: checked here, in words,
/// before the database stores it.
fn template_checked(request: &CommandRequest, catalogue: &super::Catalogue) -> Result<(), String> {
    let inputs = Value::Object(request.inputs.clone());
    let code = inputs["code"].as_str().unwrap_or("template");
    if let Some(first) =
        ledger_control::templates::unknown_names(&inputs, catalogue.printed()).first()
    {
        return Err(format!("template {code}: {first}"));
    }
    if let Some(condition) = inputs["condition"].as_str() {
        ledger_control::templates::check_condition(condition)
            .map_err(|why| format!("template {code}: condition: {why}"))?;
    }
    Ok(())
}

pub(super) fn template_define() -> Call {
    Call::new(
        info_template_define,
        GROUP,
        "select control.define_template($1)",
    )
    .checked_against(template_checked)
}

pub(super) fn template_retire() -> Call {
    Call::new(
        info_template_retire,
        GROUP,
        "select control.retire_template($1)",
    )
}

pub(super) fn setting_define() -> Call {
    Call::new(
        info_setting_define,
        GROUP,
        "select control.define_setting_of_profile($1)",
    )
}

pub(super) fn setting_retire() -> Call {
    Call::new(
        info_setting_retire,
        GROUP,
        "select control.retire_setting($1)",
    )
}

pub(super) fn setting_set() -> Call {
    Call::new(info_setting_set, SETTINGS, "select control.set_setting($1)")
}

/// `setting.unset` (M8): the business's value taken back, from a day on.
pub(super) fn setting_unset() -> Call {
    Call::new(
        info_setting_unset,
        SETTINGS,
        "select control.unset_setting($1)",
    )
}

/// `setting.get`: a setting's value on a day (today in the business's time zone when not given), or its default.
pub(super) fn setting_get() -> Read {
    Read::new(
        info_setting_get,
        SETTINGS_READ,
        |gate, principal, inputs| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                let found: Option<Value> = sqlx::query_scalar(
                    "select control.setting_on($1, coalesce($2::date, \
                   (select (now() at time zone b.time_zone)::date from foundation.business b \
                     where b.id = current_setting('ledger.business_id')::uuid)))",
                )
                .bind(
                    inputs
                        .get("code")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                )
                .bind(inputs.get("on").and_then(Value::as_str))
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?;
                found.ok_or_else(|| {
                    ErrorBody::new(
                        ledger_api::ErrorCode::Invalid,
                        format!(
                            "there is no setting {}",
                            inputs
                                .get("code")
                                .and_then(Value::as_str)
                                .unwrap_or("(none)")
                        ),
                    )
                })
            })
        },
    )
}

/// `setting.list`: every setting of the business with its value today, and the settings epoch: a cache of settings
/// reads them again when the epoch has moved.
pub(super) fn setting_list() -> Read {
    Read::new(info_setting_list, SETTINGS_READ, |gate, principal, _| {
        Box::pin(async move {
            let mut tx = gate.session(principal).await?;
            let answer: Value = sqlx::query_scalar(
                "select jsonb_build_object('settings', coalesce((select jsonb_agg(control.setting_on(s.code, \
                   (select (now() at time zone b.time_zone)::date from foundation.business b where b.id = s.business_id)) \
                   order by s.code) from control.setting_def s \
                   where s.business_id = current_setting('ledger.business_id')::uuid and s.retired_on is null), '[]'), \
                   'epoch', coalesce((select e.value from control.setting_epoch e \
                   where e.business_id = current_setting('ledger.business_id')::uuid), 0))",
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
            Ok(answer)
        })
    })
}

fn info_doctype_define() -> CommandInfo {
    CommandInfo {
        name: "doctype.define".into(),
        summary: "The installer's: a document type's whole definition, its prefix, the status it starts in and its moves; its counter goes on".into(),
        inputs: vec![
            code("doc_type", true, "The type: lower-case letters, digits and underscores"),
            code("prefix", true, "Its numbers' prefix, such as GR-"),
            code("first", false, "The status a new document starts in; posted when not given"),
            InputSpec::new("moves", InputKind::Records, false, "Its moves; none when not given").fields(vec![
                code("from", true, "The status it moves from"),
                code("to", true, "The status it moves to"),
                InputSpec::new("by_kernel", InputKind::Flag, false, "Only the kernel's own functions make it"),
            ]),
        ],
    }
}

fn info_doctype_retire() -> CommandInfo {
    CommandInfo {
        name: "doctype.retire".into(),
        summary:
            "The installer's: a pack's document type goes, refused while a document of it exists"
                .into(),
        inputs: vec![code("doc_type", true, "The type")],
    }
}

fn info_linkkind_define() -> CommandInfo {
    CommandInfo {
        name: "linkkind.define".into(),
        summary:
            "The installer's: a kind of link the business allows from one document type to another"
                .into(),
        inputs: vec![
            code("kind", true, "The link's kind, such as return_of"),
            code("from", true, "The type a link starts at"),
            code("to", true, "The type it points to"),
        ],
    }
}

fn info_linkkind_retire() -> CommandInfo {
    CommandInfo {
        name: "linkkind.retire".into(),
        summary: "The installer's: a link kind goes, refused while a link of it exists".into(),
        inputs: vec![
            code("kind", true, "The link's kind"),
            code("from", true, "Its from type"),
            code("to", true, "Its to type"),
        ],
    }
}

fn info_taxcode_define() -> CommandInfo {
    CommandInfo {
        name: "taxcode.define".into(),
        summary:
            "The installer's: a tax code, its rate read from a rate table on a document's date"
                .into(),
        inputs: vec![
            code("code", true, "The code, such as SR"),
            text("name", true, "What it is, in words"),
            InputSpec::new(
                "applies_to",
                InputKind::Choice,
                false,
                "Sales, purchases or both; sale when not given",
            )
            .choices(&["sale", "purchase", "both"]),
            code(
                "rate_table",
                false,
                "The rate table its rate is read from; none: no tax",
            ),
            InputSpec::new(
                "rate_keys",
                InputKind::Pairs,
                false,
                "The table's keys for its row, by name",
            ),
            code(
                "rate_value",
                false,
                "The table's value that is the rate; rate when not given",
            ),
            InputSpec::new(
                "claimable",
                InputKind::Flag,
                false,
                "Purchases: the tax is input tax; false, it is part of the cost",
            ),
        ],
    }
}

fn info_taxcode_retire() -> CommandInfo {
    CommandInfo {
        name: "taxcode.retire".into(),
        summary: "The installer's: a tax code goes, refused while a document's line carries it"
            .into(),
        inputs: vec![code("code", true, "The code")],
    }
}

fn info_template_define() -> CommandInfo {
    CommandInfo {
        name: "template.define".into(),
        summary: "The installer's: a document template as data, its names from the core's lists; the first whose condition holds is used".into(),
        inputs: vec![
            code("code", true, "The template's code"),
            InputSpec::new("doc_types", InputKind::Codes, true, "The document types it serves"),
            text("condition", false, "An expression over the document (total_with_tax, tax, before_tax, date, ...); true when not given"),
            InputSpec::new("order", InputKind::Integer, false, "Its place: the first whose condition holds is used"),
            text("title", true, "Its title"),
            InputSpec::new("header", InputKind::Texts, false, "The header's fields, in order"),
            InputSpec::new("columns", InputKind::Texts, false, "The lines' columns, in order"),
            InputSpec::new("totals", InputKind::Texts, false, "The totals, in order"),
            InputSpec::new("text", InputKind::Texts, false, "Fixed lines of text at its foot"),
            InputSpec::new("requires", InputKind::Texts, false, "Those of its header it is never drawn without; a customer's where it names one"),
            text("tax_name", false, "What the tax is called on it, such as GST; Tax when not given"),
        ],
    }
}

fn info_template_retire() -> CommandInfo {
    CommandInfo {
        name: "template.retire".into(),
        summary: "The installer's: a template goes (it holds no record)".into(),
        inputs: vec![code("code", true, "The template's code")],
    }
}

fn info_setting_define() -> CommandInfo {
    CommandInfo {
        name: "setting.define".into(),
        summary: "The installer's: a setting, its shape and default; a business's own value stays through an upgrade".into(),
        inputs: vec![
            code("code", true, "The setting's code, such as stock.inventory_account"),
            text("label", true, "What it is, in words"),
            text("shape", true, "text, flag, date, amount, location, choice:<a|b> or account:<kind>"),
            text("default", false, "Its value until the business sets one"),
            InputSpec::new("from_a_date", InputKind::Flag, false, "A change takes effect from a date, never backwards"),
            InputSpec::new("until_used", InputKind::Flag, false, "With from_a_date: from a past date too, while no paper with tax stands on it or after it"),
            InputSpec::new("in_profile", InputKind::Flag, false, "Whether its value goes into a profile; not given: a text and one that changes from a date do not"),
        ],
    }
}

fn info_setting_retire() -> CommandInfo {
    CommandInfo {
        name: "setting.retire".into(),
        summary:
            "The installer's: a setting goes, refused while the business has set its own value"
                .into(),
        inputs: vec![code("code", true, "The setting's code")],
    }
}

fn info_setting_set() -> CommandInfo {
    CommandInfo {
        name: "setting.set".into(),
        summary: "Set a setting's value: checked against its shape; one that changes from a date takes valid_from, never before today. What it is already on that day, with nothing set after it, is no change; for a day to come only when it was said for that very day".into(),
        inputs: vec![
            code("code", true, "The setting's code"),
            text("value", true, "Its value"),
            InputSpec::new("valid_from", InputKind::Date, false, "The first day it holds; required when the setting changes from a date"),
        ],
    }
}

fn info_setting_unset() -> CommandInfo {
    CommandInfo {
        name: "setting.unset".into(),
        summary: "Take a setting's value back, from today or a later day on: its default holds again, and a pack that brought it can go".into(),
        inputs: vec![
            code("code", true, "The setting's code"),
            InputSpec::new("valid_from", InputKind::Date, false, "The first day without it, never before today; required when the setting changes from a date"),
        ],
    }
}

fn info_setting_get() -> CommandInfo {
    CommandInfo {
        name: "setting.get".into(),
        summary: "A setting's value on a day, or its default".into(),
        inputs: vec![
            code("code", true, "The setting's code"),
            InputSpec::new(
                "on",
                InputKind::Date,
                false,
                "The day; today when not given",
            ),
        ],
    }
}

fn info_setting_list() -> CommandInfo {
    CommandInfo {
        name: "setting.list".into(),
        summary: "Every setting of the business, with its value today, and the settings epoch"
            .into(),
        inputs: vec![],
    }
}
