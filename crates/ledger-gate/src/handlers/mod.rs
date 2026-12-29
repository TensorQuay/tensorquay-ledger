//! The handlers of the gate (milestone M4, task 1; `docs/design/m4-gate-tql.md`, section 4.2): one for each command
//! and each read. The pipeline (`crate::Gate`) knows only the two traits below. A new command is a new handler in its
//! module and one line in the catalogue; the pipeline does not change (open for extension, closed for change).
//!
//! The modules follow the groups a permission may name: master data, journals, privacy, configuration, access, and
//! the reads.

use crate::{Gate, Principal, REGISTRY_VERSION, ReadSet, database, kernel_call};
use ledger_api::{CommandInfo, CommandRequest, ErrorBody, InputKind, InputSpec, Registry};
use serde_json::{Map, Value, json};
use sqlx::{Postgres, Transaction};
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

mod access;
mod approvals;
mod calculations;
mod configuration;
mod dictionary;
mod imports;
mod journal;
mod master_data;
pub(crate) mod privacy;
mod reads;
mod reports;
mod sections;

pub(crate) use access::ConfirmSignIn;
pub use access::NO_PAGE_KEY;
pub use approvals::Decision;

/// The future a handler gives back: boxed, so that handlers of every kind sit in one catalogue.
pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = Result<T, ErrorBody>> + Send + 'a>>;

/// What a command's handler is given: the command's transaction, already in the session of its actor, the business,
/// the command's key, and whether it is a preview.
pub struct Step<'a> {
    pub tx: &'a mut Transaction<'static, Postgres>,
    pub business: &'a str,
    /// The gate's modules, with the catalogue and the kinds of import they make with the core (M8, task 2c).
    pub modules: &'a crate::module::Modules,
    pub key: &'a str,
    /// The reason given with the command (M8).
    pub reason: Option<&'a str>,
    /// The command is a preview: whatever it writes is undone (M7, task 6b).
    pub preview: bool,
    /// The key that seals the approval page's secrets, when the service has one (M7, task 10b).
    pub page: Option<&'a ledger_control::signin::Seal>,
    /// The ledger's https address, when the service has one (M7, task 10b, part 3): links are whole with it.
    pub public: Option<&'a str>,
}

/// What a command's handler did: its result, and a secret to show once in the reply of the commit, under its name (a
/// credential, an enrolment link), which is never kept.
pub struct Done {
    pub result: Value,
    pub shown_once: Option<(&'static str, String)>,
    /// What the reply warns of, beside the rules' own warnings (M8).
    pub warnings: Vec<Value>,
}

impl Done {
    pub fn of(result: Value) -> Self {
        Self {
            result,
            shown_once: None,
            warnings: Vec::new(),
        }
    }
}

/// What a command moves in money: what a permission's limit on an amount is kept on (M8). A command that says `Nothing`
/// takes no such limit: `permission.set` refuses it, as it would do nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moves {
    Nothing,
    /// The positive money lines it is given: a journal's.
    Lines,
    /// The total of the document it makes, tax in it, discounts off.
    Document,
    /// This amount of its answer, in the currency of the document it makes.
    Answer(&'static str),
    /// The money its entries put anywhere, one side of each entry.
    Written,
}

/// A part of a command's answer that is of a field class (`cost`), by its path: `lines.cost_minor` is that field of every line.
/// Who may not read the class is answered without it (M8, `classed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classed {
    pub class: &'static str,
    pub path: &'static str,
}

/// Something a command knows once it has run, for the rules to judge beside its inputs (M8): an amount of money or a count, zero
/// or more, as a decimal text. What an input can't say: what a paper has given back in all, what a sale loses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fact {
    pub name: &'static str,
    /// What it is, for whoever writes a rule.
    pub is: &'static str,
    /// How a command that waits for it says it, `{}` being the amount.
    pub says: &'static str,
    /// How a command that goes through warns of it, with the amount and without; none where it warns of nothing.
    pub warns: Option<(&'static str, &'static str)>,
    /// The field class of the amount: who may not read it is told that it is so, and not how much.
    pub class: Option<&'static str>,
}

