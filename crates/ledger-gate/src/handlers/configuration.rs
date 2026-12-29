//! The commands of configuration (group `configuration`): the organisation tree and the dimensions (milestone M3,
//! tasks 1 and 2).

use super::*;

/// The group a permission may name instead of each command.
const GROUP: &str = "configuration";

/// A command on the tree lands in the units it names (and the root, for a new unit with no parent): those must be
/// within reach, as for any write (M3, task 5).
fn on_the_tree(info: fn() -> CommandInfo, sql: &'static str, root_without_parent: bool) -> Call {
    Call::new(info, GROUP, sql).lands_on(Landing::NamedUnits {
        root_without_parent,
    })
}

pub(super) fn unit_add() -> Call {
    on_the_tree(info_unit_add, "select kernel.add_unit($1)", true)
}

pub(super) fn unit_update() -> Call {
    on_the_tree(info_unit_update, "select kernel.update_unit($1)", false)
}

pub(super) fn unit_move() -> Call {
    on_the_tree(info_unit_move, "select kernel.move_unit($1)", false)
}

pub(super) fn unit_close() -> Call {
    on_the_tree(info_unit_close, "select kernel.close_unit($1)", false)
}

pub(super) fn unit_open() -> Call {
    on_the_tree(info_unit_open, "select kernel.open_unit($1)", false)
}

pub(super) fn dimension_define() -> Call {
    Call::new(
        info_dimension_define,
        GROUP,
        "select kernel.define_dimension($1)",
    )
}

pub(super) fn dimension_retire() -> Call {
    Call::new(
        info_dimension_retire,
        GROUP,
        "select kernel.retire_dimension($1)",
    )
}

pub(super) fn dimvalue_add() -> Call {
    Call::new(
        info_dimvalue_add,
        GROUP,
        "select kernel.add_dimension_value($1)",
    )
}

pub(super) fn dimvalue_update() -> Call {
    Call::new(
        info_dimvalue_update,
        GROUP,
        "select kernel.update_dimension_value($1)",
    )
}

/// `rule.set`: a rule of the business, or a new version of one (M4, task 4). What it applies to must be known.
pub(super) fn rule_set() -> Call {
    Call::new(info_rule_set, GROUP, "select control.set_any_rule($1)")
        .checked_against(a_rule_that_checks)
        .warning(a_rule_on_its_own_follow_up)
        .saying(what_a_bound_holds_for)
        .showing(&["condition"])
}

/// The commands a rule's bound on an amount holds for: those of what it applies to that move money (M8).
fn bound_holds_for(inputs: &Value, catalogue: &super::Catalogue) -> Option<Vec<String>> {
    let applies = inputs["applies_to"].as_str()?;
    (inputs["fact"] == "amount_minor").then(|| {
        catalogue.moving(|name, group| ledger_control::rules::applies_to(applies, name, group))
    })
}

fn what_a_bound_holds_for(
    inputs: &Value,
    catalogue: &super::Catalogue,
) -> Option<(&'static str, Value)> {
    bound_holds_for(inputs, catalogue).map(|on| ("amount_bound_on", json!(on)))
}

/// A follow-up rule that its own follow-up matches (M8): it runs once in a chain, which may not be what was meant.
fn a_rule_on_its_own_follow_up(inputs: &Value, catalogue: &super::Catalogue) -> Option<Value> {
    let follows = inputs["follow_command"].as_str()?;
    let applies = inputs["applies_to"].as_str()?;
    let group = catalogue.group(follows);
    ledger_control::rules::applies_to(applies, follows, group).then(|| {
        json!({
            "warning": "rule.matches-its-own-follow-up",
            "message": format!(
                "{} applies to {applies}, and so to its own follow-up {follows}: it is asked once in a chain, and not \
                 again for the follow-up itself",
                inputs["code"].as_str().unwrap_or("the rule")
            ),
        })
    })
}

/// `rule.install`: a rule in a pack's layer (M7, task 2). The installer's own: `rule.set`'s inputs, with the layer of
/// the pack that brings it.
pub(super) fn rule_install() -> Call {
    Call::new(
        info_rule_install,
        GROUP,
        "select control.install_pack_rule($1)",
    )
    .checked_against(a_rule_that_checks)
    .warning(a_rule_on_its_own_follow_up)
    .saying(what_a_bound_holds_for)
    .showing(&["condition"])
}

