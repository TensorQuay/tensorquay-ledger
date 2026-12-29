//! The gate of TensorQuay Ledger (milestone M1, task 5).
//!
//! Every command passes the same steps, in this order, before the kernel writes anything:
//! find the command; check that it carries a key; validate its inputs against the registry; look the key up (the
//! same key and inputs give the stored result again, other inputs are a conflict); open one transaction with the
//! business of the session; let the handler call the kernel functions; then either undo it all (a dry run) or write
//! the event last and commit. A refusal of the kernel comes back as it is: its rule and its facts.
//!
//! The gate never computes with a number: it checks the form of decimals and leaves the arithmetic to the database.

use ledger_api::{
    CommandInfo, CommandRequest, ErrorBody, ErrorCode, InputKind, InputSpec, Registry, Reply,
};
use serde_json::{Map, Value, json};
use sqlx::postgres::PgDatabaseError;
use sqlx::{PgPool, Postgres, Row, Transaction};
use std::time::{SystemTime, UNIX_EPOCH};

mod alike;
mod classed;
mod describe;
mod dictionary;
mod exports;
pub mod handlers;
mod imports;
pub mod jobs;
mod lists;
pub mod module;
pub mod packs;
mod principals;
mod reports;
pub mod said;
mod setup;
mod tax_returns;
mod token;
mod waiting;
pub use exports::DEFAULT_EXPORT_MAX_ROWS;
use handlers::{Catalogue, Decision, Handler, Step, catalogue};
pub use imports::ImportPlan;
use module::Modules;
use principals::Cache;
pub use principals::CacheStats;
use std::sync::{Arc, Mutex, MutexGuard};
pub use token::ReadSet;

/// The version of a record valid at a time (`$3`), or the current one when no time is given: one definition for every
/// record read as of a time (parties, items).
macro_rules! version_at {
    () => {
        "case when $3::timestamptz is null then v.superseded_by_event_id is null \
              else v.valid_from <= $3::timestamptz end"
    };
}

/// The version of the registry below. It changes whenever a command or an input does.
pub const REGISTRY_VERSION: &str = "m8.26";

/// The fields of an event in `event.list`, and the mark of its cursor (M4, task 8).
const EVENT_FIELDS: [&str; 11] = [
    "seq",
    "command",
    "key",
    "actor",
    "recorded_at",
    "reason",
    "inputs",
    "result",
    "hash",
    "reverses",
    "for",
];
const CURSOR_PREFIX: &str = "tqc1.";

/// How many event numbers one look of `event.list` asks of at most (M8). A page holds up to 1,000 events and the numbers have
/// no gaps, so whoever sees everything never meets this bound.
const EVENT_STRETCH: i64 = 5_000;

/// The most characters an idempotency key may have, as the database has it (migration 0002).
pub const LONGEST_KEY: usize = 200;

/// The time limit of every statement in the gate's transactions when none is given (M4, task 7).
pub const DEFAULT_STATEMENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The events the nightly verification checks in one statement (M6, task 8a): a part takes a few seconds on a small
/// machine, well within the statement limit.
pub const DEFAULT_VERIFY_PART: i32 = 2_000;

pub use alike::{LIKE_ONE_SINCE, READ_AGAIN};
use ledger_control::rules::{self, Verdict};
pub use ledger_control::{Permit, Principal, Reach};

/// Who may approve what lands where, as far as one answer has asked it already: a list of requests asks it of the same few (M8).
#[derive(Default)]
pub(crate) struct Others(std::sync::Mutex<std::collections::HashMap<String, Vec<String>>>);

/// An approval being carried out (M4, task 5): the request, the rules that held it (all set aside now), the approver.
struct Approval {
    request: String,
    rules: Vec<String>,
    approver: String,
    /// The day it was asked, as `today` was then (M8).
    asked: rules::Dated,
    /// Whether the command stands on that day by the gate's word and not by its own.
    given: bool,
    /// The approver asked for it themselves, or their agent did, and nobody else could decide it (M8).
    alone: bool,
    /// Pressed on the approval page: what it showed (M8).
    pressed: Option<alike::Pressed>,
}

/// What a held command runs with once it is approved (M8): its inputs, and where it takes a moment and named none, the
/// moment it was asked. What happened on Monday stands on Monday, whenever somebody finds the time to approve it. Not so
/// a change of the master data: a price or a name holds from its approval, not behind a change made in between.
struct Asked {
    inputs: Value,
    on: rules::Dated,
    /// Whether the command carries the day it was asked, by its own word or by this.
    keeps: bool,
    /// Whether the day is the gate's: the request named none.
    given: bool,
}

/// What a country's pack says until its file names who reviewed it (decision 0021).
const NOT_REVIEWED: &str = "Not reviewed by a qualified accountant. Check it before you file.";

/// Why a command stands on a day that nobody sent: in its event, and in its request.
const ASKED_THAT_DAY: &str = "the request named no day: it stands on the day it was asked";

async fn as_asked(
    tx: &mut Transaction<'static, Postgres>,
    business: &str,
    handler: &dyn Handler,
    number: &str,
    inputs: &Value,
) -> Result<Asked, ErrorBody> {
    let moment: String = sqlx::query_scalar(
        "select to_char(p.created_at at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') \
           from control.pending_command p where p.business_id = $1::uuid and p.number = $2",
    )
    .bind(business)
    .bind(number)
    .fetch_one(&mut **tx)
    .await
    .map_err(database)?;
    let on = the_day_of(tx, business, &json!({"effective_at": moment}))
        .await?
        .ok_or_else(|| ErrorBody::new(ErrorCode::Error, "the request has no day"))?;
    let mut inputs = inputs.clone();
    let named = rules::DAYS.iter().any(|input| inputs[*input].is_string());
    let takes_one = handler.dates() == Some(handlers::Dates::Entry);
    if !named && takes_one {
        inputs["effective_at"] = json!(moment);
    }
    Ok(Asked {
        inputs,
        on,
        keeps: named || takes_one,
        given: !named && takes_one,
    })
}

/// What the rules' functions give is a list. Anything else is a fault, never "no rule": nothing is done (M8).
fn a_list(given: &Value) -> Result<&Vec<Value>, ErrorBody> {
    given.as_array().ok_or_else(|| {
        ErrorBody::new(
            ErrorCode::Error,
            "the rules could not be judged: nothing was changed",
        )
    })
}

/// The day a command's inputs name, by the business's own clock (M8): nothing is asked of the database when they name none.
async fn the_day_of(
    tx: &mut Transaction<'static, Postgres>,
    business: &str,
    inputs: &Value,
) -> Result<Option<rules::Dated>, ErrorBody> {
    let named = rules::DAYS
        .iter()
        .find_map(|input| inputs[*input].as_str().map(|at| (*input, at)));
    let Some((input, at)) = named else {
        return Ok(None);
    };
    // a day is itself; a moment is of the day the business's clock shows at it
    let found: Option<(String, String, i32)> = sqlx::query_as(
        "with named as materialized ( \
           select $2::text as at \
            where pg_input_is_valid($2::text, case when length($2::text) = 10 then 'date' else 'timestamptz' end)) \
         select d.day::text, to_char(d.day, 'FMDD FMMonth YYYY'), (now() at time zone b.time_zone)::date - d.day \
           from named n cross join foundation.business b \
          cross join lateral (select case when length(n.at) = 10 then n.at::date \
                                          else (n.at::timestamptz at time zone b.time_zone)::date end as day) d \
          where b.id = $1::uuid",
    )
    .bind(business)
    .bind(at)
    .fetch_optional(&mut **tx)
    .await
    .map_err(database)?;
    let Some((day, words, ago)) = found else {
        return Err(ErrorBody::new(
            ErrorCode::Invalid,
            format!("{input}: there is no such day or time: {at}"),
        ));
    };
    Ok(Some(rules::Dated {
        input,
        day,
        words,
        ago: ago.into(),
    }))
}

/// Who may approve what lands in these units, as the roles are: neither who asked nor the person an agent asked for, but where `own`
/// holds say so, or where there is nobody else: then that person, if they may approve at all (M8, a business of one person).
async fn who_approves(
    tx: &mut Transaction<'static, Postgres>,
    units: &Value,
    proposer: &str,
    person: Option<&str>,
    own: bool,
) -> Result<Value, ErrorBody> {
    let sql = "select control.approvers($1)";
    if !own && person.is_some() {
        let others = kernel_call(
            tx,
            sql,
            json!({"units": units, "proposer": proposer, "person": person}),
        )
        .await?;
        if !a_list(&others)?.is_empty() {
            return Ok(others);
        }
    }
    kernel_call(
        tx,
        sql,
        json!({"units": units, "proposer": proposer, "person": null}),
    )
    .await
}

/// A request that is no longer pending.
/// Whether a request may still be decided: pending, and not past its time (M4, task 6: past its time it expires, even
/// before the job's round closes it).
fn pending(asked: &Value) -> bool {
    asked["status"] == json!("pending") && asked["expired"] != json!(true)
}

/// A request may wait longer than its command lives: held by another version of Ledger, or by a module that is off since.
fn unknown_command(command: &str) -> ErrorBody {
    ErrorBody::new(
        ErrorCode::Error,
        format!("the command {command} is not known"),
    )
}

/// A request of an actor who has been disabled since, or for a person who has: it is not run in their name (M8).
fn disabled(asked: &Value) -> ErrorBody {
    let number = asked["request"].as_str().unwrap_or_default();
    let who = match asked["person"].as_str() {
        Some(person) => format!("{} for {person}", asked["proposer"].as_str().unwrap_or("?")),
        None => asked["proposer"].as_str().unwrap_or("?").to_string(),
    };
    // the one who is gone, by name: of an agent and its person, it may be either
    ErrorBody::new(
        ErrorCode::Refused,
        format!(
            "the request {number} was asked by {who}, and {} no longer acts here: it is not run",
            asked["gone"].as_str().unwrap_or("who asked")
        ),
    )
    .with_rule("approval.asker-disabled", "gate")
    .with_fact("request", number)
}

fn not_pending(asked: &Value) -> ErrorBody {
    let number = asked["request"].as_str().unwrap_or_default();
    let status = match asked["status"].as_str().unwrap_or_default() {
        "pending" => "expired",
        status => status,
    };
    let message = match asked["status"].as_str() {
        Some("pending") => format!("the request {number} is past its time: it expires"),
        _ => format!("the request {number} is already {status}"),
    };
    ErrorBody::new(ErrorCode::Refused, message)
        .with_rule("approval.not-pending", "gate")
        .with_fact("request", number)
        .with_fact("status", status)
}

/// What a command did: its result, a preview's state token, and the warnings of the rules.
struct Executed {
    result: Value,
    token: Option<String>,
    warnings: Vec<Value>,
}

/// The gate over one business.
pub struct Gate {
    pool: PgPool,
    business: String,
    registry: Registry,
    cache: Mutex<Cache>,
    /// The time limit of every statement in the gate's transactions (M4, task 7).
    statement_timeout: std::time::Duration,
    /// The events the nightly verification checks in one statement (M6, task 8a).
    verify_part: i32,
    /// How many old runs of jobs go in one statement, and for how long a night (M8).
    clear_part: (i32, std::time::Duration),
    /// Held by the one verification of the chain that is at work (M8): the next waits, without a connection.
    verifying: tokio::sync::Mutex<()>,
    /// Whether this gate was opened as the installer's (M7, task 2): over a connection that may call the installer's
    /// functions. Only there does a principal of the kind `installer` have leave.
    installer: bool,
    /// The last chain verification this gate answered: when, and its outcome (M4, task 8: `status.get`).
    verified: Mutex<Option<Value>>,
    /// The business's fields, as read at their dictionary epoch (M5, task 4).
    dictionary: Mutex<Option<Arc<dictionary::Dictionary>>>,
    /// The fault point this gate stops at, in a build with the feature `fault-points` (M4, task 7).
    #[cfg(feature = "fault-points")]
    fault: Option<String>,
    /// The key that seals the approval page's secrets (M7, task 10b): none unless the service was given one.
    page: Option<ledger_control::signin::Seal>,
    /// The ledger's https address, without a trailing `/` (M7, task 10b, part 3): the approval page's links start with
    /// it. None unless the service was given one.
    public: Option<String>,
    /// The most rows a file read gives (M7, task 8a): `LEDGER_EXPORT_MAX_ROWS`, else the default.
    export_max_rows: usize,
    /// The modules this gate serves, and the catalogue built from them and the core (M8, task 2c).
    modules: Arc<Modules>,
}

/// What opening an enrolment link gave (M7, task 10b).
pub enum Enrolment {
    /// Opened now: the secret, shown this once, for the person's app.
    Open {
        actor: String,
        otpauth: String,
        secret: String,
    },
    /// Opened before, or confirmed: nothing is shown again.
    Opened,
    /// Past its 24 hours, revoked, or its person no longer an active person.
    Expired,
    Unknown,
    /// The ledger has no key for the page.
    NoKey,
}

/// What signing in on the approval page gave (M7, task 10b, part 2).
pub enum PageSignIn {
    /// A session: its token, for the cookie, and nothing else.
    Session {
        token: String,
    },
    /// One refusal, the same whatever was wrong: the name, the enrolment, the code, a code used, a lock.
    Refused,
    NoKey,
}

/// A live session of the approval page: its person, for one request.
pub struct PageSession {
    pub id: String,
    pub principal: Principal,
    /// Whether the form sent with it carried the session's own form token.
    pub form_ok: bool,
}

/// What the page may show a signed-in person of a request.
pub enum PageView {
    /// The request, with the words around it: the command's summary and its inputs', and the rule's words.
    Request(Value),
    /// The person finds the request, and is not among those it names: its approvers, its proposer, the person an agent
    /// acted for.
    NotAmong,
    /// There is no such request, or it is not theirs to find.
    Unknown,
}

/// The scope of a page session on the connect page (M8, task T14d): never a request's number (`APR-` and six digits),
/// so a session of one page opens nothing on the other.
pub const CONNECT: &str = "connect";

/// What a key asked for on the connect page gave.
pub enum PageConnect {
    /// The gate's own answer to `credential.connect`, run as the session's person: the key shown once, or a refusal.
    Done(Box<Reply>),
    /// No live session of the connect page.
    NoSession,
    /// The form did not carry the session's own form token.
    BadForm,
}

/// The event under a key, as a replay compares it.
struct Stored {
    command: String,
    inputs: Value,
    /// The digest of the inputs as sent; none on an event from before digests were kept.
    digest: Option<String>,
    /// Whether the inputs sent now are those, where the database can tell (`kernel.same_inputs`).
    same: Option<bool>,
    result: Value,
    /// The actor the event names: for an approval that committed, the proposer.
    actor: String,
    alg: String,
    /// Who approved it, for the held command's event of an approval (H5).
    approver: Option<String>,
}

/// Who asked for a request, the person an agent asked it for, and the units it lands in.
pub(crate) struct Whose {
    pub(crate) proposer: String,
    pub(crate) person: Option<String>,
    pub(crate) units: Vec<String>,
}

impl Whose {
    /// Whether the principal made it (GAT-029): it proposed it, for the same person if it is an agent; or it is the person an
    /// agent proposed it for.
    fn made_by(&self, principal: &Principal) -> bool {
        let proposed = principal.actor == self.proposer;
        let for_the_same = principal.on_behalf_of == self.person;
        let made_for = self.person.as_ref() == Some(&principal.actor);
        (proposed && for_the_same) || made_for
    }
}

/// What a decision sent from the page gave.
pub enum PageDecision {
    /// The gate's own answer to `approval.approve` or `approval.reject`, run as the person.
    Done(Box<Reply>),
    /// This session's same decision, sent again, after the request was decided by it: the first answer again, in the
    /// page's own words. (The gate's own replay gives the same since H5; the page still answers a committed or a
    /// rejected request itself.)
    Already { approved: bool },
    /// This session already made another decision: sign in again.
    Other,
    /// More rules hold the request than the page showed: it is shown again, and what is decided then is decided knowing
    /// them (M8).
    LookAgain,
    /// A reason was written, which only a rejection takes, and the button was Approve: nothing is decided, and the page asks which
    /// it is (M8).
    WhichIsIt,
    /// No live session for this request.
    NoSession,
    /// The form did not carry the session's own form token.
    BadForm,
}