/// What a command's `effective_at` dates (M8). It decides what a held command without one stands on once it is approved: what
/// happened stands on the day it was asked; a change of a record holds from its approval, as it would else lie behind a
/// change made while it waited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dates {
    /// An entry or a document: a sale, a refund, a journal.
    Entry,
    /// A record's version: a party, an item, an employee.
    Record,
}

/// A command's handler. It writes through the kernel's functions in the transaction it is given, and nowhere else.
pub trait Handler: Send + Sync {
    /// The definition the contract shows: name, summary, inputs.
    fn info(&self) -> CommandInfo;

    /// The group a permission may name instead of the command.
    fn group(&self) -> &'static str;

    /// What its `effective_at` dates: every command that takes one says it, a test over the registry asks (M8).
    fn dates(&self) -> Option<Dates> {
        None
    }

    /// What it moves in money, for the limits of a permission (M8).
    fn moves(&self) -> Moves {
        Moves::Nothing
    }

    /// The parts of its answer that are of a field class: `describe` names them, and the gate leaves them out for who may not
    /// read the class (M8). A command whose answer tells a cost says so here; a test runs them all and asks.
    fn classed(&self) -> Vec<Classed> {
        Vec::new()
    }

    /// The names in its answer of the papers it makes, each a document's number: what one of them can't be printed without is said with the
    /// answer (M8).
    fn papers(&self) -> &'static [&'static str] {
        &[]
    }

    /// What it knows once it has run, for its rules (M8). Its names are its inputs' neighbours: `Modules::new` refuses one that
    /// an input or a fact of the core has.
    fn facts(&self) -> Vec<Fact> {
        Vec::new()
    }

    /// Those facts of this run, by name: asked after it, in its transaction. One that can't be worked out fails the command: it
    /// never counts as nothing.
    fn known<'a>(
        &'a self,
        _step: Step<'a>,
        _inputs: &'a Value,
        _result: &'a Value,
    ) -> Boxed<'a, Value> {
        Box::pin(async { Ok(Value::Object(Map::new())) })
    }

    /// The inputs that are of a field class, by the same paths: left out of an event shown to who may not read the class (M8).
    /// A held request shows them: who decides must see what they decide.
    fn classed_inputs(&self) -> Vec<Classed> {
        Vec::new()
    }

    /// Whether it is refused without a reason: `describe` says so (M8).
    fn needs_reason(&self) -> bool {
        false
    }

    /// Its inputs that are not required one by one, yet without which it is refused: its example shows them too (M8).
    fn shown_too(&self) -> &'static [&'static str] {
        &[]
    }

    /// A module command may add a core record, including its business-defined fields.
    fn dictionary_target(&self) -> Option<crate::dictionary::Target> {
        None
    }

    /// Canonicalise optional inputs before validation. Replay still compares the original request.
    fn normalize(&self, _inputs: &mut Map<String, Value>) {}

    /// A check of the request beyond the form of its inputs, made before the transaction opens. None by default.
    fn check(&self, _request: &CommandRequest) -> Result<(), String> {
        Ok(())
    }

    /// The same check, given the gate's catalogue, for a check that names other commands (a rule's `applies_to`): the
    /// gate calls this one (M8, task 2c). By default, `check`.
    fn check_with(&self, request: &CommandRequest, _catalogue: &Catalogue) -> Result<(), String> {
        self.check(request)
    }

    /// What the command's outcome depends on, named from its inputs: what its state token covers (M4, task 3).
    /// Nothing by default; the token then binds the command and its inputs only.
    fn reads(&self, _inputs: &Value) -> ReadSet {
        ReadSet::default()
    }

    /// Whether only the actor `job` may run it, as the core's `jobs::JOB_ONLY` (M8, task 2c: a module's command a
    /// job runs says so here).
    fn job_only(&self) -> bool {
        false
    }

    /// Whether only a person ever does it, whatever an agent holds: a decision, a key made or taken back. The command refuses by
    /// itself; this says so before, so that no door tells an agent of it (M8, task T14a).
    fn persons_only(&self) -> bool {
        self.decision() == Some(Decision::Approve)
    }

    /// A module's commands for installing its pack data have the same protection as the core's `packs::INSTALLER_ONLY`.
    fn installer_only(&self) -> bool {
        false
    }

    /// A decision on a held command (M4, task 5): the pipeline gives it to `Gate::decide`. None for every other command.
    fn decision(&self) -> Option<Decision> {
        None
    }

    /// Do the command.
    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done>;

    /// The units the command landed in, which the actor's permission must reach (M3, task 5). By default, those the
    /// kernel wrote to in this transaction.
    fn landing<'a>(&'a self, step: Step<'a>, _inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async move {
            sqlx::query_scalar("select kernel.units_written()")
                .fetch_one(&mut **step.tx)
                .await
                .map_err(database)
        })
    }

    /// The units the inputs alone say the command lands in, asked before it runs (M8): a location, an account or a unit
    /// they name. It must not look at a document they name: whether that is in reach is its lookup's to say, in the
    /// words of one that does not exist. None by default, and none for what does not exist: the command says so.
    fn lands_first<'a>(&'a self, _step: Step<'a>, _inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// The inputs the event keeps. All of them by default.
    fn recorded(&self, inputs: &Value, _result: &Value) -> Value {
        inputs.clone()
    }
}

