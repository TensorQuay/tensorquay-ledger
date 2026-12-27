//! The reads (milestones M1 to M3). A read writes nothing; each runs in the reader's session where it reads the
//! record, so that row-level security decides what it sees.

use super::*;

/// The groups a permission may name instead of each read.
const MASTER_DATA_READ: &str = "master-data-read";
const JOURNAL_READ: &str = "journal-read";
const AUDIT: &str = "audit";
const SELF: &str = "self";

/// A read: its definition, its group, and what it does.
pub(super) struct Read {
    info: fn() -> CommandInfo,
    group: &'static str,
    run: for<'a> fn(&'a Gate, &'a Principal, &'a Map<String, Value>) -> Boxed<'a, Value>,
}

impl Read {
    /// A read of another module (M4, task 5: the approvals).
    pub(super) fn new(
        info: fn() -> CommandInfo,
        group: &'static str,
        run: for<'a> fn(&'a Gate, &'a Principal, &'a Map<String, Value>) -> Boxed<'a, Value>,
    ) -> Self {
        Self { info, group, run }
    }
}

impl ReadHandler for Read {
    fn info(&self) -> CommandInfo {
        (self.info)()
    }

    fn group(&self) -> &'static str {
        self.group
    }

    fn run<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value> {
        (self.run)(gate, principal, inputs)
    }
}

pub(super) fn dimension_list() -> Read {
    Read {
        info: info_dimension_list,
        group: MASTER_DATA_READ,
        run: |gate, _, _| Box::pin(gate.dimensions()),
    }
}

pub(super) fn actor_me() -> Read {
    Read {
        info: info_actor_me,
        group: SELF,
        run: |gate, principal, _| Box::pin(gate.me(principal)),
    }
}

pub(super) fn unit_list() -> Read {
    Read {
        info: info_unit_list,
        group: MASTER_DATA_READ,
        run: |gate, _, _| Box::pin(gate.units()),
    }
}

pub(super) fn event_list() -> Read {
    Read {
        info: info_event_list,
        group: AUDIT,
        run: |gate, principal, inputs| Box::pin(gate.events(principal, inputs)),
    }
}

pub(super) fn audit_verify() -> Read {
    Read {
        info: info_audit_verify,
        group: AUDIT,
        run: |gate, _, _| {
            Box::pin(async move {
                let outcome = gate.verify_whole().await?;
                let at: String = sqlx::query_scalar("select clock_timestamp()::text")
                    .fetch_one(&gate.pool)
                    .await
                    .map_err(database)?;
                // remembered for status.get (M4, task 8)
                gate.note_verified(&outcome, at);
                Ok(outcome)
            })
        },
    }
}

/// `status.get` (M4, task 8): what `tql status` shows.
pub(super) fn status_get() -> Read {
    Read {
        info: info_status_get,
        group: SELF,
        run: |gate, principal, _| {
            Box::pin(async move {
                let mut status = gate.status().await?;
                gate.waiting_for(principal, &mut status, crate::waiting::MOST_FOR_THE_STATUS)
                    .await?;
                Ok(status)
            })
        },
    }
}

fn info_status_get() -> CommandInfo {
    CommandInfo {
        name: "status.get".into(),
        summary: "The service as it stands: schema and registry versions, the last event, the last chain verification, the last backup, how many requests wait for your decision".into(),
        inputs: vec![],
    }
}

pub(super) fn document_get() -> Read {
    Read {
        info: info_document_get,
        group: JOURNAL_READ,
        run: |gate, principal, inputs| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                gate.document(
                    &mut tx,
                    inputs
                        .get("number")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                )
                .await
            })
        },
    }
}

pub(super) fn record_get() -> Read {
    Read {
        info: info_record_get,
        group: MASTER_DATA_READ,
        run: |gate, principal, inputs| Box::pin(gate.record(principal, inputs)),
    }
}

pub(super) fn balance_list() -> Read {
    Read {
        info: info_balance_list,
        group: JOURNAL_READ,
        run: |gate, principal, inputs| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                gate.balances(
                    &mut tx,
                    inputs.get("account").and_then(Value::as_str),
                    inputs.get("party").and_then(Value::as_str),
                )
                .await
            })
        },
    }
}

