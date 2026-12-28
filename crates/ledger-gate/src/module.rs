//! The module seam (milestone M8, task 2c; design `m8-shop-track.md`, section 17; decision 0018). A domain module is a
//! crate, `ledger-mod-<name>`, that implements [`Module`] and uses nothing of the gate but what this module exports.
//! `ledgerd` alone lists the modules and hands them to the gate ([`Modules::new`], then `Gate::with_modules`).
//!
//! What a module registers: its commands and reads (ordinary handlers), its migrations (its own folder, schema
//! `mod_<name>`, applied after the whole core), its domain pack (a manifest whose header says `module = "<name>"`),
//! its pack sections, and its kinds of task, import and job. A feed consumer is a job ([`FeedJob`]).
//!
//! `Modules::new` checks the modules among themselves and against the core before anything opens: a name, a group or
//! a kind claimed twice stops it, naming both owners (case MOD-001).

use crate::handlers::{Catalogue, catalogue};
pub use crate::packs;
pub use crate::{Gate, Principal};
use ledger_api::{CommandRequest, ErrorBody, ErrorCode};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub use crate::classed::{COST, WITHOUT};
pub use crate::dictionary::Target;
pub use crate::handlers::{Boxed, Classed, Dates, Done, Fact, Handler, Moves, ReadHandler, Step};
pub use crate::imports::outside_columns;
pub use crate::{ReadSet, database, kernel_call};
pub use ledger_api::{CommandInfo, InputKind, InputSpec};
pub use ledger_control::cells;
pub use ledger_control::imports::{
    Group as ImportGroup, GroupPlan as ImportGroupPlan, ImportKind, Mapping as ImportMapping,
    RowCommand, RowFault, RowPlan, Target as ImportTarget, plain as plain_word,
};
pub use ledger_kernel::ModuleMigrations;

/// The core handler a module extends, with its input contract and event privacy policy.
pub fn core_command(name: &str) -> Option<&'static dyn Handler> {
    catalogue().command(name)
}

/// The kinds of task the core ships (migrations 0027, 0032, 0060).
pub const CORE_TASK_KINDS: [&str; 4] = ["follow-up", "flag", "reconcile", "chain"];

/// A domain module: what it registers with the gate.
pub trait Module: Send + Sync {
    /// Its word: lower-case letters and digits, a letter first (`stock`). Its schema is `mod_<name>`, its domain
    /// pack's code is `<name>`, and its migrations are recorded under it.
    fn name(&self) -> &'static str;

    /// Its own registry version (`1`), changed whenever its commands or their inputs change. The gate's registry
    /// version is the core's followed by each module's.
    fn version(&self) -> &'static str;

    /// Its commands.
    fn commands(&self) -> Vec<Box<dyn Handler>> {
        Vec::new()
    }

    /// Its reads.
    fn reads(&self) -> Vec<Box<dyn ReadHandler>> {
        Vec::new()
    }

    /// Its migrations, embedded: none for a module with no tables.
    fn migrations(&self) -> Option<ModuleMigrations> {
        None
    }

    /// Its domain pack's manifest, as text: the header names the module (`module = "<name>"`).
    fn domain_pack(&self) -> &'static str;

    /// The installer's sections for the module's own data, filed in a manifest under the module's name.
    fn sections(&self) -> Vec<crate::packs::SectionDef> {
        Vec::new()
    }