/// The form token of a session, made from its token: the page puts it in its form, and a decision must carry it.
pub fn page_form_of(token: &str) -> String {
    use sha2::{Digest, Sha512};
    Sha512::digest(format!("ledger-page-form:{token}").as_bytes())[..32]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What a code sent to confirm an enrolment gave (M7, task 10b).
pub enum Confirmation {
    Enrolled {
        actor: String,
    },
    WrongCode,
    Used,
    Expired,
    /// Not opened yet: there is no secret to check a code against.
    Unopened,
    Unknown,
    NoKey,
}

impl Gate {
    /// The gate over the one business of this database, through a pool of the service role.
    pub async fn open(pool: PgPool) -> Result<Self, String> {
        let rows = sqlx::query("select id::text from foundation.business order by created_at")
            .fetch_all(&pool)
            .await
            .map_err(|error| format!("cannot read the business: {error}"))?;
        match rows.as_slice() {
            [row] => Ok(Self {
                business: row.get(0),
                pool,
                registry: registry(),
                cache: Mutex::default(),
                statement_timeout: DEFAULT_STATEMENT_TIMEOUT,
                verify_part: DEFAULT_VERIFY_PART,
                clear_part: (jobs::CLEAR_PART, jobs::CLEAR_FOR),
                verifying: tokio::sync::Mutex::new(()),
                installer: false,
                verified: Mutex::default(),
                dictionary: Mutex::default(),
                #[cfg(feature = "fault-points")]
                fault: None,
                page: None,
                public: None,
                export_max_rows: DEFAULT_EXPORT_MAX_ROWS,
                modules: Modules::none_shared(),
            }),
            [] => Err("the database holds no business yet".into()),
            _ => Err("the database holds more than one business; M1 serves one".into()),
        }
    }

    /// The installer's gate (M7, task 2; decision 0012): over a connection that may call the installer's functions, the
    /// schema's owner, as `ledgerd pack` signs in. Over the service's role it does not open.
    pub async fn open_as_installer(pool: PgPool) -> Result<Self, String> {
        let installs: bool = sqlx::query_scalar(
            "select has_function_privilege(current_user, 'control.begin_pack(jsonb)', 'execute')",
        )
        .fetch_one(&pool)
        .await
        .map_err(|error| format!("cannot ask what this connection may do: {error}"))?;
        if !installs {
            return Err(
                "this connection is not the installer's: packs are installed by the owner of the schema".into(),
            );
        }
        let mut gate = Self::open(pool).await?;
        gate.installer = true;
        Ok(gate)
    }

    /// The gate serving these modules (M8, task 2c): its catalogue holds their commands and reads after the core's,
    /// and its registry version names them.
    pub fn with_modules(mut self, modules: Arc<Modules>) -> Self {
        self.registry = modules.catalogue().registry();
        self.modules = modules;
        self
    }

    /// The modules this gate serves.
    pub fn modules(&self) -> &Modules {
        &self.modules
    }

    /// This gate's catalogue: the core's handlers, then its modules'.
    pub fn catalogue(&self) -> &Catalogue {
        self.modules.catalogue()
    }

    /// The gate with another time limit for every statement of its transactions (M4, task 7).
    pub fn with_statement_timeout(mut self, limit: std::time::Duration) -> Self {
        self.statement_timeout = limit;
        self
    }

    /// The gate with another number of events the nightly verification checks in one statement (M6, task 8a).
    pub fn with_verify_part(mut self, events: i32) -> Self {
        self.verify_part = events.max(1);
        self
    }

    /// The gate with another number of old runs of jobs cleared in one statement, and another time for it (M8).
    pub fn with_clear_part(mut self, runs: i32, time: std::time::Duration) -> Self {
        self.clear_part = (runs.max(1), time);
        self
    }

    /// The statement time limit as PostgreSQL takes it: whole milliseconds.
    fn limit(&self) -> String {
        format!("{}ms", self.statement_timeout.as_millis().max(1))
    }

    /// Whether this gate stops at the fault point `point` (M4, task 7): never, in a normal build.
    #[cfg(feature = "fault-points")]
    fn at_fault(&self, point: &str) -> bool {
        self.fault.as_deref() == Some(point)
    }

    /// The gate stopping at a fault point (M4, task 7): only in a build with the feature `fault-points`.
    #[cfg(feature = "fault-points")]
    pub fn with_fault_point(mut self, point: &str) -> Self {
        self.fault = Some(point.to_string());
        self
    }

    /// A command or a read described for `tql describe` (M4, task 8): its definition, the permission that lets it run,
    /// the live rules that apply to it in words, an example in `tql`'s words, the error codes it can give, and the
    /// registry version.
    pub async fn describe(&self, name: &str) -> Result<Value, ErrorBody> {
        // a record command carries the business's fields as they stand (M5, task 4)
        let extended = match (
            self.registry.command(name),
            self.catalogue().dictionary_target(name),
        ) {
            (Some(info), Some(target)) => Some(dictionary::extend(
                info.clone(),
                target,
                &*self.dictionary().await?,
            )),
            _ => None,
        };
        let (info, command) = match (
            extended.as_ref().or(self.registry.command(name)),
            self.registry.read(name),
        ) {
            (Some(info), _) => (info, true),
            (None, Some(info)) => (info, false),
            (None, None) => {
                return Err(ErrorBody::new(
                    ErrorCode::Invalid,
                    format!("there is no command or read {name}"),
                ));
            }
        };
        let handler = self.catalogue().command(name);
        let needs_reason = handler.is_some_and(|handler| handler.needs_reason());
        let shown_too = handler.map_or(&[][..], |handler| handler.shown_too());
        let group = self.catalogue().group(name);
        let resource = if command {
            format!("command:{name}")
        } else {
            format!("read:{name}")
        };
        // the rules judge commands only: those naming this command, its group, or every command
        let mut rules = Vec::new();
        if command {
            let listed = self.rules().await?;
            for rule in listed["rules"].as_array().into_iter().flatten() {
                let applies = rule["applies_to"].as_str().unwrap_or_default();
                if applies == resource || applies == format!("group:{group}") || applies == "*" {
                    rules.push(json!({
                        "code": rule["code"], "layer": rule["layer"], "effect": rule["effect"], "words": rule["words"],
                    }));
                }
            }
        }
        let errors: Vec<Value> = std::iter::once(json!({"code": "ok", "exit": 0}))
            .chain(
                ErrorCode::ALL
                    .iter()
                    .filter(|code| {
                        command
                            || matches!(
                                code,
                                ErrorCode::Error | ErrorCode::Invalid | ErrorCode::Forbidden
                            )
                    })
                    .map(|code| json!({"code": code, "exit": code.exit_code()})),
            )
            .collect();
        let mut sorted = errors;
        sorted.sort_by_key(|error| error["exit"].as_i64().unwrap_or(0));
        let mut described = json!({
            "name": info.name, "summary": info.summary, "kind": if command { "command" } else { "read" },
            "inputs": info.inputs,
            "permission": {"resource": resource, "group": format!("group:{group}"), "all": "group:*"},
            "rules": rules, "example": example(info, shown_too, needs_reason), "errors": sorted,
            "registry_version": self.catalogue().version(), "owner": self.catalogue().owner(&info.name).unwrap_or("core"),
        });
        // a reason is no input of a command: it is kept with the event. A read takes none
        if command {
            described["reason"] = json!(if needs_reason { "required" } else { "optional" });
        }
        // what of its answer is there only for who may read a class (M8)
        let mut left_out: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
        for part in handler.map(|handler| handler.classed()).unwrap_or_default() {
            left_out.entry(part.class).or_default().push(part.path);
        }
        // and what its rules may read beside its inputs
        let facts: Vec<Value> = handler
            .map(|handler| handler.facts())
            .unwrap_or_default()
            .iter()
            .map(|fact| json!({"name": fact.name, "is": fact.is, "class": fact.class}))
            .collect();
        if !facts.is_empty() {
            described["facts"] = json!(facts);
        }
        if !left_out.is_empty() {
            described["left_out"] = json!(left_out);
        }
        Ok(described)
    }

    /// The service as it stands (M4, task 8: `status.get`): the schema and registry versions, the last event, the
    /// last chain verification this gate answered, the last backup (none yet).
    async fn status(&self) -> Result<Value, ErrorBody> {
        let schema: i64 = sqlx::query_scalar("select foundation.schema_version()")
            .fetch_one(&self.pool)
            .await
            .map_err(database)?;
        let last: Option<Value> = sqlx::query_scalar(
            "select jsonb_build_object('seq', seq, 'command', command, 'recorded_at', recorded_at::text) \
               from kernel.event where business_id = $1::uuid order by seq desc limit 1",
        )
        .bind(&self.business)
        .fetch_optional(&self.pool)
        .await
        .map_err(database)?;
        // the last verification: the nightly job's checkpoint in the chain (M6, task 4), else the last audit.verify
        // this gate answered
        let checkpoint: Option<Value> = sqlx::query_scalar(
            "select jsonb_build_object('at', recorded_at::text, 'ok', inputs -> 'ok', 'events', inputs -> 'events', \
                    'latest_hash', inputs -> 'latest_hash', 'at_event', inputs -> 'at', 'problem', inputs -> 'problem') \
                    || jsonb_strip_nulls(jsonb_build_object('table', inputs -> 'table', 'row', inputs -> 'row', \
                                                            'covered_from', inputs -> 'covered_from', 'note', inputs -> 'note')) \
               from kernel.event where business_id = $1::uuid and command = 'audit.checkpoint' \
              order by seq desc limit 1",
        )
        .bind(&self.business)
        .fetch_optional(&self.pool)
        .await
        .map_err(database)?;
        let verified =
            checkpoint.or_else(|| self.verified.lock().map(|v| v.clone()).unwrap_or(None));
        // the last run of each kind of job, however many of the others came after it
        let jobs = self.last_job_runs().await?;
        // the packs and where each stands (M7, task 2)
        let packs: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_build_object('code', p.code, 'version', p.version, 'state', p.state) \
                             order by p.code), '[]') \
               from control.pack p where p.business_id = $1::uuid and p.state <> 'removed'",
        )
        .bind(&self.business)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        // the business: its name, its time zone, its today and its offset now (M7, task 7b: what `tql setup` needs)
        let clock = self.business_clock().await?;
        let business = json!({
            "name": clock.name, "time_zone": clock.time_zone, "today": clock.today, "utc_offset": clock.utc_offset,
        });
        Ok(json!({
            "schema_version": schema, "registry_version": self.catalogue().version(), "last_event": last,
            "last_verification": verified, "jobs": jobs, "last_backup": null, "packs": packs,
            "business": business,
        }))
    }

    /// Remember a chain verification this gate answered, for `status.get`.
    fn note_verified(&self, outcome: &Value, at: String) {
        if let Ok(mut verified) = self.verified.lock() {
            *verified = Some(
                json!({"at": at, "ok": outcome["ok"], "events": outcome["events"],
                "covered_from": outcome["covered_from"], "note": outcome["note"], "problem": outcome["problem"]}),
            );
        }
    }

    /// The rules of the expression kind that apply to a command, judged on its facts and added to what the thresholds
    /// gave (M5, task 6). The rule an approval decides is left out, as the thresholds leave it out.
    #[allow(clippy::too_many_arguments)]
    async fn with_expressions(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        command: &str,
        inputs: &Value,
        principal: &Principal,
        landed: &[String],
        fields: Option<&dictionary::Dictionary>,
        except: &[String],
        day: Option<&str>,
        asked_on: Option<&str>,
        judged: Value,
    ) -> Result<Value, ErrorBody> {
        let mut all = a_list(&judged)?.clone();
        let context = kernel_call(
            tx,
            "select control.command_context($1)",
            json!({"actor": principal.actor, "units": landed}),
        )
        .await?;
        let texts = |value: &Value| -> Vec<String> {
            value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        };
        let (roles, units) = (texts(&context["roles"]), texts(&context["units"]));
        // an approval is judged with the today of the day it was asked (M8): the days that passed while it waited make no
        // back-dated command of it, to be held once more
        let today = asked_on
            .or(context["today"].as_str())
            .unwrap_or_default()
            .to_string();
        // the class of each field a change may give: a party's name, phone and email are personal (M3), the business's
        // own fields have theirs (M5, task 5)
        let mut classes: std::collections::BTreeMap<String, String> = ["name", "phone", "email"]
            .into_iter()
            .filter(|_| command.starts_with("party."))
            .map(|name| (name.to_string(), "personal".to_string()))
            .collect();
        let record_type = command.split('.').next().unwrap_or_default();
        for field in fields.into_iter().flat_map(|fields| fields.fields.iter()) {
            if field.record_type == record_type && field.origin != "core" {
                classes.insert(field.name.clone(), field.field_class.clone());
            }
        }
        let plan = ledger_control::expressions::Plan {
            command,
            group: self.catalogue().group(command),
            inputs,
            today: &today,
            day,
            unit: units.last().map(String::as_str).unwrap_or_default(),
            actor_kind: &principal.kind,
            roles: &roles,
            classes: &classes,
        };
        let listed = kernel_call(
            tx,
            "select control.expression_rules($1)",
            json!({
                "command": command, "group": self.catalogue().group(command), "actor": principal.actor,
                "person": principal.on_behalf_of, "units": landed, "date": plan.date(),
            }),
        )
        .await?;
        if a_list(&listed)?.is_empty() {
            return Ok(judged);
        }
        all.extend(
            ledger_control::expressions::judge(&listed, &plan, &self.catalogue().rule_commands())
                .into_iter()
                .filter(|rule| !except.iter().any(|code| rule["code"] == json!(code))),
        );
        Ok(Value::Array(all))
    }

    /// The rules that were judged, each with the sentence it was set with (M8). It is kept with the event that set this
    /// version of the rule, so a rule set again without one has none. One that could not be judged says why instead.
    async fn with_sentences(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        mut judged: Value,
    ) -> Result<Value, ErrorBody> {
        let codes: Vec<String> = a_list(&judged)?
            .iter()
            .filter_map(|rule| rule["code"].as_str().map(str::to_string))
            .collect();
        // most commands meet no rule, and pay nothing for this
        if codes.is_empty() {
            return Ok(judged);
        }
        let sentences: Value = sqlx::query_scalar(
            "select coalesce(jsonb_object_agg(x.code, v.inputs ->> 'words'), '{}') \
               from control.rule x \
               join kernel.event v on v.business_id = x.business_id and v.id = x.created_event_id \
              where x.business_id = $1::uuid and x.retired_event_id is null and x.code = any ($2) \
                and v.inputs ->> 'words' is not null",
        )
        .bind(&self.business)
        .bind(&codes)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
        for rule in judged.as_array_mut().into_iter().flatten() {
            let code = rule["code"].as_str().unwrap_or_default();
            if let Some(sentence) = sentences.get(code).cloned()
                && rule["unjudged"] != true
            {
                rule["sentence"] = sentence;
            }
        }
        Ok(judged)
    }

    /// What the gate can do.
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// What the gate can do for its business now: the record commands carry the fields of its dictionary (M5,
    /// task 4). This is the registry `tql` builds its commands from, so a field is a flag as soon as it is added.
    pub async fn registry_now(&self) -> Result<Registry, ErrorBody> {
        let fields = self.dictionary().await?;
        let mut registry = self.registry.clone();
        for info in &mut registry.commands {
            if let Some(target) = self.catalogue().dictionary_target(&info.name) {
                *info = dictionary::extend(info.clone(), target, &fields);
            }
        }
        Ok(registry)
    }

    /// Of a page of an import, the rows that name another day than today: how many, and the earliest (M8). A row whose day
    /// does not exist never comes here: the plan has made it a fault, as the door would.
    pub async fn rows_of_other_days(
        &self,
        rows: &[&Map<String, Value>],
    ) -> Result<Option<(usize, rules::Dated)>, ErrorBody> {
        let named: Vec<&str> = rows
            .iter()
            .filter_map(|row| {
                rules::DAYS
                    .iter()
                    .find_map(|input| row.get(*input)?.as_str())
            })
            .collect();
        let mut tx = self.unsigned().await?;
        let (count, day, words, ago): (i64, Option<String>, Option<String>, Option<i32>) = sqlx::query_as(
            "with days as materialized ( \
               select case when length(n.at) = 10 then n.at::date \
                           else (n.at::timestamptz at time zone b.time_zone)::date end as day, \
                      (now() at time zone b.time_zone)::date as today \
                 from unnest($2::text[]) n(at) cross join foundation.business b where b.id = $1::uuid) \
             select count(*), min(day)::text, to_char(min(day), 'FMDD FMMonth YYYY'), max(today) - min(day) \
               from days where day <> today",
        )
        .bind(&self.business)
        .bind(&named)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        Ok(day.zip(words).zip(ago).map(|((day, words), ago)| {
            (
                count as usize,
                rules::Dated {
                    input: "effective_at",
                    day,
                    words,
                    ago: ago.into(),
                },
            )
        }))
    }

    /// The business's fields: kept while the dictionary epoch stays the same, read again when it moves (M5, task 4).
    async fn dictionary(&self) -> Result<Arc<dictionary::Dictionary>, ErrorBody> {
        let epoch = dictionary::Dictionary::epoch(&self.pool, &self.business).await?;
        if let Some(kept) = self.dictionary.lock().ok().and_then(|kept| kept.clone())
            && kept.epoch == epoch
        {
            return Ok(kept);
        }
        let fresh = Arc::new(dictionary::Dictionary::load(&self.pool, &self.business).await?);
        if let Ok(mut kept) = self.dictionary.lock() {
            // a slower reader never puts back an older dictionary than one already kept
            if kept.as_ref().is_none_or(|old| old.epoch <= fresh.epoch) {
                *kept = Some(fresh.clone());
            }
        }
        Ok(fresh)
    }

    /// `field.list`: the fields of a record type, or of all (M5, task 4).
    pub(crate) async fn fields(&self, record_type: Option<&str>) -> Result<Value, ErrorBody> {
        Ok(self.dictionary().await?.listed(record_type))
    }

    /// A transaction of the service role with the session of a principal (M3, task 5): the business, the actor, and
    /// what it may see, which row-level security reads. Every command and every read of the record runs in one.
    pub async fn session(
        &self,
        principal: &Principal,
    ) -> Result<Transaction<'static, Postgres>, ErrorBody> {
        let (holdings, now) = self.holdings(principal).await?;
        let sight = ledger_control::sight_on(&holdings, now, principal);
        let mut tx = self.pool.begin().await.map_err(database)?;
        self.seen_as(&mut tx, &sight).await?;
        Ok(tx)
    }

    /// The transaction sees what this sight reaches, until it ends.
    async fn seen_as(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        sight: &ledger_control::Sight,
    ) -> Result<(), ErrorBody> {
        let units: Vec<&str> = sight.reach.units.iter().map(String::as_str).collect();
        // the time limit of every statement in this transaction (M4, task 7), with who is asking
        sqlx::query(
            "select set_config('ledger.business_id', $1, true), set_config('ledger.actor_id', $2, true), \
                    set_config('ledger.scope', $3, true), set_config('ledger.units', $4, true), \
                    set_config('ledger.own', $5, true), set_config('ledger.classes', $6, true), \
                    set_config('statement_timeout', $7, true)",
        )
        .bind(&self.business)
        .bind(&sight.actor_id)
        .bind(if sight.reach.all { "all" } else { "" })
        .bind(units.join(","))
        .bind(if sight.own { "yes" } else { "" })
        .bind(sight.classes.iter().map(String::as_str).collect::<Vec<_>>().join(","))
        .bind(self.limit())
        .execute(&mut **tx)
        .await
        .map_err(database)?;
        Ok(())
    }

    /// A session that will write: the business's write lock is taken first (M6, task 3). It is the lock the kernel
    /// takes to order the events of one business, taken at the start rather than at the event, so the writes of one
    /// business never interleave and no two can take their rows (the state token's, the numbering's, the balances') in
    /// different orders. Found by BYP-003: a burst of journals deadlocked.
    async fn writer(
        &self,
        principal: &Principal,
    ) -> Result<Transaction<'static, Postgres>, ErrorBody> {
        let mut tx = self.session(principal).await?;
        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1, 726500118))")
            .bind(&self.business)
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        Ok(tx)
    }

    /// Who a bearer credential belongs to, or "not permitted" (M3, task 3). The service calls this for every request;
    /// the actor of a command comes from its credential only.
    pub async fn authenticate(&self, bearer: Option<&str>) -> Result<Principal, ErrorBody> {
        use sha2::{Digest, Sha512};
        // what is not a credential at all is refused, and logged, by the database's own check
        let Some((id, secret)) = bearer.and_then(ledger_control::parse) else {
            return ledger_control::authenticate(&self.pool, &self.business, bearer).await;
        };
        let (epoch, now) = ledger_control::clock(&self.pool, &self.business).await?;
        let digest = Sha512::digest(secret.as_bytes()).to_vec();
        let cached = self.cache().signed(id, &digest, epoch, now);
        if let Some(principal) = cached {
            self.used(id, now).await;
            return Ok(principal);
        }
        let principal = ledger_control::authenticate(&self.pool, &self.business, bearer).await?;
        self.used(id, now).await;
        let expires: Option<i64> = sqlx::query_scalar(
            "select (extract(epoch from expires_at) * 1000000)::bigint from foundation.credential \
              where business_id = $1::uuid and id = $2::uuid",
        )
        .bind(&self.business)
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        self.cache()
            .sign(id, digest, epoch, principal.clone(), expires);
        Ok(principal)
    }

    /// A verified key's use, written down by the hour. A fault here never stands in the way of the request.
    async fn used(&self, id: &str, now: i64) {
        if !self.cache().first_use_this_hour(id, now) {
            return;
        }
        let written = async {
            let mut tx = self.unsigned().await?;
            sqlx::query("select foundation.credential_used($1::uuid)")
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(database)?;
            tx.commit().await.map_err(database)
        };
        if let Err(problem) = written.await {
            self.cache().forget_use(id);
            eprintln!(
                "ledger-gate: a key's use could not be written: {}",
                problem.message
            );
        }
    }

    /// The key a request carries, if it is one and works: its id and whose it is (M8). The secret is checked, as at a
    /// sign-in: an id alone is no proof, and what is counted against a key must have been sent with it. Nothing is
    /// logged: what a key that does not work may do is `authenticate`'s to say.
    pub async fn key_of(
        &self,
        bearer: Option<&str>,
    ) -> Result<Option<(String, Principal)>, ErrorBody> {
        use sha2::{Digest, Sha512};
        let Some((id, secret)) = bearer.and_then(ledger_control::parse) else {
            return Ok(None);
        };
        let (epoch, now) = ledger_control::clock(&self.pool, &self.business).await?;
        let digest = Sha512::digest(secret.as_bytes()).to_vec();
        let mut verified = self.cache().signed(id, &digest, epoch, now);
        if verified.is_none() {
            let mut tx = self.unsigned().await?;
            let found: Option<(String, String, Option<String>)> = sqlx::query_as(
                "select actor, kind, on_behalf_of from foundation.verify_credential($1::uuid, $2)",
            )
            .bind(id)
            .bind(secret)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database)?;
            tx.rollback().await.map_err(database)?;
            verified = found.map(|(actor, kind, on_behalf_of)| Principal {
                actor,
                kind,
                on_behalf_of,
            });
        }
        // whoever only tries what is not there uses the key too: "never used" beside "resting" would mislead its owner
        if verified.is_some() {
            self.used(id, now).await;
        }
        Ok(verified.map(|principal| (id.to_string(), principal)))
    }

    /// A key that guesses, reported by the job as a task for whoever sees everything: once a day at most (its key holds the
    /// day), and one open task a key (M8).
    pub async fn report_guessing(&self, credential: &str, tries: usize) -> Reply {
        let day = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() / 86_400);
        let request = CommandRequest {
            inputs: Map::from_iter([
                ("credential".to_string(), json!(credential)),
                ("tries".to_string(), json!(tries)),
            ]),
            reason: None,
            source: None,
            state_token: None,
        };
        self.run_as(
            &Principal::built_in("job"),
            "key.report",
            &request,
            Some(&format!("guessing:{credential}:{day}")),
            false,
        )
        .await
    }

    /// `credential.list`: the keys, of everyone or of one actor; those that no longer work only when asked for (M8).
    pub(crate) async fn credentials(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let mut tx = self.session(principal).await?;
        let rows: Value = sqlx::query_scalar("select control.credentials($1)")
            .bind(inputs.get("actor").and_then(Value::as_str))
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        let ended = inputs.get("ended").and_then(Value::as_bool) == Some(true);
        let rows: Vec<Value> = rows
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| ended || row["works"] == json!(true))
            .cloned()
            .collect();
        Ok(json!({"credentials": rows}))
    }

    /// The keys a signed-in person sees on the connect page: their agents' and their own, those that work.
    pub async fn page_keys(&self, person: &str) -> Result<Vec<Value>, ErrorBody> {
        let mut tx = self
            .session(&Principal {
                actor: person.to_string(),
                kind: "person".to_string(),
                on_behalf_of: None,
            })
            .await?;
        // the moments as the shop's own clock and calendar say them, as the rest of the page does
        let rows: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(k.key || jsonb_build_object( \
                      'made_on', to_char((k.key ->> 'made')::timestamptz at time zone b.time_zone, 'FMDD FMMonth YYYY, HH24:MI'), \
                      'used_at', to_char((k.key ->> 'last_used_hour')::timestamptz at time zone b.time_zone, 'FMDD FMMonth YYYY, \"after\" HH24:MI')) \
                    order by k.n), '[]'::jsonb) \
               from foundation.business b, jsonb_array_elements(control.credentials($1)) with ordinality as k (key, n) \
              where b.id = $2::uuid",
        )
            .bind(person)
            .bind(&self.business)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        Ok(rows
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["works"] == json!(true))
            .cloned()
            .collect())
    }

    /// What the business's clock shows after this long: `14:52`.
    pub async fn clock_after(&self, wait: std::time::Duration) -> Result<String, ErrorBody> {
        sqlx::query_scalar(
            "select to_char((now() + $2 * interval '1 second') at time zone b.time_zone, 'HH24:MI') \
               from foundation.business b where b.id = $1::uuid",
        )
        .bind(&self.business)
        .bind(wait.as_secs_f64())
        .fetch_one(&self.pool)
        .await
        .map_err(database)
    }

    /// A key taken back on the connect page: `credential.takeback` through the gate, as the session's person. The same
    /// button pressed twice is one command.
    pub async fn take_back_on_page(
        &self,
        token: &str,
        form: &str,
        credential: &str,
    ) -> Result<PageConnect, ErrorBody> {
        let Some(session) = self.page_session(token, CONNECT, Some(form)).await? else {
            return Ok(PageConnect::NoSession);
        };
        let its_own = session.form_ok;
        if !its_own {
            return Ok(PageConnect::BadForm);
        }
        let asked = CommandRequest {
            inputs: Map::from_iter([("credential".to_string(), json!(credential))]),
            reason: None,
            source: None,
            state_token: None,
        };
        let key = format!("takeback-{}-{credential:.40}", session.principal.actor);
        Ok(PageConnect::Done(Box::new(
            self.run_as(
                &session.principal,
                "credential.takeback",
                &asked,
                Some(&key),
                false,
            )
            .await,
        )))
    }

    /// How the cache of principals has served (M4, task 2).
    pub fn principal_cache(&self) -> CacheStats {
        self.cache().stats()
    }

    fn cache(&self) -> MutexGuard<'_, Cache> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The gate with the key that seals the approval page's secrets (M7, task 10b).
    pub fn with_page_key(mut self, seal: ledger_control::signin::Seal) -> Self {
        self.page = Some(seal);
        self
    }

    /// The gate with the ledger's https address (M7, task 10b, part 3): a held answer names its page's link.
    pub fn with_public_url(mut self, address: &str) -> Self {
        self.public = Some(address.trim_end_matches('/').to_string());
        self
    }

    /// A held answer with the approval page's link for its request, when the ledger knows its address.
    fn linked(&self, held: ErrorBody, request: &Value) -> ErrorBody {
        match (&self.public, request.as_str()) {
            (Some(public), Some(number)) => {
                held.with_fact("approval_url", format!("{public}/approve/{number}"))
            }
            _ => held,
        }
    }

    /// A transaction for the approval page before anyone signed in: the business only, no actor.
    async fn unsigned(&self) -> Result<Transaction<'static, Postgres>, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        sqlx::query("select set_config('ledger.business_id', $1, true), set_config('statement_timeout', $2, true)")
            .bind(&self.business)
            .bind(self.limit())
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        Ok(tx)
    }

    /// What a sealed secret is bound to: its business and its person, so it opens for that row only.
    fn bound(&self, actor: &str) -> Vec<u8> {
        format!("{}/{actor}", self.business).into_bytes()
    }

    /// Open an enrolment link, once (M7, task 10b): the secret is made, sealed for the link's person and kept, waiting
    /// for its confirmation; the answer shows it this once.
    pub async fn open_enrolment(&self, token: &str) -> Result<Enrolment, ErrorBody> {
        use ledger_control::signin::{self, HashAlg, Totp};
        let Some(seal) = &self.page else {
            return Ok(Enrolment::NoKey);
        };
        let digest = signin::token_digest(token);
        let mut tx = self.unsigned().await?;
        let row = sqlx::query("select status, actor from foundation.enrolment_waiting($1)")
            .bind(&digest)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        let (status, actor): (String, Option<String>) = (row.get(0), row.get(1));
        let actor = match (status.as_str(), actor) {
            ("unopened", Some(actor)) => actor,
            ("waiting" | "used", _) => return Ok(Enrolment::Opened),
            ("expired", _) => return Ok(Enrolment::Expired),
            _ => return Ok(Enrolment::Unknown),
        };
        let secret = signin::new_secret(HashAlg::Sha1);
        let sealed = seal.seal(&secret, &self.bound(&actor));
        let row = sqlx::query(
            "select status, actor, business from foundation.open_enrolment($1, $2, $3, $4, $5)",
        )
        .bind(&digest)
        .bind(&sealed)
        .bind(signin::SEAL_ALG)
        .bind(seal.key_id())
        .bind(HashAlg::Sha1.name())
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        let (status, business): (String, Option<String>) = (row.get(0), row.get(2));
        tx.commit().await.map_err(database)?;
        Ok(match status.as_str() {
            "open" => Enrolment::Open {
                otpauth: signin::otpauth(
                    &business.unwrap_or_default(),
                    &actor,
                    &secret,
                    &Totp::DEFAULT,
                ),
                secret: signin::base32(&secret),
                actor,
            },
            // another request opened it in the meantime
            "opened" => Enrolment::Opened,
            "expired" => Enrolment::Expired,
            _ => Enrolment::Unknown,
        })
    }

    /// Confirm an enrolment with a code from the app (M7, task 10b): the gate's own step, never a command of the API.
    /// A right code confirms it as the link's person, through the same pipeline as a command (one event,
    /// `signin.confirm`); a wrong one is written to the access log.
    pub async fn confirm_enrolment(
        &self,
        token: &str,
        code: &str,
    ) -> Result<Confirmation, ErrorBody> {
        use ledger_control::signin::{self, HashAlg, Totp};
        let Some(seal) = &self.page else {
            return Ok(Confirmation::NoKey);
        };
        let digest = signin::token_digest(token);
        let mut tx = self.unsigned().await?;
        let row = sqlx::query(
            "select status, link_id::text, actor, secret_sealed, key_id, code_hash_alg \
               from foundation.enrolment_waiting($1)",
        )
        .bind(&digest)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        let status: String = row.get(0);
        match status.as_str() {
            "waiting" => {}
            "used" => return Ok(Confirmation::Used),
            "expired" => return Ok(Confirmation::Expired),
            "unopened" => return Ok(Confirmation::Unopened),
            _ => return Ok(Confirmation::Unknown),
        }
        let (link, actor): (String, String) = (row.get(1), row.get(2));
        let (sealed, key_id, alg): (Vec<u8>, String, String) = (row.get(3), row.get(4), row.get(5));
        // a secret sealed under another key cannot be opened: the link must be issued again
        let Some(secret) = (key_id == seal.key_id())
            .then(|| seal.open(&sealed, &self.bound(&actor)))
            .flatten()
        else {
            return Ok(Confirmation::Expired);
        };
        let totp = Totp {
            alg: HashAlg::parse(&alg).unwrap_or(HashAlg::Sha1),
            ..Totp::DEFAULT
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let Some(step) = totp.check(&secret, now, code, None) else {
            sqlx::query("select control.log_access('sign-in-code-failed', $1)")
                .bind(format!("enrol:{actor}"))
                .execute(&mut *tx)
                .await
                .map_err(database)?;
            tx.commit().await.map_err(database)?;
            return Ok(Confirmation::WrongCode);
        };
        tx.rollback().await.map_err(database)?;
        let principal = Principal {
            actor: actor.clone(),
            kind: "person".to_string(),
            on_behalf_of: None,
        };
        let inputs = json!({"link": link, "step": step});
        let request = CommandRequest {
            inputs: inputs.as_object().cloned().unwrap_or_default(),
            reason: None,
            source: None,
            state_token: None,
        };
        let key = format!("signin.confirm-{link}");
        let correlation = correlation_id("signin.confirm");
        let digest = self.digest(&inputs).await?;
        // the page checked the code; the confirmation needs no permission of the person's own
        let permit = Permit {
            reach: ledger_control::Reach::everywhere(),
            runs: ledger_control::Reach::everywhere(),
            may_run: true,
            ways: Vec::new(),
        };
        self.execute(
            &handlers::ConfirmSignIn,
            "signin.confirm",
            &inputs,
            &request,
            &key,
            &correlation,
            Some(&digest),
            &principal,
            &permit,
            None,
        )
        .await?;
        Ok(Confirmation::Enrolled { actor })
    }

    /// Sign in on the approval page with a name and a code (M7, task 10b, part 2). A right code, later than the last one
    /// used, opens a session for that person and that request; anything else is one refusal, written to the access
    /// log, and the fifth in 15 minutes locks the person out for 15 minutes.
    pub async fn sign_in_on_page(
        &self,
        actor: &str,
        code: &str,
        request: &str,
    ) -> Result<PageSignIn, ErrorBody> {
        use ledger_control::signin::{self, HashAlg, Totp};
        let Some(seal) = &self.page else {
            return Ok(PageSignIn::NoKey);
        };
        let mut tx = self.unsigned().await?;
        let row = sqlx::query(
            "select status, secret_sealed, key_id, hash_alg, digits, period, last_step \
               from foundation.sign_in_code_of($1)",
        )
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        let status: String = row.get(0);
        let step = if status == "ready" {
            let (sealed, key_id, alg): (Vec<u8>, String, String) =
                (row.get(1), row.get(2), row.get(3));
            let (digits, period, last): (i32, i32, i64) = (row.get(4), row.get(5), row.get(6));
            // a secret opens only with this key and for its own person: one copied to another row opens for no one
            let secret = (key_id == seal.key_id())
                .then(|| seal.open(&sealed, &self.bound(actor)))
                .flatten();
            let totp = Totp {
                alg: HashAlg::parse(&alg).unwrap_or(HashAlg::Sha1),
                digits: u32::try_from(digits).unwrap_or(6),
                period: u64::try_from(period).unwrap_or(30),
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            secret.and_then(|secret| totp.check(&secret, now, code, u64::try_from(last).ok()))
        } else {
            None
        };
        let outcome: String = sqlx::query_scalar("select foundation.record_sign_in($1, $2)")
            .bind(actor)
            .bind(step.and_then(|step| i64::try_from(step).ok()))
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        if outcome != "ok" {
            tx.commit().await.map_err(database)?;
            return Ok(PageSignIn::Refused);
        }
        let token = signin::token();
        sqlx::query("select foundation.open_page_session($1, $2, $3, $4)")
            .bind(actor)
            .bind(request)
            .bind(signin::token_digest(&token))
            .bind(signin::token_digest(&page_form_of(&token)))
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(PageSignIn::Session { token })
    }

    /// The live session a cookie's token holds for this request, if any, and whether a form's token is its own.
    pub async fn page_session(
        &self,
        token: &str,
        request: &str,
        form: Option<&str>,
    ) -> Result<Option<PageSession>, ErrorBody> {
        use ledger_control::signin;
        let mut tx = self.unsigned().await?;
        let row = sqlx::query(
            "select session_id::text, actor, form_ok from foundation.page_session_of($1, $2, $3)",
        )
        .bind(signin::token_digest(token))
        .bind(request)
        .bind(form.map(signin::token_digest))
        .fetch_optional(&mut *tx)
        .await
        .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        Ok(row.map(|row| PageSession {
            id: row.get(0),
            principal: Principal {
                actor: row.get(1),
                kind: "person".to_string(),
                on_behalf_of: None,
            },
            form_ok: row.get::<Option<bool>, _>(2).unwrap_or(false),
        }))
    }

    /// A request as the page shows it to a signed-in person, if they are among those it names. One they would not find
    /// with a command is unknown here too: the page says no more than `tql` does (M8).
    pub async fn page_request(&self, actor: &str, number: &str) -> Result<PageView, ErrorBody> {
        let person = Principal {
            actor: actor.to_string(),
            kind: "person".to_string(),
            on_behalf_of: None,
        };
        if !self.finds(&person, "approval.get", number).await?
            && !self.finds(&person, "approval.approve", number).await?
        {
            return Ok(PageView::Unknown);
        }
        let asked = match self.request(number.to_string()).await {
            Ok(asked) => asked,
            Err(error) if error.code == ErrorCode::Invalid => return Ok(PageView::Unknown),
            Err(error) => return Err(error),
        };
        // whose it is, and who may decide it now: roles change after a request was made, so the approvers noted with it say only
        // who could then. One that waits no more, decided or past its time, is shown to those
        // and to who decided it: the noted approvers may not name them
        let theirs = ["proposed_by", "on_behalf_of", "decided_by"]
            .iter()
            .any(|whose| asked[*whose] == json!(actor));
        let may = self.decides(&person, number).await?;
        let decides = may.as_ref().map(waiting::May::decides);
        let named = theirs
            || match decides {
                Some(now) => now,
                None => asked["approvers"]
                    .as_array()
                    .is_some_and(|approvers| approvers.iter().any(|who| who == actor)),
            };
        if !named {
            return Ok(PageView::NotAmong);
        }
        let mut shown = self.request_said(&person, asked).await?;
        let command = shown["command"].as_str().unwrap_or_default().to_string();
        if let Some(problem) = self.cannot_run(&shown) {
            shown["problem"] = json!(problem);
        }
        if let Some(info) = self
            .catalogue()
            .command(&command)
            .map(|handler| handler.info())
        {
            shown["summary"] = json!(info.summary);
            shown["input_order"] = json!(
                info.inputs
                    .iter()
                    .map(|spec| &spec.name)
                    .collect::<Vec<_>>()
            );
            shown["input_words"] = json!(
                info.inputs
                    .iter()
                    .map(|spec| (spec.name.clone(), json!(spec.summary)))
                    .collect::<Map<String, Value>>()
            );
        }
        // every rule that holds it, in its words (a rule retired since has none)
        let mut told = self.rules_told(&shown["rules"]).await;
        // the gate's own holds as a business's rules: why in a few words, and the whole of it word for word
        for rule in told.as_array_mut().into_iter().flatten() {
            if let Some(reason) = rule["code"].as_str().and_then(rules::own_reason) {
                rule["worked_out"] = rule["words"].clone();
                rule["sentence"] = json!(reason);
            }
        }
        shown["rules"] = told;
        // the day it would be recorded for, in words, when it isn't today
        let mut look = self.unsigned().await?;
        let mut earlier = false;
        if let Some(handler) = self.catalogue().command(&command) {
            let asked =
                as_asked(&mut look, &self.business, handler, number, &shown["inputs"]).await?;
            let dated = the_day_of(&mut look, &self.business, &asked.inputs).await?;
            earlier = asked.on.ago != 0;
            match dated {
                Some(dated) if dated.ago != 0 => shown["dated"] = json!(dated.said()),
                None if asked.on.ago != 0 && !asked.keeps => {
                    shown["asked"] = json!(rules::asked_earlier(&asked.on));
                }
                _ => {}
            }
        } else if let Some(dated) = the_day_of(&mut look, &self.business, &shown["inputs"]).await?
            && dated.ago != 0
        {
            // a command this version hasn't: the day it names is said all the same
            shown["dated"] = json!(dated.said());
        }
        // what it comes to: the amount of its paper. What it writes has the goods' cost in it, which is not for everybody (M8)
        if let Some(handler) = self.catalogue().command(&command)
            && handler.moves() == handlers::Moves::Document
        {
            let moved: Option<Value> = sqlx::query_scalar("select control.moves_of_request($1)")
                .bind(number)
                .fetch_one(&mut *look)
                .await
                .map_err(database)?;
            self.at_a_glance(&mut shown, &moved.unwrap_or(Value::Null), earlier);
        }
        look.rollback().await.map_err(database)?;
        self.parties_said(&person, &mut shown).await?;
        // what this person can do with it, by the gate's own answer; and who can approve it, where they can't
        if decides.is_some() {
            // what is like it: a yes would book the same again (M8)
            let like = self.like_ones_of(&person, number).await?;
            alike::tell(&like, &mut shown);
            shown["like_booked"] = json!(alike::booked(&like).join(" "));
            let runs = shown["problem"].is_null();
            let asked_for_it = self.made_request(&person, number).await?;
            let approves = decides == Some(true) && runs;
            shown["may"] = json!({"approve": approves, "reject": decides == Some(true) || asked_for_it,
                                  "asked_for_it": asked_for_it,
                                  "nobody_else": matches!(may, Some(waiting::May::Alone))});
            if !approves && runs {
                // asked now: somebody may have become a manager since it was asked (M8)
                shown["for"] = json!(self.deciders(number).await?);
            }
        }
        Ok(PageView::Request(shown))
    }

    /// A decision sent from the page: `approval.approve` or `approval.reject` through the gate as the session's person,
    /// with the key of the session, so that the same decision sent again is answered as the first. A session decides
    /// once: another decision is refused.
    /// The active agents that work for a person, by code, for the connect page to name.
    pub async fn page_agents(&self, person: &str) -> Result<Vec<String>, ErrorBody> {
        let mut tx = self.unsigned().await?;
        let agents: Vec<String> = sqlx::query_scalar(
            "select g.code from foundation.actor g \
               join foundation.actor p on p.business_id = g.business_id and p.id = g.principal_id \
              where g.business_id = $1::uuid and p.code = $2 and p.kind = 'person' \
                and g.kind = 'agent' and g.status = 'active' \
              order by g.code",
        )
        .bind(&self.business)
        .bind(person)
        .fetch_all(&mut *tx)
        .await
        .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        Ok(agents)
    }

    /// A key for the session's person's own agent, asked for on the connect page: `credential.connect` through the
    /// gate, as that person, under a key of the form's own (`once`): each form makes one key (M8, task T14d).
    pub async fn connect_on_page(
        &self,
        token: &str,
        form: &str,
        agent: Option<&str>,
        once: Option<&str>,
    ) -> Result<PageConnect, ErrorBody> {
        let session = match self.page_session(token, CONNECT, Some(form)).await? {
            Some(session) if session.form_ok => session,
            Some(_) => return Ok(PageConnect::BadForm),
            None => return Ok(PageConnect::NoSession),
        };
        // the agent named, or the only one that works for the person, so that the record names it
        let agent = match agent.map(str::trim).filter(|agent| !agent.is_empty()) {
            Some(agent) => Some(agent.to_lowercase()),
            None => match self.page_agents(&session.principal.actor).await?.as_slice() {
                [only] => Some(only.clone()),
                _ => None,
            },
        };
        let mut inputs = Map::new();
        if let Some(agent) = agent {
            inputs.insert("agent".to_string(), json!(agent));
        }
        inputs.insert("label".to_string(), json!("Connected on the page"));
        let asked = CommandRequest {
            inputs,
            reason: None,
            source: None,
            state_token: None,
        };
        // one form makes one key: sent again, by a page that is loaded anew or a second press, it is the same command, whose
        // answer shows no key (M8)
        let once = once.unwrap_or_default();
        if once.len() != 32 || !once.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(PageConnect::BadForm);
        }
        let key = format!("connect-{}-{once}", session.id);
        Ok(PageConnect::Done(Box::new(
            self.run_as(
                &session.principal,
                "credential.connect",
                &asked,
                Some(&key),
                false,
            )
            .await,
        )))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn decide_on_page(
        &self,
        token: &str,
        request: &str,
        form: &str,
        approve: bool,
        reason: Option<&str>,
        rules_shown: usize,
        like_shown: &[String],
    ) -> Result<PageDecision, ErrorBody> {
        let Some(session) = self.page_session(token, request, Some(form)).await? else {
            return Ok(PageDecision::NoSession);
        };
        if !session.form_ok {
            return Ok(PageDecision::BadForm);
        }
        // a reason says no: one that came with an approval was pressed by Enter, or by mistake (M8)
        if approve && reason.is_some_and(|written| !written.trim().is_empty()) {
            return Ok(PageDecision::WhichIsIt);
        }
        // the request as it stands, if it is theirs to see; the gate answers for the rest
        let waits = match self.page_request(&session.principal.actor, request).await? {
            PageView::Request(asked) if asked["status"] == json!("pending") => Some(asked),
            _ => None,
        };
        // nobody approves what a rule holds without having read it: the page they press on named fewer
        let held_by = |asked: &Value| asked["rules"].as_array().map_or(0, Vec::len);
        let read_all = waits
            .as_ref()
            .is_none_or(|asked| held_by(asked) == rules_shown);
        if approve && !read_all {
            return Ok(PageDecision::LookAgain);
        }
        let decision = if approve { "approve" } else { "reject" };
        let mut tx = self.unsigned().await?;
        let kept: String =
            sqlx::query_scalar("select foundation.decide_page_session($1::uuid, $2)")
                .bind(&session.id)
                .bind(decision)
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?;
        tx.commit().await.map_err(database)?;
        // a session decides once; while the request waits still, nothing was decided by it
        if kept == "other" && waits.is_none() {
            return Ok(PageDecision::Other);
        }
        if kept == "none" {
            return Ok(PageDecision::NoSession);
        }
        if kept == "same" {
            let asked = self.request(request.to_string()).await?;
            // a refused one goes to the gate again under the session's key, whose replay gives the first refusal (H3)
            if asked["decided_by"] == json!(session.principal.actor)
                && (asked["status"] == json!("committed") || asked["status"] == json!("rejected"))
            {
                // an approved request is stored as `committed` (the statuses: pending, committed, refused, rejected,
                // expired); there is no `approved`
                return Ok(PageDecision::Already {
                    approved: asked["status"] == json!("committed"),
                });
            }
        }
        let mut inputs = Map::new();
        inputs.insert("request".to_string(), json!(request));
        if !approve && let Some(reason) = reason.filter(|r| !r.trim().is_empty()) {
            inputs.insert("reason".to_string(), json!(reason));
        }
        let asked = CommandRequest {
            inputs,
            reason: None,
            source: None,
            state_token: None,
        };
        let command = if approve {
            "approval.approve"
        } else {
            "approval.reject"
        };
        // one press of what one page showed: pressed twice it is one decision, and the page shown again with one rule more
        // is another
        let key = format!("page-{}-{decision}-{rules_shown}", session.id);
        Ok(PageDecision::Done(Box::new(
            self.run_by(
                &session.principal,
                command,
                &asked,
                Some(&key),
                false,
                Some(like_shown),
            )
            .await,
        )))
    }

    /// `signin.list` (M7, task 10b): who is enrolled on the approval page; never a secret.
    pub(crate) async fn sign_ins(&self, principal: &Principal) -> Result<Value, ErrorBody> {
        let mut tx = self.session(principal).await?;
        let rows: Value = sqlx::query_scalar("select control.sign_ins()")
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        Ok(json!({"rows": rows}))
    }

    /// What a principal holds, from the cache while the access epoch stays the same, and the database's clock.
    async fn holdings(
        &self,
        principal: &Principal,
    ) -> Result<(Arc<ledger_control::Holdings>, i64), ErrorBody> {
        let (epoch, now) = ledger_control::clock(&self.pool, &self.business).await?;
        // the installer: leave for everything, on its own gate only (M7, task 2)
        if principal.kind == "installer" {
            if !self.installer {
                return Err(ErrorBody::new(
                    ErrorCode::Forbidden,
                    "the installer acts through ledgerd pack, signed in as the owner of the schema, not through the service",
                )
                .with_rule("installer.only", "access"));
            }
            let id: String = sqlx::query_scalar(
                "select id::text from foundation.actor where business_id = $1::uuid and code = 'installer'",
            )
            .bind(&self.business)
            .fetch_one(&self.pool)
            .await
            .map_err(database)?;
            return Ok((Arc::new(ledger_control::Holdings::of_installer(&id)), now));
        }
        let cached = self.cache().held(principal, epoch);
        if let Some(holdings) = cached {
            return Ok((holdings, now));
        }
        let holdings =
            Arc::new(ledger_control::Holdings::load(&self.pool, &self.business, principal).await?);
        self.cache().hold(principal, epoch, holdings.clone());
        Ok((holdings, now))
    }

    /// What each of these settings is called, by its code (M8).
    pub async fn setting_labels(&self, codes: &[String]) -> Result<Value, ErrorBody> {
        let mut tx = self.unsigned().await?;
        let labels: Value = sqlx::query_scalar("select control.setting_labels($1)")
            .bind(codes)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        Ok(labels)
    }

    /// Which of these objects, each a kind and a code, the business has already (M8): the core's and the modules', each with
    /// what must agree for it to be taken as it is, and what stays the business's own.
    pub async fn there(&self, asked: &[(String, String)]) -> Result<Vec<Value>, ErrorBody> {
        let list: Vec<Value> = asked
            .iter()
            .map(|(kind, code)| json!({"kind": kind, "code": code}))
            .collect();
        let mut tx = self.unsigned().await?;
        let found: Value = sqlx::query_scalar("select control.there($1)")
            .bind(Value::Array(list))
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        let mut all = found.as_array().cloned().unwrap_or_default();
        all.extend(self.own_reports_and_measures(asked).await?);
        self.who_decided(asked, &mut all).await?;
        all.extend(self.own_fields(asked).await?);
        let kinds: std::collections::BTreeSet<&String> =
            asked.iter().map(|(kind, _)| kind).collect();
        for kind in kinds {
            let codes: Vec<String> = asked
                .iter()
                .filter(|(of, _)| of == kind)
                .map(|(_, code)| code.clone())
                .collect();
            for module in self.modules().list() {
                all.extend(module.there(self, kind, &codes).await?);
            }
        }
        Ok(all)
    }

    /// The business's own live fields among these, by record type and name: one of the same type and class is taken as it is, with the
    /// values it holds (M8). A field another pack made isn't the business's own: that pack may go and take it along.
    async fn own_fields(&self, asked: &[(String, String)]) -> Result<Vec<Value>, ErrorBody> {
        let names: Vec<&str> = asked
            .iter()
            .filter(|(of, _)| of == "field")
            .map(|(_, code)| code.as_str())
            .collect();
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let mut look = self.unsigned().await?;
        let found: Vec<Value> = sqlx::query_scalar(
            "select jsonb_build_object('kind', 'field', 'code', f.record_type || '.' || f.name, 'own', '{}'::jsonb, \
                    'must', jsonb_build_object('data_type', f.data_type, 'field_class', f.field_class, 'scale', f.scale, \
                                               'currency', f.currency, 'allowed_values', f.allowed_values)) \
               from foundation.field_def f \
              where f.business_id = $1::uuid and f.status = 'active' and f.origin = 'business' \
                and f.record_type || '.' || f.name = any ($2) \
                and not exists (select 1 from control.pack_object o where o.business_id = f.business_id and o.object_kind = 'field' \
                                   and o.object_code = f.record_type || '.' || f.name and o.retired_event_id is null)",
        )
        .bind(&self.business)
        .bind(&names)
        .fetch_all(&mut *look)
        .await
        .map_err(database)?;
        look.rollback().await.map_err(database)?;
        Ok(found)
    }

    /// The business's own live reports and measures among these: a pack may bring one of the same code. A report stays as it is; a
    /// measure is worked with by the pack's others, so the pack stops before its first step, and says so (M8).
    async fn own_reports_and_measures(
        &self,
        asked: &[(String, String)],
    ) -> Result<Vec<Value>, ErrorBody> {
        let codes = |kind: &str| -> Vec<&str> {
            asked
                .iter()
                .filter(|(of, _)| of == kind)
                .map(|(_, code)| code.as_str())
                .collect()
        };
        let (reports, measures) = (codes("report"), codes("measure"));
        if reports.is_empty() && measures.is_empty() {
            return Ok(Vec::new());
        }
        let mut look = self.unsigned().await?;
        let found: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "select 'report', s.code, s.name from control.saved_report s \
              where s.business_id = $1::uuid and s.retired_event_id is null and s.origin = 'business' and s.code = any ($2) \
             union all \
             select 'measure', m.code, null from control.report_measure m \
              where m.business_id = $1::uuid and m.retired_event_id is null and m.origin = 'business' and m.code = any ($3)",
        )
        .bind(&self.business)
        .bind(&reports)
        .bind(&measures)
        .fetch_all(&mut *look)
        .await
        .map_err(database)?;
        look.rollback().await.map_err(database)?;
        Ok(found
            .into_iter()
            .map(|(kind, code, name)| {
                if kind == "measure" {
                    json!({"kind": kind, "code": code, "refuse": format!(
                        "the business has a measure {code} of its own, and the pack brings one of that name: define yours under another \
                         code, retire this one (tql measure retire --code {code}), then run this again")})
                } else {
                    json!({"kind": kind, "code": code, "own": {"name": name}})
                }
            })
            .collect())
    }

    /// Who decided last on each of these permissions, where a person or an agent of theirs did: `decided` on what is there, or an entry
    /// of its own, without `own`, where it was taken away. Asked of the history once, for all of them. The installer's word is no
    /// decision, and neither is a profile's or the set-up's: it is sent under a person's name, and its source says so. What an agent
    /// asked and a person approved, the person decided.
    ///
    /// A right that is not there, and that nobody decided on, may be of a group somebody decided on: then `group` is that group and
    /// `whole` what stands of it, or nothing. The other way round, a group nobody decided on may hold commands somebody did: they are
    /// its `parts`, as rights add up and the group would let them through (M8).
    async fn who_decided(
        &self,
        asked: &[(String, String)],
        all: &mut Vec<Value>,
    ) -> Result<(), ErrorBody> {
        let codes: Vec<(&str, &str, &str)> = asked
            .iter()
            .filter(|(kind, _)| kind == "permission")
            .filter_map(|(_, code)| {
                let (role, resource) = code.split_once('/')?;
                Some((code.as_str(), role, resource))
            })
            .collect();
        if codes.is_empty() {
            return Ok(());
        }
        // the group a command or a read is in; a group is in the one of everything
        let group_of = |resource: &str| match resource.split_once(':') {
            Some(("command" | "read", name)) => {
                Some(format!("group:{}", self.catalogue().group(name)))
            }
            _ => None,
        };
        let roles: Vec<&str> = codes.iter().map(|(_, role, _)| *role).collect();
        let mut look = self.unsigned().await?;
        let found: Vec<(String, String, String, String, Option<Value>)> = sqlx::query_as(
            "select l.role, l.resource, coalesce(y.code, a.code), \
                    pg_catalog.to_char(l.recorded_at at time zone b.time_zone, 'FMDD FMMonth YYYY'), \
                    case when p.role_code is not null then pg_catalog.jsonb_build_object('scope', p.scope_kind, 'propose', p.propose, \
                      'limits', p.limits, 'allowed_inputs', p.allowed_inputs) end \
               from (select distinct on (e.result ->> 'role', e.result ->> 'resource') \
                            e.result ->> 'role' as role, e.result ->> 'resource' as resource, e.business_id, e.actor_id, \
                            e.approved_by, e.source ->> 'kind' as source, e.recorded_at \
                       from kernel.event e \
                      where e.business_id = $1::uuid and e.command = 'permission.set' and e.result ->> 'role' = any ($2) \
                      order by e.result ->> 'role', e.result ->> 'resource', e.seq desc) l \
               join foundation.actor a on a.business_id = l.business_id and a.id = l.actor_id \
               left join foundation.actor y on y.business_id = l.business_id and y.id = l.approved_by \
               join foundation.business b on b.id = l.business_id \
               left join control.permission p on p.business_id = l.business_id and p.role_code = l.role and p.resource = l.resource \
              where a.kind <> 'installer' and l.source is distinct from 'profile' \
              order by l.role, l.resource",
        )
        .bind(&self.business)
        .bind(&roles)
        .fetch_all(&mut *look)
        .await
        .map_err(database)?;
        look.rollback().await.map_err(database)?;
        for (code, role, resource) in codes {
            let decision = |on: &str| found.iter().find(|one| one.0 == role && one.1 == on);
            let there = all
                .iter_mut()
                .find(|there| there["kind"] == "permission" && there["code"] == code);
            let said = |by: &str, on: &str| json!({"by": by, "on": on});
            if let Some((_, _, by, on, _)) = decision(resource) {
                match there {
                    Some(there) => there["decided"] = said(by, on),
                    None => all
                        .push(json!({"kind": "permission", "code": code, "decided": said(by, on)})),
                }
                continue;
            }
            if there.is_none()
                && let Some((_, group, by, on, whole)) = group_of(resource)
                    .and_then(|group| decision(&group))
                    .or_else(|| decision("group:*"))
            {
                all.push(json!({"kind": "permission", "code": code, "decided": said(by, on), "group": group, "whole": whole}));
                continue;
            }
            if !resource.starts_with("group:") {
                continue;
            }
            let parts: Vec<Value> = found
                .iter()
                .filter(|one| one.0 == role)
                .filter(|one| {
                    group_of(&one.1).is_some_and(|group| resource == "group:*" || group == resource)
                })
                .map(|(_, part, by, on, own)| {
                    json!({"resource": part, "decided": said(by, on), "own": own})
                })
                .collect();
            match there {
                _ if parts.is_empty() => {}
                Some(there) => there["parts"] = Value::Array(parts),
                None => all.push(json!({"kind": "permission", "code": code, "parts": parts})),
            }
        }
        Ok(())
    }

    /// Which of these keys a command was recorded under: a step sent again under its key is a replay (M8).
    pub async fn recorded_keys(
        &self,
        keys: &[&str],
    ) -> Result<std::collections::HashSet<String>, ErrorBody> {
        let found: Vec<String> = sqlx::query_scalar(
            "select idempotency_key from kernel.event where business_id = $1::uuid and idempotency_key = any ($2)",
        )
        .bind(&self.business)
        .bind(keys)
        .fetch_all(&self.pool)
        .await
        .map_err(database)?;
        Ok(found.into_iter().collect())
    }

    /// Whether the principal may run a command at all: what a service asks before it reads what it was sent (M8). A refusal
    /// says nothing of the inputs, whatever is wrong with them.
    pub async fn may_begin(
        &self,
        principal: &Principal,
        name: &str,
        inputs: &Map<String, Value>,
    ) -> Result<(), ErrorBody> {
        self.authorize(principal, name, inputs).await.map(|_| ())
    }

    /// May the principal run this command or read, on what it holds now.
    async fn authorize(
        &self,
        principal: &Principal,
        name: &str,
        inputs: &Map<String, Value>,
    ) -> Result<Permit, ErrorBody> {
        let (holdings, now) = self.holdings(principal).await?;
        ledger_control::authorize_on(
            &holdings,
            now,
            principal,
            name,
            self.catalogue().group(name),
            inputs,
        )
    }

    /// Run a command as the built-in owner: for the service's own work and for tests in the same process. A caller
    /// from outside is authenticated and runs as its own principal (`run_as`).
    pub async fn run(
        &self,
        command: &str,
        request: &CommandRequest,
        key: Option<&str>,
        dry_run: bool,
    ) -> Reply {
        self.run_as(
            &Principal::built_in("owner"),
            command,
            request,
            key,
            dry_run,
        )
        .await
    }

    /// Run a command as a principal: the actor who signed in, or one of the built-in actors. `key` is the caller's
    /// Idempotency-Key; `dry_run` does it all, shows it, and undoes it.
    pub async fn run_as(
        &self,
        principal: &Principal,
        command: &str,
        request: &CommandRequest,
        key: Option<&str>,
        dry_run: bool,
    ) -> Reply {
        self.run_by(principal, command, request, key, dry_run, None)
            .await
    }

    /// `run_as`; and of a press on the approval page, where the authenticator's code stands behind it, what the page named as booked and
    /// like it (M8).
    async fn run_by(
        &self,
        principal: &Principal,
        command: &str,
        request: &CommandRequest,
        key: Option<&str>,
        dry_run: bool,
        on_page: Option<&[String]>,
    ) -> Reply {
        let whole = self
            .run_whole(principal, command, request, key, dry_run, on_page)
            .await;
        let told = self.told_to(principal, command, whole).await;
        self.with_its_papers(principal, command, told).await
    }

    /// The answer as its reader may read it (M8): the only way one leaves, so none leaves with a cost for who may not read
    /// costs. Asked now, of a replay too: what one could read when it was made does not count. If it can't be asked, the
    /// reader is told what anybody is.
    async fn told_to(&self, principal: &Principal, command: &str, whole: Reply) -> Reply {
        if !classed::has_some(self.catalogue(), command, &whole) {
            return whole;
        }
        let classes = self.classes_of(principal).await;
        classed::for_reader(self.catalogue(), command, whole, &classes)
    }

    /// The field classes the principal may read now; an agent, those its person may read too. None if it can't be asked.
    async fn classes_of(&self, principal: &Principal) -> std::collections::BTreeSet<String> {
        match self.holdings(principal).await {
            Ok((holdings, now)) => ledger_control::sight_on(&holdings, now, principal).classes,
            Err(problem) => {
                eprintln!(
                    "ledger: what {} may read can't be asked, so an answer goes without costs: {}",
                    principal.actor, problem.message
                );
                Default::default()
            }
        }
    }

    /// The command run, and its answer with all that is in it.
    async fn run_whole(
        &self,
        principal: &Principal,
        command: &str,
        request: &CommandRequest,
        key: Option<&str>,
        dry_run: bool,
        on_page: Option<&[String]>,
    ) -> Reply {
        let correlation = correlation_id(command);
        let Some(handler) = self.catalogue().command(command) else {
            return invalid(&correlation, format!("there is no command {command}"));
        };
        // the job's own commands: a person must not write what only the job may say (M6, task 2)
        if (jobs::JOB_ONLY.contains(&command) || handler.job_only()) && principal.kind != "job" {
            return Reply::error(
                &correlation,
                ErrorBody::new(
                    ErrorCode::Forbidden,
                    format!("{command} is the job's own command: no one else may run it"),
                )
                .with_rule("job.only", "access"),
            );
        }
        // the installer's own commands (M7, task 2): no one else may run them, whatever they hold
        let installer_only = packs::INSTALLER_ONLY.contains(&command) || handler.installer_only();
        if installer_only && principal.kind != "installer" {
            return Reply::error(
                &correlation,
                ErrorBody::new(
                    ErrorCode::Forbidden,
                    format!("{command} is the installer's own command: packs are installed with ledgerd pack"),
                )
                .with_rule("installer.only", "access"),
            );
        }
        let mut info = handler.info();
        // a record command's inputs are its own and the business's fields of its record type (M5, task 4)
        let target = self.catalogue().dictionary_target(command);
        let mut fields = None;
        if let Some(target) = target {
            match self.dictionary().await {
                Ok(read) => {
                    info = dictionary::extend(info, target, &read);
                    fields = Some(read);
                }
                Err(error) => return Reply::error(&correlation, error),
            }
        }
        // may the principal run it at all: asked before its inputs are looked at, so a refusal says nothing of them
        // the job running a waiting follow-up: the rule that asked for it is its permission (M5, task 7)
        let permit = match self
            .follow_up_permit(principal, command, request, key)
            .await
        {
            Some(permit) => permit,
            None => match self.authorize(principal, command, &request.inputs).await {
                Ok(permit) => permit,
                // one's own request may be taken back without the permission to decide any other (M8)
                Err(error) if error.code == ErrorCode::Forbidden => {
                    let own = self.withdraws(principal, handler, &request.inputs).await;
                    // not theirs, or not to be told just now: forbidden, as before
                    if !own.unwrap_or(false) {
                        return Reply::error(&correlation, error);
                    }
                    Permit {
                        reach: ledger_control::Reach::everywhere(),
                        runs: ledger_control::Reach::everywhere(),
                        may_run: true,
                        ways: Vec::new(),
                    }
                }
                Err(error) => return Reply::error(&correlation, error),
            },
        };
        // a commit needs its key; a preview writes nothing and needs none (design, section 6)
        let key = match key.filter(|key| !key.is_empty()) {
            Some(key) => key,
            None if dry_run => "dry-run",
            None => {
                return invalid(
                    &correlation,
                    "a command needs an Idempotency-Key".to_string(),
                );
            }
        };
        // said here: the database would refuse it as a fault, and a fault is tried again (M8)
        let length = key.chars().count();
        if length > LONGEST_KEY {
            return invalid(
                &correlation,
                format!(
                    "an Idempotency-Key has at most {LONGEST_KEY} characters, and this one has {length}"
                ),
            );
        }
        // an old name or a retired field's is named as such, and a new record takes its fields' defaults (M5, task 4)
        let mut given = request.inputs.clone();
        handler.normalize(&mut given);
        if let (Some(target), Some(fields)) = (target, &fields)
            && let Err(message) = dictionary::screen(target, &mut given, fields)
        {
            return invalid(&correlation, message);
        }
        if let Err(message) = validate(&info.inputs, &given, "") {
            return invalid(&correlation, message);
        }
        if let Err(message) = handler.check_with(request, self.catalogue()) {
            return invalid(&correlation, message);
        }
        // the inputs as sent are what a key's replay is compared by; the inputs run are those with the defaults
        let sent = Value::Object(request.inputs.clone());
        let inputs = Value::Object(given);

        // computed once, before the transaction: a second connection taken inside it could starve the pool
        let mut digest = None;
        if !dry_run {
            let computed = match self.digest(&sent).await {
                Ok(computed) => computed,
                Err(error) => return Reply::error(&correlation, error),
            };
            let digest = &*digest.insert(computed);
            match self
                .replay_of(
                    key,
                    command,
                    &sent,
                    &inputs,
                    digest,
                    principal,
                    &correlation,
                )
                .await
            {
                Ok(Some(reply)) => return reply,
                Ok(None) => {}
                Err(error) => return Reply::error(&correlation, error),
            }
        }

        if let Some(decision) = handler.decision() {
            // a decision is never proposed: one whose permission to decide only proposes does not decide (M4, task 6);
            // to take back one's own request is no decision on another's
            let own = match self.withdraws(principal, handler, &request.inputs).await {
                Ok(own) => own,
                Err(error) => return Reply::error(&correlation, error),
            };
            if !own && !permit.runs_at(&[]) {
                return Reply::error(
                    &correlation,
                    ErrorBody::new(
                        ErrorCode::Forbidden,
                        format!(
                            "{} may only propose {command}, so may not decide",
                            principal.actor
                        ),
                    )
                    .with_rule("access.not-permitted", "access"),
                );
            }
            return self
                .decide(
                    principal,
                    decision,
                    request,
                    key,
                    &correlation,
                    digest.as_deref(),
                    on_page,
                )
                .await;
        }
        let outcome = self
            .execute(
                handler,
                command,
                &inputs,
                request,
                key,
                &correlation,
                digest.as_deref(),
                principal,
                &permit,
                None,
            )
            .await;
        match outcome {
            Ok(done) => {
                let mut reply = if dry_run {
                    Reply::preview(&correlation, done.result)
                } else {
                    Reply::result(&correlation, done.result).with_key(key)
                };
                if let Some(token) = &done.token {
                    reply = reply.with_state_token(token);
                }
                for warning in done.warnings {
                    reply = reply.with_warning(warning);
                }
                reply
            }
            Err(error) => {
                if let Some(digest) = digest.as_deref().filter(|_| !dry_run) {
                    // the same key sent twice at once: the other request recorded it first, so the kernel refused this
                    // one's event on its key. It answers as a replay would (M6, task 3, BYP-003).
                    if key_taken(&error)
                        && let Ok(Some(reply)) = self
                            .replay_of(
                                key,
                                command,
                                &sent,
                                &inputs,
                                digest,
                                principal,
                                &correlation,
                            )
                            .await
                    {
                        return reply;
                    }
                    // a refusal by a rule or an invariant is kept under its key: the same request again gets it again
                    // (M6, task 6; found by W1-012)
                    if error.code == ErrorCode::Refused {
                        self.keep_refusal(key, command, digest, principal, &error)
                            .await;
                    }
                }
                Reply::error(&correlation, error)
            }
        }
    }

    /// The answer to a key already used, if it was: a replay of the first answer for the same request by the same
    /// actor, or a conflict (GAT-021). `None` when the key is not used yet.
    #[allow(clippy::too_many_arguments)]
    async fn replay_of(
        &self,
        key: &str,
        command: &str,
        sent: &Value,
        inputs: &Value,
        digest: &str,
        principal: &Principal,
        correlation: &str,
    ) -> Result<Option<Reply>, ErrorBody> {
        let Some(Stored {
            command: stored_command,
            inputs: stored_inputs,
            digest: stored_digest,
            same: told,
            result,
            actor: stored_actor,
            alg: stored_alg,
            approver,
        }) = self.stored(key, digest).await?
        else {
            // no event under the key: a refusal kept under it, if any (M6, task 6)
            return self
                .refusal_replay(key, command, digest, principal, correlation)
                .await;
        };
        // the inputs as sent, by their digest: the stored inputs may leave personal values out. An event from before
        // the switch to SHA-512 is compared by its own algorithm (decision 0009).
        let same = match (told, stored_digest) {
            (Some(told), _) => told,
            (None, Some(stored)) => stored == self.digest_by(inputs, &stored_alg).await?,
            (None, None) => stored_inputs == *sent,
        };
        // the same command, held for approval under this key: it is held still, and says so again, by the same request
        // (M6, task 5; found by OPS-006: a held journal sent again after a restart was answered as a conflict)
        if stored_command == "approval.request"
            && result["command"] == command
            && same
            && stored_actor == principal.actor
        {
            // held no more: how it ended, and by whom (M8: it was said to wait for ever)
            // in who asks' own session: the documents it made are named as far as they reach
            let mut theirs = self.session(principal).await?;
            let end: Option<Value> = sqlx::query_scalar("select control.request_end($1)")
                .bind(result["request"].as_str())
                .fetch_one(&mut *theirs)
                .await
                .map_err(database)?;
            theirs.rollback().await.map_err(database)?;
            if let Some(done) = end.as_ref().and_then(imports::done_since) {
                return Ok(Some(
                    Reply::result(correlation, done).with_key(key).replayed(),
                ));
            }
            if let Some(ended) = end.and_then(|end| imports::refused_as_ended(command, &end)) {
                return Ok(Some(
                    Reply::error(correlation, ended).with_key(key).replayed(),
                ));
            }
            let rule = result["rule"].as_str().unwrap_or("rule");
            return Ok(Some(
                Reply::error(
                    correlation,
                    self.linked(
                        ErrorBody::new(
                            ErrorCode::NeedsApproval,
                            format!(
                                "{command} is held for approval already, as request {}",
                                result["request"].as_str().unwrap_or("?")
                            ),
                        )
                        .with_rule(rule, result["layer"].as_str().unwrap_or("business"))
                        .with_fact("request", result["request"].clone())
                        .with_fact("approvers", result["approvers"].clone()),
                        &result["request"],
                    ),
                )
                .with_key(key)
                .replayed(),
            ));
        }
        // an approval the gate refused, or found held by one more rule (the status pending): its event under the key is
        // the approver's; it answers
        // the refusal kept under the key, as it was given (H3: it was replayed as done, exit 0)
        if stored_command == "approval.approve"
            && (result["status"] == "refused" || result["status"] == "pending")
            && command == "approval.approve"
            && same
            && stored_actor == principal.actor
        {
            if let Some(kept) = self
                .refusal_replay(key, command, digest, principal, correlation)
                .await?
            {
                return Ok(Some(kept));
            }
            // refused before the refusal was kept with it: its first code was not kept, so it is answered as Refused,
            // with the rule its event names
            let number = result["request"].as_str().unwrap_or("?");
            let mut refusal = ErrorBody::new(
                ErrorCode::Refused,
                format!("the request {number} was refused when it was approved"),
            )
            .with_fact("request", number)
            .with_fact("status", "refused");
            if let Some(rule) = result["rule"].as_str() {
                refusal = refusal.with_rule(rule, "gate");
            }
            return Ok(Some(
                Reply::error(correlation, refusal).with_key(key).replayed(),
            ));
        }
        // an approval that committed: its event under the key is the held command's own, in the proposer's name, with
        // the approver in approved_by and the request added to its result. The approver sending the same approval
        // again gets its first answer: the result without the request (H5: it was answered as a conflict). The inputs
        // as sent must be the request alone, the event's: approval.approve takes nothing else, and the event keeps no
        // digest of them (its digest is the held command's)
        if command == "approval.approve"
            && approver.as_deref() == Some(principal.actor.as_str())
            && result
                .get("request")
                .is_some_and(|number| *sent == json!({"request": number}))
        {
            let mut first = result;
            if let Some(fields) = first.as_object_mut() {
                fields.remove("request");
            }
            return Ok(Some(
                Reply::result(correlation, first).with_key(key).replayed(),
            ));
        }
        // a key belongs to the actor who used it: another gets a conflict, never its answer (GAT-021)
        if stored_command == command && same && stored_actor == principal.actor {
            return Ok(Some(
                Reply::result(correlation, result).with_key(key).replayed(),
            ));
        }
        Ok(Some(key_conflict(correlation, key)))
    }

    /// The job worker's round: void every hold whose time limit has passed, with the reason "expired" and the key
    /// `expire:<hold>`, and close every request past its time by `approval.expire`, key `expire:<request>` (M4, task
    /// 6); as the actor `job`, through the same steps as any command. Returns how many it closed.
    pub async fn expire_due(&self) -> Result<usize, ErrorBody> {
        // the job worker's own look for due holds sees every unit: it is the service, not an actor reading
        let mut tx = self.pool.begin().await.map_err(database)?;
        sqlx::query(
            "select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true), \
                    set_config('statement_timeout', $2, true)",
        )
        .bind(&self.business)
        .bind(self.limit())
        .execute(&mut *tx)
        .await
        .map_err(database)?;
        let due: Vec<String> = sqlx::query_scalar(
            "select v.idempotency_key from kernel.entry e \
               join kernel.event v on v.business_id = e.business_id and v.id = e.event_id \
              where e.business_id = $1::uuid and e.phase = 'pending' and e.expires_at <= clock_timestamp() \
                and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.resolves_entry_id = e.id) \
              order by e.expires_at",
        )
        .bind(&self.business)
        .fetch_all(&mut *tx)
        .await
        .map_err(database)?;
        tx.commit().await.map_err(database)?;
        let mut voided = 0;
        for hold in due {
            if self.expire_one("hold.void", "hold", &hold).await {
                voided += 1;
            }
        }
        // requests past their time (M4, task 6)
        let mut tx = self.pool.begin().await.map_err(database)?;
        sqlx::query(
            "select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true), \
                    set_config('statement_timeout', $2, true)",
        )
        .bind(&self.business)
        .bind(self.limit())
        .execute(&mut *tx)
        .await
        .map_err(database)?;
        let due: Value = sqlx::query_scalar("select control.due_requests()")
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        for number in due
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if self.expire_one("approval.expire", "request", number).await {
                voided += 1;
            }
        }
        Ok(voided)
    }

    /// One round of follow-ups (M5, task 7): each waiting follow-up run once, as the actor `job`, with its key and
    /// the source naming its cause. One the gate refuses is closed by `followup.close`, which opens a task; one the
    /// service could not run (the database away) waits for the next round. How many ran now.
    pub async fn follow_up_due(&self) -> Result<usize, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        sqlx::query(
            "select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true), \
                    set_config('statement_timeout', $2, true)",
        )
        .bind(&self.business)
        .bind(self.limit())
        .execute(&mut *tx)
        .await
        .map_err(database)?;
        let due: Value = sqlx::query_scalar("select control.due_follow_ups()")
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        let job = Principal::built_in("job");
        let mut ran = 0;
        for follow in due.as_array().into_iter().flatten() {
            let (id, key) = (
                follow["id"].as_str().unwrap_or_default(),
                follow["key"].as_str().unwrap_or_default(),
            );
            let request = CommandRequest {
                inputs: follow["inputs"].as_object().cloned().unwrap_or_default(),
                reason: Some(format!(
                    "the follow-up of rule {}",
                    follow["rule"].as_str().unwrap_or_default()
                )),
                source: Some(ledger_api::Source {
                    kind: "follow-up".into(),
                    reference: follow["cause"].as_str().unwrap_or_default().to_string(),
                }),
                state_token: None,
            };
            let command = follow["command"].as_str().unwrap_or_default();
            let reply = self.run_as(&job, command, &request, Some(key), false).await;
            if reply.is_ok() {
                if !reply.is_replayed() {
                    ran += 1;
                }
                continue;
            }
            let error = reply.error_body().cloned().unwrap_or_else(|| {
                ErrorBody::new(ErrorCode::Error, "no answer".to_string()).retry()
            });
            // the database away, or a time limit: the next round tries again
            if error.retry {
                eprintln!(
                    "ledger-gate: the follow-up {key} could not run now: {}",
                    error.message
                );
                continue;
            }
            // held by a rule: it waits with its request, and ends as that ends (M8)
            if error.code == ErrorCode::NeedsApproval {
                continue;
            }
            let close = CommandRequest {
                inputs: [
                    ("follow_up".to_string(), json!(id)),
                    ("why".to_string(), json!(error.message)),
                ]
                .into_iter()
                .collect(),
                reason: Some("the gate refused the follow-up".into()),
                source: None,
                state_token: None,
            };
            let closed = self
                .run_as(
                    &job,
                    "followup.close",
                    &close,
                    Some(&format!("close:{id}")),
                    false,
                )
                .await;
            if !closed.is_ok() {
                eprintln!(
                    "ledger-gate: the refused follow-up {key} could not be closed: {:?}",
                    closed.error_body()
                );
            }
        }
        Ok(ran)
    }

    /// What the proposer of a held command may do when it is approved: what they may do now; for a follow-up the job was
    /// held at, whatever it is, as the rule that asked for it is its permission (M8).
    async fn may_still(
        &self,
        proposer: &Principal,
        number: &str,
        command: &str,
        inputs: &Map<String, Value>,
    ) -> Result<Permit, ErrorBody> {
        if proposer.kind == "job" {
            let mut tx = self.session(proposer).await?;
            let of_a_rule: Option<String> =
                sqlx::query_scalar("select control.follow_up_of_request($1)")
                    .bind(number)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(database)?;
            tx.rollback().await.map_err(database)?;
            if of_a_rule.is_some() {
                return Ok(Permit {
                    reach: ledger_control::Reach::everywhere(),
                    runs: ledger_control::Reach::everywhere(),
                    may_run: true,
                    ways: Vec::new(),
                });
            }
        }
        self.authorize(proposer, command, inputs).await
    }

    /// The permit of the job running a follow-up (M5, task 7): only the actor `job`, only with the source of a
    /// follow-up, and only for the command of a follow-up still waiting under that key. The rule that asked for it,
    /// set by one who may configure the business, is its permission; the role `job` stays as it is built.
    async fn follow_up_permit(
        &self,
        principal: &Principal,
        command: &str,
        request: &CommandRequest,
        key: Option<&str>,
    ) -> Option<Permit> {
        let key = key?;
        if principal.kind != "job"
            || request
                .source
                .as_ref()
                .is_none_or(|source| source.kind != "follow-up")
        {
            return None;
        }
        let waiting: bool = sqlx::query_scalar(
            "select exists (select 1 from control.follow_up f where f.business_id = $1::uuid and f.key = $2 \
                              and f.command = $3 and f.status = 'waiting')",
        )
        .bind(&self.business)
        .bind(key)
        .bind(command)
        .fetch_one(&self.pool)
        .await
        .ok()?;
        waiting.then(|| Permit {
            reach: ledger_control::Reach::everywhere(),
            runs: ledger_control::Reach::everywhere(),
            may_run: true,
            ways: Vec::new(),
        })
    }

    /// `pack.list`: the packs with their state, version and digest, who reviewed each (a country's pack says so too when
    /// nobody has: decision 0021), and what each made, in the order it was made, with
    /// whether something uses it and the inputs it was made with (M7, tasks 2, 4 and 4b).
    pub(crate) async fn packs(&self) -> Result<Value, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        sqlx::query("select set_config('ledger.business_id', $1, true), set_config('statement_timeout', $2, true)")
            .bind(&self.business)
            .bind(self.limit())
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        let packs: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_build_object('code', p.code, 'kind', p.kind, 'version', p.version, \
                      'state', p.state, 'digest', encode(p.manifest_digest, 'hex'), 'requires', p.requires, \
                      'review', case when p.review is not null then p.review \
                                     when p.kind = 'country' then to_jsonb($2::text) end, \
                      'objects', (select coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object( \
                                                 'kind', o.object_kind, 'code', o.object_code, \
                                                 'used', control.pack_object_use(o.object_kind, o.object_code), \
                                                 'inputs', e.inputs)) \
                                               order by e.seq), '[]') \
                                    from control.pack_object o \
                                    join kernel.event e on e.business_id = o.business_id and e.id = o.event_id \
                                   where o.business_id = p.business_id and o.pack_code = p.code \
                                     and o.retired_event_id is null)) \
                    order by p.code), '[]') \
               from control.pack p where p.business_id = $1::uuid",
        )
        .bind(&self.business)
        .bind(NOT_REVIEWED)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(json!({"packs": packs}))
    }

    /// `task.list`: the open tasks the principal's session reaches, oldest first (M5, task 7; M8).
    pub(crate) async fn tasks(&self, principal: &Principal) -> Result<Value, ErrorBody> {
        let mut tx = self.session(principal).await?;
        let tasks: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_build_object('id', t.id, 'kind', t.kind, 'subject', t.subject, \
                    'sentence', t.sentence, 'status', t.status) order by t.id), '[]') \
               from control.task t where t.business_id = $1::uuid and t.status = 'open' and control.task_in_reach(t)",
        )
        .bind(&self.business)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        let classes = self.classes_of(principal).await;
        let tasks: Vec<Value> = tasks
            .as_array()
            .into_iter()
            .flatten()
            .map(|task| classed::task_for(task.clone(), &classes))
            .collect();
        Ok(json!({"tasks": tasks}))
    }

    /// One closing of the job's round: `command` {`input`: `id`} as the actor `job`, with the reason "expired" and the
    /// key `expire:<id>`. Whether it closed it now (not a replay of an earlier round).
    async fn expire_one(&self, command: &str, input: &str, id: &str) -> bool {
        let request = CommandRequest {
            inputs: [(input.to_string(), json!(id))].into_iter().collect(),
            reason: Some("expired".into()),
            source: None,
            state_token: None,
        };
        let reply = self
            .run_as(
                &Principal::built_in("job"),
                command,
                &request,
                Some(&format!("expire:{id}")),
                false,
            )
            .await;
        if !reply.is_ok() {
            eprintln!(
                "ledger-gate: {command} could not expire {id}: {:?}",
                reply.error_body()
            );
        }
        let done = reply.is_ok() && !reply.is_replayed();
        // M6, task 1: a worker killed in the middle of a run, after its first item (JOB-004)
        #[cfg(feature = "fault-points")]
        if done && self.at_fault("job.after-one") {
            // the worker dies here, its first item done
            use std::process::abort;
            abort();
        }
        done
    }

    /// Run a read. It writes nothing.
    pub async fn read(&self, name: &str, inputs: &Map<String, Value>) -> Reply {
        self.read_as(&Principal::built_in("owner"), name, inputs)
            .await
    }

    /// A read as a principal, who must be permitted it (M3, task 4).
    pub async fn read_as(
        &self,
        principal: &Principal,
        name: &str,
        inputs: &Map<String, Value>,
    ) -> Reply {
        let correlation = correlation_id(name);
        let Some(handler) = self.catalogue().read(name) else {
            return invalid(&correlation, format!("there is no read {name}"));
        };
        let info = handler.info();
        if let Err(error) = self.authorize(principal, name, inputs).await {
            // without the permission, one may still read what is one's own (GAT-029); any other fault stands
            if error.code != ErrorCode::Forbidden {
                return Reply::error(&correlation, error);
            }
            match handler.own(self, principal, inputs).await {
                Ok(true) => {}
                Ok(false) => return Reply::error(&correlation, error),
                Err(fault) => return Reply::error(&correlation, fault),
            }
        }
        if let Err(message) = validate(&info.inputs, inputs, "") {
            return invalid(&correlation, message);
        }
        let outcome = handler.run(self, principal, inputs).await;
        match outcome {
            Ok(result) => Reply::result(&correlation, result),
            Err(error) => Reply::error(&correlation, error),
        }
    }

    /// A digest of inputs as sent: SHA-512 of their canonical JSON (the database's own `jsonb` text), as every event
    /// from migration 0023 on holds it (decision 0009).
    async fn digest(&self, inputs: &Value) -> Result<String, ErrorBody> {
        self.digest_by(inputs, "sha512").await
    }

    /// The same digest by a named algorithm: a repeated request is compared with its stored event by that event's own
    /// algorithm, so a request first sent before the switch is still recognised after it (GAT-027).
    async fn digest_by(&self, inputs: &Value, algorithm: &str) -> Result<String, ErrorBody> {
        let sql = match algorithm {
            "sha256" => "select encode(sha256(convert_to($1::jsonb::text, 'UTF8')), 'hex')",
            _ => "select encode(sha512(convert_to($1::jsonb::text, 'UTF8')), 'hex')",
        };
        sqlx::query_scalar(sql)
            .bind(inputs)
            .fetch_one(&self.pool)
            .await
            .map_err(database)
    }

    /// Keep a refusal under its key (M6, task 6), but for a row of a file, in a transaction of its own: the command's has rolled back. A failure
    /// to keep it is logged and leaves the refusal as it was answered.
    async fn keep_refusal(
        &self,
        key: &str,
        command: &str,
        digest: &str,
        principal: &Principal,
        error: &ErrorBody,
    ) {
        let of_a_row = ledger_control::imports::is_row_key(key);
        if of_a_row {
            return;
        }
        let kept = async {
            let mut tx = self.pool.begin().await.map_err(database)?;
            sqlx::query("select set_config('ledger.business_id', $1, true)")
                .bind(&self.business)
                .execute(&mut *tx)
                .await
                .map_err(database)?;
            sqlx::query("select control.keep_refusal($1)")
                .bind(
                    json!({"key": key, "command": command, "inputs_digest": digest,
                    "actor": principal.actor, "refusal": error}),
                )
                .execute(&mut *tx)
                .await
                .map_err(database)?;
            tx.commit().await.map_err(database)
        };
        if let Err(problem) = kept.await {
            eprintln!(
                "ledger-gate: the refusal under the key {key} could not be kept: {}",
                problem.message
            );
        }
    }

    /// The answer to a key whose command was refused (M6, task 6): the same refusal again for the same request by the
    /// same actor, a conflict for any other; `None` when nothing is kept under the key.
    async fn refusal_replay(
        &self,
        key: &str,
        command: &str,
        digest: &str,
        principal: &Principal,
        correlation: &str,
    ) -> Result<Option<Reply>, ErrorBody> {
        // a row of a file is tried again each time: what refused it, an empty shelf or a limit, may be gone (M8). One kept by an earlier
        // version is not asked either
        if ledger_control::imports::is_row_key(key) {
            return Ok(None);
        }
        let mut tx = self.pool.begin().await.map_err(database)?;
        sqlx::query("select set_config('ledger.business_id', $1, true)")
            .bind(&self.business)
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        let kept: Option<Value> = sqlx::query_scalar("select control.refusal_of($1)")
            .bind(key)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        let Some(kept) = kept else {
            return Ok(None);
        };
        if kept["command"] == command
            // an erasure empties the digest: the refusal is known by its key, its command and its actor then
            && (kept["inputs_digest"].is_null() || kept["inputs_digest"] == digest)
            && kept["actor"] == principal.actor.as_str()
        {
            let refusal: ErrorBody =
                serde_json::from_value(kept["refusal"].clone()).map_err(|_| {
                    ErrorBody::new(
                        ErrorCode::Error,
                        format!("the refusal kept under {key} cannot be read"),
                    )
                })?;
            return Ok(Some(
                Reply::error(correlation, refusal).with_key(key).replayed(),
            ));
        }
        Ok(Some(key_conflict(correlation, key)))
    }

    /// The command, the inputs, their digest and the result stored under a key, if the key was used.
    async fn stored(&self, key: &str, digest: &str) -> Result<Option<Stored>, ErrorBody> {
        let row = sqlx::query(
            "select e.command, e.inputs, e.inputs_digest, e.result, a.code, e.hash_alg, x.code, \
                    kernel.same_inputs(e.business_id, e.idempotency_key, $3) from kernel.event e \
               join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
               left join foundation.actor x on x.business_id = e.business_id and x.id = e.approved_by \
              where e.business_id = $1::uuid and e.idempotency_key = $2",
        )
        .bind(&self.business)
        .bind(key)
        .bind(digest)
        .fetch_optional(&self.pool)
        .await
        .map_err(database)?;
        Ok(row.map(|row| Stored {
            command: row.get(0),
            inputs: row.get(1),
            digest: row.get(2),
            same: row.get(7),
            result: row.get(3),
            actor: row.get(4),
            alg: row.get(5),
            approver: row.get(6),
        }))
    }

    // the steps of one command, in one transaction: each argument is one of them, and a struct would only rename them
    #[allow(clippy::too_many_arguments)]
    async fn execute(
        &self,
        handler: &dyn Handler,
        command: &str,
        inputs: &Value,
        request: &CommandRequest,
        key: &str,
        correlation: &str,
        digest: Option<&str>,
        principal: &Principal,
        permit: &Permit,
        approval: Option<&Approval>,
    ) -> Result<Executed, ErrorBody> {
        let reach = &permit.reach;
        // a dry run is the only run without a digest: it is never recorded
        let dry_run = digest.is_none();
        // the business's fields, read before the transaction opens: a second connection taken inside it could starve
        // the pool (M5, task 4)
        let mut fields = None;
        if let Some(target) = self.catalogue().dictionary_target(command) {
            fields = Some((target, self.dictionary().await?));
        }
        let mut tx = self.writer(principal).await?;
        // the key again, now that the business's write lock is held (M7, task 3): a request of the same key that
        // committed while this one waited is answered as recorded, before the handler can object to what it made.
        // An approval runs the held command under its own key, which is recorded already: it is not looked for.
        if !dry_run && approval.is_none() {
            let recorded: bool = sqlx::query_scalar(
                "select exists (select 1 from kernel.event where business_id = $1::uuid and idempotency_key = $2)",
            )
            .bind(&self.business)
            .bind(key)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
            if recorded {
                tx.rollback().await.map_err(database)?;
                return Err(key_recorded(key));
            }
        }
        // the command, named in its transaction: what a function that belongs inside a command checks
        // (control.open_task, M8 task 2c), as only a command writes the event such a row names
        // and the follow-up this is, if the job runs one: what it asks for belongs to its chain (M8)
        let follow_up = principal.kind == "job"
            && request
                .source
                .as_ref()
                .is_some_and(|source| source.kind == "follow-up");
        // a held one that is approved belongs to its chain as well, whoever approves it
        sqlx::query(
            "select set_config('ledger.command', $1, true),                     set_config('ledger.follow_up', coalesce($2, control.follow_up_of_request($3), ''), true)",
        )
            .bind(command)
            .bind(follow_up.then_some(key))
            .bind(approval.map(|approval| approval.request.as_str()))
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        // a module's command where the business has not installed the module (M8, task 2c, MOD-003): its data, the
        // document types and settings of its domain pack, would be missing. Read here, in the command's transaction,
        // with the pack's row held until it ends, so a removal cannot commit between this check and the write.
        if let Some(module) = self.catalogue().owner(command) {
            // The installer previews a domain pack's own definitions before pack.begin creates its row.
            // Every write, including the installer's, still needs that row.
            let own_preview = dry_run
                && principal.kind == "installer"
                && handler.installer_only()
                && request.source.as_ref().is_some_and(|source| {
                    source.kind == "pack"
                        && source
                            .reference
                            .split_once('@')
                            .is_some_and(|(pack, _)| pack == module)
                });
            if !own_preview {
                Self::module_installed_in(&mut tx, module).await?;
            }
        }
        // a field that names the roles that may set it: the actor holds one, and an agent's person too (M5, task 5)
        if let Some((target, fields)) = &fields {
            for (field, roles) in dictionary::restricted(*target, inputs, fields) {
                for actor in std::iter::once(&principal.actor).chain(principal.on_behalf_of.iter())
                {
                    let may: bool = sqlx::query_scalar("select control.may_set_field($1, $2)")
                        .bind(actor)
                        .bind(json!(roles))
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(database)?;
                    if !may {
                        return Err(ErrorBody::new(
                            ErrorCode::Forbidden,
                            format!(
                                "{actor} may not set {field}: only {} may",
                                roles.join(" or ")
                            ),
                        )
                        .with_fact("field", field.as_str())
                        .with_rule("field.editable-by", "access"));
                    }
                }
            }
        }
        // the limits of the permissions, counted inside this transaction (M3, task 6): refused here where none lets it through
        // anywhere, and below by the units it landed in (M8)
        let mut kept =
            ledger_control::keep_limits(&mut tx, &self.business, &permit.ways, inputs, &|name| {
                self.catalogue().group(name)
            })
            .await?;
        // where the inputs alone say it lands, asked before anything there is locked, read or judged (M8): a refusal
        // must not tell what a location out of reach holds. Asked again of what was written, below.
        // Nothing to ask of a grant that reaches everywhere.
        if !reach.all {
            let named = handler
                .lands_first(
                    Step {
                        tx: &mut tx,
                        business: &self.business,
                        modules: &self.modules,
                        key,
                        reason: request.reason.as_deref(),
                        preview: dry_run,
                        page: self.page.as_ref(),
                        public: self.public.as_deref(),
                    },
                    inputs,
                )
                .await?;
            if named.iter().any(|unit| !reach.covers(unit)) {
                tx.rollback().await.map_err(database)?;
                return Err(outside(principal, command));
            }
        }
        // the versions of what the outcome depends on, under the kernel's locks; a commit's token is checked against
        // them before anything is written, and a preview's token is made of them (M4, task 3)
        let versions = kernel_call(
            &mut tx,
            "select kernel.lock_versions($1)",
            handler.reads(inputs).as_json(),
        )
        .await?;
        // an approval: the request, locked until this transaction ends, must still be pending (M4, task 5)
        if let Some(approval) = approval {
            let asked = kernel_call(
                &mut tx,
                "select control.open_request($1 #>> '{}')",
                json!(approval.request),
            )
            .await?;
            if !pending(&asked) {
                return Err(not_pending(&asked));
            }
            // asked here, under the business's write lock, so that a disabling cannot slip in between
            if asked["active"] != json!(true) {
                return Err(disabled(&asked));
            }
            // here too: of two presses in one second, on two pages, the second has to see what the first booked
            if let Some(pressed) = &approval.pressed {
                self.nothing_like_it_since(&mut tx, pressed, &approval.request)
                    .await?;
            }
        }
        let inputs_digest = token::digest(&request.inputs);
        if !dry_run && let Some(carried) = &request.state_token {
            token::check(carried, command, &inputs_digest, &versions)?;
        }

        // a credential's secret is shown once, in the reply of the commit, and never kept: not in the event, not in a
        // replay, not in a preview (M3, task 3)
        let done = handler
            .execute(
                Step {
                    tx: &mut tx,
                    business: &self.business,
                    modules: &self.modules,
                    key,
                    reason: request.reason.as_deref(),
                    preview: dry_run,
                    page: self.page.as_ref(),
                    public: self.public.as_deref(),
                },
                inputs,
            )
            .await?;
        let (result, shown_once, said) = (done.result, done.shown_once, done.warnings);
        // the values of the business's fields, beside the version or the lines the command made (M5, task 4)
        if let Some((target, fields)) = &fields {
            dictionary::write(&mut tx, *target, inputs, &result, fields).await?;
        }
        // a plan of two entries whose second does not balance (GAT-022), in a test build only
        #[cfg(feature = "fault-points")]
        if self.at_fault("second-entry") && command == "journal.post" {
            // the same lines, the last off by one minor unit: two lines that do not balance
            let mut second = inputs.clone();
            if let Some(last) = second
                .get_mut("lines")
                .and_then(Value::as_array_mut)
                .and_then(|lines| lines.last_mut())
            {
                let off = last["amount_minor"].as_i64().unwrap_or(0) + 1;
                last["amount_minor"] = json!(off);
            }
            kernel_call(&mut tx, "select kernel.post_entry($1)", second).await?;
        }

        // where the command landed: it must be within the reach of the permission that let it run (M3, task 5), and
        // it is where rules at a unit apply (M4, task 4)
        let landed = handler
            .landing(
                Step {
                    tx: &mut tx,
                    business: &self.business,
                    modules: &self.modules,
                    key,
                    reason: request.reason.as_deref(),
                    preview: dry_run,
                    page: self.page.as_ref(),
                    public: self.public.as_deref(),
                },
                inputs,
            )
            .await?;
        if !reach.all && landed.iter().any(|unit| !reach.covers(unit)) {
            tx.rollback().await.map_err(database)?;
            return Err(outside(principal, command));
        }
        // what it moved, against the permission's limit on an amount: a journal's lines were asked above, any other command's
        // figure is known now that it has run, with its tax and discounts (M8)
        let moved = self.money_moved(&mut tx, handler, &result).await?;
        // a rule's bound on an amount is judged on the lines: a journal's own, and for any other command what it moved
        let mut judged_lines = inputs["lines"].as_array().cloned().unwrap_or_default();
        if handler.moves() != handlers::Moves::Lines {
            kept.money(&moved);
            judged_lines.extend(moved.as_array().cloned().unwrap_or_default());
        }
        // each unit it landed in asks for a permission that reaches it and stands
        if let Err(over) = kept.at(&landed) {
            return Err(self.at_the_shop(&mut tx, over).await);
        }
        // and what only the module can say of it now that it has run: for the rules, and for whoever is asked (M8)
        let facts = handler.facts();
        let (mut judged_inputs, mut known, mut told_of) = (inputs.clone(), Vec::new(), Vec::new());
        if !facts.is_empty() {
            let found = handler
                .known(
                    Step {
                        tx: &mut tx,
                        business: &self.business,
                        modules: &self.modules,
                        key,
                        reason: request.reason.as_deref(),
                        preview: dry_run,
                        page: self.page.as_ref(),
                        public: self.public.as_deref(),
                    },
                    inputs,
                    &result,
                )
                .await?;
            for fact in &facts {
                let value = found[fact.name]
                    .as_str()
                    .filter(|value| is_decimal(value) && !value.starts_with('-'))
                    .ok_or_else(|| {
                        ErrorBody::new(
                            ErrorCode::Error,
                            format!(
                                "{command}: {} can't be worked out, so no rule can judge it",
                                fact.name
                            ),
                        )
                    })?;
                judged_inputs[fact.name] = json!(value);
                let none = value.bytes().all(|b| matches!(b, b'0' | b'.'));
                known.push(json!({
                    "fact": fact.name, "value": value, "class": fact.class,
                    "words": (!none).then(|| fact.says.replace("{}", value)),
                }));
                if let Some((with, without)) = fact.warns.filter(|_| !none) {
                    let mut warning = json!({"warning": format!("{command}.{}", fact.name), fact.name: value,
                                             "message": with.replace("{}", value)});
                    if let Some(class) = fact.class {
                        warning[classed::WITHOUT] =
                            json!({"class": class, "message": without, "fields": [fact.name]});
                    }
                    told_of.push(warning);
                }
            }
        }
        // the day it names, if it names one: the business's day, by its own clock
        let dated = the_day_of(&mut tx, &self.business, inputs).await?;
        // the rules: every live rule that applies, judged by the database; the strictest effect wins (M4, task 4).
        // A refusal or a hold leaves with the transaction undone.
        let judged = kernel_call(
            &mut tx,
            "select control.judge($1)",
            json!({
                "command": command, "group": self.catalogue().group(command), "actor": principal.actor,
                "person": principal.on_behalf_of, "units": landed,
                "lines": judged_lines,
                "except": approval.map(|a| a.rules.clone()),
            }),
        )
        .await?;
        // and the rules of the expression kind, judged here on the command's facts (M5, task 6)
        let judged = self
            .with_expressions(
                &mut tx,
                command,
                &judged_inputs,
                principal,
                &landed,
                fields.as_ref().map(|(_, fields)| fields.as_ref()),
                approval.map_or(&[][..], |a| &a.rules),
                dated
                    .as_ref()
                    .filter(|dated| dated.input == "effective_at")
                    .map(|dated| dated.day.as_str()),
                approval.map(|approval| approval.asked.day.as_str()),
                judged,
            )
            .await?;
        // the business's own rules do not judge the installer (M7, task 3): a pack comes before the business's own
        // set-up. The rules of the pack layers do.
        let judged = if principal.kind == "installer" {
            Value::Array(
                judged
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|rule| rule["layer"] != "business")
                    .cloned()
                    .collect(),
            )
        } else {
            judged
        };
        let judged = self.with_sentences(&mut tx, judged).await?;
        // an agent's command for another day waits for its person (M8), on every install and beside whatever rule holds
        // it. Judged when it is asked: what was asked for today and approved tomorrow was no mistake of the day.
        let mut holding = a_list(&judged)?.clone();
        if principal.kind == "agent"
            && approval.is_none()
            && let Some(dated) = dated.as_ref().filter(|dated| dated.ago != 0)
        {
            holding.push(rules::other_day(command, &principal.actor, dated));
        }
        let judged = Value::Array(holding);
        let mut verdict = rules::verdict(&judged);
        // a person's own command that a rule holds for another's approval, and there is no other: they have just decided it
        // themselves, and are told of the rule. Its event names the rules nobody was there to answer (M8)
        let mut nobody_to_ask = Vec::new();
        let own_word = principal.kind == "person" && approval.is_none();
        if own_word
            && let Verdict::Hold { rules, warnings } = &verdict
            && rules::asks_for_approval(rules)
            && a_list(&who_approves(&mut tx, &json!(landed), &principal.actor, None, false).await?)?
                .is_empty()
        {
            nobody_to_ask = rules.iter().map(|rule| rule["code"].clone()).collect();
            verdict = Verdict::Warn(rules::nobody_else(rules, warnings));
        }
        let warnings = match verdict {
            Verdict::Allow => Vec::new(),
            Verdict::Warn(warnings) => warnings,
            // in an approval, a rule that did not hold it when it was asked: the request waits still, now for that rule
            // too (`decide`)
            Verdict::Hold { rules, .. } if dry_run || approval.is_some() => {
                return Err(rules::with_known(rules::held(&rules), &rules, &known));
            }
            Verdict::Hold { rules, .. } => {
                tx.rollback().await.map_err(database)?;
                return Err(self
                    .hold(
                        command,
                        handler,
                        inputs,
                        &landed,
                        &moved,
                        &known,
                        &rules,
                        key,
                        correlation,
                        digest,
                        principal,
                    )
                    .await);
            }
            Verdict::Refuse(refusing) => {
                return Err(rules::with_known(
                    rules::refusal(&refusing),
                    &refusing,
                    &known,
                ));
            }
        };
        // the follow-ups the rules ask for, written with the command and run once by the job after it (M5, task 7)
        let mut warnings = warnings;
        // and what the command itself warns of
        warnings.extend(said);
        warnings.extend(told_of);
        // and the day, when it isn't today: to whoever asks, in a preview too
        warnings.extend(dated.as_ref().and_then(rules::Dated::warning));
        // asked on an earlier day, and the command names none: it stands on today, and the approver is told so
        if let Some(approval) = approval
            && dated.is_none()
            && approval.asked.ago != 0
        {
            warnings.push(
                json!({"rule": ledger_control::rules::RECORDED_FOR_ANOTHER_DAY, "layer": "gate",
                                 "message": rules::asked_earlier(&approval.asked)}),
            );
        }
        // a reason or a key that names somebody stays for ever (M8): who writes one is told
        if ["person", "agent"].contains(&principal.kind.as_str()) {
            warnings.extend(handlers::privacy::contact_warnings(
                request.reason.as_deref(),
                inputs,
                key,
            ));
        }
        for rule in judged
            .as_array()
            .into_iter()
            .flatten()
            .filter(|rule| rule["effect"] == json!("follow-up"))
        {
            let code = rule["code"].as_str().unwrap_or_default();
            let asked = kernel_call(
                &mut tx,
                "select control.add_follow_up($1)",
                json!({"rule": code, "inputs": inputs}),
            )
            .await?;
            // it is in this chain already: a rule runs once in a chain
            if asked["skipped"] == true {
                continue;
            }
            warnings.push(json!({
                "rule": code, "layer": rule["layer"],
                "message": format!("a follow-up will run: {}", rules::words(rule)),
            }));
        }
        // the follow-up's own command, run by the job: done by this event (M5, task 7)
        if follow_up {
            kernel_call(
                &mut tx,
                "select '{}'::jsonb from (select control.follow_up_done($1 #>> '{}')) done",
                json!(key),
            )
            .await?;
        }
        // what a pack's step made is recorded as the pack's, by this event (M7, task 2)
        if principal.kind == "installer"
            && !dry_run
            && let Some(source) = request
                .source
                .as_ref()
                .filter(|source| source.kind == "pack")
            && let Some(made) = packs::made(&source.reference, key, command)?
        {
            let sql = if made["removed"] == true {
                "select control.pack_unmade($1)"
            } else {
                "select control.pack_made($1)"
            };
            kernel_call(&mut tx, sql, made).await?;
        }
        // a command its asker may only propose is held for a person who may run it; an approval is that decision
        // (M4, task 6)
        if approval.is_none() && !permit.runs_at(&landed) {
            let rule = [rules::propose_only(command, &principal.actor)];
            tx.rollback().await.map_err(database)?;
            // a preview answers as the commit would, and keeps nothing
            return Err(match digest {
                None => rules::held(&rule),
                Some(_) => {
                    self.hold(
                        command,
                        handler,
                        inputs,
                        &landed,
                        &moved,
                        &known,
                        &rule,
                        key,
                        correlation,
                        digest,
                        principal,
                    )
                    .await
                }
            });
        }
        if dry_run {
            tx.rollback().await.map_err(database)?;
            return Ok(Executed {
                result,
                token: Some(token::issue(command, &inputs_digest, &versions)),
                warnings,
            });
        }
        // its inputs hold a moment that nobody sent: the answer and the history say whose word it is (M8)
        let mut result = result;
        if let Some(approval) = approval.filter(|approval| approval.given) {
            result["recorded_for"] = json!(approval.asked.day);
            result["because"] = json!(ASKED_THAT_DAY);
        }
        // the event keeps no personal value of the business's fields, only the names of those given (M5, task 5)
        let mut recorded = handler.recorded(inputs, &result);
        if let Some((target, fields)) = &fields {
            dictionary::without_personal(*target, &mut recorded, fields);
        }
        let mut event = json!({
            "command": command, "inputs": recorded, "result": result,
            "actor": principal.actor, "on_behalf_of": principal.on_behalf_of,
            "idempotency_key": key, "correlation_id": correlation, "inputs_digest": digest,
        });
        if !nobody_to_ask.is_empty() {
            event["result"]["nobody_to_ask"] = json!(nobody_to_ask);
        }
        // the held command, approved: its event names the approver, and the request closes by the same event
        if let Some(approval) = approval {
            event["approved_by"] = json!(approval.approver);
            event["result"]["request"] = json!(approval.request);
            // who asked and who decided are one person: the history says that there was no other
            if approval.alone {
                event["result"]["nobody_else"] = json!(true);
            }
            kernel_call(
                &mut tx,
                "select control.close_request($1)",
                json!({"request": approval.request, "status": "committed", "decided_by": approval.approver}),
            )
            .await?;
        }
        if let Some(reason) = &request.reason {
            event["reason"] = json!(reason);
        }
        if let Some(source) = &request.source {
            event["source"] = json!({"kind": source.kind, "ref": source.reference});
        }
        // the process dies here, the work done and the event not written (GAT-014), in a test build only
        #[cfg(feature = "fault-points")]
        if self.at_fault("before-event") {
            eprintln!("ledger-gate: fault point before-event: the process aborts");
            std::process::abort();
        }
        kernel_call(&mut tx, "select kernel.append_event($1)", event).await?;
        tx.commit().await.map_err(database)?;
        if let Some((name, shown)) = shown_once {
            result[name] = json!(shown);
        }
        Ok(Executed {
            result,
            token: None,
            warnings,
        })
    }

    /// What a command that has run in this transaction moved in money: `[{currency, amount_minor}]` (M8).
    async fn money_moved(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        handler: &dyn Handler,
        result: &Value,
    ) -> Result<Value, ErrorBody> {
        let (how, field) = match handler.moves() {
            handlers::Moves::Nothing => return Ok(json!([])),
            handlers::Moves::Lines | handlers::Moves::Written => ("written", ""),
            handlers::Moves::Document => ("document", ""),
            handlers::Moves::Answer(field) => ("answer", field),
        };
        sqlx::query_scalar("select kernel.money_moved($1, $2, $3)")
            .bind(how)
            .bind(field)
            .bind(result)
            .fetch_one(&mut **tx)
            .await
            .map_err(database)
    }

    /// Keep a held command as a request, by the event `approval.request`, in a transaction of its own: the command's
    /// own work was undone. The reply names the request and who may decide it (M4, task 5).
    #[allow(clippy::too_many_arguments)]
    async fn hold(
        &self,
        command: &str,
        handler: &dyn Handler,
        inputs: &Value,
        landed: &[String],
        moved: &Value,
        known: &[Value],
        holding: &[Value],
        key: &str,
        correlation: &str,
        digest: Option<&str>,
        principal: &Principal,
    ) -> ErrorBody {
        let kept = async {
            let mut tx = self.writer(principal).await?;
            // the person an agent acted for may decide what it only proposed, or dated on another day
            let first = &holding[0];
            let codes: Vec<&Value> = holding.iter().map(|rule| &rule["code"]).collect();
            let waits: Vec<&Value> = holding.iter().map(|rule| &rule["expires_after"]).collect();
            let own = rules::own_person_decides(codes.iter().copied());
            let approvers = who_approves(
                &mut tx,
                &json!(landed),
                &principal.actor,
                principal.on_behalf_of.as_deref(),
                own,
            )
            .await?;
            let kept = kernel_call(
                &mut tx,
                "select control.hold_command($1)",
                json!({
                    "command": command, "inputs": inputs, "proposer": principal.actor,
                    "person": principal.on_behalf_of, "rules": codes, "units": landed,
                    "approvers": approvers, "waits": waits,
                }),
            )
            .await?;
            let number = kept["request"].clone();
            let mut asked_for = json!({"request": number, "command": command, "rule": first["code"], "layer": first["layer"],
                                       "rules": codes, "approvers": approvers});
            // what it would do that its inputs don't say: who decides reads it, as far as they may
            let told: Vec<&Value> = known
                .iter()
                .filter(|fact| !fact["words"].is_null())
                .collect();
            if !told.is_empty() {
                asked_for[classed::KNOWN] = json!(told);
            }
            // what it would move: who decides on it may have a limit of their own (M8)
            sqlx::query("select control.request_moves($1, $2)")
                .bind(number.as_str())
                .bind(moved)
                .execute(&mut *tx)
                .await
                .map_err(database)?;
            kernel_call(
                &mut tx,
                "select kernel.append_event($1)",
                json!({
                    "command": "approval.request", "inputs": handler.recorded(inputs, &json!({})),
                    "result": asked_for,
                    "on_behalf_of": principal.on_behalf_of, "actor": principal.actor,
                    "idempotency_key": key, "correlation_id": correlation, "inputs_digest": digest,
                }),
            )
            .await?;
            if principal.kind == "job" {
                sqlx::query("select control.follow_up_held($1)")
                    .bind(key)
                    .execute(&mut *tx)
                    .await
                    .map_err(database)?;
            }
            // the day it will carry, however long it waits
            let asked = as_asked(
                &mut tx,
                &self.business,
                handler,
                number.as_str().unwrap_or_default(),
                inputs,
            )
            .await?;
            let day = the_day_of(&mut tx, &self.business, &asked.inputs)
                .await?
                .map(|dated| dated.day);
            tx.commit().await.map_err(database)?;
            Ok::<_, ErrorBody>((number, approvers, day))
        };
        match kept.await {
            Ok((number, approvers, day)) => {
                let request = json!(number);
                let mut held = rules::with_known(rules::held(holding), holding, known)
                    .with_fact("request", number)
                    .with_fact("approvers", approvers);
                if let Some(day) = day {
                    held = held.with_fact("recorded_for", day);
                }
                // asked twice by mistake: who asked hears it first, before anybody is asked to decide. The request is kept by now, and stays
                // so where the look fails (M8)
                let its_number = request.as_str().unwrap_or_default();
                // a file brought in tells of its held rows by their numbers alone, so it doesn't look for each of them: who decides reads it
                if !ledger_control::imports::is_row_key(key) {
                    match self.like_ones_of(principal, its_number).await {
                        Ok(like) => held = alike::with_like_ones(held, &like, its_number),
                        Err(problem) => eprintln!(
                            "ledger: what is like {its_number} can't be asked, so its answer goes without: {}",
                            problem.message
                        ),
                    }
                }
                self.linked(held, &request)
            }
            Err(error) => error,
        }
    }

    /// A decision on a request (M4, task 5). The approver must be a person, not its proposer nor the proposer's
    /// person, and allowed to run the held command itself, where it lands and within its own limits. An approval runs
    /// the command again as its proposer, on the state as it is now, with the rule that held it set aside; if that is
    /// refused, the request closes as refused.
    #[allow(clippy::too_many_arguments)]
    async fn decide(
        &self,
        principal: &Principal,
        decision: Decision,
        request: &CommandRequest,
        key: &str,
        correlation: &str,
        digest: Option<&str>,
        on_page: Option<&[String]>,
    ) -> Reply {
        let number = request
            .inputs
            .get("request")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        match self
            .decided(
                principal,
                decision,
                &number,
                request,
                key,
                correlation,
                digest,
                on_page,
            )
            .await
        {
            // a dry run shows what the decision would do: a preview, under no key (H4)
            Ok(done) if digest.is_none() => done.warnings.into_iter().fold(
                Reply::preview(correlation, done.result),
                Reply::with_warning,
            ),
            Ok(done) => done.warnings.into_iter().fold(
                Reply::result(correlation, done.result).with_key(key),
                Reply::with_warning,
            ),
            Err(error) => Reply::error(correlation, error),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn decided(
        &self,
        principal: &Principal,
        decision: Decision,
        number: &str,
        request: &CommandRequest,
        key: &str,
        correlation: &str,
        sent_digest: Option<&str>,
        on_page: Option<&[String]>,
    ) -> Result<Executed, ErrorBody> {
        // a dry run has no digest (as in execute()): it checks all, and writes nothing (H4: it decided for real)
        let dry_run = sent_digest.is_none();
        // whose it is, before anything is said of it: its state, who asked, what
        let name = match decision {
            Decision::Approve => "approval.approve",
            Decision::Reject => "approval.reject",
        };
        if !self.finds(principal, name, number).await? {
            return Err(no_request(number));
        }
        // what is asked, looked at without holding it: the checks need no lock, and the decision below takes it
        let mut look = self.session(principal).await?;
        let asked = kernel_call(
            &mut look,
            "select control.open_request($1 #>> '{}')",
            json!(number),
        )
        .await?;
        look.rollback().await.map_err(database)?;
        if !pending(&asked) {
            return Err(not_pending(&asked));
        }
        // taken back by who asked it, or by the person it was asked for: it harms nobody, so none of what follows is asked
        // (M8: it waited out its days, and nobody it belonged to could end it). To approve it stays closed to both.
        if decision == Decision::Reject && self.made_request(principal, number).await? {
            return self
                .reject(principal, number, request, key, correlation, dry_run, true)
                .await;
        }
        // what this version can't run can't be approved, and nobody's permission for it can be asked: a person who finds it with
        // `approval.reject` may end it, or it would wait out its days
        let ends_unknown = decision == Decision::Reject
            && principal.kind == "person"
            && self.cannot_run(&asked).is_some();
        let alone = !ends_unknown
            && self
                .may_decide(principal, number, &asked, &Others::default())
                .await?;

        if decision == Decision::Reject {
            return self
                .reject(principal, number, request, key, correlation, dry_run, false)
                .await;
        }

        // nobody else stands between who asked and the books: then it is the person at that moment who decides, not a stored key,
        // which may lie beside their agent's. Where there is a page and they are enrolled, only there (M8). The same where their agent
        // may only propose, and others could decide as well
        let mut by_key = None;
        let their_agents = asked["person"] == json!(principal.actor);
        if (alone || their_agents) && on_page.is_none() {
            let page = self.page.is_some() && self.public.is_some();
            if page && self.is_enrolled(principal).await? {
                let why = if alone {
                    format!("nobody else could approve {number}, so it is yours to decide")
                } else {
                    format!("your own agent asks for {number}, so you decide it")
                };
                let there = ErrorBody::new(
                    ledger_api::ErrorCode::Refused,
                    format!("{why}, on the approval page: a key alone doesn't"),
                )
                .with_rule("approval.on-the-page", "access")
                .with_fact("request", number);
                return Err(self.linked(there, &json!(number)));
            }
            by_key = alone.then(|| json!({
                "warning": "approval.by-a-key",
                "message": if page {
                    format!(
                        "nobody else could approve it, and your key alone decided. With an authenticator it is asked on the approval page: \
                         tql signin enrol --actor {}", principal.actor
                    )
                } else {
                    "nobody else could approve it, and your key alone decided: keep it away from your agent".to_string()
                },
            }));
        }
        let (proposer, person) = (
            asked["proposer"].as_str().unwrap_or_default(),
            asked["person"].as_str(),
        );
        let command = asked["command"].as_str().unwrap_or_default().to_string();
        let Some(held) = self.catalogue().command(&command) else {
            return Err(unknown_command(&command));
        };
        let held_inputs = asked["inputs"].as_object().cloned().unwrap_or_default();
        // the approval: the held command runs again as its proposer, on the state as it is now
        let as_proposer = Principal {
            actor: proposer.to_string(),
            kind: asked["proposer_kind"]
                .as_str()
                .unwrap_or("person")
                .to_string(),
            on_behalf_of: person.map(String::from),
        };
        let mut look = self.session(principal).await?;
        let asked_then =
            as_asked(&mut look, &self.business, held, number, &asked["inputs"]).await?;
        look.rollback().await.map_err(database)?;
        let held_request = CommandRequest {
            inputs: held_inputs.clone(),
            reason: request.reason.clone(),
            source: None,
            state_token: None,
        };
        let mut pressed = None;
        if let Some(shown) = on_page {
            pressed = Some(alike::Pressed {
                reader: self.reader(principal).await?,
                shown: shown.to_vec(),
            });
        }
        let approval = Approval {
            request: number.to_string(),
            rules: asked["rules"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|rule| rule.as_str().map(String::from))
                .collect(),
            approver: principal.actor.clone(),
            asked: asked_then.on,
            given: asked_then.given,
            alone,
            pressed,
        };
        let digest = self.digest(&asked["inputs"]).await?;
        let may = self
            .may_still(&as_proposer, number, &command, &held_inputs)
            .await;
        let outcome = match may {
            Ok(proposer_permit) => {
                self.execute(
                    held,
                    &command,
                    &asked_then.inputs,
                    &held_request,
                    key,
                    correlation,
                    // none on a dry run: the held command is only shown, and rolled back
                    (!dry_run).then_some(digest.as_str()),
                    &as_proposer,
                    &proposer_permit,
                    Some(&approval),
                )
                .await
            }
            Err(error) => Err(error),
        };
        match outcome {
            Ok(mut done) => {
                done.warnings.extend(by_key);
                Ok(done)
            }
            // a fault of the service, another decision first, or one like it that the page didn't show: the request is as it was
            Err(error)
                if error.code == ErrorCode::Error
                    || error.rule.as_ref().is_some_and(|r| {
                        r.id == "approval.not-pending" || r.id == LIKE_ONE_SINCE
                    }) =>
            {
                Err(error)
            }
            // a dry run: the refusal it would meet, and the request left as it is
            Err(error) if dry_run => Err(error),
            // a rule that did not hold it when it was asked: it is added, and the request waits for whoever decides
            // knowing it (M8: it closed as refused)
            Err(error) if error.code == ErrorCode::NeedsApproval => {
                self.held_by_more(
                    principal,
                    number,
                    request,
                    key,
                    correlation,
                    sent_digest,
                    error,
                )
                .await
            }
            // no longer valid on the state as it is: the request closes as refused, by the approver's event
            Err(error) => {
                let mut tx = self.writer(principal).await?;
                let again = kernel_call(
                    &mut tx,
                    "select control.open_request($1 #>> '{}')",
                    json!(number),
                )
                .await?;
                if !pending(&again) {
                    return Err(not_pending(&again));
                }
                let rule = error.rule.as_ref().map(|r| r.id.clone());
                // the request is read by whoever finds it, whatever they may read: its reason tells no amount with a cost
                let reason = if rule.as_deref() == Some(ledger_control::LIMIT_AMOUNT)
                    && held.moves() == handlers::Moves::Written
                {
                    ledger_control::without_the_amount(&error).message
                } else {
                    error.message.clone()
                };
                kernel_call(
                    &mut tx,
                    "select control.close_request($1)",
                    json!({"request": number, "status": "refused", "decided_by": principal.actor,
                           "reason": reason}),
                )
                .await?;
                kernel_call(
                    &mut tx,
                    "select kernel.append_event($1)",
                    json!({"command": "approval.approve", "inputs": request.inputs,
                           "result": {"request": number, "status": "refused", "rule": rule},
                           "actor": principal.actor, "idempotency_key": key, "correlation_id": correlation}),
                )
                .await?;
                // the refusal is kept under the approver's key, in this same transaction, so that the approval sent
                // again answers it as it was given, its code too (H3: it was replayed as done); none on a dry run
                if let Some(digest) = sent_digest {
                    sqlx::query("select control.keep_refusal($1)")
                        .bind(json!({"key": key, "command": "approval.approve", "inputs_digest": digest,
                                     "actor": principal.actor, "refusal": &error}))
                        .execute(&mut *tx)
                        .await
                        .map_err(database)?;
                }
                tx.commit().await.map_err(database)?;
                Err(error)
            }
        }
    }

    /// Whether this is `approval.reject` of a request the principal made, or that was made for them: an agent's own only.
    async fn withdraws(
        &self,
        principal: &Principal,
        handler: &dyn Handler,
        inputs: &Map<String, Value>,
    ) -> Result<bool, ErrorBody> {
        match inputs.get("request").and_then(Value::as_str) {
            Some(number) if handler.decision() == Some(Decision::Reject) => {
                self.made_request(principal, number).await
            }
            _ => Ok(false),
        }
    }

    /// A limit that holds at a unit, said with the unit's code: the holder has a role there. Where it can't be asked, without it.
    async fn at_the_shop(
        &self,
        look: &mut Transaction<'static, Postgres>,
        mut over: ErrorBody,
    ) -> ErrorBody {
        let Some(unit) = over.facts.remove("unit") else {
            return over;
        };
        let code: Option<String> = sqlx::query_scalar(
            "select code from foundation.org_unit where business_id = $1::uuid and id::text = $2",
        )
        .bind(&self.business)
        .bind(unit.as_str())
        .fetch_optional(&mut **look)
        .await
        .unwrap_or_default();
        match code {
            Some(code) => {
                over.message = format!("at {code}: {}", over.message);
                over.with_fact("unit", code)
            }
            None => over,
        }
    }

    /// Whether a request that waits is this principal's to decide, as things stand now (M4, task 5): `asked` is the request as
    /// `control.open_request` gives it. A person; not who asked, nor whom it was asked for, but for what their own agent may only
    /// propose, and where nobody else could decide it; who may run the held command themselves, with these inputs, where it lands and
    /// within their own limits. The approval asks it, and so do the list and the approval page: whoever is told "you may decide this"
    /// may. The answer is whether they decide it because nobody else could.
    pub(crate) async fn may_decide(
        &self,
        principal: &Principal,
        number: &str,
        asked: &Value,
        others: &Others,
    ) -> Result<bool, ErrorBody> {
        let forbidden = |message: String| {
            ErrorBody::new(ErrorCode::Forbidden, message)
                .with_rule("access.not-permitted", "access")
        };
        if principal.kind != "person" {
            return Err(forbidden(format!(
                "{} may not decide {number}: a person decides",
                principal.actor
            )));
        }
        let (proposer, person) = (
            asked["proposer"].as_str().unwrap_or_default(),
            asked["person"].as_str(),
        );
        // what a rule held is another person's, as long as there is one who could: asked now, as somebody may have come or gone (M8).
        // What they only proposed, a person never decides themselves (M4, task 6)
        let proposed = rules::own_person_decides(asked["rules"].as_array().into_iter().flatten());
        let own = principal.actor == proposer;
        if own && proposed {
            return Err(forbidden(format!(
                "{} proposed {number}: another person decides",
                principal.actor
            )));
        }
        let alone = own || (!proposed && person == Some(principal.actor.as_str()));
        if alone && let Some(other) = self.another_could(number, asked, others).await? {
            return Err(forbidden(format!(
                "{} asked for {number}{}: another person decides, {other} for one",
                proposer,
                if own {
                    String::new()
                } else {
                    format!(" for {}", principal.actor)
                }
            )));
        }
        let command = asked["command"].as_str().unwrap_or_default().to_string();
        let Some(held) = self.catalogue().command(&command) else {
            return Err(unknown_command(&command));
        };
        let held_inputs = asked["inputs"].as_object().cloned().unwrap_or_default();
        // the approver may run the held command itself, where it lands and within its own limits
        let permit = self
            .authorize(principal, &command, &held_inputs)
            .await
            .map_err(|_| {
                forbidden(format!(
                    "{} may not {command}, so may not decide {number}",
                    principal.actor
                ))
            })?;
        let units: Vec<String> = asked["units"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|unit| unit.as_str().map(String::from))
            .collect();
        if !permit.reach.all && units.iter().any(|unit| !permit.reach.covers(unit)) {
            return Err(forbidden(format!(
                "{number} lands outside the units of {}",
                principal.actor
            )));
        }
        // one who may only propose the command does not decide it (M4, task 6)
        if !permit.runs_at(&units) {
            return Err(forbidden(format!(
                "{} may only propose {command}, so may not decide {number}",
                principal.actor
            )));
        }
        // no limits, nothing to ask the database
        if !permit.is_limited() {
            return Ok(alone);
        }
        let mut limits = self.session(principal).await?;
        let within = ledger_control::keep_limits(
            &mut limits,
            &self.business,
            &permit.ways,
            &asked["inputs"],
            &|command| self.catalogue().group(command),
        )
        .await;
        // after a no nothing more is asked: inputs it can't count end the transaction, and the next question in it would look like
        // a database that is away
        let moves: Value = match &within {
            Err(_) => Value::Null,
            Ok(_) => sqlx::query_scalar::<_, Option<Value>>("select control.moves_of_request($1)")
                .bind(number)
                .fetch_one(&mut *limits)
                .await
                .map_err(database)?
                .unwrap_or(Value::Null),
        };
        limits.rollback().await.map_err(database)?;
        let within = within.and_then(|mut kept| {
            if !matches!(
                held.moves(),
                handlers::Moves::Nothing | handlers::Moves::Lines
            ) {
                kept.money(&moves);
            }
            kept.at(&units)
        });
        let within = match within {
            Err(over) => {
                let mut look = self.unsigned().await?;
                Err(self.at_the_shop(&mut look, over).await)
            }
            Ok(()) => Ok(()),
        };
        within.map_err(|error| {
            forbidden(format!(
                "{} may not decide {number}: {}",
                principal.actor, error.message
            ))
        })?;
        Ok(alone)
    }

    /// Why this version can't run what a request that waits holds, in words; none when it can, or when it waits no more.
    pub(crate) fn cannot_run(&self, asked: &Value) -> Option<String> {
        let command = asked["command"].as_str().unwrap_or_default();
        let unknown = pending(asked) && self.catalogue().command(command).is_none();
        unknown.then(|| {
            format!(
                "this version doesn't know the command {command}: the request can be rejected or taken back, not approved"
            )
        })
    }

    /// The request closed as rejected by the decider's event, nothing of it recorded: by who may decide it, or taken back
    /// by whose it is (`withdrawn`).
    #[allow(clippy::too_many_arguments)]
    async fn reject(
        &self,
        principal: &Principal,
        number: &str,
        request: &CommandRequest,
        key: &str,
        correlation: &str,
        shown_only: bool,
        withdrawn: bool,
    ) -> Result<Executed, ErrorBody> {
        let mut result = json!({"request": number, "status": "rejected"});
        if withdrawn {
            result["withdrawn_by"] = json!(principal.actor);
        }
        let done = Executed {
            result: result.clone(),
            token: None,
            warnings: Vec::new(),
        };
        if shown_only {
            return Ok(done);
        }
        let mut tx = self.writer(principal).await?;
        let again = kernel_call(
            &mut tx,
            "select control.open_request($1 #>> '{}')",
            json!(number),
        )
        .await?;
        if !pending(&again) {
            return Err(not_pending(&again));
        }
        kernel_call(
            &mut tx,
            "select control.close_request($1)",
            json!({"request": number, "status": "rejected", "decided_by": principal.actor,
                   "reason": request.inputs.get("reason").or(request.reason.as_ref().map(|r| json!(r)).as_ref())}),
        )
        .await?;
        kernel_call(
            &mut tx,
            "select kernel.append_event($1)",
            json!({"command": "approval.reject", "inputs": request.inputs, "result": result,
                   "on_behalf_of": principal.on_behalf_of, "actor": principal.actor,
                   "idempotency_key": key, "correlation_id": correlation}),
        )
        .await?;
        tx.commit().await.map_err(database)?;
        Ok(done)
    }

    /// A request that more rules hold than when it was asked, found by its approval: the rules are added by the approver's
    /// event, the request stays pending, and the answer, kept under the approver's key, names them.
    #[allow(clippy::too_many_arguments)]
    async fn held_by_more(
        &self,
        principal: &Principal,
        number: &str,
        request: &CommandRequest,
        key: &str,
        correlation: &str,
        sent_digest: Option<&str>,
        held: ErrorBody,
    ) -> Result<Executed, ErrorBody> {
        let mut tx = self.writer(principal).await?;
        let again = kernel_call(
            &mut tx,
            "select control.open_request($1 #>> '{}')",
            json!(number),
        )
        .await?;
        if !pending(&again) {
            return Err(not_pending(&again));
        }
        let codes: Vec<Value> = held.facts["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|rule| rule["code"].clone())
            .collect();
        let all = kernel_call(
            &mut tx,
            "select control.hold_by_more($1 ->> 'request', $1 -> 'more')",
            json!({"request": number, "more": codes}),
        )
        .await?;
        kernel_call(
            &mut tx,
            "select kernel.append_event($1)",
            json!({"command": "approval.approve", "inputs": request.inputs,
                   "result": {"request": number, "status": "pending", "rules": all},
                   "actor": principal.actor, "idempotency_key": key, "correlation_id": correlation}),
        )
        .await?;
        let message = format!(
            "{}. This did not hold {number} when it was asked: it waits still, now for this too; look at it again and decide",
            held.message
        );
        let error = ErrorBody { message, ..held }
            .with_fact("request", number)
            .with_fact("status", "pending");
        if let Some(digest) = sent_digest {
            sqlx::query("select control.keep_refusal($1)")
                .bind(
                    json!({"key": key, "command": "approval.approve", "inputs_digest": digest,
                             "actor": principal.actor, "refusal": &error}),
                )
                .execute(&mut *tx)
                .await
                .map_err(database)?;
        }
        tx.commit().await.map_err(database)?;
        Err(error)
    }

    /// Whether the principal made this request (GAT-029): it proposed it, for the same person if it is an agent; or
    /// it is the person an agent proposed it for. A request that does not exist is no one's: the refusal is the same.
    async fn made_request(&self, principal: &Principal, number: &str) -> Result<bool, ErrorBody> {
        Ok(self
            .whose(number)
            .await?
            .is_some_and(|whose| whose.made_by(principal)))
    }

    /// Who asked for a request, for whom, and where it lands.
    async fn whose(&self, number: &str) -> Result<Option<Whose>, ErrorBody> {
        let row = sqlx::query(
            "select a.code, x.code, p.units from control.pending_command p \
               join foundation.actor a on a.business_id = p.business_id and a.id = p.proposed_by \
               left join foundation.actor x on x.business_id = p.business_id and x.id = p.on_behalf_of \
              where p.business_id = $1::uuid and p.number = $2",
        )
        .bind(&self.business)
        .bind(number)
        .fetch_optional(&self.pool)
        .await
        .map_err(database)?;
        Ok(row.map(|row| Whose {
            proposer: row.get(0),
            person: row.get(1),
            units: row.get(2),
        }))
    }

    /// Whether this person has an authenticator for the approval page.
    async fn is_enrolled(&self, principal: &Principal) -> Result<bool, ErrorBody> {
        let mine = self.sign_ins(principal).await?;
        let mut rows = mine["rows"].as_array().into_iter().flatten();
        Ok(rows.any(|row| row["actor"] == json!(principal.actor)))
    }

    /// Who could decide a request as things stand: they may approve where it lands, and may run what it holds within their own limits;
    /// where nobody else could, who asked for it, if they are a person (M8).
    async fn approvers_now(&self, number: &str, asked: &Value) -> Result<Vec<String>, ErrorBody> {
        let others = Others::default();
        let rules = asked["rules"].as_array().into_iter().flatten();
        let own = rules::own_person_decides(rules);
        let person = if own { &Value::Null } else { &asked["person"] };
        let mut could = Vec::new();
        for one in self.may_approve(asked, person, &others).await? {
            if self.could(&one, number, asked, &others).await? {
                could.push(one);
            }
        }
        if could.is_empty() {
            // the job asks too, and decides nothing
            let whose = match asked["person"].as_str() {
                Some(person) => Some(person),
                _ if asked["proposer_kind"] == "person" => asked["proposer"].as_str(),
                _ => None,
            };
            if let Some(one) = whose
                && self.could(one, number, asked, &others).await?
            {
                could.push(one.to_string());
            }
        }
        Ok(could)
    }

    /// Who may approve where a request lands, but who asked and this person: by their roles alone. Asked once for one answer.
    async fn may_approve(
        &self,
        asked: &Value,
        person: &Value,
        others: &Others,
    ) -> Result<Vec<String>, ErrorBody> {
        let whom =
            json!({"units": asked["units"], "proposer": asked["proposer"], "person": person});
        let known = others
            .0
            .lock()
            .ok()
            .and_then(|seen| seen.get(&whom.to_string()).cloned());
        if let Some(known) = known {
            return Ok(known);
        }
        let mut look = self.unsigned().await?;
        let found = kernel_call(&mut look, "select control.approvers($1)", whom.clone()).await?;
        look.rollback().await.map_err(database)?;
        let found: Vec<String> = (a_list(&found)?.iter())
            .filter_map(|one| one.as_str().map(str::to_string))
            .collect();
        if let Ok(mut seen) = others.0.lock() {
            seen.insert(whom.to_string(), found.clone());
        }
        Ok(found)
    }

    /// Whether this person, who may approve, could decide the request.
    async fn could(
        &self,
        who: &str,
        number: &str,
        asked: &Value,
        others: &Others,
    ) -> Result<bool, ErrorBody> {
        let one = Principal {
            actor: who.to_string(),
            kind: "person".to_string(),
            on_behalf_of: None,
        };
        let may = Box::pin(self.may_decide(&one, number, asked, others)).await;
        Ok(waiting::may(may)?.decides())
    }

    /// Another than who asked, and than the person their agent asked for, who could approve a request as things stand. None in a business
    /// of one person: there they decide it themselves (M8). It goes no deeper: of anybody it asks here, nobody else is asked.
    async fn another_could(
        &self,
        number: &str,
        asked: &Value,
        others: &Others,
    ) -> Result<Option<String>, ErrorBody> {
        for one in self.may_approve(asked, &asked["person"], others).await? {
            if self.could(&one, number, asked, others).await? {
                return Ok(Some(one));
            }
        }
        Ok(None)
    }

    /// Whether a request is the principal's to find, by the command or read they use (M8): they made it, it was made for
    /// them, or the permission that lets them use it reaches every unit the request lands in. One that lands in no unit
    /// (a party, a setting) is found by whoever holds that permission.
    pub(crate) async fn finds(
        &self,
        principal: &Principal,
        name: &str,
        number: &str,
    ) -> Result<bool, ErrorBody> {
        match self.whose(number).await? {
            Some(whose) => self.found(principal, name, number, &whose).await,
            None => Ok(false),
        }
    }

    /// The same of a request whose facts are read already: the one rule of `approval.get`, `approval.list`, the decisions and the
    /// approval page.
    pub(crate) async fn found(
        &self,
        principal: &Principal,
        name: &str,
        number: &str,
        whose: &Whose,
    ) -> Result<bool, ErrorBody> {
        if whose.made_by(principal) {
            return Ok(true);
        }
        let inputs = Map::from_iter([("request".to_string(), json!(number))]);
        match self.authorize(principal, name, &inputs).await {
            Ok(permit) => Ok(whose.units.iter().all(|unit| permit.reach.covers(unit))),
            Err(error) if error.code == ErrorCode::Forbidden => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// A request for approval, as it stands (M4, task 5), with the event that decided it, named as `event.list` and
    /// `event.reverse` name an event: an approval's is the held command's own.
    async fn request(&self, number: String) -> Result<Value, ErrorBody> {
        let found: Option<Value> = sqlx::query_scalar(
            "select jsonb_build_object('request', p.number, 'status', p.status, 'command', p.command, \
                    'inputs', p.inputs, 'proposed_by', a.code, 'on_behalf_of', x.code, 'rule', p.rule_code, 'rules', p.rules, \
                    'approvers', p.approvers, 'known', q.result -> 'known', 'decided_by', d.code, 'reason', p.reason, \
                    'withdrawn_by', case when p.status = 'rejected' and p.decided_by in (p.proposed_by, p.on_behalf_of) then d.code end, \
                    'expires_at', p.expires_at, 'decided_at', p.decided_at, \
                    'event', case when v.id is not null then \
                       jsonb_build_object('seq', v.seq, 'command', v.command, 'key', v.idempotency_key) end) \
               from control.pending_command p \
               join foundation.actor a on a.business_id = p.business_id and a.id = p.proposed_by \
               left join foundation.actor x on x.business_id = p.business_id and x.id = p.on_behalf_of \
               left join foundation.actor d on d.business_id = p.business_id and d.id = p.decided_by \
               left join kernel.event v on v.business_id = p.business_id and v.id = p.decided_event_id \
               left join kernel.event q on q.business_id = p.business_id and q.id = p.request_event_id \
              where p.business_id = $1::uuid and p.number = $2",
        )
        .bind(&self.business)
        .bind(&number)
        .fetch_optional(&self.pool)
        .await
        .map_err(database)?;
        found.ok_or_else(|| no_request(&number))
    }

    /// The rules that hold a request, by their codes, each as `approval.list` tells it. The codes alone when the rules
    /// cannot be read: a request is shown all the same.
    pub(crate) async fn rules_told(&self, codes: &Value) -> Value {
        let Ok(rules) = self.rules().await else {
            return codes.clone();
        };
        let live = rules["rules"].as_array().cloned().unwrap_or_default();
        codes
            .as_array()
            .into_iter()
            .flatten()
            .map(|code| waiting::rule_said(&live, code))
            .collect()
    }

    /// A request that waits, with the day it will stand on once approved, where the gate gives it one (M8).
    pub(crate) async fn with_its_day(&self, mut request: Value) -> Result<Value, ErrorBody> {
        let command = request["command"].as_str().unwrap_or_default().to_string();
        if request["status"] == json!("pending")
            && let Some(handler) = self.catalogue().command(&command)
        {
            let number = request["request"].as_str().unwrap_or_default().to_string();
            let mut look = self.unsigned().await?;
            let asked = as_asked(
                &mut look,
                &self.business,
                handler,
                &number,
                &request["inputs"],
            )
            .await?;
            look.rollback().await.map_err(database)?;
            if asked.given {
                request["recorded_for"] = json!(asked.on.day);
                request["because"] = json!(ASKED_THAT_DAY);
            }
        }
        Ok(request)
    }

    /// The live rules, each in words (M4, task 4).
    async fn rules(&self) -> Result<Value, ErrorBody> {
        // each rule's own event, by its id: joined, every event of the shop up to the newest rule would be read
        let judged: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_build_object('code', x.code, 'layer', x.layer, 'effect', x.effect, \
                    'applies_to', x.applies_to, 'roles', x.roles, 'fact', x.condition ->> 'fact', \
                    'currency', x.condition ->> 'currency', 'over', x.condition ->> 'over', 'unit', u.code, \
                    'valid_from', x.valid_from, 'valid_to', x.valid_to, 'kind', x.kind, \
                    'condition', x.condition ->> 'text', 'sentence', (select v.inputs ->> 'words' from kernel.event v \
                                   where v.business_id = x.business_id and v.id = x.created_event_id)) order by x.code), '[]') \
               from control.rule x left join foundation.org_unit u on u.business_id = x.business_id and u.id = x.org_unit_id \
              where x.business_id = $1::uuid and x.retired_event_id is null",
        )
        .bind(&self.business)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        let listed: Vec<Value> = judged
            .as_array()
            .into_iter()
            .flatten()
            .map(|rule| {
                let mut rule = rule.clone();
                // a rule of the expression kind is said from its condition (M5, task 6)
                if rule["kind"] == json!("expression") {
                    let said = ledger_control::expressions::words_of(
                        rule["condition"].as_str().unwrap_or_default(),
                        rule["applies_to"].as_str().unwrap_or("*"),
                        rule["currency"].as_str(),
                        &self.catalogue().rule_commands(),
                    );
                    rule["message"] = json!(format!(
                        "{}: {said}, so it {}",
                        rule["code"].as_str().unwrap_or("rule"),
                        rules::effect_words(rule["effect"].as_str().unwrap_or_default())
                    ));
                }
                rule["words"] = json!(rules::words(&rule));
                // what it really does, beside the sentence somebody gave it (M8)
                rule["worked_out"] = json!(rules::worked_out(&rule));
                if rule["sentence"].is_null()
                    && let Some(rule) = rule.as_object_mut()
                {
                    rule.remove("sentence");
                }
                rule
            })
            .collect();
        Ok(json!({"rules": listed}))
    }

    /// A record as it stood at a time (now, if none is given): a party or an item.
    /// `record.get`: the record as its own read gives it, with the values of the business's fields by the names they
    /// have now, retired ones included and named as such (M5, task 4).
    async fn record(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let mut read = self.record_itself(principal, inputs).await?;
        let record = &read["record"];
        let (Some(kind), Some(code), Some(version)) = (
            record["type"].as_str().map(str::to_string),
            record["code"].as_str().map(str::to_string),
            record["version"].as_i64(),
        ) else {
            return Ok(read);
        };
        // in the reader's session: the views give only the classes it holds, and a party's personal values only to
        // one that holds personal (M5, task 5)
        let mut tx = self.session(principal).await?;
        let row = sqlx::query(
            "with mine as (select case $2 when 'item' then (select i.id from kernel.item i \
                                            where i.business_id = $1::uuid and upper(i.code) = upper($3)) \
                                          else (select p.id from kernel.party p \
                                            where p.business_id = $1::uuid and upper(p.code) = upper($3)) end as id), \
                  plain as (select r.custom from kernel.record_custom_seen r, mine \
                             where r.business_id = $1::uuid and r.kind = $2 and r.record_id = mine.id \
                               and r.version <= $4 order by r.version desc limit 1), \
                  personal as (select r.custom from kernel.record_custom_personal_seen r, mine \
                                where r.business_id = $1::uuid and r.kind = $2 and r.record_id = mine.id \
                                  and r.version <= $4 order by r.version desc limit 1), \
                  given as (select coalesce((select custom from plain), '{}'::jsonb) as plain, \
                                   coalesce((select custom from personal), '{}'::jsonb) as personal) \
             select (select coalesce(jsonb_object_agg(f.name, kv.value), '{}') \
                       from given, jsonb_each(given.plain || given.personal) kv \
                       join foundation.field_def f on f.business_id = $1::uuid and f.record_type = $2 \
                        and f.slot = kv.key), \
                    (select coalesce(jsonb_agg(f.name order by f.name), '[]') \
                       from given, jsonb_each(given.plain || given.personal) kv \
                       join foundation.field_def f on f.business_id = $1::uuid and f.record_type = $2 \
                        and f.slot = kv.key \
                      where f.status = 'retired'), \
                    (select personal <> '{}'::jsonb from given)",
        )
        .bind(&self.business)
        .bind(&kind)
        .bind(&code)
        .bind(version as i32)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        let (fields, retired, personal): (Value, Value, bool) =
            (row.get(0), row.get(1), row.get(2));
        // a read that returns a personal value is logged (ACC-021)
        if personal {
            sqlx::query("select control.log_read($1, 'personal')")
                .bind(format!("{kind} {code}"))
                .execute(&mut *tx)
                .await
                .map_err(database)?;
        }
        tx.commit().await.map_err(database)?;
        if fields.as_object().is_some_and(|map| !map.is_empty()) {
            read["record"]["fields"] = fields;
        }
        if retired.as_array().is_some_and(|names| !names.is_empty()) {
            read["record"]["retired_fields"] = retired;
        }
        Ok(read)
    }

    async fn record_itself(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        if inputs.get("type").and_then(Value::as_str) == Some("item") {
            let code = inputs
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or_default();
            return self
                .item_record(principal, code, inputs.get("as_of").and_then(Value::as_str))
                .await;
        }
        let code = inputs
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let as_of = inputs.get("as_of").and_then(Value::as_str);
        // in the reader's session: the personal fields come back only to one that holds the class (M3, task 7)
        let mut tx = self.session(principal).await?;
        let row = sqlx::query(concat!(
            "select p.code, p.kind, v.name, v.phone, v.email, v.version, v.valid_from::text, \
                    p.redacted_at is not null, \
                    (select m.code from kernel.party m where m.business_id = p.business_id and m.id = p.merged_into_id), \
                    (select coalesce(jsonb_agg(r.role order by r.role), '[]') from kernel.party_role r \
                      where r.business_id = p.business_id and r.party_id = p.id) \
               from kernel.party p \
               join kernel.party_version_seen v on v.business_id = p.business_id and v.party_id = p.id \
              where p.business_id = $1::uuid and upper(p.code) = upper($2) \
                and ",
            version_at!(),
            " order by v.version desc limit 1"
        ),
        )
        .bind(&self.business)
        .bind(code)
        .bind(as_of)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database)?;
        // a read that returns a personal value is logged: who, which record, which classes, when (ACC-021)
        if let Some(row) = &row
            && (0..3).any(|n| row.get::<Option<String>, _>(2 + n).is_some())
        {
            sqlx::query("select control.log_read($1, 'personal')")
                .bind(format!("party {}", row.get::<String, _>(0)))
                .execute(&mut *tx)
                .await
                .map_err(database)?;
        }
        tx.commit().await.map_err(database)?;
        Ok(match row {
            None => json!({"found": false}),
            Some(row) => json!({"found": true, "record": {
                "type": "party", "code": row.get::<String, _>(0), "kind": row.get::<String, _>(1),
                "name": row.get::<Option<String>, _>(2), "phone": row.get::<Option<String>, _>(3),
                "email": row.get::<Option<String>, _>(4), "version": row.get::<i32, _>(5),
                "valid_from": row.get::<String, _>(6), "roles": row.get::<Value, _>(9),
                "redacted": row.get::<bool, _>(7), "merged_into": row.get::<Option<String>, _>(8),
            }}),
        })
    }

    /// The events after a number, in order; with `wait`, the next one when none is there yet (EVT-015). The wait looks
    /// again every quarter of a second: simple, and enough for M2; a notification from the database can replace it.
    /// `event.list`: the events the principal's session reaches (M8), in order: those whose every unit it sees, or its
    /// actor made, where a role is scoped so; one that touched no unit only to a session that sees everything.
    async fn events(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        // a cursor (M4, task 8) is where the last page ended, opaque to its reader
        let cursor = match inputs.get("cursor").and_then(Value::as_str) {
            None => None,
            Some(text) => Some(
                text.strip_prefix(CURSOR_PREFIX)
                    .and_then(|hex| i64::from_str_radix(hex, 16).ok())
                    .ok_or_else(|| {
                        ErrorBody::new(
                            ErrorCode::Invalid,
                            "cursor is not one this service gave: use next_cursor as it came",
                        )
                    })?,
            ),
        };
        if cursor.is_some() && inputs.contains_key("after") {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                "give after or cursor, not both",
            ));
        }
        let fields: Option<Vec<String>> =
            inputs.get("fields").and_then(Value::as_array).map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });
        if let Some(unknown) = fields
            .iter()
            .flatten()
            .find(|f| !EVENT_FIELDS.contains(&f.as_str()))
        {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!(
                    "fields: {unknown} is not a field of an event; they are {}",
                    EVENT_FIELDS.join(", ")
                ),
            ));
        }
        let after =
            cursor.unwrap_or_else(|| inputs.get("after").and_then(Value::as_i64).unwrap_or(0));
        let limit = inputs.get("limit").and_then(Value::as_i64).unwrap_or(100);
        let wait = inputs.get("wait").and_then(Value::as_i64).unwrap_or(0);
        if !(1..=1000).contains(&limit) {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!("limit is {limit}: a page holds 1 to 1000 events"),
            ));
        }
        if !(0..=30).contains(&wait) {
            return Err(ErrorBody::new(
                ErrorCode::Invalid,
                format!("wait is {wait}: a wait is 0 to 30 seconds"),
            ));
        }
        let until = std::time::Instant::now() + std::time::Duration::from_secs(wait as u64);
        // Where the next look begins. One look asks of a bounded stretch of numbers (M8): a reader at one small shop passes
        // nearly every event of a large business, and a look for a full page would run into the time limit, answer nothing,
        // and begin at the same place for ever. A page says how far it looked, also an empty one.
        let mut from = after;
        // the newest event there was at the last look: while a wait finds no newer one, there is nothing to ask again. A wait
        // of a reader at one shop looks at every new event of the others, four times a second at most
        let mut newest = None;
        loop {
            let now: i64 = sqlx::query_scalar(
                "select coalesce(max(seq), 0) from kernel.event where business_id = $1::uuid",
            )
            .bind(&self.business)
            .fetch_one(&self.pool)
            .await
            .map_err(database)?;
            if newest == Some(now) && std::time::Instant::now() < until {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                continue;
            }
            newest = Some(now);
            let end = (from + EVENT_STRETCH).min(now.max(from));
            let mut tx = self.session(principal).await?;
            let rows = sqlx::query(
                "select e.seq, e.command, e.idempotency_key, a.code, e.recorded_at::text, e.reason, e.inputs, e.result, \
                        encode(e.hash, 'hex'), e.hash_alg, \
                        (select o.idempotency_key from kernel.event o where o.business_id = e.business_id and o.id = e.reverses_event_id), \
                        p.code \
                   from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
                   left join foundation.actor p on p.business_id = e.business_id and p.id = e.on_behalf_of \
                  where e.business_id = $1::uuid and e.seq > $2 and e.seq <= $4 and kernel.event_listed(e.id) order by e.seq limit $3",
            )
            .bind(&self.business)
            .bind(from)
            .bind(limit)
            .bind(end)
            .fetch_all(&mut *tx)
            .await
            .map_err(database)?;
            tx.rollback().await.map_err(database)?;
            // nothing of theirs so far: a wait goes on from here, at once where there is more
            if rows.is_empty() {
                from = end;
                if end < now && std::time::Instant::now() < until {
                    newest = None;
                    continue;
                }
            }
            if !rows.is_empty() || std::time::Instant::now() >= until {
                let events: Vec<Value> = rows
                    .iter()
                    .map(|row| {
                        json!({
                            "seq": row.get::<i64, _>(0), "command": row.get::<String, _>(1),
                            "key": row.get::<String, _>(2), "actor": row.get::<String, _>(3),
                            "recorded_at": row.get::<String, _>(4), "reason": row.get::<Option<String>, _>(5),
                            "inputs": row.get::<Value, _>(6), "result": row.get::<Value, _>(7),
                            "hash": row.get::<String, _>(8), "hash_alg": row.get::<String, _>(9),
                            "reverses": row.get::<Option<String>, _>(10),
                            // the person an agent acted for; nothing for a person's own event (F-AG-7; M7, task 9d)
                            "for": row.get::<Option<String>, _>(11),
                        })
                    })
                    .collect();
                // the event keeps what goods cost; a reader who may not read costs is shown it without (M8)
                let classes = self.classes_of(principal).await;
                let events: Vec<Value> = events
                    .into_iter()
                    .map(|event| classed::event_for(self.catalogue(), event, &classes))
                    .collect();
                // nor is it shown what the business's own fields hold of a class it may not read
                let own = self.dictionary().await?;
                let events: Vec<Value> = events
                    .into_iter()
                    .map(|event| dictionary::event_for(self.modules(), event, &own, &classes))
                    .collect();
                // how far this page looked: a full one to its last event, any other to the end of its stretch
                let full = events.len() as i64 == limit;
                let through = events
                    .last()
                    .and_then(|event| event["seq"].as_i64())
                    .filter(|_| full)
                    .unwrap_or(end);
                let more = through < now;
                // a full page may not be the last, and one that did not look to the end is not: the next starts there
                let next = (full || more).then(|| format!("{CURSOR_PREFIX}{through:x}"));
                let events: Vec<Value> = match &fields {
                    None => events,
                    Some(fields) => events
                        .into_iter()
                        .map(|event| {
                            Value::Object(
                                fields
                                    .iter()
                                    .map(|f| (f.clone(), event[f.as_str()].clone()))
                                    .collect(),
                            )
                        })
                        .collect(),
                };
                let mut page = json!({"events": events, "through": through, "more": more});
                if let Some(next) = next {
                    page["next_cursor"] = json!(next);
                }
                return Ok(page);
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }

    /// A document, its status and the history of its statuses.
    /// `grant.list`: who holds which role and where (M8). Who gives roles at one shop sees that shop's, not everybody's. An actor
    /// or a role that isn't there is an error, not an empty list: somebody who looks for what to take away must not read a slip
    /// of the pen as "nothing"; and an actor whose roles are all out of sight is answered as one that isn't there.
    pub(crate) async fn grants(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let text = |name: &str| inputs.get(name).and_then(Value::as_str);
        let (actor, role) = (text("actor"), text("role"));
        let mut tx = self.session(principal).await?;
        let (sees_all, actor_is_there, role_is_there): (bool, bool, bool) = sqlx::query_as(
            "select coalesce(current_setting('ledger.scope', true), '') = 'all', \
                    $2::text is null or exists (select 1 from foundation.actor a \
                                                 where a.business_id = $1::uuid and a.code = $2), \
                    $3::text is null or exists (select 1 from control.role r where r.business_id = $1::uuid and r.code = $3)",
        )
        .bind(&self.business)
        .bind(actor)
        .bind(role)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        let rows: Value = sqlx::query_scalar(
            "with held as ( \
               select a.code as actor, r.code as role, g.id, g.valid_from, g.valid_to, g.revoked_at, a.kind, a.display_name, r.name, \
                      g.revoked_at is null and (g.valid_from is null or g.valid_from <= clock_timestamp()) \
                        and (g.valid_to is null or g.valid_to > clock_timestamp()) as live, \
                      (select coalesce(jsonb_agg(u.code order by u.code), '[]') from control.role_grant_unit x \
                         join foundation.org_unit u on u.business_id = x.business_id and u.id = x.org_unit_id \
                        where x.business_id = g.business_id and x.grant_id = g.id) as units \
                 from control.role_grant g \
                 join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id \
                 join control.role r on r.business_id = g.business_id and r.code = g.role_code \
                where g.business_id = $1::uuid and ($2::text is null or a.code = $2) and ($3::text is null or r.code = $3) \
                  and ($5 or current_setting('ledger.actor_id', true) in (a.id::text, a.principal_id::text) \
                       or (select bool_and(foundation.sees_unit(x.org_unit_id)) from control.role_grant_unit x \
                            where x.business_id = g.business_id and x.grant_id = g.id))) \
             select coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object( \
                      'grant', replace(id::text, '-', ''), 'actor', actor, 'kind', kind, 'name', display_name, \
                      'role', role, 'role_name', name, 'units', units, 'valid_from', valid_from, 'valid_to', valid_to, \
                      'revoked_at', revoked_at, 'live', live)) order by actor, role, id), '[]') \
               from held where live or $4",
        )
        .bind(&self.business)
        .bind(actor)
        .bind(role)
        .bind(inputs.get("ended").and_then(Value::as_bool) == Some(true))
        .bind(sees_all)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        let none = rows.as_array().is_none_or(Vec::is_empty);
        for (there, kind, code) in [
            (actor_is_there && (sees_all || !none), "actor", actor),
            (role_is_there, "role", role),
        ] {
            if let (false, Some(code)) = (there, code) {
                return Err(ErrorBody::new(
                    ErrorCode::Invalid,
                    format!("there is no {kind} {code}"),
                ));
            }
        }
        Ok(json!({"grants": rows}))
    }

    /// Who signed in, for whom, and which roles they hold where: the first thing an agent should ask.
    async fn me(&self, principal: &Principal) -> Result<Value, ErrorBody> {
        let grants: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object('grant', replace(g.id::text, '-', ''), \
                    'role', g.role_code, 'valid_from', g.valid_from, 'valid_to', g.valid_to, \
                    'live', g.revoked_at is null and (g.valid_from is null or g.valid_from <= clock_timestamp()) \
                            and (g.valid_to is null or g.valid_to > clock_timestamp()), \
                    'units', (select coalesce(jsonb_agg(u.code order by u.code), '[]') from control.role_grant_unit x \
                                join foundation.org_unit u on u.business_id = x.business_id and u.id = x.org_unit_id \
                               where x.business_id = g.business_id and x.grant_id = g.id))) order by g.id), '[]') \
               from control.role_grant g join foundation.actor a on a.business_id = g.business_id and a.id = g.actor_id \
              where g.business_id = $1::uuid and a.code = $2 and g.revoked_at is null",
        )
        .bind(&self.business)
        .bind(&principal.actor)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        Ok(
            json!({"actor": principal.actor, "kind": principal.kind, "for": principal.on_behalf_of, "grants": grants}),
        )
    }

    /// The organisation tree, the root first and each unit before the units under it.
    async fn units(&self) -> Result<Value, ErrorBody> {
        let units: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_build_object('code', u.code, 'name', u.name, 'kind', u.kind, \
                    'parent', p.code, 'status', u.status, \
                    'depth', length(u.path) - length(replace(u.path, '/', '')) - 2) order by u.path), '[]') \
               from foundation.org_unit u \
               left join foundation.org_unit p on p.business_id = u.business_id and p.id = u.parent_id \
              where u.business_id = $1::uuid",
        )
        .bind(&self.business)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        Ok(json!({ "units": units }))
    }

    /// Every dimension and its values.
    async fn dimensions(&self) -> Result<Value, ErrorBody> {
        let dimensions: Value = sqlx::query_scalar(
            "select coalesce(jsonb_agg(jsonb_build_object('code', d.code, 'name', d.name, 'applies_to', d.applies_to, \
                    'status', d.status, 'values', \
                    (select coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object('code', v.code, 'name', v.name, \
                            'under', v.parent_code, 'valid_from', v.valid_from::text, 'valid_to', v.valid_to::text, \
                            'status', v.status)) order by v.code), '[]') \
                       from foundation.dimension_value v \
                      where v.business_id = d.business_id and v.dimension_code = d.code)) order by d.code), '[]') \
               from foundation.dimension d where d.business_id = $1::uuid",
        )
        .bind(&self.business)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        Ok(json!({ "dimensions": dimensions }))
    }

    async fn document(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        number: &str,
    ) -> Result<Value, ErrorBody> {
        let row = sqlx::query(
            "select d.number, d.doc_type, d.status, d.effective_at::text, \
                    (select jsonb_agg(jsonb_build_object('status', s.status, 'at', s.at) order by s.seq) \
                       from kernel.document_status s where s.business_id = d.business_id and s.document_id = d.id), \
                    u.code, \
                    (select coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object('phase', e.phase, 'line', l.line_no, \
                            'account', a.code, 'account_name', a.name, 'sku', x.sku, 'quantity', l.quantity::text, 'amount_minor', l.amount_minor, \
                            'currency', l.currency, 'party', p.code)) || jsonb_build_object('dims', l.dims) \
                            || (case when lc.custom is null or lc.custom = '{}'::jsonb then '{}'::jsonb else jsonb_build_object('fields', \
                                  (select coalesce(jsonb_object_agg(f.name, kv.value), '{}') from jsonb_each(lc.custom) kv \
                                     join foundation.field_def f on f.business_id = lc.business_id \
                                      and f.record_type = 'line' and f.slot = kv.key)) end) \
                            order by e.id, l.line_no), '[]') \
                       from kernel.entry e \
                       join kernel.entry_line l on l.business_id = e.business_id and l.entry_id = e.id \
                       left join kernel.line_custom_seen lc on lc.business_id = l.business_id and lc.entry_id = l.entry_id \
                            and lc.line_no = l.line_no \
                       join kernel.account a on a.business_id = l.business_id and a.id = l.account_id \
                       left join kernel.item_variant x on x.business_id = l.business_id and x.id = l.variant_id \
                       left join kernel.party p on p.business_id = l.business_id and p.id = l.party_id \
                      where e.business_id = d.business_id and e.document_id = d.id), \
                    (select coalesce(jsonb_agg(v.reason order by v.seq), '[]') from kernel.event v \
                      where v.business_id = d.business_id and v.reason is not null \
                        and v.id in (select e.event_id from kernel.entry e \
                                      where e.business_id = d.business_id and e.document_id = d.id)), \
                    (d.effective_at at time zone b.time_zone)::date::text \
               from kernel.document d \
               join foundation.org_unit u on u.business_id = d.business_id and u.id = d.org_unit_id \
               join foundation.business b on b.id = d.business_id \
              where d.business_id = $1::uuid and d.number = $2",
        )
        .bind(&self.business)
        .bind(number)
        .fetch_optional(&mut **tx)
        .await
        .map_err(database)?;
        Ok(match row {
            None => json!({"found": false}),
            Some(row) => json!({"found": true, "document": {
                "number": row.get::<String, _>(0), "doc_type": row.get::<String, _>(1),
                "status": row.get::<String, _>(2), "effective_at": row.get::<String, _>(3),
                "history": row.get::<Value, _>(4), "unit": row.get::<String, _>(5),
                "lines": row.get::<Value, _>(6), "reasons": row.get::<Value, _>(7), "day": row.get::<String, _>(8),
            }}),
        })
    }

    /// What a refund gives back, as its paper says it: "S-000012 of 2027-01-14" (M8). Asked once the reader found the
    /// refund itself; the sale is named also where they would not find it, as the paper is the customer's: the one place
    /// where a paper shows the number of a document out of its reader's reach, and its number and day are all it shows. Its type and
    /// its total are for the choice of the template only.
    async fn credit_of(
        &self,
        number: &str,
    ) -> Result<Option<(String, String, Option<i64>)>, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        // the service's own look, not the reader's
        self.scope(&mut tx).await?;
        let said: Option<(String, String, Option<i64>)> = sqlx::query_as(
            "select o.number || ' of ' || to_char(o.effective_at at time zone b.time_zone, 'YYYY-MM-DD'), o.doc_type, o.total_minor \
               from kernel.document d \
               join foundation.business b on b.id = d.business_id \
               join kernel.document_link k on k.business_id = d.business_id and k.from_document_id = d.id \
                and k.kind = 'refund_of' \
               join kernel.document o on o.business_id = k.business_id and o.id = k.to_document_id \
              where d.business_id = $1::uuid and d.number = $2",
        )
        .bind(&self.business)
        .bind(number)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        Ok(said)
    }

    /// What the modules print of a document (`Module::printed`), for the names its templates ask for: each with its label
    /// and its value (M8).
    async fn printed_by_modules(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        number: &str,
        trade: &Value,
    ) -> Result<Value, ErrorBody> {
        let asked: Vec<&str> = trade["templates"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|template| [&template["header"], &template["totals"]])
            .flat_map(|names| names.as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .collect();
        let mut found = Map::new();
        for module in self.modules().list() {
            let Some(printed) = module.printed() else {
                continue;
            };
            let names = || printed.fields.iter().chain(printed.amounts);
            if !names().any(|(name, _)| asked.contains(name)) {
                continue;
            }
            let values: Value = sqlx::query_scalar(printed.sql)
                .bind(number)
                .fetch_one(&mut **tx)
                .await
                .map_err(database)?;
            for (name, label) in names() {
                found.insert(
                    (*name).to_string(),
                    json!({"label": label, "value": values[*name]}),
                );
            }
        }
        Ok(Value::Object(found))
    }

    /// What a document's paper is drawn from, as this session may read it (M8): for who prints it, and for the answer of the command
    /// that made it.
    async fn trade(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        number: &str,
    ) -> Result<Value, ErrorBody> {
        // a line's words: its own, else the item's name on the document's day (or the first it had after) and what tells
        // the variant apart, by the business's fields of a variant that anybody may read
        let mut trade: Value = sqlx::query_scalar(
            "select jsonb_build_object('number', d.number, 'doc_type', d.doc_type, \
                    'day', to_char(d.effective_at at time zone b.time_zone, 'YYYY-MM-DD'), 'currency', d.currency, \
                    'total_minor', d.total_minor, 'tax_minor', d.tax_minor, 'business_name', b.name, \
                    'status', d.status, 'status_day', (select to_char(s.at at time zone b.time_zone, 'YYYY-MM-DD') \
                                from kernel.document_status s \
                               where s.business_id = d.business_id and s.document_id = d.id and s.status = d.status \
                               order by s.seq desc limit 1), \
                    'customer', pv.name, 'customer_code', cp.code, \
                    'has_customer', d.party_id is not null, 'customer_hidden', d.party_id is not null and not foundation.holds_class('personal'), \
                    'customer_from', (select rtrim(rtrim(to_char(greatest(d.effective_at, min(v.valid_from)) at time zone 'UTC', \
                                       'YYYY-MM-DD\"T\"HH24:MI:SS.US'), '0'), '.') || 'Z' \
                                from kernel.party_version_seen v \
                               where v.business_id = d.business_id and v.party_id = d.party_id), \
                    'customer_address', case when cp.redacted_at is not null and foundation.holds_class('personal') then '[redacted]' \
                       else (select a.given from kernel.party_version_seen v \
                                join foundation.field_def f on f.business_id = v.business_id and f.record_type = 'party' \
                                 and f.name = 'address' and f.status = 'active' \
                               cross join lateral (select coalesce( \
                                  (select rp.custom ->> f.slot from kernel.record_custom_personal_seen rp \
                                    where rp.business_id = v.business_id and rp.kind = 'party' \
                                      and rp.record_id = v.party_id and rp.version = v.version), \
                                  (select rc.custom ->> f.slot from kernel.record_custom_seen rc \
                                    where rc.business_id = v.business_id and rc.kind = 'party' \
                                      and rc.record_id = v.party_id and rc.version = v.version)) as given) a \
                               where v.business_id = d.business_id and v.party_id = d.party_id and a.given <> '' \
                                 and (v.version = pv.version or v.valid_from > d.effective_at) \
                               order by (v.valid_from <= d.effective_at) desc, v.valid_from, v.version desc limit 1) end, \
                    'registered', coalesce(control.setting_on('tax.registered', \
                                (d.effective_at at time zone b.time_zone)::date) ->> 'value' = 'true', false), \
                    'business_address', control.setting_on('tax.business_address', \
                                (d.effective_at at time zone b.time_zone)::date) ->> 'value', \
                    'customer_uen', (select rc.custom ->> f.slot from foundation.field_def f \
                                join kernel.record_custom_seen rc on rc.business_id = f.business_id and rc.kind = 'party' \
                                 and rc.record_id = d.party_id and rc.version = pv.version \
                               where f.business_id = d.business_id and f.record_type = 'party' and f.name = 'uen' \
                                 and f.status = 'active'), \
                    'business_gst_no', control.setting_on('tax.registration_no', \
                                (d.effective_at at time zone b.time_zone)::date) ->> 'value', \
                    'lines', (select coalesce(jsonb_agg(jsonb_build_object('line_no', l.line_no, \
                                'description', coalesce(l.description, \
                                  (select i.name from kernel.item_version i \
                                    where i.business_id = l.business_id and i.item_id = x.item_id \
                                    order by (i.valid_from <= d.effective_at) desc, \
                                             case when i.valid_from <= d.effective_at then i.version end desc, \
                                             i.version limit 1) \
                                  || coalesce((select string_agg(', ' || (xa.attributes ->> f.name), '' order by f.first) \
                                       from (select f.name, min(f.id::text) as first from foundation.field_def f \
                                              where f.business_id = l.business_id and f.record_type = 'variant' \
                                                and f.data_type in ('text', 'choice', 'whole', 'decimal') \
                                              group by f.name having bool_and(f.field_class = 'public')) f \
                                      where coalesce(xa.attributes ->> f.name, '') <> ''), '')), 'sku', x.sku, 'quantity', l.quantity::text, \
                                'unit_price_minor', l.unit_price_minor, 'tax_code', l.tax_code, \
                                'tax_code_name', (select t.name from kernel.tax_code t \
                                  where t.business_id = l.business_id and t.code = l.tax_code), \
                                'tax_rate', l.tax_rate::text, 'tax_minor', l.tax_minor, \
                                'discount_minor', l.discount_minor, \
                                'order_discount_minor', l.order_discount_minor, 'total_minor', l.total_minor) \
                                order by l.line_no), '[]') \
                                from kernel.document_line l \
                                left join kernel.item_variant x on x.business_id = l.business_id and x.id = l.variant_id \
                                left join kernel.variant_attributes_seen xa on xa.business_id = l.business_id and xa.variant_id = l.variant_id \
                               where l.business_id = d.business_id and l.document_id = d.id), \
                    'templates', (select coalesce(jsonb_agg(jsonb_build_object('code', t.code, \
                                'condition', t.condition, 'title', t.title, 'header', t.header, \
                                'columns', t.columns, 'totals', t.totals, 'text', t.lines_text, \
                                'requires', t.requires, 'tax_name', t.tax_name, 'issue_within', t.issue_within, \
                                'issue_by', to_char((d.effective_at at time zone b.time_zone)::date + t.issue_within, 'YYYY-MM-DD')) \
                                order by t.ord, t.code), '[]') \
                                from control.template t \
                               where t.business_id = d.business_id and d.doc_type = any (t.doc_types))) \
               from kernel.document d join foundation.business b on b.id = d.business_id \
               left join kernel.party cp on cp.business_id = d.business_id and cp.id = d.party_id \
               left join lateral (select v.name, v.version from kernel.party_version_seen v \
                                   where v.business_id = d.business_id and v.party_id = d.party_id \
                                   order by (v.valid_from <= d.effective_at) desc, v.version desc limit 1) pv on true \
              where d.business_id = $1::uuid and d.number = $2",
        )
        .bind(&self.business)
        .bind(number)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
        trade["printed"] = self.printed_by_modules(tx, number, &trade).await?;
        Ok(trade)
    }

    /// The answer, with what the papers it made still need (M8): the booking stands, and who made it hears at once that its paper can't
    /// be printed yet, not from the customer who waits for it. Asked now, of an answer sent again too. If it can't be asked, the answer
    /// goes without: what is booked is booked.
    async fn with_its_papers(
        &self,
        principal: &Principal,
        command: &str,
        mut reply: Reply,
    ) -> Reply {
        let result = match reply.result_value() {
            Some(result) if reply.kind() == ledger_api::ReplyKind::Result => result,
            _ => return reply,
        };
        let names: std::collections::BTreeSet<&str> = match self.catalogue().command(command) {
            // a decision answers with what the held command answered, whichever it is
            Some(handler) if handler.decision().is_some() => {
                let every = self.catalogue().every_command();
                every.flat_map(|held| held.papers()).copied().collect()
            }
            Some(handler) => handler.papers().iter().copied().collect(),
            None => return reply,
        };
        // an exchange names its refund twice
        let papers: std::collections::BTreeSet<String> = names
            .into_iter()
            .filter_map(|name| result[name].as_str().map(str::to_string))
            .collect();
        for number in papers {
            match self.paper_waits(principal, &number).await {
                Ok(Some(warning)) => reply = reply.with_warning(warning),
                Ok(None) => {}
                Err(problem) => eprintln!(
                    "ledger: what the paper of {number} needs can't be asked: {}",
                    problem.message
                ),
            }
        }
        reply
    }

    /// Why a paper can't be printed by its reader yet, in the words of the refusal they would get. None where it can, or where nothing
    /// is asked of it: a shop whose templates require nothing pays one short question.
    async fn paper_waits(
        &self,
        principal: &Principal,
        number: &str,
    ) -> Result<Option<Value>, ErrorBody> {
        let mut tx = self.session(principal).await?;
        // who made the paper has its number, and may hold no read: the paper is found for them all the same. Their classes stay, so a
        // customer they may not see stays hidden
        sqlx::query("select set_config('ledger.scope', 'all', true)")
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        let asked: bool = sqlx::query_scalar(
            "select exists (select 1 from kernel.document d \
                              join control.template t on t.business_id = d.business_id and d.doc_type = any (t.doc_types) \
                             where d.business_id = $1::uuid and d.number = $2 and d.status not in ('reversed', 'voided') \
                               and t.requires <> '[]')",
        )
        .bind(&self.business)
        .bind(number)
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
        if !asked {
            tx.rollback().await.map_err(database)?;
            return Ok(None);
        }
        // nothing personal of it is told, so nothing is logged
        let mut trade = self.trade(&mut tx, number).await?;
        tx.rollback().await.map_err(database)?;
        self.with_what_it_corrects(number, &mut trade).await?;
        let templates: Vec<Value> = trade["templates"].as_array().cloned().unwrap_or_default();
        let chosen = ledger_control::templates::choose(&templates, &trade)
            .map_err(|why| ErrorBody::new(ErrorCode::Invalid, why))?;
        let Some(Err(gap)) = chosen.map(|chosen| without_a_gap(chosen, &trade, number)) else {
            return Ok(None);
        };
        let mut warning = json!({"warning": "paper.waits", "document": number, "message": gap.message,
                                 "fields": gap.facts.get("fields")});
        if let Some(by) = gap.facts.get("issue_by") {
            warning["issue_by"] = by.clone();
        }
        Ok(Some(warning))
    }

    async fn with_what_it_corrects(
        &self,
        number: &str,
        trade: &mut Value,
    ) -> Result<(), ErrorBody> {
        if let Some((said, doc_type, total)) = self.credit_of(number).await? {
            trade["credit_of"] = json!(said);
            trade["corrects_type"] = json!(doc_type);
            trade["corrects_total_minor"] = json!(total);
        }
        Ok(())
    }

    /// `document.render` (M7, task 8c; M8, task 3): the document as `document.get` gives it. When its type has
    /// templates, the first whose condition holds is chosen and the document drawn by it as text; none holding is
    /// refused, naming the type (`template.none`). As `pdf`, `ledger-services` draws the page from the same answer.
    pub(crate) async fn document_render(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let number = inputs
            .get("number")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let format = inputs
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or("pdf");
        let mut tx = self.session(principal).await?;
        let mut answer = self.document(&mut tx, number).await?;
        if answer["found"] != true {
            return Ok(answer);
        }
        let mut trade = self.trade(&mut tx, number).await?;
        // the customer's name and address are personal: shown only to a session that holds the class, and its read is logged
        // once for both (ACC-021)
        if trade["customer"].is_string() || trade["customer_address"].is_string() {
            sqlx::query("select control.log_read($1, 'personal')")
                .bind(format!(
                    "party {}",
                    trade["customer_code"].as_str().unwrap_or_default()
                ))
                .execute(&mut *tx)
                .await
                .map_err(database)?;
        }
        tx.commit().await.map_err(database)?;
        self.with_what_it_corrects(number, &mut trade).await?;
        let templates: Vec<Value> = trade["templates"].as_array().cloned().unwrap_or_default();
        let doc_type = trade["doc_type"].as_str().unwrap_or_default().to_string();
        let none = |why: String| {
            ErrorBody::new(ErrorCode::Refused, why)
                .with_rule("template.none", "core")
                .with_fact("doc_type", doc_type.clone())
                .with_fact("document", number)
        };
        // a type with no template (the core's journal): its voucher, drawn by ledger-services
        if templates.is_empty() {
            if format == "text" {
                return Err(none(format!(
                    "{number}: the document type {doc_type} has no template to draw it as text"
                )));
            }
            return Ok(answer);
        }
        let chosen = ledger_control::templates::choose(&templates, &trade)
            .map_err(|why| ErrorBody::new(ErrorCode::Invalid, why))?
            .ok_or_else(|| {
                none(format!(
                    "{number}: no template of the document type {doc_type} holds for it"
                ))
            })?;
        without_a_gap(chosen, &trade, number)?;
        let text = ledger_control::templates::text(chosen, &trade);
        let warnings = ledger_control::templates::warnings(chosen, &trade);
        if format == "text" {
            let mut said = json!({"number": number, "template": chosen["code"], "text": text});
            if !warnings.is_empty() {
                said["warnings"] = Value::Array(warnings);
            }
            return Ok(said);
        }
        if !warnings.is_empty() {
            answer["warnings"] = Value::Array(warnings);
        }
        answer["template"] = chosen.clone();
        answer["trade"] = trade;
        answer["text"] = Value::String(text);
        Ok(answer)
    }

    async fn item_record(
        &self,
        principal: &Principal,
        code: &str,
        as_of: Option<&str>,
    ) -> Result<Value, ErrorBody> {
        // in the reader's session: a variant's attributes come back only to one that holds their class
        let mut tx = self.session(principal).await?;
        let row = sqlx::query(concat!(
            "select i.code, i.kind, v.name, v.unit, v.version, v.valid_from::text, \
                    (select coalesce(jsonb_agg(jsonb_build_object('sku', x.sku, 'barcode', x.barcode, \
                            'attributes', (select s.attributes from kernel.variant_attributes_seen s \
                                            where s.business_id = x.business_id and s.variant_id = x.id), \
                            'status', x.status) order by x.sku), '[]') \
                       from kernel.item_variant x where x.business_id = i.business_id and x.item_id = i.id) \
               from kernel.item i \
               join kernel.item_version v on v.business_id = i.business_id and v.item_id = i.id \
              where i.business_id = $1::uuid and upper(i.code) = upper($2) \
                and ",
            version_at!(),
            " order by v.version desc limit 1"
        ),
        )
        .bind(&self.business)
        .bind(code)
        .bind(as_of)
        .fetch_optional(&mut *tx)
        .await
        .map_err(database)?;
        tx.rollback().await.map_err(database)?;
        Ok(match row {
            None => json!({"found": false}),
            Some(row) => json!({"found": true, "record": {
                "type": "item", "code": row.get::<String, _>(0), "kind": row.get::<String, _>(1),
                "name": row.get::<String, _>(2), "unit": row.get::<Option<String>, _>(3),
                "version": row.get::<i32, _>(4), "valid_from": row.get::<String, _>(5),
                "variants": row.get::<Value, _>(6),
            }}),
        })
    }

    async fn balances(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        account: Option<&str>,
        party: Option<&str>,
    ) -> Result<Value, ErrorBody> {
        let rows = sqlx::query(
            "select a.code, v.sku, b.currency, b.quantity_posted::text, b.amount_posted_minor, p.code, \
                    b.quantity_pending_out::text, (b.quantity_posted - b.quantity_pending_out)::text, \
                    b.amount_pending_out_minor, b.amount_posted_minor - b.amount_pending_out_minor \
               from kernel.balance b \
               join kernel.account a on a.business_id = b.business_id and a.id = b.account_id \
               left join kernel.item_variant v on v.business_id = b.business_id and v.id = b.variant_id \
               left join kernel.party p on p.business_id = b.business_id and p.id = b.party_id \
              where b.business_id = $1::uuid and ($2::text is null or upper(a.code) = upper($2)) \
                and ($3::text is null or upper(p.code) = upper($3)) \
              order by a.code, v.sku nulls first, b.currency nulls first, p.code nulls first",
        )
        .bind(&self.business)
        .bind(account)
        .bind(party)
        .fetch_all(&mut **tx)
        .await
        .map_err(database)?;
        Ok(json!({"balances": rows.iter().map(balance_row).collect::<Vec<_>>()}))
    }

    async fn state_hash(&self, tx: &mut Transaction<'_, Postgres>) -> Result<Value, ErrorBody> {
        let row = sqlx::query(
            "select coalesce((select seq from kernel.event where business_id = $1::uuid order by seq desc limit 1), 0), \
                    encode(sha512(convert_to(coalesce((select encode(hash, 'hex') from kernel.event \
                      where business_id = $1::uuid order by seq desc limit 1), '') || '|' || coalesce((select string_agg( \
                      account_id::text || ':' || coalesce(variant_id::text, '') || ':' || coalesce(currency, '') || ':' \
                      || coalesce(party_id::text, '') || ':' \
                      || quantity_posted::text || ':' || amount_posted_minor::text || ':' || quantity_pending_out::text || ':' \
                      || amount_pending_out_minor::text, ';' order by account_id, variant_id, currency, party_id) \
                      from kernel.balance where business_id = $1::uuid), ''), 'UTF8')), 'hex')",
        )
        .bind(&self.business)
        .fetch_one(&mut **tx)
        .await
        .map_err(database)?;
        Ok(json!({"seq": row.get::<i64, _>(0), "hash": row.get::<String, _>(1)}))
    }
}