/// Where an entry lands, from the unit and the accounts it names: the kernel's own choice, asked before it is written.
pub(super) async fn entry_lands(
    step: Step<'_>,
    unit: Option<&str>,
    accounts: Vec<&str>,
) -> Result<Vec<String>, ErrorBody> {
    let accounts: Vec<String> = accounts.into_iter().map(str::to_string).collect();
    let unit: Option<String> = sqlx::query_scalar("select kernel.entry_lands($1, $2)::text")
        .bind(unit)
        .bind(&accounts)
        .fetch_one(&mut **step.tx)
        .await
        .map_err(database)?;
    Ok(unit.into_iter().collect())
}

/// The units the inputs name (`unit`, `under`), and the root for a new unit given no parent.
async fn named_units(
    step: Step<'_>,
    inputs: &Value,
    root_without_parent: bool,
) -> Result<Vec<String>, ErrorBody> {
    let codes: Vec<String> = ["unit", "under"]
        .iter()
        .filter_map(|field| inputs.get(*field).and_then(Value::as_str))
        .map(str::to_uppercase)
        .chain((root_without_parent && inputs.get("under").is_none()).then(|| "ROOT".to_string()))
        .collect();
    sqlx::query_scalar(
        "select coalesce(array_agg(id::text), '{}') from foundation.org_unit \
          where business_id = $1::uuid and code = any($2)",
    )
    .bind(step.business)
    .bind(&codes)
    .fetch_one(&mut **step.tx)
    .await
    .map_err(database)
}

/// A read's handler. It writes nothing.
pub trait ReadHandler: Send + Sync {
    /// The definition the contract shows.
    fn info(&self) -> CommandInfo;

    /// The group a permission may name instead of the read.
    fn group(&self) -> &'static str;

    /// Whether some of what it reads may be the asker's own (`own`): it is shown to everybody then (M8, task T14a).
    fn has_own(&self) -> bool {
        false
    }

    /// Whether what is asked for is the principal's own, so that it may be read without a permission (GAT-029). Asked
    /// only once the permission is refused. Nothing is anyone's own by default.
    fn own<'a>(
        &'a self,
        _gate: &'a Gate,
        _principal: &'a Principal,
        _inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, bool> {
        Box::pin(async { Ok(false) })
    }

    /// Do the read, as the principal.
    fn run<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value>;
}