fn info_rule_install() -> CommandInfo {
    let mut info = info_rule_set();
    info.name = "rule.install".into();
    info.summary =
        "Install a rule of a pack's layer: module, country or trade (the installer's own command)"
            .into();
    for input in &mut info.inputs {
        if input.name == "layer" {
            *input = InputSpec::new("layer", InputKind::Choice, true, "The pack's layer")
                .choices(&["module", "country", "trade"]);
        }
    }
    info
}

/// `pack.begin`: a pack's install begins (M7, task 2). The installer's own.
pub(super) fn pack_begin() -> Call {
    Call::new(
        info_pack_begin,
        GROUP,
        "select control.begin_reviewed_pack($1)",
    )
}

fn info_pack_begin() -> CommandInfo {
    CommandInfo {
        name: "pack.begin".into(),
        summary: "Begin a pack's install (the installer's own command: packs are installed with ledgerd pack)".into(),
        inputs: vec![
            code("code", true, "The pack's code"),
            InputSpec::new("kind", InputKind::Choice, true, "What it brings").choices(&["domain", "country", "trade"]),
            text("version", true, "Its version, major.minor"),
            text("digest", true, "The SHA-512 of its manifest, in hexadecimal"),
            InputSpec::new("requires", InputKind::Records, false, "The packs it requires").fields(vec![
                code("code", true, "A pack's code"),
                text("version", true, "1.x, or an exact version"),
            ]),
            InputSpec::new("review", InputKind::Records, false, "Who reviewed it, once: the day and what they looked at, as its file says").fields(vec![
                text("by", true, "The person, and their profession or body"),
                InputSpec::new("on", InputKind::Date, true, "The day"),
                text("scope", true, "What they looked at"),
            ]),
        ],
    }
}

/// `pack.finish`: every step of a pack's install is done (M7, task 2). The installer's own.
pub(super) fn pack_finish() -> Call {
    Call::new(info_pack_finish, GROUP, "select control.finish_pack($1)")
}

fn info_pack_finish() -> CommandInfo {
    CommandInfo {
        name: "pack.finish".into(),
        summary: "Finish a pack's install (the installer's own command)".into(),
        inputs: vec![
            code("code", true, "The pack's code"),
            InputSpec::new(
                "wider",
                InputKind::Records,
                false,
                "The permissions that stay wider than the pack's, as somebody here decided: a task each",
            )
            .fields(vec![
                code("role", true, "The role"),
                text("resource", true, "What it may use"),
                text("stands", true, "What it has, in words"),
                text("gives", true, "What the pack gives, in words"),
                text("sentence", true, "What the task says"),
            ]),
            InputSpec::new("still", InputKind::Texts, false, "Those that are as they were, and wider still: their task stays open"),
        ],
    }
}

/// `pack.retire`: a pack's removal begins (M7, task 4). The installer's own.
pub(super) fn pack_retire() -> Call {
    Call::new(info_pack_retire, GROUP, "select control.retire_pack($1)")
}

fn info_pack_retire() -> CommandInfo {
    CommandInfo {
        name: "pack.retire".into(),
        summary: "Begin a pack's removal (the installer's own command: packs are removed with ledgerd pack)".into(),
        inputs: vec![code("code", true, "The pack's code")],
    }
}

/// `pack.release`: an object of a kind with no retiring command is kept as it is, no longer the pack's (M7, task 4).
/// The installer's own.
pub(super) fn pack_release() -> Call {
    Call::new(
        info_pack_release,
        GROUP,
        "select control.release_pack_object($1)",
    )
}

fn info_pack_release() -> CommandInfo {
    CommandInfo {
        name: "pack.release".into(),
        summary:
            "Keep an object a pack made, no longer as the pack's (the installer's own command)"
                .into(),
        inputs: vec![
            code("code", true, "The pack's code"),
            text("kind", true, "The object's kind"),
            text("object", true, "The object's code within the pack"),
        ],
    }
}

/// `rule.uninstall`: a rule of a pack's layer retired (M7, task 4). The installer's own.
pub(super) fn rule_uninstall() -> Call {
    Call::new(
        info_rule_uninstall,
        GROUP,
        "select control.uninstall_pack_rule($1)",
    )
}

fn info_rule_uninstall() -> CommandInfo {
    CommandInfo {
        name: "rule.uninstall".into(),
        summary: "Retire a rule of a pack's layer (the installer's own command)".into(),
        inputs: vec![code("code", true, "The rule's code")],
    }
}

