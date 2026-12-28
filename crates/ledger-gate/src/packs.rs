//! Packs at the gate (milestone M7, tasks 2 and 4; design `m7-shared-services.md`; decision 0012). A pack is installed,
//! upgraded and removed by `ledgerd pack`, through a gate opened as the installer's, as the built-in actor `installer`.
//! Here: the commands only the installer may run, and which object a step made or took from its pack.

use ledger_api::{ErrorBody, ErrorCode};
use serde_json::{Value, json};

/// The commands only the installer may run: the gate refuses them to anyone else, rule `installer.only`, and the
/// database refuses their functions to the service's role.
pub const INSTALLER_ONLY: [&str; 23] = [
    "pack.begin",
    "pack.finish",
    "rule.install",
    "pack.retire",
    "pack.release",
    "rule.uninstall",
    "measure.install",
    "measure.uninstall",
    // the five sections of task 3 (M8), and their retiring commands
    "doctype.define",
    "doctype.retire",
    "linkkind.define",
    "linkkind.retire",
    "taxcode.define",
    "taxcode.retire",
    "template.define",
    "template.retire",
    "setting.define",
    "setting.retire",
    // a module's report subject (M8, task 6b), and its retiring command
    "subject.install",
    "subject.retire",
    // a calculation goes with its pack
    "calculation.retire",
    // a country's tax return, and its retiring command (M8, task 7a)
    "taxreturn.define",
    "taxreturn.retire",
];

/// What a pack's step made, or what it took from the pack, from the step's key, where `reference`
/// (`<code>@<version>`) is the request's source:
/// - `pack:<code>@<version>:<kind>:<object code>` made the object;
/// - `pack:<code>@<version>:remove:<kind>:<object code>` retired or released it (task 4): the answer says `removed`.
///
/// `None` for the pack's own beginning and end, which make no object. A key that is not the step's is refused, not
/// guessed.
pub(crate) fn made(reference: &str, key: &str, command: &str) -> Result<Option<Value>, ErrorBody> {
    let not_a_step = || {
        ErrorBody::new(
            ErrorCode::Invalid,
            format!(
                "a step of the pack {reference} has the key pack:{reference}:<kind>:<object>, not {key}"
            ),
        )
    };
    let (pack, version) = reference.split_once('@').ok_or_else(not_a_step)?;
    let step = key
        .strip_prefix("pack:")
        .and_then(|rest| rest.strip_prefix(reference))
        .and_then(|rest| rest.strip_prefix(':'))
        .ok_or_else(not_a_step)?;
    if matches!(command, "pack.begin" | "pack.finish" | "pack.retire") {
        return Ok(None);
    }
    let (removed, step) = match step.strip_prefix("remove:") {
        Some(rest) => (true, rest),
        None => (false, step),
    };
    let (kind, code) = step.split_once(':').ok_or_else(not_a_step)?;
    if kind.is_empty() || code.is_empty() {
        return Err(not_a_step());
    }
    Ok(Some(
        json!({"pack": pack, "version": version, "kind": kind, "code": code, "removed": removed}),
    ))
}