pub(super) fn rule_list() -> Read {
    Read {
        info: info_rule_list,
        group: MASTER_DATA_READ,
        run: |gate, _, _| Box::pin(gate.rules()),
    }
}

pub(super) fn rule_check() -> Read {
    Read {
        info: info_rule_check,
        group: MASTER_DATA_READ,
        run: |gate, _, inputs| {
            Box::pin(async move {
                let given = |name: &str| inputs.get(name).and_then(Value::as_str);
                ledger_control::expressions::described(
                    given("condition").unwrap_or_default(),
                    given("applies_to").unwrap_or("*"),
                    given("currency").map(str::to_uppercase).as_deref(),
                    &gate.catalogue().rule_commands(),
                )
                .map_err(|why| {
                    ErrorBody::new(ledger_api::ErrorCode::Invalid, format!("condition: {why}"))
                })
            })
        },
    }
}

pub(super) fn pack_list() -> Read {
    Read {
        info: info_pack_list,
        group: MASTER_DATA_READ,
        run: |gate, _, _| Box::pin(gate.packs()),
    }
}

fn info_pack_list() -> CommandInfo {
    CommandInfo {
        name: "pack.list".into(),
        summary: "The packs of the business: their state, version and digest, and what each made"
            .into(),
        inputs: vec![],
    }
}

/// `report.query` (M7, task 5): a question of the reporting model, answered in the caller's read-only session.
pub(super) fn report_query() -> Read {
    Read {
        info: info_report_query,
        group: JOURNAL_READ,
        run: |gate, principal, inputs| Box::pin(gate.report(principal, inputs)),
    }
}

/// `measure.list` (M7, task 5b): what can be asked of the reporting model.
pub(super) fn measure_list() -> Read {
    Read {
        info: info_measure_list,
        group: JOURNAL_READ,
        run: |gate, principal, _| Box::pin(gate.measures(principal)),
    }
}

fn info_measure_list() -> CommandInfo {
    CommandInfo {
        name: "measure.list".into(),
        summary:
            "What a report can be asked: each subject's measures and groupings, and the dimensions"
                .into(),
        inputs: vec![],
    }
}

/// The inputs of a question: `report.query` takes them, and `report.save` keeps them (task 5f).
pub(super) fn question_inputs() -> Vec<InputSpec> {
    vec![
        InputSpec::new(
            "measures",
            InputKind::Codes,
            true,
            "The measures, such as amount_total,line_count: all of one subject",
        ),
        InputSpec::new(
            "group_by",
            InputKind::Codes,
            false,
            "The groupings, such as account,month: a grouping of the subject, or a dimension by its code",
        ),
        InputSpec::new(
            "where",
            InputKind::Text,
            false,
            "Filters joined by ; such as: account = CASH; channel in web, shop; day between 2027-01-05 and 2027-01-09",
        ),
        InputSpec::new(
            "period",
            InputKind::Text,
            false,
            "A year, a month, a day, or two joined by .. such as 2027-01..2027-03; ..2027-01-31 is everything up to that day; \
             or this-month, last-month, last:90d (the 90 days that end today)",
        ),
        InputSpec::new(
            "unit_level",
            InputKind::Integer,
            false,
            "The depth the units roll up to: 0 is the root",
        ),
        InputSpec::new(
            "limit",
            InputKind::Integer,
            false,
            "The most rows: 1000 unless given, 10000 at most",
        ),
        InputSpec::new(
            "heads",
            InputKind::Text,
            false,
            "Heads of its own for a page, joined by ; such as: account = Place; on_hand_end = In stock",
        ),
    ]
}

fn info_report_query() -> CommandInfo {
    CommandInfo {
        name: "report.query".into(),
        summary: "A question of the reporting model: measures, by groupings, over a period".into(),
        inputs: question_inputs(),
    }
}

/// `report.run` (M7, task 5f): a saved report asked now, as its asker.
pub(super) fn report_run() -> Read {
    Read {
        info: info_report_run,
        group: JOURNAL_READ,
        run: |gate, principal, inputs| Box::pin(gate.run_report(principal, inputs)),
    }
}