/// A catalogue of handlers, in the order the contract lists them: the core's, then each module's (M8, task 2c), with
/// the owner of every name that is not the core's.
pub struct Catalogue {
    commands: Vec<(String, Box<dyn Handler>)>,
    reads: Vec<(String, Box<dyn ReadHandler>)>,
    /// The module that owns a command or read; a name not here is the core's.
    owners: Vec<(String, &'static str)>,
    /// What the modules print of their own documents.
    printed: Vec<(&'static str, &'static str)>,
    /// The registry version: the core's, then `+<module>.<version>` for each module, by name.
    version: String,
}

/// The core's catalogue, made once: what the free functions `registry()` and `group_of()` read.
/// The core's only; a gate with modules has more: use `Gate::catalogue()`.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(Catalogue::core)
}

impl Catalogue {
    /// The core's handlers and nothing else.
    pub fn core() -> Self {
        Self::new(&ledger_control::imports::CORE_IMPORT_KINDS)
    }

    /// The core's handlers, then each module's, modules in the order given (by name: `Modules::new` sorts them and
    /// has already refused a name claimed twice).
    pub(crate) fn with_modules(
        modules: &[Box<dyn crate::module::Module>],
        kinds: &[ledger_control::imports::ImportKind],
    ) -> Self {
        let mut catalogue = Self::new(kinds);
        for module in modules {
            let owner = module.name();
            for handler in module.commands() {
                let name = handler.info().name;
                catalogue.owners.push((name.clone(), owner));
                catalogue.commands.push((name, handler));
            }
            for handler in module.reads() {
                let name = handler.info().name;
                catalogue.owners.push((name.clone(), owner));
                catalogue.reads.push((name, handler));
            }
            catalogue
                .printed
                .extend(crate::module::printed_names(module.as_ref()));
            catalogue
                .version
                .push_str(&format!("+{owner}.{}", module.version()));
        }
        catalogue
    }