    /// The kinds of task it opens. Its migration registers them in `control.task_kind`.
    fn task_kinds(&self) -> Vec<&'static str> {
        Vec::new()
    }

    /// The kinds of import it plans. Its migration registers them in `control.import_kind`.
    fn import_kinds(&self) -> Vec<ImportKind> {
        Vec::new()
    }

    /// How a file's columns differ from the inputs of its command, if at all.
    fn import_columns(&self, _kind: &str) -> Option<&dyn ImportColumns> {
        None
    }

    /// What it prints of its own documents (M8): names a template's header and its totals may use beside the
    /// core's. None by default.
    fn printed(&self) -> Option<Printed> {
        None
    }

    /// Its jobs, a feed consumer among them. Its migration registers their kinds in `control.job_kind`.
    fn jobs(&self) -> Vec<Box<dyn Job>> {
        Vec::new()
    }

    /// Which of these objects of one of its own kinds the business has already (M8): each `{kind, code, must, own}`, as
    /// `control.there` gives the core's. None by default.
    fn there<'a>(
        &'a self,
        _gate: &'a Gate,
        _kind: &'a str,
        _codes: &'a [String],
    ) -> Boxed<'a, Vec<Value>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Its own sections of the business's profile, each with its entries (M8). An account that is in one of them by its
    /// code is not among the profile's accounts. None by default.
    fn profiled<'a>(&'a self, _gate: &'a Gate) -> Boxed<'a, Vec<(&'static str, Vec<Value>)>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Words for what the business holds in the module's tables ("3 open counts"): its domain pack is not removed
    /// while there are any. None by default.
    fn held<'a>(&'a self, _gate: &'a Gate) -> Boxed<'a, Vec<String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// A module's own fields of a printed document.
#[derive(Debug, Clone, Copy)]
pub struct Printed {
    /// Each name, the module's word and a dot in front (`sales.due_on`), with the label it is printed under.
    pub fields: &'static [(&'static str, &'static str)],
    /// The same for the totals: a name's value is a list, `[{label, amount_minor}]`, and prints a line for each.
    pub amounts: &'static [(&'static str, &'static str)],
    /// The statement that gives a document's values, as one JSON object by name: `$1` is the document's number. It runs in
    /// the reader's session, after the document was found in it.
    pub sql: &'static str,
}

/// An import whose rows take columns specific to the business, such as one per channel.
/// The usual mapping checks, duplicate handling and dry run of each command still apply.
pub trait ImportColumns: Send + Sync {
    /// Adapt the command's fields for describe, map and planning, in the batch's business.
    fn targets<'a>(
        &'a self,
        tx: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
        business: &'a str,
        targets: &'a mut Vec<ImportTarget>,
    ) -> Boxed<'a, ()>;

    /// A field whose value must come from the row and cannot be fixed for the whole file.
    fn column_only(&self, _field: &str) -> bool {
        false
    }

    /// A field that is one value for the whole file: no column gives it (M8, task 9a).
    fn file_only(&self, _field: &str) -> bool {
        false
    }

    /// A field whose value becomes an attribute of a variant, of a name the file says itself (M8): who may not read one of the business's
    /// fields of a variant is shown no value of such a column.
    fn of_a_variant(&self, _field: &str) -> bool {
        false
    }

    /// What a preview says of the file's columns that no mapping has: one that would be missed (M8, task 9b).
    fn unread(&self, _headers: &[String]) -> Vec<String> {
        Vec::new()
    }

    /// Why a mapping, whole by the usual checks, is refused all the same (M8, task 9a).
    fn mapped(&self, _mapping: &ImportMapping) -> Option<String> {
        None
    }

    /// Assemble the mapped inputs in both preview and apply. A warning is per column and
    /// must name no value from the file, as the preview shows it to every importer.
    fn row(
        &self,
        mapping: &ImportMapping,
        uploaded_at: &str,
        inputs: &mut serde_json::Map<String, Value>,
        warnings: &mut std::collections::BTreeSet<String>,
    );

    /// Why a row whose group has no name is nothing to book and nothing wrong (M8, task 9b): a payment not paid out yet, a
    /// product's further picture. None: it is a fault.
    fn nameless(&self, _kind: &str, _values: &BTreeMap<String, String>) -> Option<String> {
        None
    }

    /// Plan the groups of a page, one plan a group, in their order (M8, task 9a): for a kind with `group_by`. In the reader's
    /// transaction, or in the one that records the page: it reads, and writes nothing. An error refuses the whole file.
    fn groups<'a>(
        &'a self,
        _tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        _batch: &'a str,
        _mapping: &'a ImportMapping,
        _groups: &'a [ImportGroup],
    ) -> Boxed<'a, Vec<ImportGroupPlan>> {
        Box::pin(async {
            Err(ErrorBody::new(
                ErrorCode::Error,
                "this kind of import has no groups",
            ))
        })
    }

    /// What the whole file asks a person, and by which answers it is read, each under the name a preview gives it (M8): what stands in many
    /// rows is said once. Each has a `count`, which is all that is told to who may not see the file's cells. None by default.
    fn asks<'a>(
        &'a self,
        _tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        _batch: &'a str,
        _mapping: &'a ImportMapping,
    ) -> Boxed<'a, Vec<(&'static str, Value)>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    /// Write what a recorded page leaves beside its commands (`settle` of its groups), in the event of `import.apply`.
    fn settled<'a>(
        &'a self,
        _tx: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
        _mapping: &'a ImportMapping,
        _settle: Vec<Value>,
    ) -> Boxed<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}