/// A paper that lacks what its title promises isn't drawn: refused, with what is missing and the command that gives it. What the
/// reader may not see is told as that, in the same words whether it is there or not (M8).
fn without_a_gap(template: &Value, trade: &Value, number: &str) -> Result<(), ErrorBody> {
    let lacking = ledger_control::templates::lacking(template, trade);
    let title = template["title"].as_str().unwrap_or_default();
    let words = |hidden: bool| -> Vec<&str> {
        lacking
            .iter()
            .filter(|one| one.hidden == hidden)
            .map(|one| one.words)
            .collect()
    };
    let refused = |rule: &str, fields: &[&str], why: String| {
        let mut error = ErrorBody::new(ErrorCode::Refused, why)
            .with_rule(rule, "core")
            .with_fact("document", number)
            .with_fact("fields", fields.to_vec());
        if let Some(by) = template["issue_by"].as_str() {
            error = error.with_fact("issue_by", by);
        }
        Err(error)
    };
    // the authority's days run, whoever may print it
    let by = match (template["issue_by"].as_str(), &template["issue_within"]) {
        (Some(by), days) => format!(". It has to be issued by {by}, within {days} days"),
        _ => String::new(),
    };
    let (hidden, missing) = (words(true), words(false));
    if !hidden.is_empty() {
        let fields = hidden.join(" and ");
        let why = format!(
            "{number}: a {title} shows {fields}, which you may not see: ask someone who may to print it{by}"
        );
        return refused("template.field-hidden", &hidden, why);
    }
    if missing.is_empty() {
        return Ok(());
    }
    let ways: Vec<&str> = lacking
        .iter()
        .filter_map(|one| one.way.as_deref())
        .collect();
    let mut why = format!(
        "{number}: a {title} needs {}, and there is none. What was booked stays as it is; only the paper waits{by}",
        missing.join(" and ")
    );
    if !ways.is_empty() {
        why = format!("{why}. Give it with {}", ways.join(" and "));
    }
    refused("template.field-missing", &missing, why)
}