/// A piece of what names an entry.
#[derive(Debug, Clone, Copy)]
pub enum Part {
    /// The text of an input.
    Input(&'static str),
    /// The pairs of an input, as `key=value`, in the order of their keys.
    Pairs(&'static str),
    Text(&'static str),
}

/// What an entry refers to: the input that names it (a text or a list of texts; `lines.codes`, that of each of its lines), the kind of
/// object, and the names the core itself ships.
#[derive(Debug, Clone, Copy)]
pub struct Reference {
    pub input: &'static str,
    pub kind: &'static str,
    pub core: &'static [&'static str],
}

/// A section of a manifest (M7, task 2; moved to the gate in M8, task 2c, so a module hands over its own): the command
/// an entry becomes, what names the entry, and what it refers to. A module's section is filed in a manifest under the
/// module's name (`[[stock.location_kinds]]`).
#[derive(Debug, Clone, Copy)]
pub struct SectionDef {
    pub name: &'static str,
    /// The kind of object an entry makes.
    pub kind: &'static str,
    /// The installer's command. Empty: a section of a profile only, which no pack may have.
    pub command: &'static str,
    /// The command whose inputs an entry is checked against, when it is not `command` itself.
    pub checked_as: &'static str,
    /// The business's own command for an entry of a company profile (task 7a): a rule by `rule.set`, a measure of the
    /// business's own by `measure.define`.
    pub business: &'static str,
    pub identity: &'static [Part],
    pub references: &'static [Reference],
    /// The inputs that hold an expression of the M5 language.
    pub expressions: &'static [&'static str],
    /// Whether the entry is a question of the reporting model (`group_by`, `where`): a field of the pack itself that it
    /// groups by or filters on is one of its needs, so it is tried only once that field is made.
    pub groupings: bool,
}

pub const CORE_ROLES: &[&str] = &[
    "owner",
    "manager",
    "staff",
    "accountant",
    "assistant-agent",
    "back-office-agent",
];
pub const CORE_UNITS: &[&str] = &["ROOT"];
/// The report subjects the core ships (migrations 0041 and 0089): a pack's measure may be of one, or of a subject of a pack.
pub const CORE_SUBJECTS: &[&str] = &["journal_line", "tax_line"];
/// The measures the core ships for the journal and for the tax lines: a pack's report may ask for them.
pub const CORE_MEASURES: &[&str] = &[
    "amount_total",
    "amount_in",
    "amount_out",
    "quantity_total",
    "quantity_in",
    "quantity_out",
    "line_count",
    "tax_value",
    "tax_amount",
    "tax_gross",
    "tax_line_count",
];

/// The core's sections of a manifest, in the order their objects are made: each after what it refers to.
pub const CORE_SECTIONS: &[SectionDef] = &[
    SectionDef {
        name: "units",
        kind: "unit",
        command: "unit.add",
        checked_as: "unit.add",
        business: "unit.add",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "under",
            kind: "unit",
            core: CORE_UNITS,
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "dimensions",
        kind: "dimension",
        command: "dimension.define",
        checked_as: "dimension.define",
        business: "dimension.define",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "dimension_values",
        kind: "dimension_value",
        command: "dimvalue.add",
        checked_as: "dimvalue.add",
        business: "dimvalue.add",
        identity: &[
            Part::Input("dimension"),
            Part::Text("/"),
            Part::Input("code"),
        ],
        references: &[Reference {
            input: "dimension",
            kind: "dimension",
            core: &[],
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "roles",
        kind: "role",
        command: "role.add",
        checked_as: "role.add",
        business: "role.add",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "permissions",
        kind: "permission",
        command: "permission.set",
        checked_as: "permission.set",
        business: "permission.set",
        identity: &[
            Part::Input("role"),
            Part::Text("/"),
            Part::Input("resource"),
        ],
        references: &[Reference {
            input: "role",
            kind: "role",
            core: CORE_ROLES,
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "accounts",
        kind: "account",
        command: "account.add",
        checked_as: "account.add",
        business: "account.add",
        identity: &[Part::Input("code")],
        // an account that values stock names its cost account (task 2b's flag, settable since task 3): made first when
        // it is the same pack's, so the install previews and runs it after (M8, task 4)
        references: &[
            Reference {
                input: "unit",
                kind: "unit",
                core: CORE_UNITS,
            },
            Reference {
                input: "cost_account",
                kind: "account",
                core: &[],
            },
        ],
        expressions: &[],
        groupings: false,
    },
    // what the business set (M8): a profile's only, after the accounts a value may name. A pack brings a setting with
    // its default; its value is the business's
    SectionDef {
        name: "setting_values",
        kind: "setting_value",
        command: "",
        checked_as: "",
        business: "setting.set",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "fields",
        kind: "field",
        command: "field.add",
        checked_as: "field.add",
        business: "field.add",
        identity: &[
            Part::Input("record_type"),
            Part::Text("."),
            Part::Input("name"),
        ],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    // a module's report subject (M8, task 6b; section 13, question 6): the installer's command, over the view the
    // module's migration made. Before the measures, which may be of it.
    SectionDef {
        name: "subjects",
        kind: "subject",
        command: "subject.install",
        checked_as: "subject.install",
        business: "subject.install",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    // a base measure of the pack: the installer's command (task 5e). After the fields: it may read one of a line.
    SectionDef {
        name: "measures",
        kind: "measure",
        command: "measure.install",
        checked_as: "measure.install",
        business: "measure.define", // a profile's measure is the business's own
        identity: &[Part::Input("code")],
        // its subject: the core's journal, or a subject of a pack (task 6b), made before it
        references: &[
            Reference {
                input: "field",
                kind: "field",
                core: &[],
            },
            Reference {
                input: "subject",
                kind: "subject",
                core: CORE_SUBJECTS,
            },
        ],
        expressions: &[],
        groupings: false,
    },
    // a business measure of the pack (M8, task 8b-1): measure.define, run by the installer, which keeps it as the
    // pack's; after the measures its expression reads
    SectionDef {
        name: "business_measures",
        kind: "measure",
        command: "measure.define",
        checked_as: "measure.define",
        business: "measure.define",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "expression",
            kind: "measure",
            core: CORE_MEASURES,
        }],
        expressions: &["expression"],
        groupings: false,
    },
    // a saved report of the pack (task 5f): after the measures it asks for
    SectionDef {
        name: "reports",
        kind: "report",
        command: "report.save",
        checked_as: "report.save",
        business: "report.save",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "measures",
            kind: "measure",
            core: CORE_MEASURES, // a report may ask for the core's measures
        }],
        expressions: &[],
        groupings: true,
    },
    SectionDef {
        name: "rate_tables",
        kind: "rate_table",
        command: "ratetable.define",
        checked_as: "ratetable.define",
        business: "ratetable.define",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "rate_rows",
        kind: "rate_row",
        command: "raterow.set",
        checked_as: "raterow.set",
        business: "raterow.set",
        identity: &[
            Part::Input("table"),
            Part::Text("/"),
            Part::Pairs("keys"),
            Part::Text("/"),
            Part::Input("valid_from"),
        ],
        references: &[Reference {
            input: "table",
            kind: "rate_table",
            core: &[],
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "calculations",
        kind: "calculation",
        command: "calculation.define",
        checked_as: "calculation.define",
        business: "calculation.define",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "tables",
            kind: "rate_table",
            core: &[],
        }],
        expressions: &["formula"],
        groupings: false,
    },
    // a rule in the pack's layer: the installer's command (task 2), with rule.set's inputs; the layer is the pack's
    SectionDef {
        name: "rules",
        kind: "rule",
        command: "rule.install",
        checked_as: "rule.set",
        business: "rule.set",
        identity: &[Part::Input("code")],
        references: &[
            Reference {
                input: "roles",
                kind: "role",
                core: CORE_ROLES,
            },
            Reference {
                input: "unit",
                kind: "unit",
                core: CORE_UNITS,
            },
        ],
        expressions: &["condition"],
        groupings: false,
    },
    // the installer's five new sections (M8, task 3; design section 20): after what each may name. A document type
    // is its whole definition: prefix, first status and moves.
    SectionDef {
        name: "numbering",
        kind: "doc_type",
        command: "doctype.define",
        checked_as: "doctype.define",
        business: "doctype.define",
        identity: &[Part::Input("doc_type")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "link_kinds",
        kind: "link_kind",
        command: "linkkind.define",
        checked_as: "linkkind.define",
        business: "linkkind.define",
        identity: &[
            Part::Input("kind"),
            Part::Text("/"),
            Part::Input("from"),
            Part::Text("/"),
            Part::Input("to"),
        ],
        references: &[
            Reference {
                input: "from",
                kind: "doc_type",
                core: CORE_DOC_TYPES,
            },
            Reference {
                input: "to",
                kind: "doc_type",
                core: CORE_DOC_TYPES,
            },
        ],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "tax_codes",
        kind: "tax_code",
        command: "taxcode.define",
        checked_as: "taxcode.define",
        business: "taxcode.define",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "rate_table",
            kind: "rate_table",
            core: &[],
        }],
        expressions: &[],
        groupings: false,
    },
    SectionDef {
        name: "templates",
        kind: "template",
        command: "template.define",
        checked_as: "template.define",
        business: "template.define",
        identity: &[Part::Input("code")],
        references: &[Reference {
            input: "doc_types",
            kind: "doc_type",
            core: CORE_DOC_TYPES,
        }],
        expressions: &["condition"],
        groupings: false,
    },
    // a country's tax return (M8, task 7a): boxes over the tax lines, by the codes of the pack or of one it requires
    SectionDef {
        name: "tax_returns",
        kind: "tax_return",
        command: "taxreturn.define",
        checked_as: "taxreturn.define",
        business: "taxreturn.define",
        identity: &[Part::Input("code")],
        references: &[
            Reference {
                input: "lines.codes",
                kind: "tax_code",
                core: &[],
            },
            Reference {
                input: "left_out",
                kind: "tax_code",
                core: &[],
            },
        ],
        expressions: &[],
        groupings: false,
    },
    // last: a setting may name any object before it (an account, a location)
    SectionDef {
        name: "settings",
        kind: "setting",
        command: "setting.define",
        checked_as: "setting.define",
        business: "setting.define",
        identity: &[Part::Input("code")],
        references: &[],
        expressions: &[],
        groupings: false,
    },
];

/// The core's own document types (migration 0061, `kernel.core_doc_types`): a pack's link or template may name them.
pub const CORE_DOC_TYPES: &[&str] = &["journal"];

/// A setting's prefix the core keeps (M8, task 3, answer 4): a pack's setting named `business.*` is refused.
pub const RESERVED_SETTING_PREFIX: &str = "business.";

/// The set-up's answers, each with the spellings a pack's setting may not take, wherever it puts them (`currency`,
/// `stock.currency`): the answers stay where the set-up writes them, never repeated as a setting (task 3, answer 4).
pub const SETUP_ANSWERS: &[(&str, &[&str])] = &[
    ("currency", &["currency"]),
    ("time zone", &["time_zone", "timezone"]),
    (
        "first day",
        &["first_day", "first_day_of_year", "year_start"],
    ),
];

/// Why a pack may not define a setting of this code, or `None` when it may.
pub fn setting_refused(code: &str) -> Option<String> {
    if code.starts_with(RESERVED_SETTING_PREFIX) {
        return Some(format!(
            "{code}: the prefix {RESERVED_SETTING_PREFIX} is the core's: a pack's setting takes another name"
        ));
    }
    let last = code.rsplit('.').next().unwrap_or(code);
    SETUP_ANSWERS
        .iter()
        .find(|(_, spellings)| spellings.contains(&last))
        .map(|(answer, _)| {
            format!(
                "{code} repeats the set-up's answer {answer}: the business answers it once, at the set-up, and a pack reads it there"
            )
        })
}

/// A section and who owns it: `core`, or the module whose manifest table it is filed under.
#[derive(Debug, Clone, Copy)]
pub struct Section {
    pub owner: &'static str,
    pub def: SectionDef,
}

impl Section {
    /// Its name in a manifest: the core's as it is (`accounts`), a module's under the module (`stock.location_kinds`).
    pub fn name(&self) -> String {
        if self.owner == "core" {
            self.def.name.to_string()
        } else {
            format!("{}.{}", self.owner, self.def.name)
        }
    }
}

/// What the installer knows of the sections (M8, task 2c): the core's in their order, then each module's in its own,
/// modules by name; and the modules this program carries.
#[derive(Debug, Clone)]
pub struct Sections {
    pub list: Vec<Section>,
    pub modules: Vec<&'static str>,
    /// What the modules print of their own documents: names a template may use, each in its part.
    pub printed: Vec<(&'static str, &'static str)>,
}

impl Sections {
    /// The core's sections alone, with no module.
    pub fn core() -> Self {
        Self {
            list: CORE_SECTIONS
                .iter()
                .map(|def| Section {
                    owner: "core",
                    def: *def,
                })
                .collect(),
            modules: Vec::new(),
            printed: Vec::new(),
        }
    }
}