fn info_report_run() -> CommandInfo {
    CommandInfo {
        name: "report.run".into(),
        summary: "Run a saved report: the question as it was saved, asked now".into(),
        inputs: vec![
            text("code", true, "The report's code"),
            InputSpec::new(
                "period",
                InputKind::Text,
                false,
                "A period that takes the place of the saved one, such as 2027-02 or last-month",
            ),
        ],
    }
}

/// `report.list` (M7, task 5f): the saved reports.
pub(super) fn report_list() -> Read {
    Read {
        info: info_report_list,
        group: JOURNAL_READ,
        run: |gate, principal, _| Box::pin(gate.saved_reports(principal)),
    }
}

fn info_report_list() -> CommandInfo {
    CommandInfo {
        name: "report.list".into(),
        summary: "The saved reports, each with its question".into(),
        inputs: vec![],
    }
}

/// `import.list` (M7, task 6a): the batches of imports, and how far each is.
pub(super) fn import_list() -> Read {
    Read {
        info: info_import_list,
        group: MASTER_DATA_READ,
        run: |gate, principal, _| Box::pin(gate.import_batches(principal)),
    }
}

fn info_import_list() -> CommandInfo {
    CommandInfo {
        name: "import.list".into(),
        summary: "The imports: each batch with its file's name and digest, its rows and its state"
            .into(),
        inputs: vec![],
    }
}

/// `profile.export` (M7, task 7a): the business's own set-up as the sections of a company profile. Who may change
/// the set-up may read it.
pub(super) fn profile_export() -> Read {
    Read {
        info: info_profile_export,
        group: "configuration",
        run: |gate, principal, _inputs| Box::pin(gate.profile_exported(principal)),
    }
}

fn info_profile_export() -> CommandInfo {
    CommandInfo {
        name: "profile.export".into(),
        summary: "The business's own set-up as a company profile, to apply to another branch (tql profile export)".into(),
        inputs: vec![],
    }
}

/// Who may set a business up, by the three reads that reach the set-up (M7, task 7b; SET-018): the owner's group.
const SETUP_GROUP: &str = "configuration";

/// `setup.questions` (M7, task 7b, part 2): the guided set-up's questions, as `tql setup` and the agent ask them. Who
/// may change the set-up may read them.
pub(super) fn setup_questions() -> Read {
    Read {
        info: info_setup_questions,
        group: SETUP_GROUP,
        run: |gate, _, _| Box::pin(gate.setup_questions()),
    }
}

fn info_setup_questions() -> CommandInfo {
    CommandInfo {
        name: "setup.questions".into(),
        summary: "The guided set-up's questions, in order, each with its default and how one line answers it (tql setup)"
            .into(),
        inputs: vec![],
    }
}

/// `setup.answer` (M7, task 7b, part 2): one line's answer added to the answers so far, or refused naming why.
pub(super) fn setup_answer() -> Read {
    Read {
        info: info_setup_answer,
        group: SETUP_GROUP,
        run: |gate, _, inputs| Box::pin(gate.setup_answer(inputs)),
    }
}

fn info_setup_answer() -> CommandInfo {
    CommandInfo {
        name: "setup.answer".into(),
        summary: "One line's answer to a question of the set-up, added to the answers so far"
            .into(),
        inputs: vec![
            text("question", true, "The question's code, such as currency"),
            text(
                "line",
                false,
                "The answer, as one line; without it, the question's default",
            ),
            text(
                "answers",
                false,
                "The answers so far, as the answers file's TOML; none yet, left out",
            ),
        ],
    }
}

/// `setup.plan` (M7, task 7b, part 2): what whole answers come to: the profile, the openings, the next steps.
pub(super) fn setup_plan() -> Read {
    Read {
        info: info_setup_plan,
        group: SETUP_GROUP,
        run: |gate, _, inputs| Box::pin(gate.setup_plan(inputs)),
    }
}

fn info_setup_plan() -> CommandInfo {
    CommandInfo {
        name: "setup.plan".into(),
        summary: "What the set-up's answers come to: the profile, the opening balances and the next steps (tql setup --dry-run)"
            .into(),
        inputs: vec![text("answers", true, "The answers file's TOML")],
    }
}