/// A job: work nobody asks for by a command, done by the service as the actor `job`, one worker at a time.
pub trait Job: Send + Sync {
    /// Its kind, as `control.job_kind` holds it and `ledgerd job run` names it.
    fn kind(&self) -> &'static str;

    /// The time of day, on the business's own clock, it runs once a night after; none for a job of every tick.
    fn nightly_at(&self) -> Option<&'static str> {
        None
    }

    /// Do the work of one run, recorded as `run`. Its answer is the run's outcome. `count`, or `acted`, says in a whole number how much
    /// it did: a run of every tick that says 0 is not kept for ever, anything else counts as having done something.
    fn run<'a>(&'a self, gate: &'a Gate, run: &'a str) -> Boxed<'a, Value>;
}

/// A consumer of the feed: it acts on the events of the commands it names, through the gate, as the actor `job`.
pub trait FeedConsumer: Send + Sync {
    /// Its name: a kind of job.
    fn name(&self) -> &'static str;

    /// The commands whose events it acts on.
    fn commands(&self) -> &'static [&'static str];

    /// Act on one event (`seq`, `command`, `inputs`, `result`, ...). Every command it runs goes through the gate with a
    /// key made of its name and the event's number ([`Gate::feed_command`]), so acting twice on one event is a replay.
    fn on_event<'a>(&'a self, gate: &'a Gate, event: &'a Value) -> Boxed<'a, ()>;
}

/// The events a feed consumer reads at once, at most.
pub const FEED_PAGE: i64 = 100;

/// How long a consumer reads on in one run while there is more: the worker's other jobs wait for it.
const FEED_TURN: std::time::Duration = std::time::Duration::from_secs(10);

/// Whether a consumer reads another page: the last one was full, and its turn isn't over. Without this it took one page
/// at each round of the worker, and stood sixty thousand events behind a shop that sold fast (M8).
fn reads_on(read: usize, spent: std::time::Duration) -> bool {
    i64::try_from(read).is_ok_and(|read| read >= FEED_PAGE) && spent < FEED_TURN
}

/// Why reading by `seq` misses nothing: `kernel.append_event` takes the business's advisory lock before it numbers an
/// event and holds it until the transaction ends, so events commit in `seq` order, and no event of a lower `seq` can
/// still commit after a reader has seen a higher one. The feed depends on that lock: it must not be taken away.
///
/// A feed consumer run as a job (section 17.2.3): read the cursor; the events after it, up to a page; act on those
/// whose command it names; move the cursor from where it was read to the last event done; and again while there is
/// more ([`reads_on`]). A failure stops the run
/// with the cursor at the last event done before it, so the failed one is read again next time; a crash between an
/// action and the cursor's move repeats the action, and its key makes it a replay.
pub struct FeedJob<C>(pub C);