/// `rule.retire`: the live rule of a code ends.
/// `followup.close`: a follow-up the gate refused becomes refused, and a task opens for a person (M5, task 7). The
/// job runs it.
pub(super) fn followup_close() -> Call {
    Call::new(
        info_followup_close,
        GROUP,
        "select control.close_follow_up($1)",
    )
}

fn info_followup_close() -> CommandInfo {
    CommandInfo {
        name: "followup.close".into(),
        summary: "Close a refused follow-up and open a task for a person (the job runs it)".into(),
        inputs: vec![
            text("follow_up", true, "The follow-up's id"),
            text("why", true, "Why the gate refused it"),
        ],
    }
}

/// `reconcile.report`: the nightly reconciliation's differences, each opening a task unless one is open already (M6,
/// task 2). The job's command only: the gate refuses it to anyone else (rule `job.only`).
pub(super) fn reconcile_report() -> Call {
    Call::new(
        info_reconcile_report,
        GROUP,
        "select control.report_differences($1)",
    )
}

fn info_reconcile_report() -> CommandInfo {
    CommandInfo {
        name: "reconcile.report".into(),
        summary:
            "Report balances that differ from their entries, a task for each (the job runs it)"
                .into(),
        inputs: vec![
            InputSpec::new("differences", InputKind::Records, true, "What differs").fields(vec![
                code("account", true, "The account"),
                code("sku", false, "The variant, for a quantity"),
                text("currency", false, "The currency, for money"),
                code("party", false, "The party the balance is kept for"),
                text("figure", true, "posted or pending_out"),
                InputSpec::new("balance", InputKind::Decimal, true, "What the balance says"),
                InputSpec::new(
                    "lines",
                    InputKind::Decimal,
                    true,
                    "What its entries add up to",
                ),
                text("balance_words", true, "The balance, as a person reads it"),
                text(
                    "lines_words",
                    true,
                    "The entries' sum, as a person reads it",
                ),
            ]),
        ],
    }
}

/// `audit.checkpoint`: what the nightly verification of the chain found, recorded by its event; a break opens a task
/// (M6, task 2). The job's command only.
pub(super) fn audit_checkpoint() -> Call {
    Call::new(
        info_audit_checkpoint,
        GROUP,
        "select control.record_checkpoint($1)",
    )
}

fn info_audit_checkpoint() -> CommandInfo {
    CommandInfo {
        name: "audit.checkpoint".into(),
        summary: "Record the nightly verification of the chain (the job runs it)".into(),
        inputs: vec![
            InputSpec::new(
                "ok",
                InputKind::Flag,
                true,
                "Whether the whole chain verified",
            ),
            InputSpec::new(
                "events",
                InputKind::Integer,
                false,
                "How many events were verified",
            ),
            text("latest_hash", false, "The hash of the last event verified"),
            InputSpec::new("at", InputKind::Integer, false, "Where the chain breaks"),
            text("problem", false, "What is wrong there"),
            text(
                "table",
                false,
                "The table of a row that belongs to no event",
            ),
            text("row", false, "Which row it is"),
            InputSpec::new(
                "covered_from",
                InputKind::Integer,
                false,
                "The first event whose books the chain covers",
            ),
            text("note", false, "What the chain does not cover, in words"),
        ],
    }
}

pub(super) fn rule_retire() -> Call {
    Call::new(info_rule_retire, GROUP, "select control.retire_rule($1)")
}