/// The contract: every command and read, as their handlers define them (M4, task 1).
/// The core's only; a gate with modules has more: use `Gate::catalogue()`.
pub fn registry() -> Registry {
    catalogue().registry()
}

/// An offset from UTC in seconds as a time writes it: `+08:00`, `+05:30`, `-05:00`.
fn offset_text(seconds: i64) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.abs() / 60;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

/// The group of a command or read, which a permission may name instead of each command (design, section 10). A
/// name in no group is covered only by `group:*`.
/// The core's only; a gate with modules has more: use `Gate::catalogue()`.
pub fn group_of(name: &str) -> &'static str {
    catalogue().group(name)
}

/// One example of a command or a read in `tql`'s words, made from its required inputs (M4, task 8), those named in
/// `shown_too`, without which it would be refused all the same, and its reason where it needs one (M8). `shown_too` names a
/// record's field as `lines.sku`; a list of records it names itself needs at least two, and is shown twice.
fn example(info: &CommandInfo, shown_too: &[&str], needs_reason: bool) -> String {
    fn value(spec: &InputSpec, shown_too: &[&str]) -> Option<String> {
        Some(match spec.kind {
            InputKind::Flag => return None,
            InputKind::Choice => spec.choices.first().cloned().unwrap_or_default(),
            InputKind::Records => spec
                .fields
                .iter()
                .filter(|field| {
                    field.required
                        || shown_too.contains(&format!("{}.{}", spec.name, field.name).as_str())
                })
                .map(|field| {
                    format!(
                        "{}={}",
                        field.name,
                        value(field, &[]).unwrap_or_else(|| "true".into())
                    )
                })
                .collect::<Vec<_>>()
                .join(","),
            kind => format!("<{}>", format!("{kind:?}").to_lowercase()),
        })
    }
    let mut words = vec!["tql".to_string()];
    words.extend(info.name.split('.').map(str::to_string));
    let shown = |spec: &&InputSpec| spec.required || shown_too.contains(&spec.name.as_str());
    for spec in info.inputs.iter().filter(shown) {
        let flag = spec.name.replace('_', "-");
        let flag = match spec.kind {
            InputKind::Records => flag.strip_suffix('s').map(str::to_string).unwrap_or(flag),
            _ => flag,
        };
        let twice = spec.kind == InputKind::Records && shown_too.contains(&spec.name.as_str());
        for _ in 0..if twice { 2 } else { 1 } {
            words.push(format!("--{flag}"));
            words.extend(value(spec, shown_too));
        }
    }
    if needs_reason {
        words.extend(["--reason".to_string(), "<text>".to_string()]);
    }
    words.join(" ")
}