    /// The module that owns a command or read; none for the core's, and for a name the catalogue does not know.
    pub fn owner(&self, name: &str) -> Option<&'static str> {
        self.owners
            .iter()
            .find(|(owned, _)| owned == name)
            .map(|(_, owner)| *owner)
    }

    /// The names a template may use beside the core's: what the modules print of their own documents, each with
    /// its part.
    pub fn printed(&self) -> &[(&'static str, &'static str)] {
        &self.printed
    }

    /// Every command's handler.
    pub(crate) fn every_command(&self) -> impl Iterator<Item = &dyn Handler> {
        self.commands.iter().map(|(_, handler)| handler.as_ref())
    }

    /// The registry version: the core's, and each module's after it.
    pub fn version(&self) -> &str {
        &self.version
    }

    fn new(kinds: &[ledger_control::imports::ImportKind]) -> Self {
        // in the contract's order, which is the order the commands came in: a new one is one more line here
        let commands: Vec<Box<dyn Handler>> = vec![
            Box::new(master_data::account_add()),
            Box::new(master_data::item_add()),
            Box::new(master_data::item_update()),
            Box::new(master_data::variant_add()),
            Box::new(master_data::variant_close()),
            Box::new(master_data::externalid_map()),
            Box::new(journal::PostJournal),
            Box::new(master_data::party_add()),
            Box::new(master_data::party_update()),
            Box::new(journal::hold_post()),
            Box::new(journal::hold_void()),
            Box::new(journal::document_move()),
            Box::new(journal::event_reverse()),
            Box::new(privacy::RedactParty),
            Box::new(master_data::party_merge()),
            Box::new(configuration::unit_add()),
            Box::new(configuration::unit_update()),
            Box::new(configuration::unit_move()),
            Box::new(configuration::unit_close()),
            Box::new(configuration::dimension_define()),
            Box::new(configuration::dimension_retire()),
            Box::new(configuration::dimvalue_add()),
            Box::new(configuration::dimvalue_update()),
            Box::new(configuration::dimvalue_close()),
            Box::new(access::actor_add()),
            Box::new(access::actor_disable()),
            Box::new(access::IssueCredential),
            Box::new(access::credential_revoke()),
            Box::new(access::role_add()),
            Box::new(access::SetPermission),
            Box::new(access::role_grant()),
            Box::new(access::role_revoke()),
            // M4
            Box::new(configuration::rule_set()),
            Box::new(configuration::rule_retire()),
            Box::new(approvals::approval_approve()),
            Box::new(approvals::approval_reject()),
            Box::new(approvals::approval_expire()),
            // M5
            Box::new(dictionary::field_add()),
            Box::new(dictionary::field_rename()),
            Box::new(dictionary::field_retire()),
            Box::new(dictionary::field_restore()),
            Box::new(dictionary::field_update()),
            Box::new(configuration::followup_close()),
            Box::new(configuration::reconcile_report()),
            Box::new(configuration::audit_checkpoint()),
            Box::new(calculations::ratetable_define()),
            Box::new(calculations::raterow_set()),
            Box::new(calculations::DefineCalculation),
            Box::new(calculations::calculation_retire()),
            Box::new(calculations::PostCalculation),
            Box::new(calculations::RecheckCalculations),
            Box::new(calculations::task_close()),
            // M7: the installer's own
            Box::new(configuration::pack_begin()),
            Box::new(configuration::pack_finish()),
            Box::new(configuration::rule_install()),
            Box::new(configuration::pack_retire()),
            Box::new(configuration::pack_release()),
            Box::new(configuration::rule_uninstall()),
            Box::new(reports::subject_install()),
            Box::new(reports::subject_retire()),
            Box::new(reports::DefineMeasure),
            Box::new(reports::measure_retire()),
            Box::new(reports::InstallMeasure),
            Box::new(reports::measure_uninstall()),
            Box::new(reports::SaveReport),
            Box::new(reports::report_retire()),
            Box::new(imports::import_upload(kinds)),
            Box::new(imports::MapImport),
            Box::new(imports::import_preview()),
            Box::new(imports::ApplyImport),
            Box::new(imports::import_cancel()),
            Box::new(imports::CloseImport),
            Box::new(imports::profile_apply()),
            // the approval page's sign-in (M7, task 10b)
            Box::new(access::EnrolSignIn),
            Box::new(access::signin_revoke()),
            // a person makes a key for their own agent (M8, task T14d)
            Box::new(access::ConnectAgent),
            // the installer's five new sections, and the business's settings (M8, task 3)
            Box::new(sections::doctype_define()),
            Box::new(sections::doctype_retire()),
            Box::new(sections::linkkind_define()),
            Box::new(sections::linkkind_retire()),
            Box::new(sections::taxcode_define()),
            Box::new(sections::taxcode_retire()),
            Box::new(sections::template_define()),
            Box::new(sections::template_retire()),
            Box::new(sections::taxreturn_define()),
            Box::new(sections::taxreturn_retire()),
            Box::new(sections::setting_define()),
            Box::new(sections::setting_retire()),
            Box::new(sections::setting_set()),
            Box::new(sections::setting_unset()),
            // who holds a key, and a key that guesses (M8)
            Box::new(access::credential_takeback()),
            Box::new(access::key_report()),
            // a shop closed by mistake (M8)
            Box::new(configuration::unit_open()),
        ];
        let reads: Vec<Box<dyn ReadHandler>> = vec![
            Box::new(reads::dimension_list()),
            Box::new(reads::actor_me()),
            Box::new(reads::unit_list()),
            Box::new(reads::event_list()),
            Box::new(reads::audit_verify()),
            Box::new(reads::document_get()),
            Box::new(reads::record_get()),
            Box::new(reads::balance_list()),
            Box::new(reads::state_hash()),
            // M4
            Box::new(reads::rule_list()),
            Box::new(approvals::GetRequest),
            Box::new(approvals::ListRequests),
            Box::new(reads::status_get()),
            // M5
            Box::new(dictionary::field_list()),
            Box::new(reads::rule_check()),
            Box::new(reads::task_list()),
            Box::new(calculations::raterow_find()),
            Box::new(calculations::calculation_explain()),
            // M7
            Box::new(reads::pack_list()),
            Box::new(reads::report_query()),
            Box::new(reads::measure_list()),
            Box::new(reads::report_run()),
            Box::new(reads::report_list()),
            Box::new(reads::import_list()),
            Box::new(reads::import_describe()),
            Box::new(reads::profile_export()),
            Box::new(reads::setup_questions()),
            Box::new(reads::setup_answer()),
            Box::new(reads::setup_plan()),
            // M7, task 8
            Box::new(reads::entry_list()),
            Box::new(reads::export_entries()),
            Box::new(reads::account_list()),
            Box::new(reads::record_list()),
            Box::new(reads::export_records()),
            Box::new(reads::document_render()),
            Box::new(sections::taxreturn_get()),
            Box::new(sections::setting_get()),
            Box::new(sections::setting_list()),
            Box::new(reads::report_render()),
            Box::new(access::signin_list()),
            Box::new(access::credential_list()),
            Box::new(access::grant_list()),
            // M7, task 9f
            Box::new(reads::business_describe()),
        ];
        Self {
            commands: commands
                .into_iter()
                .map(|handler| (handler.info().name, handler))
                .collect(),
            reads: reads
                .into_iter()
                .map(|handler| (handler.info().name, handler))
                .collect(),
            owners: Vec::new(),
            printed: Vec::new(),
            version: REGISTRY_VERSION.to_string(),
        }
    }

    /// The handler of a command.
    pub fn command(&self, name: &str) -> Option<&dyn Handler> {
        self.commands
            .iter()
            .find(|(command, _)| command == name)
            .map(|(_, handler)| handler.as_ref())
    }

    /// The commands that move money among those `named` says, by name and group: a permission's resource, or what a rule
    /// applies to.
    pub fn moving(&self, named: impl Fn(&str, &str) -> bool) -> Vec<String> {
        self.commands
            .iter()
            .filter(|(name, handler)| {
                handler.moves() != Moves::Nothing && named(name, handler.group())
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// The handler of a read.
    pub fn read(&self, name: &str) -> Option<&dyn ReadHandler> {
        self.reads
            .iter()
            .find(|(read, _)| read == name)
            .map(|(_, handler)| handler.as_ref())
    }

    pub(crate) fn dictionary_target(&self, name: &str) -> Option<crate::dictionary::Target> {
        crate::dictionary::target(name).or_else(|| self.command(name)?.dictionary_target())
    }

    /// Every command's name, in the contract's order.
    pub fn command_names(&self) -> Vec<String> {
        self.commands.iter().map(|(name, _)| name.clone()).collect()
    }

    /// Every read's name, in the contract's order.
    pub fn read_names(&self) -> Vec<String> {
        self.reads.iter().map(|(name, _)| name.clone()).collect()
    }

    /// The group of a command or read; "unlisted" for a name the catalogue does not know, which only `group:*`
    /// covers.
    /// Every command with its group: what a rule of the expression kind may apply to (M5, task 6). A module's command
    /// carries its inputs, which are facts of its rules (M8, task 5a); a core command's facts are the core's.
    pub fn rule_commands(&self) -> Vec<ledger_control::expressions::RuleCommand> {
        self.commands
            .iter()
            .map(|(name, handler)| ledger_control::expressions::RuleCommand {
                name: name.clone(),
                group: handler.group().to_string(),
                inputs: {
                    let mut inputs = if self.owners.iter().any(|(owned, _)| owned == name) {
                        handler.info().inputs
                    } else {
                        Vec::new()
                    };
                    // what it knows once it has run is read as an input is: a number
                    inputs.extend(
                        handler.facts().iter().map(|fact| {
                            InputSpec::new(fact.name, InputKind::Decimal, false, fact.is)
                        }),
                    );
                    inputs
                },
            })
            .collect()
    }

    pub fn group(&self, name: &str) -> &'static str {
        if let Some(handler) = self.command(name) {
            return handler.group();
        }
        self.read(name)
            .map_or("unlisted", |handler| handler.group())
    }

    /// The contract: every command and read, as the handlers define them.
    pub fn registry(&self) -> Registry {
        Registry {
            version: self.version.clone(),
            commands: self.commands.iter().map(|(_, h)| h.info()).collect(),
            reads: self.reads.iter().map(|(_, h)| h.info()).collect(),
        }
    }
}

/// Where a command lands, for the check of reach.
#[derive(Clone, Copy)]
pub(crate) enum Landing {
    /// The units the kernel wrote to.
    Written,
    /// The units the inputs name (`unit`, `under`), and the root for a new unit given no parent.
    NamedUnits { root_without_parent: bool },
}

/// A check of a command's request that reads the gate's catalogue (M8, task 2c).
type CheckAgainst = fn(&CommandRequest, &Catalogue) -> Result<(), String>;

/// A fact of a core command, and what works it out once the command has run (M8).
type Knows = (Fact, for<'a> fn(Step<'a>, &'a Value) -> Boxed<'a, Value>);

/// A command that is one call of a kernel or control function with its inputs as given: most commands are. The
/// kernel applies its own defaults (an item's kind, whether an account may go negative).
pub(crate) struct Call {
    info: CommandInfo,
    group: &'static str,
    sql: &'static str,
    keep: fn(&Value, &Value) -> Value,
    check: fn(&CommandRequest) -> Result<(), String>,
    /// A check that reads the gate's catalogue (M8, task 2c): a rule's command must be one of it.
    check_against: Option<CheckAgainst>,
    landing: Landing,
    reading: fn(&Value) -> ReadSet,
    /// What the reply warns of, from the inputs (M8).
    warning: fn(&Value, &Catalogue) -> Option<Value>,
    /// What the reply warns of, from the database after the command: one value, or null. $1 is the business, $2 the inputs.
    warning_by: Option<&'static str>,
    /// What the answer says beside the function's own, from the inputs: a name and a value (M8).
    saying: fn(&Value, &Catalogue) -> Option<(&'static str, Value)>,
    shown_too: &'static [&'static str],
    /// The parts of its answer that tell what goods cost.
    costs: &'static [&'static str],
    moves: Moves,
    dates: Option<Dates>,
    knows: Option<Knows>,
}