/// A rule may apply to a command only if there is one of that name.
/// A rule of the expression kind is checked when it is saved, against the facts of what it applies to (M5, task 6); a
/// threshold needs its fact and its bound.
fn a_rule_that_checks(
    request: &CommandRequest,
    catalogue: &super::Catalogue,
) -> Result<(), String> {
    a_known_command(request, catalogue)?;
    // a bound where nothing moves would do nothing, and whoever set it would believe in it (M8)
    let given = Value::Object(request.inputs.clone());
    let applies = given["applies_to"].as_str().unwrap_or("*");
    let named = applies.split_once(':').map_or(applies, |(_, name)| name);
    let known = catalogue.registry().commands.iter().any(|one| {
        ledger_control::rules::applies_to(applies, &one.name, catalogue.group(&one.name))
    });
    if known && bound_holds_for(&given, catalogue).is_some_and(|on| on.is_empty()) {
        return Err(format!(
            "{named} moves no money: a bound on an amount does nothing there"
        ));
    }
    let given = |name: &str| request.inputs.get(name).and_then(Value::as_str);
    // the gate's own holds are decided by an agent's own person: a rule under their code would be too
    if let Some(code) = given("code").filter(|code| ledger_control::rules::GATES_OWN.contains(code))
    {
        return Err(format!("{code} is the gate's own: name the rule otherwise"));
    }
    // a follow-up runs a command of the catalogue (M5, task 7)
    if given("effect") == Some("follow-up") {
        match given("follow_command") {
            None => return Err("a follow-up names the command it runs: follow_command".into()),
            Some(unknown) if catalogue.command(unknown).is_none() => {
                return Err(format!("follow_command: there is no command {unknown}"));
            }
            Some(_) if given("condition").is_none() => {
                return Err(
                    "a follow-up is a rule of the expression kind: give its condition".into(),
                );
            }
            Some(_) => {}
        }
    }
    if let Some(words) = given("words") {
        ledger_control::rules::check_sentence(words)?;
    }
    match given("condition") {
        Some(condition) => ledger_control::expressions::check_condition(
            condition,
            given("applies_to").unwrap_or("*"),
            given("currency").map(str::to_uppercase).as_deref(),
            &catalogue.rule_commands(),
        )
        .map(|_| ())
        .map_err(|why| format!("condition: {why}")),
        None if given("fact").is_some() && request.inputs.get("over").is_some() => Ok(()),
        None => Err("a rule needs a condition, or a fact and the bound it is over".into()),
    }
}

fn a_known_command(request: &CommandRequest, catalogue: &super::Catalogue) -> Result<(), String> {
    match request
        .inputs
        .get("applies_to")
        .and_then(Value::as_str)
        .and_then(|a| a.strip_prefix("command:"))
    {
        Some(name) if catalogue.command(name).is_none() => {
            Err(format!("applies_to: there is no command {name}"))
        }
        _ => Ok(()),
    }
}

fn info_rule_set() -> CommandInfo {
    CommandInfo {
        name: "rule.set".into(),
        summary: "Set a rule of the business: over a bound, a command is refused, held for approval, or warned of".into(),
        inputs: vec![
            code("code", true, "The rule's code; setting it again makes a new version"),
            text("applies_to", true, "command:<name>, group:<name>, or * for every command"),
            InputSpec::new("effect", InputKind::Choice, true, "What happens when the rule holds")
                .choices(&["refuse", "approval", "warn", "follow-up"]),
            code(
                "follow_command",
                false,
                "For a follow-up: the command the job runs after the one the rule matched (M5)",
            ),
            InputSpec::new(
                "follow_inputs",
                InputKind::Pairs,
                false,
                "For a follow-up: its inputs; a text written {name} is the matched command's input of that name",
            ),
            text(
                "condition",
                false,
                "An expression over the command's facts, true or false: the rule's effect when it is true (M5)",
            ),
            InputSpec::new("fact", InputKind::Choice, false, "For a threshold: the positive amounts, or quantities")
                .choices(&["amount_minor", "quantity"]),
            code("currency", false, "For an amount: its currency, three letters"),
            InputSpec::new("over", InputKind::Decimal, false, "For a threshold: the bound, whole minor units for an amount"),
            InputSpec::new("layer", InputKind::Choice, false, "business: the only layer a business sets")
                .choices(&["business", "trade", "country", "module"]),
            InputSpec::new("roles", InputKind::Codes, false, "Only for actors holding one of these roles"),
            code("unit", false, "Only for commands landing in this unit or under it"),
            InputSpec::new("valid_from", InputKind::Date, false, "The first day it applies"),
            InputSpec::new("valid_to", InputKind::Date, false, "The last day it applies"),
            text("expires_after", false, "For approval: how long a held command waits, such as 7 days"),
            text(
                "words",
                false,
                "The rule in a person's words, as in \"a discount of more than 20 %\": who asks and who approves reads it first. \
                 At most 160 characters; set the rule again without it, and it is gone",
            ),
        ],
    }
}

fn info_rule_retire() -> CommandInfo {
    CommandInfo {
        name: "rule.retire".into(),
        summary: "Retire the live rule of a code; its history stays".into(),
        inputs: vec![code("code", true, "The rule's code")],
    }
}