impl<C: FeedConsumer> Job for FeedJob<C> {
    fn kind(&self) -> &'static str {
        self.0.name()
    }

    fn run<'a>(&'a self, gate: &'a Gate, _run: &'a str) -> Boxed<'a, Value> {
        Box::pin(async move {
            let name = self.0.name();
            let began = std::time::Instant::now();
            let mut from = gate.feed_cursor(name).await?;
            let (mut read, mut acted) = (0_usize, 0_i64);
            loop {
                // through the ordinary read, as the actor `job`: what a consumer reads is what its grants allow (the
                // module grants its job `read:event.list`)
                let asked = json!({"after": from, "limit": FEED_PAGE});
                let reader = Principal::built_in("job");
                let reply = gate
                    .read_as(&reader, "event.list", asked.as_object().expect("an object"))
                    .await;
                let page = match reply.result_value() {
                    Some(page) if reply.is_ok() => page.clone(),
                    _ => {
                        // its own words, with the feed's: a refusal says only "not permitted"
                        let mut error = reply
                            .error_body()
                            .cloned()
                            .unwrap_or_else(|| ErrorBody::new(ErrorCode::Error, "no answer"));
                        error.message = format!(
                            "the feed consumer {name} cannot read event.list: {}",
                            error.message
                        );
                        return Err(error);
                    }
                };
                let events = page["events"].as_array().cloned().unwrap_or_default();
                let mut at = from;
                for event in &events {
                    let seq = event["seq"].as_i64().unwrap_or(at);
                    let named = event["command"]
                        .as_str()
                        .is_some_and(|command| self.0.commands().contains(&command));
                    if named {
                        if let Err(error) = self.0.on_event(gate, event).await {
                            if at > from {
                                gate.move_feed_cursor(name, from, at).await?;
                            }
                            return Err(error);
                        }
                        acted += 1;
                    }
                    at = seq;
                }
                if at > from {
                    gate.move_feed_cursor(name, from, at).await?;
                }
                (read, from) = (read + events.len(), at);
                if !reads_on(events.len(), began.elapsed()) {
                    return Ok(json!({"read": read, "acted": acted, "cursor": at}));
                }
            }
        })
    }
}