impl Call {
    pub(crate) fn new(
        info: impl FnOnce() -> CommandInfo,
        group: &'static str,
        sql: &'static str,
    ) -> Self {
        Self {
            info: info(),
            group,
            sql,
            keep: |inputs, _| inputs.clone(),
            check: |_| Ok(()),
            check_against: None,
            landing: Landing::Written,
            reading: |_| ReadSet::default(),
            warning: |_, _| None,
            warning_by: None,
            saying: |_, _| None,
            shown_too: &[],
            costs: &[],
            moves: Moves::Nothing,
            dates: None,
            knows: None,
        }
    }

    /// What the reply warns of, from the inputs: the command is done all the same.
    pub(crate) fn warning(mut self, warning: fn(&Value, &Catalogue) -> Option<Value>) -> Self {
        self.warning = warning;
        self
    }

    /// What the reply warns of, asked of the database after the command.
    pub(crate) fn warning_by(mut self, sql: &'static str) -> Self {
        self.warning_by = Some(sql);
        self
    }

    /// What the answer says beside the function's own.
    pub(crate) fn saying(
        mut self,
        saying: fn(&Value, &Catalogue) -> Option<(&'static str, Value)>,
    ) -> Self {
        self.saying = saying;
        self
    }

    /// What its `effective_at` dates.
    pub(crate) fn dating(mut self, dates: Dates) -> Self {
        self.dates = Some(dates);
        self
    }

    /// What it knows once it has run, for the rules.
    pub(crate) fn knowing(mut self, knows: Knows) -> Self {
        self.knows = Some(knows);
        self
    }

    /// What it moves in money.
    pub(crate) fn moving(mut self, moves: Moves) -> Self {
        self.moves = moves;
        self
    }

    /// These parts of its answer tell what goods cost.
    pub(crate) fn costing(mut self, paths: &'static [&'static str]) -> Self {
        self.costs = paths;
        self
    }

