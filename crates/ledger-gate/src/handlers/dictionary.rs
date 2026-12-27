//! The commands of the data dictionary (milestone M5, task 4; group `configuration`): a business's own fields on
//! items, parties and journal lines. Each is one call of a kernel function; the read lists the fields.

use super::*;

const GROUP: &str = "configuration";

pub(super) fn field_add() -> Call {
    Call::new(
        info_field_add,
        GROUP,
        "select control.define_named_field($1, true)",
    )
}

pub(super) fn field_rename() -> Call {
    Call::new(info_field_rename, GROUP, "select kernel.rename_field($1)")
}

pub(super) fn field_retire() -> Call {
    Call::new(info_field_retire, GROUP, "select kernel.retire_field($1)")
}

pub(super) fn field_restore() -> Call {
    Call::new(info_field_restore, GROUP, "select kernel.restore_field($1)")
}

pub(super) fn field_update() -> Call {
    Call::new(
        info_field_update,
        GROUP,
        "select control.define_named_field($1, false)",
    )
}

pub(super) fn field_list() -> reads::Read {
    reads::Read::new(info_field_list, "master-data-read", |gate, _, inputs| {
        Box::pin(gate.fields(inputs.get("record_type").and_then(Value::as_str)))
    })
}

fn record_type(required: bool) -> InputSpec {
    InputSpec::new(
        "record_type",
        InputKind::Choice,
        required,
        "What the field is on: an item, a party, a journal's line, or a variant (its attributes, by name)",
    )
    .choices(&["item", "party", "line", "variant"])
}

fn name(summary: &str) -> InputSpec {
    code("name", true, summary)
}

fn shape(required: bool) -> Vec<InputSpec> {
    vec![
        InputSpec::new(
            "data_type",
            InputKind::Choice,
            required,
            "The kind of value it takes",
        )
        .choices(&[
            "text", "whole", "decimal", "money", "date", "yes_no", "choice",
        ]),
        InputSpec::new(
            "scale",
            InputKind::Integer,
            false,
            "The decimal places of a decimal or money field, 0 to 4; 2 when not given",
        ),
        code(
            "currency",
            false,
            "The currency of a money field, such as SGD",
        ),
        InputSpec::new(
            "required",
            InputKind::Flag,
            false,
            "Must a new record give it",
        ),
        text(
            "default",
            false,
            "The value a new record takes when it gives none, written as text",
        ),
        InputSpec::new(
            "allowed_values",
            InputKind::Codes,
            false,
            "The values a choice allows",
        ),
        InputSpec::new(
            "field_class",
            InputKind::Choice,
            false,
            "Who sees its values: public (anyone who reads the record, the default), internal, personal (parties only), cost or bank",
        )
        .choices(&["public", "internal", "personal", "cost", "bank"]),
        InputSpec::new(
            "editable_by",
            InputKind::Codes,
            false,
            "The roles that may set it; anyone who may change the record when not given",
        ),
        InputSpec::new(
            "time_kind",
            InputKind::Choice,
            false,
            "For a calculation: effective (a value from a date, such as a grade; the default) or fact (true of every day, such as a join date)",
        )
        .choices(&["effective", "fact"]),
        text(
            "label",
            false,
            "What a page calls it, such as Colour: at most 40 characters; made from its name when not given",
        ),
    ]
}

fn info_field_add() -> CommandInfo {
    let mut inputs = vec![
        record_type(true),
        name("The field's name: lower-case letters, digits and underscores"),
    ];
    inputs.extend(shape(true));
    CommandInfo {
        name: "field.add".into(),
        summary: "Add a field of the business's own to items, parties or journal lines".into(),
        inputs,
    }
}

fn info_field_rename() -> CommandInfo {
    CommandInfo {
        name: "field.rename".into(),
        summary: "Rename a field: its values stay, read under the new name; the old name is refused from now on".into(),
        inputs: vec![
            record_type(true),
            name("The field's name now"),
            code("new_name", true, "Its new name"),
        ],
    }
}

fn info_field_retire() -> CommandInfo {
    CommandInfo {
        name: "field.retire".into(),
        summary: "Retire a field: its values stay readable, it takes no new value".into(),
        inputs: vec![record_type(true), name("The field's name")],
    }
}

fn info_field_restore() -> CommandInfo {
    CommandInfo {
        name: "field.restore".into(),
        summary: "Restore a retired field: it takes values again".into(),
        inputs: vec![record_type(true), name("The field's name")],
    }
}

fn info_field_update() -> CommandInfo {
    let mut inputs = vec![record_type(true), name("The field's name")];
    inputs.extend(shape(false));
    CommandInfo {
        name: "field.update".into(),
        summary: "Change a field: required, default, allowed values; its type only while no value is stored".into(),
        inputs,
    }
}

fn info_field_list() -> CommandInfo {
    CommandInfo {
        name: "field.list".into(),
        summary:
            "The fields of items, parties and journal lines: the core ones and the business's own"
                .into(),
        inputs: vec![record_type(false)],
    }
}