/// `import.describe` (M7, task 6b): a batch's headers, sample values and the proposed mapping. A step of bringing
/// records in: for who may.
pub(super) fn import_describe() -> Read {
    Read {
        info: info_import_describe,
        group: "master-data",
        run: |gate, principal, inputs| Box::pin(gate.import_described(principal, inputs)),
    }
}

fn info_import_describe() -> CommandInfo {
    CommandInfo {
        name: "import.describe".into(),
        summary: "A batch's columns, with sample values and the mapping proposed for them (tql describe import <batch>)"
            .into(),
        inputs: vec![text("batch", true, "The batch")],
    }
}

pub(super) fn task_list() -> Read {
    Read {
        info: info_task_list,
        group: MASTER_DATA_READ,
        run: |gate, principal, _| Box::pin(gate.tasks(principal)),
    }
}

fn info_task_list() -> CommandInfo {
    CommandInfo {
        name: "task.list".into(),
        summary:
            "The open tasks for a person: refused follow-ups, and later the flags of calculations"
                .into(),
        inputs: vec![],
    }
}

fn info_rule_check() -> CommandInfo {
    CommandInfo {
        name: "rule.check".into(),
        summary: "Check a rule's condition and say it in words, without saving it".into(),
        inputs: vec![
            text("applies_to", true, "command:<name>, group:<name>, or *"),
            text("condition", true, "The expression, true or false"),
            code("currency", false, "The currency of the fact amount"),
        ],
    }
}

fn info_rule_list() -> CommandInfo {
    CommandInfo {
        name: "rule.list".into(),
        summary: "The live rules of the business, each in words".into(),
        inputs: vec![],
    }
}

pub(super) fn state_hash() -> Read {
    Read {
        info: info_state_hash,
        group: JOURNAL_READ,
        run: |gate, principal, _| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                gate.state_hash(&mut tx).await
            })
        },
    }
}

fn info_dimension_list() -> CommandInfo {
    CommandInfo {
        name: "dimension.list".into(),
        summary: "Every dimension and its values, with their days and whether they may be used"
            .into(),
        inputs: vec![],
    }
}

fn info_actor_me() -> CommandInfo {
    CommandInfo {
        name: "actor.me".into(),
        summary: "Who signed in, for whom, and which roles they hold where".into(),
        inputs: vec![],
    }
}

fn info_unit_list() -> CommandInfo {
    CommandInfo {
        name: "unit.list".into(),
        summary: "The organisation tree: every unit, the root first, each under its parent".into(),
        inputs: vec![],
    }
}

fn info_event_list() -> CommandInfo {
    CommandInfo {
        name: "event.list".into(),
        summary:
            "The events after a number, in order; with wait, the next one when none is there yet"
                .into(),
        inputs: vec![
            InputSpec::new(
                "after",
                InputKind::Integer,
                false,
                "The number after which to start; 0 when not given",
            ),
            InputSpec::new(
                "limit",
                InputKind::Integer,
                false,
                "At most this many, 1 to 1000; 100 when not given",
            ),
            InputSpec::new(
                "wait",
                InputKind::Integer,
                false,
                "Seconds to wait for a new event, 0 to 30",
            ),
            // M4, task 8
            InputSpec::new(
                "cursor",
                InputKind::Text,
                false,
                "Where the last page ended: its next_cursor, as it came; instead of after. A page has only the events the \
                 reader may see, and says how far it looked (through): read on while its more is true, after an empty \
                 page too",
            ),
            InputSpec::new(
                "fields",
                InputKind::Codes,
                false,
                "Only these fields of each event, separated by commas",
            ),
        ],
    }
}

fn info_audit_verify() -> CommandInfo {
    CommandInfo {
        name: "audit.verify".into(),
        summary: "Verify the chain of events: numbers without a gap, each hash recomputed".into(),
        inputs: vec![],
    }
}

/// `document.render` (M7, task 8c): at the gate, the document as `document.get` gives it; `ledger_services::read_as`
/// makes it the voucher. Registered here so that `describe`, MCP's tools and the authorisation know it.
pub(super) fn document_render() -> Read {
    Read {
        info: info_document_render,
        group: JOURNAL_READ,
        run: |gate, principal, inputs| Box::pin(gate.document_render(principal, inputs)),
    }
}