    /// Its example shows these inputs too.
    pub(crate) fn showing(mut self, inputs: &'static [&'static str]) -> Self {
        self.shown_too = inputs;
        self
    }

    /// What the event keeps of the inputs.
    pub(crate) fn keeping(mut self, keep: fn(&Value, &Value) -> Value) -> Self {
        self.keep = keep;
        self
    }

    /// A check of the request before the transaction.
    pub(crate) fn checked(mut self, check: fn(&CommandRequest) -> Result<(), String>) -> Self {
        self.check = check;
        self
    }

    /// A check of the request before the transaction, against the gate's catalogue.
    pub(crate) fn checked_against(mut self, check: CheckAgainst) -> Self {
        self.check_against = Some(check);
        self
    }

    /// Where the command lands.
    pub(crate) fn lands_on(mut self, landing: Landing) -> Self {
        self.landing = landing;
        self
    }

    /// What its outcome depends on, for the state token.
    pub(crate) fn reading(mut self, reading: fn(&Value) -> ReadSet) -> Self {
        self.reading = reading;
        self
    }
}

impl Handler for Call {
    fn info(&self) -> CommandInfo {
        self.info.clone()
    }

    fn group(&self) -> &'static str {
        self.group
    }

    fn check(&self, request: &CommandRequest) -> Result<(), String> {
        self.check_with(request, catalogue())
    }

    fn dates(&self) -> Option<Dates> {
        self.dates
    }

    fn moves(&self) -> Moves {
        self.moves
    }

    fn classed(&self) -> Vec<Classed> {
        let class = crate::classed::COST;
        self.costs
            .iter()
            .map(|path| Classed { class, path })
            .collect()
    }

    fn shown_too(&self) -> &'static [&'static str] {
        self.shown_too
    }

    fn facts(&self) -> Vec<Fact> {
        self.knows.iter().map(|(fact, _)| *fact).collect()
    }

    fn known<'a>(
        &'a self,
        step: Step<'a>,
        inputs: &'a Value,
        _result: &'a Value,
    ) -> Boxed<'a, Value> {
        match self.knows {
            Some((_, by)) => by(step, inputs),
            None => Box::pin(async { Ok(json!({})) }),
        }
    }

    fn check_with(&self, request: &CommandRequest, catalogue: &Catalogue) -> Result<(), String> {
        (self.check)(request)?;
        match self.check_against {
            Some(check) => check(request, catalogue),
            None => Ok(()),
        }
    }

    fn reads(&self, inputs: &Value) -> ReadSet {
        (self.reading)(inputs)
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let mut done = kernel_call(step.tx, self.sql, inputs.clone())
                .await
                .map(Done::of)?;
            done.warnings
                .extend((self.warning)(inputs, step.modules.catalogue()));
            if let Some(sql) = self.warning_by {
                let warned: Option<Value> = sqlx::query_scalar(sql)
                    .bind(step.business)
                    .bind(inputs)
                    .fetch_one(&mut **step.tx)
                    .await
                    .map_err(database)?;
                done.warnings.extend(warned);
            }
            if let Some((name, value)) = (self.saying)(inputs, step.modules.catalogue()) {
                done.result[name] = value;
            }
            Ok(done)
        })
    }

    fn landing<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async move {
            match self.landing {
                Landing::Written => sqlx::query_scalar("select kernel.units_written()")
                    .fetch_one(&mut **step.tx)
                    .await
                    .map_err(database),
                Landing::NamedUnits {
                    root_without_parent,
                } => named_units(step, inputs, root_without_parent).await,
            }
        })
    }

    fn lands_first<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async move {
            let Landing::NamedUnits {
                root_without_parent,
            } = self.landing
            else {
                return Ok(Vec::new());
            };
            named_units(step, inputs, root_without_parent).await
        })
    }

    fn recorded(&self, inputs: &Value, result: &Value) -> Value {
        (self.keep)(inputs, result)
    }
}

/// An input that is a code.
fn code(name: &str, required: bool, summary: &str) -> InputSpec {
    InputSpec::new(name, InputKind::Code, required, summary)
}

/// An input that is text.
fn text(name: &str, required: bool, summary: &str) -> InputSpec {
    InputSpec::new(name, InputKind::Text, required, summary)
}