pub(super) fn dimvalue_close() -> Call {
    Call::new(
        info_dimvalue_close,
        GROUP,
        "select kernel.close_dimension_value($1)",
    )
}

fn info_unit_add() -> CommandInfo {
    CommandInfo {
        name: "unit.add".into(),
        summary:
            "Add an organisation unit under another: a division, a branch, a department, a shop"
                .into(),
        inputs: vec![
            code(
                "code",
                true,
                "The unit's code: capital letters, digits and dashes",
            ),
            text("name", true, "The unit's name"),
            code(
                "kind",
                false,
                "A word of the business's own, such as division or shop; unit when not given",
            ),
            code(
                "under",
                false,
                "The unit it belongs to; the root when not given",
            ),
        ],
    }
}

fn info_unit_update() -> CommandInfo {
    CommandInfo {
        name: "unit.update".into(),
        summary: "Rename a unit or change its kind; its code never changes".into(),
        inputs: vec![
            code("unit", true, "The unit's code"),
            text("name", false, "Its new name"),
            code("kind", false, "Its new kind"),
        ],
    }
}

fn info_unit_move() -> CommandInfo {
    CommandInfo {
        name: "unit.move".into(),
        summary:
            "Move a unit, and everything under it, under another; its documents keep their unit"
                .into(),
        inputs: vec![
            code("unit", true, "The unit that moves"),
            code("under", true, "The unit it moves under"),
        ],
    }
}

fn info_unit_close() -> CommandInfo {
    CommandInfo {
        name: "unit.close".into(),
        summary:
            "Close a unit with no open document and no open unit under it; it keeps its history"
                .into(),
        inputs: vec![code("unit", true, "The unit's code")],
    }
}

fn info_unit_open() -> CommandInfo {
    CommandInfo {
        name: "unit.open".into(),
        summary: "Open a closed unit again; the answer says since when it was closed".into(),
        inputs: vec![code("unit", true, "The unit's code")],
    }
}

fn info_dimension_define() -> CommandInfo {
    CommandInfo {
        name: "dimension.define".into(),
        summary: "Define a dimension: a tag across the tree, such as a channel, a project or a cost centre".into(),
        inputs: vec![
            code("code", true, "The dimension's code: lower-case"),
            text("name", true, "Its name"),
            InputSpec::new("applies_to", InputKind::Choice, false, "What it tags; both when not given")
                .choices(&["documents", "entries", "both"]),
        ],
    }
}

fn info_dimension_retire() -> CommandInfo {
    CommandInfo {
        name: "dimension.retire".into(),
        summary: "Retire a dimension: no new line may use it; old lines keep their values".into(),
        inputs: vec![code("dimension", true, "The dimension's code")],
    }
}

fn info_dimvalue_add() -> CommandInfo {
    CommandInfo {
        name: "dimvalue.add".into(),
        summary:
            "Add a value to a dimension, under another value if given, between two days if given"
                .into(),
        inputs: vec![
            code("dimension", true, "The dimension's code"),
            code("code", true, "The value's code; it never changes"),
            text("name", true, "Its name"),
            code("under", false, "The value it belongs under"),
            InputSpec::new(
                "valid_from",
                InputKind::Date,
                false,
                "The first day it may be used, the business's own",
            ),
            InputSpec::new(
                "valid_to",
                InputKind::Date,
                false,
                "The last day it may be used",
            ),
        ],
    }
}

fn info_dimvalue_update() -> CommandInfo {
    CommandInfo {
        name: "dimvalue.update".into(),
        summary: "Rename a value or change its days; its code never changes".into(),
        inputs: vec![
            code("dimension", true, "The dimension's code"),
            code("code", true, "The value's code"),
            text("name", false, "Its new name"),
            InputSpec::new(
                "valid_from",
                InputKind::Date,
                false,
                "The first day it may be used",
            ),
            InputSpec::new(
                "valid_to",
                InputKind::Date,
                false,
                "The last day it may be used",
            ),
        ],
    }
}

fn info_dimvalue_close() -> CommandInfo {
    CommandInfo {
        name: "dimvalue.close".into(),
        summary: "Close a value: no new line may use it; old lines keep it".into(),
        inputs: vec![
            code("dimension", true, "The dimension's code"),
            code("code", true, "The value's code"),
        ],
    }
}