/// What each name is claimed by, by what it is a name of: a second claim is refused, naming both owners (MOD-001).
#[derive(Default)]
struct Claimed(BTreeMap<(&'static str, String), String>);

impl Claimed {
    fn claim(&mut self, what: &'static str, name: String, owner: &str) -> Result<(), String> {
        match self.0.get(&(what, name.clone())) {
            Some(first) => Err(format!(
                "the {what} {name} is claimed by {first} and by {owner}"
            )),
            None => {
                self.0.insert((what, name), owner.to_string());
                Ok(())
            }
        }
    }

    /// Claimed by `owner` unless it is already: the groups the core's commands share.
    fn keep(&mut self, what: &'static str, name: String, owner: &str) {
        self.0
            .entry((what, name))
            .or_insert_with(|| owner.to_string());
    }
}

/// The modules `ledgerd` wires, checked, with the catalogue the gate is built from.
pub struct Modules {
    list: Vec<Box<dyn Module>>,
    catalogue: Catalogue,
    jobs: Vec<(&'static str, Box<dyn Job>)>,
    import_kinds: Vec<ImportKind>,
}

/// The names a module prints of its own documents, each with the part of a template it may stand in.
pub(crate) fn printed_names(module: &dyn Module) -> Vec<(&'static str, &'static str)> {
    let of = |part, names: &'static [(&'static str, &'static str)]| {
        names.iter().map(move |(name, _)| (part, *name))
    };
    module
        .printed()
        .iter()
        .flat_map(|printed| of("header", printed.fields).chain(of("totals", printed.amounts)))
        .collect()
}

/// A module's name: lower-case letters and digits, a letter first, at most 31.
fn is_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && name.len() <= 31
}

impl Modules {
    /// No module, made once and shared: what a gate serves until it is given its modules.
    pub fn none_shared() -> std::sync::Arc<Self> {
        static NONE: std::sync::OnceLock<std::sync::Arc<Modules>> = std::sync::OnceLock::new();
        NONE.get_or_init(|| std::sync::Arc::new(Self::none()))
            .clone()
    }

    /// No module: the core alone.
    pub fn none() -> Self {
        Self {
            list: Vec::new(),
            catalogue: Catalogue::core(),
            jobs: Vec::new(),
            import_kinds: ledger_control::imports::CORE_IMPORT_KINDS.to_vec(),
        }
    }

    /// The modules, checked among themselves and against the core: every name, group and kind claimed once. The
    /// words of a refusal name the thing claimed and both owners.
    pub fn new(list: Vec<Box<dyn Module>>) -> Result<Self, String> {
        let core = catalogue();
        let mut list = list;
        list.sort_by_key(|module| module.name());
        // what each thing is claimed by, so a second claim names the first
        let mut claimed = Claimed::default();
        for name in core.command_names().into_iter().chain(core.read_names()) {
            claimed.claim("command", name, "core")?;
        }
        // a group of the core's is the core's, however many of its commands share it
        for name in core.command_names().into_iter().chain(core.read_names()) {
            claimed.keep("group", core.group(&name).to_string(), "core");
        }
        // `core` is the core's own word in the registries (their `owner`) and in every refusal: no module takes it
        claimed.claim("module", "core".into(), "the core")?;
        for kind in CORE_TASK_KINDS {
            claimed.claim("task kind", kind.into(), "core")?;
        }
        for kind in crate::jobs::CORE_JOB_KINDS {
            claimed.claim("job kind", kind.into(), "core")?;
        }
        for kind in ledger_control::imports::CORE_IMPORT_KINDS {
            claimed.claim("import kind", kind.kind.into(), "core")?;
        }
        for module in &list {
            let owner = module.name();
            if !is_name(owner) {
                return Err(format!(
                    "{owner:?} is not a module's name: lower-case letters and digits, a letter first, at most 31"
                ));
            }
            claimed.claim("module", owner.into(), owner)?;
            let mut groups: Vec<&'static str> = Vec::new();
            for handler in module.commands() {
                let info = handler.info();
                let mut taken: Vec<&str> = ledger_control::expressions::CORE_FACTS.to_vec();
                taken.extend(info.inputs.iter().map(|input| input.name.as_str()));
                for fact in handler.facts() {
                    if taken.contains(&fact.name) {
                        return Err(format!(
                            "module {owner}: {} has the fact {}, and an input or a fact of that name already",
                            info.name, fact.name
                        ));
                    }
                    taken.push(fact.name);
                }
                claimed.claim("command", info.name.clone(), owner)?;
                groups.push(handler.group());
            }
            for handler in module.reads() {
                claimed.claim("command", handler.info().name, owner)?;
                groups.push(handler.group());
            }
            groups.sort_unstable();
            groups.dedup();
            for group in groups {
                claimed.claim("group", group.into(), owner)?;
            }
            for kind in module.task_kinds() {
                claimed.claim("task kind", kind.into(), owner)?;
            }
            for kind in module.import_kinds() {
                claimed.claim("import kind", kind.kind.into(), owner)?;
            }
            for job in module.jobs() {
                claimed.claim("job kind", job.kind().into(), owner)?;
            }
            for (_, name) in printed_names(module.as_ref()) {
                if !name
                    .strip_prefix(owner)
                    .is_some_and(|rest| rest.starts_with('.') && rest.len() > 1)
                {
                    return Err(format!(
                        "module {owner} prints {name}: a field of its own begins with {owner}."
                    ));
                }
                claimed.claim("printed field", name.to_string(), owner)?;
            }
            for section in module.sections() {
                claimed.claim("section", format!("{owner}.{}", section.name), owner)?;
            }
            if let Some(migrations) = module.migrations()
                && migrations.module != owner
            {
                return Err(format!(
                    "module {owner} hands over the migrations of {}: they are recorded under its own name",
                    migrations.module
                ));
            }
        }
        // a module's section refers to the core's kinds and its own, never another module's (section 17.6, question
        // 9): only its definition can, so it is refused here, before any pack is planned
        let owner_of = |kind: &str| -> Option<&'static str> {
            if crate::packs::CORE_SECTIONS
                .iter()
                .any(|def| def.kind == kind)
            {
                return Some("core");
            }
            list.iter().find_map(|module| {
                module
                    .sections()
                    .iter()
                    .any(|def| def.kind == kind)
                    .then(|| module.name())
            })
        };
        for module in &list {
            for section in module.sections() {
                for reference in section.references {
                    if let Some(other) = owner_of(reference.kind)
                        && other != "core"
                        && other != module.name()
                    {
                        return Err(format!(
                            "the section {}.{} refers to a {}, which is {other}'s: a module's section refers to the \
                             core and to its own module only",
                            module.name(),
                            section.name,
                            reference.kind
                        ));
                    }
                }
            }
        }
        let jobs = list
            .iter()
            .flat_map(|module| {
                let owner = module.name();
                module.jobs().into_iter().map(move |job| (owner, job))
            })
            .collect();
        let import_kinds: Vec<_> = ledger_control::imports::CORE_IMPORT_KINDS
            .iter()
            .copied()
            .chain(list.iter().flat_map(|module| module.import_kinds()))
            .collect();
        let catalogue = Catalogue::with_modules(&list, &import_kinds);
        for module in &list {
            for kind in module.import_kinds() {
                if let Some(owner) = catalogue.owner(kind.command)
                    && owner != module.name()
                {
                    return Err(format!(
                        "module {} plans the import of {} by {}, a command of {owner}: a kind's rows become commands of its own or the core's",
                        module.name(),
                        kind.kind,
                        kind.command
                    ));
                }
            }
        }
        Ok(Self {
            list,
            catalogue,
            jobs,
            import_kinds,
        })
    }

    /// The modules' names, in order.
    pub fn names(&self) -> Vec<&'static str> {
        self.list.iter().map(|module| module.name()).collect()
    }

    /// The modules, in order.
    pub fn list(&self) -> &[Box<dyn Module>] {
        &self.list
    }

    /// The catalogue: the core's handlers, then each module's.
    pub fn catalogue(&self) -> &Catalogue {
        &self.catalogue
    }

    /// Every module's migrations, by name: what `ledgerd migrate` applies after the core and `modules_fit` checks.
    pub fn migrations(&self) -> Vec<ModuleMigrations> {
        self.list
            .iter()
            .filter_map(|module| module.migrations())
            .collect()
    }

    /// The kinds of the modules' jobs, modules by name.
    pub fn job_kinds(&self) -> Vec<&'static str> {
        self.jobs.iter().map(|(_, job)| job.kind()).collect()
    }

    /// The modules' jobs, with their owners.
    pub(crate) fn jobs(&self) -> &[(&'static str, Box<dyn Job>)] {
        &self.jobs
    }

    /// The kinds of import: the core's, then each module's.
    pub fn import_kinds(&self) -> &[ImportKind] {
        &self.import_kinds
    }

    /// The module that declares the kind adapts its inputs: `new` refused a kind whose command is another module's.
    pub(crate) fn import_columns(&self, kind: &ImportKind) -> Option<&dyn ImportColumns> {
        self.list
            .iter()
            .find(|module| {
                module
                    .import_kinds()
                    .iter()
                    .any(|own| own.kind == kind.kind)
            })?
            .import_columns(kind.kind)
    }

    /// The installer's sections: the core's, in their order, then each module's in its own, modules by name; and the
    /// modules this program carries.
    pub fn sections(&self) -> crate::packs::Sections {
        let mut sections = crate::packs::Sections::core();
        for module in &self.list {
            let owner = module.name();
            sections.list.extend(
                module
                    .sections()
                    .into_iter()
                    .map(|def| crate::packs::Section { owner, def }),
            );
            sections.modules.push(owner);
            sections.printed.extend(printed_names(module.as_ref()));
        }
        sections
    }

    /// The domain packs of the modules: `(module, manifest text)`.
    pub fn domain_packs(&self) -> Vec<(&'static str, &'static str)> {
        self.list
            .iter()
            .map(|module| (module.name(), module.domain_pack()))
            .collect()
    }
}