/// Check inputs against their specification. The message names the field, with its place in a list.
pub(crate) fn validate(
    specs: &[InputSpec],
    inputs: &Map<String, Value>,
    prefix: &str,
) -> Result<(), String> {
    for name in inputs.keys() {
        if !specs.iter().any(|spec| &spec.name == name) {
            return Err(format!("{prefix}{name}: not an input of this command"));
        }
    }
    for spec in specs {
        let field = format!("{prefix}{}", spec.name);
        let Some(value) = inputs.get(&spec.name).filter(|value| !value.is_null()) else {
            if spec.required {
                return Err(format!("{field}: required"));
            }
            continue;
        };
        let fits = match spec.kind {
            InputKind::Text => value.as_str().is_some_and(|text| !text.trim().is_empty()),
            InputKind::Code => value.as_str().is_some_and(is_code),
            InputKind::Decimal => value.as_str().is_some_and(is_decimal),
            InputKind::Integer => value.as_i64().is_some(),
            InputKind::Time => value.as_str().is_some_and(is_time),
            InputKind::Date => value.as_str().is_some_and(is_date),
            InputKind::Choice => value
                .as_str()
                .is_some_and(|word| spec.choices.iter().any(|choice| choice == word)),
            InputKind::Flag => value.is_boolean(),
            InputKind::Pairs => value.as_object().is_some_and(|pairs| {
                pairs
                    .iter()
                    .all(|(name, text)| is_code(name) && text.is_string())
            }),
            InputKind::Codes => value.as_array().is_some_and(|list| {
                !list.is_empty() && list.iter().all(|word| word.as_str().is_some_and(is_code))
            }),
            InputKind::Texts => value
                .as_array()
                .is_some_and(|list| !list.is_empty() && list.iter().all(Value::is_string)),
            InputKind::Records => match value.as_array() {
                Some(records) if !records.is_empty() => {
                    for (index, record) in records.iter().enumerate() {
                        let Some(record) = record.as_object() else {
                            return Err(format!("{field}[{}]: not a record", index + 1));
                        };
                        validate(&spec.fields, record, &format!("{field}[{}].", index + 1))?;
                    }
                    true
                }
                _ => false,
            },
        };
        if !fits {
            return Err(format!("{field}: {} is not {}", value, describe(spec)));
        }
        if matches!(spec.kind, InputKind::Time | InputKind::Date)
            && let Some(text) = value.as_str().filter(|text| !exists(text))
        {
            return Err(format!("{field}: there is no such day or time: {text}"));
        }
    }
    Ok(())
}