fn info_document_render() -> CommandInfo {
    CommandInfo {
        name: "document.render".into(),
        summary:
            "A document as PDF or text: by the first of its type's templates whose condition holds (task 3), a journal as its voucher"
                .into(),
        inputs: vec![
            code("number", true, "The document's number"),
            InputSpec::new("format", InputKind::Choice, false, "pdf or text; pdf when not given")
                .choices(&["pdf", "text"]),
        ],
    }
}

/// `report.render` (M7, task 8d): the answer a report's page or file is made from, a saved report's (as
/// `report.run`) or a question's (as `report.query`); `ledger-services` draws it.
pub(super) fn report_render() -> Read {
    Read {
        info: info_report_render,
        group: JOURNAL_READ,
        run: |gate, principal, inputs| Box::pin(gate.report_render(principal, inputs)),
    }
}

fn info_report_render() -> CommandInfo {
    let mut inputs = vec![
        text("format", true, "pdf (one page) or csv (a file of its rows)"),
        text(
            "code",
            false,
            "A saved report's code; or ask a question with measures",
        ),
    ];
    // a question's inputs, none required here: a saved report has no measures (one of the two is checked at the read)
    inputs.extend(question_inputs().into_iter().map(|mut spec| {
        spec.required = false;
        spec
    }));
    CommandInfo {
        name: "report.render".into(),
        summary: "A report as one page (pdf) or as a file of its rows (csv): a saved report, or a question".into(),
        inputs,
    }
}

fn info_document_get() -> CommandInfo {
    CommandInfo {
        name: "document.get".into(),
        summary: "A document, its status and the history of its statuses".into(),
        inputs: vec![code("number", true, "The document's number")],
    }
}

fn info_record_get() -> CommandInfo {
    CommandInfo {
        name: "record.get".into(),
        summary: "A record as it stood at a time: now, or as of the time given".into(),
        inputs: vec![
            InputSpec::new("type", InputKind::Choice, true, "The kind of record")
                .choices(&["party", "item"]),
            code("code", true, "Its code"),
            InputSpec::new(
                "as_of",
                InputKind::Time,
                false,
                "The time; now when not given",
            ),
        ],
    }
}

fn info_balance_list() -> CommandInfo {
    CommandInfo {
        name: "balance.list".into(),
        summary: "The balances, of one account or of all".into(),
        inputs: vec![
            code("account", false, "Only this account"),
            code("party", false, "Only this party"),
        ],
    }
}

fn info_state_hash() -> CommandInfo {
    CommandInfo {
        name: "state.hash".into(),
        summary: "A hash of the record: the last event and every balance".into(),
        inputs: vec![],
    }
}

/// `entry.list` (M7, task 8a): the posted money lines of some days, with their names; the rows of the accountant's
/// file, as the caller may read them.
pub(super) fn entry_list() -> Read {
    Read {
        info: info_entry_list,
        group: JOURNAL_READ,
        run: |gate, principal, inputs| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                gate.entry_rows(&mut tx, inputs, false).await
            })
        },
    }
}

/// `export.entries` (M7, task 8a): at the gate, the rows of `entry.list`, an account keeping its entries whole;
/// `ledger_services::read_as` makes them the accountant's file. Registered here so that `describe`, MCP's tools and the authorisation know it.
pub(super) fn export_entries() -> Read {
    Read {
        info: info_export_entries,
        group: JOURNAL_READ,
        run: |gate, principal, inputs| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                gate.entry_rows(&mut tx, inputs, true).await
            })
        },
    }
}

/// `account.list` (M7, task 8b): the accounts within sight, empty ones too.
pub(super) fn account_list() -> Read {
    Read {
        info: info_account_list,
        group: MASTER_DATA_READ,
        run: |gate, principal, inputs| {
            Box::pin(async move {
                let mut tx = gate.session(principal).await?;
                let rows = gate.account_rows(&mut tx, inputs).await?;
                tx.commit().await.map_err(super::super::database)?;
                Ok(rows)
            })
        },
    }
}

