//! The customers pack defines both the channels and the reasons a contact may use.
//! The installer alone may set whether a reason needs marketing consent.

use ledger_gate::module::packs::{Part, SectionDef};
use ledger_gate::module::{
    Boxed, CommandInfo, Done, Handler, InputKind, InputSpec, Step, kernel_call,
};
use serde_json::Value;

const fn section(name: &'static str, kind: &'static str, command: &'static str) -> SectionDef {
    SectionDef {
        name,
        kind,
        command,
        checked_as: command,
        business: command,
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    }
}

struct Define {
    section: SectionDef,
    summary: &'static str,
    flag: &'static str,
    meaning: &'static str,
    sql: &'static str,
}

const DEFINITIONS: [Define; 2] = [
    Define {
        section: section("channels", "channel", "channel.define"),
        summary: "Define a channel for customer contacts",
        flag: "phone",
        meaning: "Whether a Do Not Call registry check applies to this channel",
        sql: "select mod_customers.define_channel($1)",
    },
    Define {
        section: section("contact_reasons", "contact_reason", "contactreason.define"),
        summary: "Define a reason for contacting a customer",
        flag: "service",
        meaning: "Whether this is a service contact that needs no marketing consent",
        sql: "select mod_customers.define_contact_reason($1)",
    },
];

pub(crate) fn sections() -> Vec<SectionDef> {
    DEFINITIONS.iter().map(|d| d.section).collect()
}

pub(crate) fn commands() -> Vec<Box<dyn Handler>> {
    DEFINITIONS
        .into_iter()
        .map(|d| Box::new(d) as Box<dyn Handler>)
        .collect()
}

impl Handler for Define {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: self.section.command.into(),
            summary: self.summary.into(),
            inputs: vec![
                InputSpec::new("code", InputKind::Code, true, "The code in the pack"),
                InputSpec::new(self.flag, InputKind::Flag, true, self.meaning),
            ],
        }
    }

    fn group(&self) -> &'static str {
        "customers"
    }

    fn installer_only(&self) -> bool {
        true
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            kernel_call(step.tx, self.sql, inputs.clone())
                .await
                .map(Done::of)
        })
    }
}