fn describe(spec: &InputSpec) -> String {
    match spec.kind {
        InputKind::Text => "text".into(),
        InputKind::Code => "a code (letters, digits, dot, dash or underscore)".into(),
        InputKind::Decimal => "a decimal number written as a string, up to four places".into(),
        InputKind::Integer => "a whole number".into(),
        InputKind::Time => "a time with its offset, such as 2026-12-01T10:00:00+08:00".into(),
        InputKind::Date => "a day, such as 2026-12-01".into(),
        InputKind::Choice => format!("one of {}", spec.choices.join(", ")),
        InputKind::Flag => "true or false".into(),
        InputKind::Codes => "a list of at least one code".into(),
        InputKind::Pairs => "named texts, such as {\"size\": \"38\"}".into(),
        InputKind::Records => "a list of at least one record".into(),
        InputKind::Texts => "a list of at least one text".into(),
    }
}

fn is_code(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && text.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn is_decimal(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, places) = digits.split_once('.').unwrap_or((digits, ""));
    !whole.is_empty()
        && whole.len() <= 24
        && whole.chars().all(|c| c.is_ascii_digit())
        && places.len() <= 4
        && places.chars().all(|c| c.is_ascii_digit())
        && (!digits.contains('.') || !places.is_empty())
}

/// The whole number a text of digits gives; nothing for anything else, a sign too.
fn digits(text: &str) -> Option<u32> {
    (!text.is_empty() && text.chars().all(|c| c.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// How a day is written: `2026-12-01`.
fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    matches!(parts[..], [year, month, day] if (year.len(), month.len(), day.len()) == (4, 2, 2))
        && parts.iter().all(|part| digits(part).is_some())
}

/// How a moment is written: `2026-12-01T10:00:00+08:00`, with parts of a second or none, and `Z`, `+08` or `+0800` too.
fn is_time(text: &str) -> bool {
    moment_of(text).is_some()
}

/// A moment's day, clock and offset, as written.
fn moment_of(text: &str) -> Option<(&str, [u32; 3], [u32; 2])> {
    let (day, rest) = text.split_once('T')?;
    let at = rest.find(['Z', '+', '-'])?;
    let (clock, offset) = rest.split_at(at);
    let (clock, parts) = clock.split_once('.').unwrap_or((clock, "0"));
    let clock: Vec<u32> = clock
        .split(':')
        .map(|part| digits(part).filter(|_| part.len() == 2))
        .collect::<Option<_>>()?;
    let offset = match offset.strip_prefix(['+', '-']) {
        None => [0, 0],
        Some(ahead) => {
            let ahead = ahead.replacen(':', "", 1);
            match ahead.len() {
                2 => [digits(&ahead)?, 0],
                4 => [digits(ahead.get(..2)?)?, digits(ahead.get(2..)?)?],
                _ => return None,
            }
        }
    };
    let whole = is_date(day)
        && digits_only(parts)
        && (at + 1 == rest.len() || !rest[at..].starts_with('Z'));
    whole.then_some((day, clock.try_into().ok()?, offset))
}

fn digits_only(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// Whether the calendar and the clock have what is written so: there is no 31 November, and no 25 o'clock (M8). Asked at the
/// door: the database refuses such a day as a fault of its own, and a fault is tried again.
fn exists(text: &str) -> bool {
    let day_exists = |day: &str| {
        let part = |range: std::ops::Range<usize>| day.get(range).and_then(digits).unwrap_or(0);
        let (year, month, day) = (part(0..4), part(5..7), part(8..10));
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let last = match month {
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 31,
        };
        year > 0 && (1..=12).contains(&month) && (1..=last).contains(&day)
    };
    match moment_of(text) {
        Some((day, [hour, minute, second], [ahead, minutes])) => {
            day_exists(day) && hour < 24 && minute < 60 && second < 60 && ahead < 16 && minutes < 60
        }
        None => day_exists(text),
    }
}

/// One call of a kernel or control function with one JSON argument, in the command's transaction: its JSON answer, or
/// the error the database gave, as the gate says it. What a module's handler calls (M8, task 2c).
pub async fn kernel_call(
    tx: &mut Transaction<'_, Postgres>,
    sql: &'static str,
    argument: Value,
) -> Result<Value, ErrorBody> {
    sqlx::query(sql)
        .bind(argument)
        .fetch_one(&mut **tx)
        .await
        .map(|row| row.get::<Value, _>(0))
        .map_err(database)
}

fn balance_row(row: &sqlx::postgres::PgRow) -> Value {
    let mut balance = json!({"account": row.get::<String, _>(0)});
    match row.get::<Option<String>, _>(1) {
        Some(sku) => {
            balance["sku"] = json!(sku);
            balance["quantity"] = json!(row.get::<String, _>(3));
            balance["pending_out"] = json!(row.get::<String, _>(6));
            balance["available"] = json!(row.get::<String, _>(7));
        }
        None => {
            balance["currency"] = json!(row.get::<Option<String>, _>(2));
            balance["amount_minor"] = json!(row.get::<i64, _>(4));
            balance["pending_out_minor"] = json!(row.get::<i64, _>(8));
            balance["available_minor"] = json!(row.get::<i64, _>(9));
        }
    }
    if let Some(party) = row.get::<Option<String>, _>(5) {
        balance["party"] = json!(party);
    }
    balance
}

/// A database error as the caller should see it: the kernel's refusals and invalid inputs as they are, anything
/// else as an error of the service.
/// The answer to a key used for another request: by other inputs, another command or another actor (EVT-003,
/// GAT-021). One place for it, whether the key holds an event or a kept refusal (M6, task 6).
fn key_conflict(correlation: &str, key: &str) -> Reply {
    Reply::error(
        correlation,
        ErrorBody::new(
            ErrorCode::Conflict,
            format!("the key {key} was used for another request"),
        )
        .with_fact("idempotency_key", key),
    )
}

/// Whether the kernel refused an event because its key was used meanwhile (M6, task 3).
/// The refusal of a key found recorded once the write lock is held (M7, task 3): the kernel's own, as its last check
/// would give it, so that the caller answers with the replay.
fn key_recorded(key: &str) -> ErrorBody {
    let refused = ErrorBody::new(ErrorCode::Refused, format!("the key {key} is already used"));
    refused.with_rule("event.key-unique", "kernel")
}

fn key_taken(error: &ErrorBody) -> bool {
    error
        .rule
        .as_ref()
        .is_some_and(|rule| rule.id == "event.key-unique")
}

/// A database error as the gate says it: a kernel's refusal with its rule, invalid input, a conflict, or an error.
pub fn database(error: sqlx::Error) -> ErrorBody {
    if let sqlx::Error::Database(error) = &error {
        let code = error
            .code()
            .map(|code| code.to_string())
            .unwrap_or_default();
        let message = error.message().to_string();
        let detail: Option<Value> = error
            .try_downcast_ref::<PgDatabaseError>()
            .and_then(PgDatabaseError::detail)
            .and_then(|detail| serde_json::from_str(detail).ok());
        match code.as_str() {
            // a refusal (LG002) or a conflict (LG006) of the kernel: its rule and its facts, as they are
            "LG002" | "LG006" => {
                let detail = detail.unwrap_or(Value::Null);
                let rule = detail["rule"].as_str().unwrap_or("kernel");
                let kind = if code == "LG006" {
                    ErrorCode::Conflict
                } else {
                    ErrorCode::Refused
                };
                let mut body = ErrorBody::new(kind, message).with_rule(rule, "kernel");
                if let Some(facts) = detail["facts"].as_object() {
                    for (name, value) in facts {
                        body = body.with_fact(name, value.clone());
                    }
                }
                return body;
            }
            "LG004" => return ErrorBody::new(ErrorCode::Invalid, message),
            // a refusal of permission from the kernel (M5, task 6)
            "LG005" => return ErrorBody::new(ErrorCode::Forbidden, message),
            // the statement time limit (M4, task 7) stopped it: said as such, so the caller knows to ask for less (found
            // in M7, task 8e: a file read stopped by it said only that the record could not be read)
            "57014" => {
                return ErrorBody::new(
                    ErrorCode::Error,
                    "the time limit stopped it before it was done, and nothing was changed or given: ask for less (fewer \
                     days, one account), or try again",
                )
                .retry();
            }
            _ => {}
        }
    }
    // the caller sees a plain message; the cause goes to the service's log, without inputs or settings
    eprintln!("ledger-gate: database error: {error}");
    // away, not at fault: whoever stands at the till should know which it is (found by working a shop with it stopped)
    let words = match error {
        sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed => {
            "the database does not answer"
        }
        _ => "the record could not be read or written",
    };
    ErrorBody::new(ErrorCode::Error, words).retry()
}

/// A command that lands where the actor's grants do not reach: one answer, whether asked before it runs or after.
fn outside(principal: &Principal, command: &str) -> ErrorBody {
    ErrorBody::new(
        ErrorCode::Forbidden,
        format!(
            "{} may not {command} there: it lands outside the units of its grants",
            principal.actor
        ),
    )
    .with_rule("access.not-permitted", "access")
}

/// A request that does not exist, or is not the asker's to find: one answer.
pub(crate) fn no_request(number: &str) -> ErrorBody {
    ErrorBody::new(ErrorCode::Invalid, format!("there is no request {number}"))
}

fn invalid(correlation: &str, message: String) -> Reply {
    Reply::error(correlation, ErrorBody::new(ErrorCode::Invalid, message))
}

/// An id for one request, unique enough to follow it through the logs.
fn correlation_id(name: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{name}-{nanos:x}")
}

impl Gate {
    /// `profile.export` (M7, task 7a): the business's own set-up, as the sections of a company profile, with its header
    /// (the business's name, the format, when it was exported). Read through `control.profile_of`, which sees the whole
    /// business's set-up; whether the caller may is asked by the read's group, before this.
    pub(crate) async fn profile_exported(&self, principal: &Principal) -> Result<Value, ErrorBody> {
        let mut reading = self.session(principal).await?;
        let row = sqlx::query(
            "select control.profile_of(), b.name, \
                    to_char(clock_timestamp() at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                    control.profile_settings(), control.cannot_be_made() \
               from foundation.business b where b.id = $1::uuid",
        )
        .bind(&self.business)
        .fetch_one(&mut *reading)
        .await
        .map_err(database)?;
        reading.rollback().await.map_err(database)?;
        let mut profile = Map::new();
        profile.insert(
            "profile".into(),
            json!({"name": row.get::<String, _>(1), "format": 1, "exported_at": row.get::<String, _>(2)}),
        );
        if let Value::Object(sections) = row.get::<Value, _>(0) {
            profile.extend(sections);
        }
        // what names a field that is retired can be made nowhere else: left out, and said below
        let stays: Vec<Value> = row
            .get::<Value, _>(4)
            .as_array()
            .cloned()
            .unwrap_or_default();
        for one in &stays {
            let section = format!("{}s", one["kind"].as_str().unwrap_or_default());
            if let Some(entries) = profile.get_mut(&section).and_then(Value::as_array_mut) {
                entries.retain(|entry| entry["code"] != one["code"]);
            }
            if profile
                .get(&section)
                .is_some_and(|entries| entries == &json!([]))
            {
                profile.remove(&section);
            }
        }
        // the modules' own sections, filed under the module's name, as a pack's are; what one has is no plain account (M8)
        for module in self.modules().list() {
            let mut filed = Map::new();
            for (section, entries) in module.profiled(self).await? {
                let has = |code: &Value| entries.iter().any(|entry| entry["code"] == *code);
                if let Some(accounts) = profile.get_mut("accounts").and_then(Value::as_array_mut) {
                    accounts.retain(|account| !has(&account["code"]));
                }
                if !entries.is_empty() {
                    filed.insert(section.into(), Value::Array(entries));
                }
            }
            if !filed.is_empty() {
                profile.insert(module.name().into(), Value::Object(filed));
            }
        }
        if profile
            .get("accounts")
            .is_some_and(|accounts| accounts == &json!([]))
        {
            profile.remove("accounts");
        }
        // the settings, and by name those that are each business's own (M8)
        let settings: Value = row.get(3);
        if settings["values"]
            .as_array()
            .is_some_and(|values| !values.is_empty())
        {
            profile.insert("setting_values".into(), settings["values"].clone());
        }
        let left_out: Vec<&Value> = settings["left_out"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|left| &left["code"])
            .collect();
        if !left_out.is_empty() {
            profile["profile"]["left_out"] = json!(left_out);
        }
        let mut said = stays;
        said.extend(settings["left_out"].as_array().cloned().unwrap_or_default());
        Ok(json!({"profile": profile, "left_out": said}))
    }
}

#[cfg(test)]
mod away {
    use super::database;

    #[test]
    fn a_database_that_is_away_is_told_from_one_that_fails() {
        for away in [
            sqlx::Error::PoolTimedOut,
            sqlx::Error::PoolClosed,
            sqlx::Error::Io(std::io::ErrorKind::ConnectionReset.into()),
        ] {
            let said = database(away);
            assert!(said.retry);
            assert_eq!(said.message, "the database does not answer");
        }
        let failed = database(sqlx::Error::RowNotFound);
        assert_eq!(failed.message, "the record could not be read or written");
    }
}

#[cfg(test)]
mod dates {
    use super::{exists, is_date, is_time};

    #[test]
    fn a_moment_is_written_whole_and_exists() {
        for good in [
            "2026-12-01T10:00:00+08:00",
            "2026-12-01T10:00:00.123456Z",
            "2028-02-29T23:59:59-0330",
            "2026-12-01T00:00:00+14",
        ] {
            assert!(is_time(good) && exists(good), "{good}");
        }
        for none in [
            "2026-11-31T10:00:00+08:00",
            "2026-02-29T10:00:00Z",
            "2026-13-01T10:00:00Z",
            "2026-12-01T25:00:00Z",
            "2026-12-01T10:60:00Z",
            "2026-12-01T10:00:00+19:00",
        ] {
            assert!(is_time(none) && !exists(none), "{none}");
        }
        for not in [
            "2026-12-01T10:00:00",
            "2026-12-01 10:00:00+08:00",
            "2026-12-01T10:00:00Zoo",
            "2026-12-01T10:00:00+08:00 or so",
            "2026-12-01T10:00:0\u{e9}+08:00",
            "yesterday",
            "",
        ] {
            assert!(!is_time(not), "{not}");
        }
        assert!(is_date("2026-12-01") && exists("2026-12-01"));
        assert!(is_date("2026-11-31") && !exists("2026-11-31"));
        assert!(!is_date("2026-12-1") && !is_date("+026-12-01"));
    }
}