/// `record.list` (M7, task 8b): the parties or the items as they stand, within the caller's classes.
pub(super) fn record_list() -> Read {
    Read {
        info: info_record_list,
        group: MASTER_DATA_READ,
        run: |gate, principal, inputs| {
            Box::pin(async move {
                let kind = inputs
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let mut tx = gate.session(principal).await?;
                let rows = gate.record_rows(&mut tx, &kind).await?;
                // the log of a personal read is kept
                tx.commit().await.map_err(super::super::database)?;
                Ok(rows)
            })
        },
    }
}

/// `export.records` (M7, task 8b): at the gate, the rows of `record.list` (`party`, `item`) or of `account.list`
/// (`accounts`); `ledger_services::read_as` makes them the file.
pub(super) fn export_records() -> Read {
    Read {
        info: info_export_records,
        group: MASTER_DATA_READ,
        run: |gate, principal, inputs| {
            Box::pin(async move {
                let kind = inputs
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let mut tx = gate.session(principal).await?;
                let rows = match kind.as_str() {
                    "accounts" => gate.account_rows(&mut tx, &Map::new()).await?,
                    _ => gate.record_rows(&mut tx, &kind).await?,
                };
                tx.commit().await.map_err(super::super::database)?;
                Ok(rows)
            })
        },
    }
}

/// `business.describe` (M7, task 9f): what there is and what the caller may do, in one answer.
pub(super) fn business_describe() -> Read {
    Read {
        info: info_business_describe,
        group: MASTER_DATA_READ,
        run: |gate, principal, _| Box::pin(gate.business_described(principal)),
    }
}

fn info_business_describe() -> CommandInfo {
    CommandInfo {
        name: "business.describe".into(),
        summary: "Where to start: the business, its units, its accounts by kind (the empty ones too), its items with \
                  their open SKUs, the rules that hold a command, and what you may do"
            .into(),
        inputs: Vec::new(),
    }
}

fn info_account_list() -> CommandInfo {
    CommandInfo {
        name: "account.list".into(),
        summary: "The accounts within sight, those that hold nothing too".into(),
        inputs: vec![
            InputSpec::new(
                "kind",
                InputKind::Choice,
                false,
                "Only accounts of this kind",
            )
            .choices(&["money", "quantity", "boundary"]),
            code("unit", false, "Only the locations at this unit or under it"),
        ],
    }
}

fn info_record_list() -> CommandInfo {
    CommandInfo {
        name: "record.list".into(),
        summary:
            "The parties or the items as they stand now, with the fields the reader's classes allow"
                .into(),
        inputs: vec![
            InputSpec::new("type", InputKind::Choice, true, "The kind of record")
                .choices(&["party", "item"]),
        ],
    }
}

fn info_export_records() -> CommandInfo {
    CommandInfo {
        name: "export.records".into(),
        summary:
            "The parties, the items or the accounts as CSV, with the import's own column names"
                .into(),
        inputs: vec![
            InputSpec::new("type", InputKind::Choice, true, "What the file holds")
                .choices(&["party", "item", "accounts"]),
        ],
    }
}

fn day(name: &str, required: bool, summary: &str) -> InputSpec {
    InputSpec::new(name, InputKind::Date, required, summary)
}

fn info_entry_list() -> CommandInfo {
    CommandInfo {
        name: "entry.list".into(),
        summary: "The posted money lines that take effect on these days, with their accounts, documents and reasons"
            .into(),
        inputs: vec![
            day("from", true, "The first day, on the business's clock"),
            day("to", true, "The last day"),
            code("account", false, "Only this account's lines"),
            code("unit", false, "Only this unit"),
            code("document", false, "Only this document's lines"),
        ],
    }
}

fn info_export_entries() -> CommandInfo {
    CommandInfo {
        name: "export.entries".into(),
        summary:
            "The accountant's file: the posted money lines of these days as CSV, debits and credits"
                .into(),
        inputs: vec![
            day("from", true, "The first day, on the business's clock"),
            day("to", true, "The last day"),
            code(
                "account",
                false,
                "Only the entries with a line on this account, each whole, so the file balances",
            ),
            code("unit", false, "Only this unit"),
        ],
    }
}