impl Gate {
    /// The installer's sections, the core's and this gate's modules' (section 17.2.4).
    pub fn sections(&self) -> crate::packs::Sections {
        self.modules.sections()
    }

    /// Whether the business has installed a module, read in the command's own transaction: its domain pack is in
    /// `control.pack` and not removed (being installed, upgraded or removed counts, as the installer runs the module's
    /// commands then). The pack's row is locked `for share` until the transaction ends (`control.module_pack_held`), so
    /// a removal, which takes it `for update`, waits for the command, and the command for a removal under way.
    /// Refused otherwise, `module.not-installed`, naming the module and its pack (MOD-003).
    pub async fn module_installed_in(
        tx: &mut sqlx::PgConnection,
        module: &str,
    ) -> Result<(), ErrorBody> {
        let state: Option<String> = sqlx::query_scalar("select control.module_pack_held($1)")
            .bind(module)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        if state.is_some_and(|state| state != "removed") {
            return Ok(());
        }
        Err(ErrorBody::new(
            ErrorCode::Refused,
            format!(
                "the module {module} is not installed in this business: install its domain pack first \
                 (ledgerd pack install {module})"
            ),
        )
        .with_rule("module.not-installed", "kernel"))
    }

    /// Where a feed consumer has read up to: 0 when it never moved.
    pub async fn feed_cursor(&self, consumer: &str) -> Result<i64, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        self.scope(&mut tx).await?;
        let at: i64 = sqlx::query_scalar("select control.feed_cursor_of($1)")
            .bind(consumer)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(at)
    }

    /// Move a feed consumer's cursor from where it was read to `to`; refused (`feed.cursor-moved`) when another worker
    /// moved it meanwhile.
    pub async fn move_feed_cursor(
        &self,
        consumer: &str,
        from: i64,
        to: i64,
    ) -> Result<i64, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        self.scope(&mut tx).await?;
        let at: i64 = sqlx::query_scalar("select control.move_feed_cursor($1, $2, $3)")
            .bind(consumer)
            .bind(from)
            .bind(to)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(at)
    }

    /// A read a feed consumer makes for an event (a record the event names, say), as the actor `job`: what it sees, and
    /// what is logged of it, follow the job's grants, as any reader's do (answer 8: a consumer reads with a grant, not
    /// around it). A personal value read is in the personal-read log as the job's.
    pub async fn feed_read(
        &self,
        consumer: &str,
        read: &str,
        inputs: Value,
    ) -> Result<Value, ErrorBody> {
        let inputs = inputs.as_object().cloned().unwrap_or_default();
        let reply = self
            .read_as(&Principal::built_in("job"), read, &inputs)
            .await;
        match reply.result_value() {
            Some(value) => Ok(value.clone()),
            None => Err(reply.error_body().cloned().unwrap_or_else(|| {
                ErrorBody::new(
                    ledger_api::ErrorCode::Error,
                    format!("the feed consumer {consumer} read {read}: no answer"),
                )
            })),
        }
    }

    /// A command a feed consumer runs for an event, as the actor `job`, keyed `<consumer>-<event number>-<what>`: run
    /// again for the same event, it is a replay. `what` names the thing acted on, where an event may make several: not
    /// its place among those still to do, which is another one after a crash between two of them. Its result, or why it
    /// was not recorded.
    pub async fn feed_command(
        &self,
        consumer: &str,
        event_seq: i64,
        what: impl std::fmt::Display,
        command: &str,
        inputs: Value,
    ) -> Result<Value, ErrorBody> {
        let request = CommandRequest {
            inputs: inputs.as_object().cloned().unwrap_or_default(),
            reason: Some(format!(
                "the feed consumer {consumer}, for event {event_seq}"
            )),
            source: None,
            state_token: None,
        };
        let key = format!("{consumer}-{event_seq}-{what}");
        let reply = self
            .run_as(
                &Principal::built_in("job"),
                command,
                &request,
                Some(key.as_str()),
                false,
            )
            .await;
        match reply.result_value() {
            Some(result) if reply.is_ok() => Ok(result.clone()),
            _ => Err(reply.error_body().cloned().unwrap_or_else(|| {
                ErrorBody::new(ErrorCode::Error, format!("{command} gave no answer"))
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A consumer goes on after a full page, not after one that wasn't, and not past its turn: the other jobs wait for it.
    #[test]
    fn a_consumer_has_a_turn() {
        let page = usize::try_from(FEED_PAGE).unwrap();
        let soon = std::time::Duration::from_secs(1);
        assert!(reads_on(page, soon));
        assert!(!reads_on(page - 1, soon));
        assert!(!reads_on(0, soon));
        assert!(!reads_on(page, FEED_TURN));
        assert!(FEED_TURN <= std::time::Duration::from_secs(30));
    }
}
