//! Tests of the module seam at the gate (milestone M8, task 2c; design `m8-shop-track.md`, section 17.2.1 to 17.2.3;
//! decision 0018): cases MOD-001 and MOD-003, the catalogue per gate, the job registry and a feed consumer. Written
//! before the code.
//!
//! As these tests use them (`ledger_gate::module`):
//!   `Module` (name, version, commands, reads, migrations, domain_pack, task_kinds, import_kinds, jobs, sections),
//!   `Modules::new(list)` (refused with words naming both owners), `Gate::with_modules`, `Gate::catalogue().owner`,
//!   `Gate::job_kinds`, `Gate::run_job(kind, worker)` by its word, `FeedConsumer` run as a job by `FeedJob`, and
//!   `Gate::feed_command(consumer, event, n, command, inputs)`, keyed `<consumer>-<event>-<n>`.
//! The test module `alpha` has its migration under tests/modules/alpha: its kinds, and the job's right to `alpha.note`.

use ledger_api::{CommandInfo, CommandRequest, ErrorCode, InputKind, InputSpec};
use ledger_control::imports::ImportKind;
use ledger_gate::jobs::{CORE_JOB_KINDS, JobRun};
use ledger_gate::module::{
    Boxed, Done, Fact, FeedConsumer, FeedJob, Handler, Job, Module, ModuleMigrations, Modules,
    Printed, ReadHandler, Step,
};
use ledger_gate::packs::{Reference, SectionDef};
use ledger_gate::{Gate, Principal};
use ledger_kernel::testing::TestDb;
use serde_json::{Map, Value, json};
use sqlx::Row;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

static ALPHA: sqlx::migrate::Migrator = sqlx::migrate!("tests/modules/alpha");

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

/// A command of a test module that writes nothing of its own: the gate records its event.
struct Ping {
    name: &'static str,
    group: &'static str,
    job_only: bool,
}

impl Handler for Ping {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: self.name.into(),
            summary: "A test module's command".into(),
            inputs: vec![InputSpec::new("note", InputKind::Text, false, "Anything")],
        }
    }

    fn group(&self) -> &'static str {
        self.group
    }

    fn job_only(&self) -> bool {
        self.job_only
    }

    fn execute<'a>(&'a self, _step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move { Ok(Done::of(json!({"pong": inputs["note"]}))) })
    }

    fn landing<'a>(&'a self, _step: Step<'a>, _inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// A command that knows something once it has run, under this name.
struct Knowing(&'static str);

impl Handler for Knowing {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "alpha.know".into(),
            summary: "A test module's command that knows".into(),
            inputs: vec![InputSpec::new("note", InputKind::Text, false, "Anything")],
        }
    }

    fn group(&self) -> &'static str {
        "alpha"
    }

    fn facts(&self) -> Vec<Fact> {
        vec![Fact {
            name: self.0,
            is: "A test's fact",
            says: "{} known",
            warns: None,
            class: None,
        }]
    }

    fn execute<'a>(&'a self, _step: Step<'a>, _inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async { Ok(Done::of(json!({}))) })
    }

    fn landing<'a>(&'a self, _step: Step<'a>, _inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// A command of a test module that holds its transaction open: it says it is in (1), and waits until it is let go (2).
struct Wait(Arc<AtomicUsize>);

/// How long a test waits for anything before it fails: a break that takes a command away must fail the test, not hang
/// it.
const BOUND: std::time::Duration = std::time::Duration::from_secs(30);

/// `what` done within `BOUND`, or the test fails, naming what it waited for.
async fn within<T>(what: &str, done: impl std::future::Future<Output = T>) -> T {
    match tokio::time::timeout(BOUND, done).await {
        Ok(value) => value,
        Err(_) => panic!("waited {}s for {what}", BOUND.as_secs()),
    }
}

impl Handler for Wait {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: "alpha.wait".into(),
            summary: "A test module's command that waits".into(),
            inputs: Vec::new(),
        }
    }

    fn group(&self) -> &'static str {
        "alpha"
    }

    fn execute<'a>(&'a self, _step: Step<'a>, _inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            self.0.store(1, Ordering::SeqCst);
            // released by the test; never for ever: a test fails, it does not wait
            let released = within("the test to release alpha.wait", async {
                while self.0.load(Ordering::SeqCst) != 2 {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            });
            released.await;
            Ok(Done::of(json!({"waited": true})))
        })
    }

    fn landing<'a>(&'a self, _step: Step<'a>, _inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// A read of a test module.
struct Look(&'static str, &'static str);

impl ReadHandler for Look {
    fn info(&self) -> CommandInfo {
        CommandInfo {
            name: self.0.into(),
            summary: "A test module's read".into(),
            inputs: Vec::new(),
        }
    }

    fn group(&self) -> &'static str {
        self.1
    }

    fn run<'a>(
        &'a self,
        _gate: &'a Gate,
        _principal: &'a Principal,
        _inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value> {
        Box::pin(async { Ok(json!({"seen": true})) })
    }
}

/// A job of a test module: it counts its runs.
struct Tidy(Arc<AtomicUsize>);

impl Job for Tidy {
    fn kind(&self) -> &'static str {
        "alpha.tidy"
    }

    fn run<'a>(&'a self, _gate: &'a Gate, _run: &'a str) -> Boxed<'a, Value> {
        Box::pin(async move {
            let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(json!({"count": n}))
        })
    }
}

/// A feed consumer of a test module: for each party added, `alpha.note` by the job, keyed by the event. It can be told
/// to fail at one event.
struct Notes {
    fail_at: Arc<AtomicUsize>,
    /// When the case wants it: each event the consumer was given, and the party it then read by `record.get`.
    seen: Option<Arc<std::sync::Mutex<Vec<Value>>>>,
}

impl FeedConsumer for Notes {
    fn name(&self) -> &'static str {
        "alpha.feed"
    }

    fn commands(&self) -> &'static [&'static str] {
        &["party.add"]
    }

    fn on_event<'a>(&'a self, gate: &'a Gate, event: &'a Value) -> Boxed<'a, ()> {
        Box::pin(async move {
            let seq = event["seq"].as_i64().unwrap();
            if self.fail_at.load(Ordering::SeqCst) == seq as usize {
                return Err(ledger_api::ErrorBody::new(
                    ErrorCode::Error,
                    format!("told to fail at {seq}"),
                ));
            }
            if let Some(seen) = &self.seen {
                // follow the event to its party, as the job, through the ordinary read
                let party = gate
                    .feed_read(
                        self.name(),
                        "record.get",
                        json!({"type": "party", "code": event["inputs"]["code"]}),
                    )
                    .await?;
                let mut seen = seen.lock().unwrap();
                seen.push(event.clone());
                seen.push(party);
            }
            gate.feed_command(
                self.name(),
                seq,
                0,
                "alpha.note",
                json!({"note": event["inputs"]["code"]}),
            )
            .await
            .map(|_| ())
        })
    }
}

/// A test module, as each case wants it.
#[derive(Default)]
struct Test {
    printed: Option<Printed>,
    name: &'static str,
    commands: Vec<(&'static str, &'static str, bool)>,
    reads: Vec<(&'static str, &'static str)>,
    task_kinds: Vec<&'static str>,
    import_kinds: Vec<&'static str>,
    /// The command their rows become; party.add when it says none.
    import_command: Option<&'static str>,
    /// Its sections: name, the kind an entry makes, and a kind it refers to.
    sections: Vec<(&'static str, &'static str, Option<&'static str>)>,
    tidy: Option<Arc<AtomicUsize>>,
    feed: Option<Arc<AtomicUsize>>,
    /// What the feed consumer saw, when the case keeps it.
    seen: Option<Arc<std::sync::Mutex<Vec<Value>>>>,
    /// `alpha.know`, with the name of its fact.
    knows: Option<&'static str>,
    /// `alpha.wait`, with its state.
    wait: Option<Arc<AtomicUsize>>,
    migrated: bool,
}

impl Module for Test {
    fn name(&self) -> &'static str {
        self.name
    }

    fn version(&self) -> &'static str {
        "1"
    }

    fn commands(&self) -> Vec<Box<dyn Handler>> {
        self.commands
            .iter()
            .map(|(name, group, job_only)| {
                Box::new(Ping {
                    name,
                    group,
                    job_only: *job_only,
                }) as Box<dyn Handler>
            })
            .chain(
                self.knows
                    .iter()
                    .map(|fact| Box::new(Knowing(fact)) as Box<dyn Handler>),
            )
            .chain(
                self.wait
                    .iter()
                    .map(|state| Box::new(Wait(state.clone())) as Box<dyn Handler>),
            )
            .collect()
    }

    fn reads(&self) -> Vec<Box<dyn ReadHandler>> {
        self.reads
            .iter()
            .map(|(name, group)| Box::new(Look(name, group)) as Box<dyn ReadHandler>)
            .collect()
    }

    fn migrations(&self) -> Option<ModuleMigrations> {
        self.migrated.then_some(ModuleMigrations {
            module: "alpha",
            migrator: &ALPHA,
        })
    }

    fn domain_pack(&self) -> &'static str {
        ""
    }

    fn printed(&self) -> Option<Printed> {
        self.printed
    }

    fn task_kinds(&self) -> Vec<&'static str> {
        self.task_kinds.clone()
    }

    fn import_kinds(&self) -> Vec<ImportKind> {
        self.import_kinds
            .iter()
            .map(|kind| ImportKind {
                kind,
                command: self.import_command.unwrap_or("party.add"),
                record: "party",
                key_target: None,
                update: None,
                synonyms: &[],
                group_by: None,
                outside_by: &[],
                open: None,
                keyed: false,
                personal: true,
            })
            .collect()
    }

    fn jobs(&self) -> Vec<Box<dyn Job>> {
        let mut jobs: Vec<Box<dyn Job>> = Vec::new();
        if let Some(count) = &self.tidy {
            jobs.push(Box::new(Tidy(count.clone())));
        }
        if let Some(fail_at) = &self.feed {
            jobs.push(Box::new(FeedJob(Notes {
                fail_at: fail_at.clone(),
                seen: self.seen.clone(),
            })));
        }
        jobs
    }

    fn sections(&self) -> Vec<SectionDef> {
        self.sections
            .iter()
            .map(|(name, kind, refers)| SectionDef {
                name,
                kind,
                command: "alpha.ping",
                checked_as: "alpha.ping",
                business: "alpha.ping",
                identity: &[],
                references: match refers {
                    None => &[],
                    Some(kind) => Box::leak(Box::new([Reference {
                        input: "of",
                        kind,
                        core: &[],
                    }])),
                },
                expressions: &[],
                groupings: false,
            })
            .collect()
    }
}

/// The module alpha as most cases want it: a command, a job-only command, a read, its kinds and its jobs.
fn alpha(tidy: Arc<AtomicUsize>, feed: Arc<AtomicUsize>) -> Test {
    Test {
        name: "alpha",
        commands: vec![
            ("alpha.ping", "alpha", false),
            ("alpha.note", "alpha", true),
        ],
        reads: vec![("alpha.look", "alpha")],
        task_kinds: vec!["alpha.check"],
        tidy: Some(tidy),
        feed: Some(feed),
        migrated: true,
        ..Test::default()
    }
}

fn refused(list: Vec<Box<dyn Module>>) -> String {
    match Modules::new(list) {
        Ok(_) => panic!("the modules were taken"),
        Err(words) => words,
    }
}

fn named(name: &'static str) -> Test {
    Test {
        name,
        ..Test::default()
    }
}

/// What a module prints of its documents carries its own word: no module speaks for another, or for the core.
#[test]
fn a_module_prints_under_its_own_name() {
    let printing = |fields: &'static [(&'static str, &'static str)]| {
        vec![Box::new(Test {
            printed: Some(Printed {
                fields,
                amounts: &[],
                sql: "",
            }),
            ..named("alpha")
        }) as Box<dyn Module>]
    };
    assert!(Modules::new(printing(&[("alpha.due_on", "Due")])).is_ok());
    for fields in [
        &[("beta.due_on", "Due")] as &'static [_],
        &[("total", "Total")],
        &[("alphabet", "Due")],
        &[("alpha.", "Due")],
    ] {
        assert_eq!(
            refused(printing(fields)),
            format!(
                "module alpha prints {}: a field of its own begins with alpha.",
                fields[0].0
            )
        );
    }
}

/// A rule reads a fact by its name: one that an input or the core has already would be judged for it.
#[test]
fn a_fact_is_named_once() {
    let with = |fact: &'static str| Test {
        knows: Some(fact),
        ..named("alpha")
    };
    assert!(Modules::new(vec![Box::new(with("lost"))]).is_ok());
    for taken in ["note", "amount", "date"] {
        assert_eq!(
            refused(vec![Box::new(with(taken))]),
            format!(
                "module alpha: alpha.know has the fact {taken}, and an input or a fact of that name already"
            )
        );
    }
}

/// MOD-001: a name claimed twice stops the wiring, naming both owners, whatever it is a name of.
#[test]
fn mod_001_a_name_claimed_twice_is_refused_naming_both() {
    let with = |name: &'static str, command: &'static str| Test {
        name,
        commands: vec![(command, name, false)],
        ..Test::default()
    };
    let words = refused(vec![
        Box::new(with("alpha", "alpha.ping")),
        Box::new(with("beta", "alpha.ping")),
    ]);
    assert_eq!(
        words,
        "the command alpha.ping is claimed by alpha and by beta"
    );
    // `core` is the core's own word: no module takes it
    assert_eq!(
        refused(vec![Box::new(named("core"))]),
        "the module core is claimed by the core and by core"
    );
    // against the core: its command, its group, its kinds
    let words = refused(vec![Box::new(with("alpha", "journal.post"))]);
    assert_eq!(
        words,
        "the command journal.post is claimed by core and by alpha"
    );
    let core_group = ledger_gate::group_of("journal.post");
    let words = refused(vec![Box::new(Test {
        name: "alpha",
        commands: vec![("alpha.ping", core_group, false)],
        ..Test::default()
    })]);
    assert_eq!(
        words,
        format!("the group {core_group} is claimed by core and by alpha")
    );
    for (module, words) in [
        (
            Test {
                task_kinds: vec!["flag"],
                ..named("alpha")
            },
            "the task kind flag is claimed by core and by alpha",
        ),
        (
            Test {
                import_kinds: vec!["parties"],
                ..named("alpha")
            },
            "the import kind parties is claimed by core and by alpha",
        ),
        (
            Test {
                sections: vec![("things", "thing", None), ("things", "thing", None)],
                ..named("alpha")
            },
            "the section alpha.things is claimed by alpha and by alpha",
        ),
    ] {
        assert_eq!(refused(vec![Box::new(module)]), words);
    }
    // a module's import writes by its own commands and the core's, not by another module's
    let words = refused(vec![
        Box::new(Test {
            commands: vec![("alpha.ping", "alpha", false)],
            ..named("alpha")
        }),
        Box::new(Test {
            import_kinds: vec!["pings"],
            import_command: Some("alpha.ping"),
            ..named("beta")
        }),
    ]);
    assert_eq!(
        words,
        "module beta plans the import of pings by alpha.ping, a command of alpha: a kind's rows become commands of its own \
         or the core's"
    );
    // a module's section refers to the core's kinds and its own, not to another module's
    let words = refused(vec![
        Box::new(Test {
            sections: vec![("things", "thing", Some("unit"))],
            ..named("alpha")
        }),
        Box::new(Test {
            sections: vec![("bits", "bit", Some("thing"))],
            ..named("beta")
        }),
    ]);
    assert_eq!(
        words,
        "the section beta.bits refers to a thing, which is alpha's: a module's section refers to the core and to its \
         own module only"
    );
    assert!(
        Modules::new(vec![Box::new(Test {
            sections: vec![
                ("things", "thing", Some("unit")),
                ("bits", "bit", Some("thing"))
            ],
            ..named("alpha")
        })])
        .is_ok(),
        "the core's kinds and its own"
    );
    let words = refused(vec![
        Box::new(Test {
            task_kinds: vec!["x.check"],
            ..named("alpha")
        }),
        Box::new(Test {
            task_kinds: vec!["x.check"],
            ..named("beta")
        }),
    ]);
    assert_eq!(
        words,
        "the task kind x.check is claimed by alpha and by beta"
    );
    let words = refused(vec![
        Box::new(Test {
            tidy: Some(Arc::default()),
            ..named("alpha")
        }),
        Box::new(Test {
            tidy: Some(Arc::default()),
            ..named("beta")
        }),
    ]);
    assert_eq!(
        words,
        "the job kind alpha.tidy is claimed by alpha and by beta"
    );
    // a module's name: claimed once, and a word
    let words = refused(vec![Box::new(named("alpha")), Box::new(named("alpha"))]);
    assert_eq!(words, "the module alpha is claimed by alpha and by alpha");
    for bad in ["Alpha", "1alpha", "al-pha", ""] {
        let words = refused(vec![Box::new(named(bad))]);
        assert!(words.contains("is not a module's name"), "{bad}: {words}");
    }
}

/// The catalogue is the gate's: the core's handlers first, then each module's, modules by name; each name says its
/// owner; the registry version names each module after the core's.
#[tokio::test]
async fn the_catalogue_is_the_gate_s_with_its_modules() {
    let modules = Modules::new(vec![
        Box::new(Test {
            name: "beta",
            commands: vec![("beta.ping", "beta", false)],
            ..Test::default()
        }),
        Box::new(alpha(Arc::default(), Arc::default())),
    ])
    .unwrap();
    assert_eq!(modules.names(), ["alpha", "beta"]);
    let db = TestDb::fresh_with(&[ModuleMigrations {
        module: "alpha",
        migrator: &ALPHA,
    }])
    .await;
    let (g, _) = gate_on(&db).await;
    let core = g.registry().clone();
    assert_eq!(
        core.version,
        ledger_gate::REGISTRY_VERSION,
        "a gate with no module is the core's"
    );
    let g = g.with_modules(Arc::new(modules));
    let registry = g.registry();
    assert_eq!(
        registry.version,
        format!("{}+alpha.1+beta.1", ledger_gate::REGISTRY_VERSION)
    );
    let names: Vec<&str> = registry.commands.iter().map(|c| c.name.as_str()).collect();
    let core_names: Vec<&str> = core.commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        &names[..core_names.len()],
        &core_names[..],
        "the core's first, in its order"
    );
    assert_eq!(
        &names[core_names.len()..],
        ["alpha.ping", "alpha.note", "beta.ping"]
    );
    assert!(registry.reads.iter().any(|r| r.name == "alpha.look"));
    assert_eq!(g.catalogue().owner("alpha.ping"), Some("alpha"));
    assert_eq!(g.catalogue().owner("beta.ping"), Some("beta"));
    assert_eq!(g.catalogue().owner("journal.post"), None);
    // describe says whose a command is
    let described = g.describe("alpha.ping").await.unwrap();
    assert_eq!(described["owner"], "alpha");
    assert_eq!(described["registry_version"], registry.version.as_str());
    let described = g.describe("journal.post").await.unwrap();
    assert_eq!(described["owner"], "core");
    // the free registry stays the core's
    assert_eq!(
        ledger_gate::registry().version,
        ledger_gate::REGISTRY_VERSION
    );
}

async fn gate_on(db: &TestDb) -> (Gate, String) {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
        .bind(&id)
        .execute(&db.owner)
        .await
        .unwrap();
    (Gate::open(db.app.clone()).await.unwrap(), id)
}

/// A gate with alpha wired, on a database with alpha's migration. The job counter and the feed's failing event.
async fn with_alpha(db: &TestDb) -> (Gate, String, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let (tidy, feed) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let modules = Modules::new(vec![Box::new(alpha(tidy.clone(), feed.clone()))]).unwrap();
    let (g, id) = gate_on(db).await;
    (g.with_modules(Arc::new(modules)), id, tidy, feed)
}

/// alpha's domain pack, installed: as the installer leaves it.
async fn install_alpha(db: &TestDb, business: &str) {
    sqlx::query(
        "insert into control.pack (business_id, code, kind, version, state, manifest_digest, begun_event_id) \
         values ($1::uuid, 'alpha', 'domain', '1.0', 'installed', decode(repeat('00', 64), 'hex'), gen_random_uuid())",
    )
    .bind(business)
    .execute(&db.owner)
    .await
    .unwrap();
}

fn alpha_db() -> [ModuleMigrations; 1] {
    [ModuleMigrations {
        module: "alpha",
        migrator: &ALPHA,
    }]
}

/// MOD-003: a module's command where its domain pack is not installed is refused before its handler, naming the
/// module and its pack; installed, it runs. A removed pack is not installed.
#[tokio::test]
async fn mod_003_a_module_s_command_needs_its_pack() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (g, b, _, _) = with_alpha(&db).await;
    let reply = g
        .run(
            "alpha.ping",
            &request(json!({"note": "hi"})),
            Some("p1"),
            false,
        )
        .await;
    let error = reply
        .error_body()
        .cloned()
        .unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.code, ErrorCode::Refused, "{error:?}");
    assert_eq!(reply.exit_code(), 2);
    assert_eq!(error.rule.as_ref().unwrap().id, "module.not-installed");
    assert!(
        error.message.contains("module alpha")
            && error.message.contains("ledgerd pack install alpha"),
        "{}",
        error.message
    );
    let events: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where command = 'alpha.ping'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(events, 0, "nothing recorded");
    // the core's commands need no module
    let reply = g
        .run(
            "party.add",
            &request(
                json!({"code": "C1", "name": "Aisha", "kind": "person", "roles": ["customer"]}),
            ),
            Some("c1"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");

    install_alpha(&db, &b).await;
    let reply = g
        .run(
            "alpha.ping",
            &request(json!({"note": "hi"})),
            Some("p2"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    assert_eq!(reply.result_value().unwrap()["pong"], "hi");

    sqlx::query("update control.pack set state = 'removed' where code = 'alpha'")
        .execute(&db.owner)
        .await
        .unwrap();
    let reply = g
        .run(
            "alpha.ping",
            &request(json!({"note": "hi"})),
            Some("p3"),
            false,
        )
        .await;
    assert_eq!(
        reply.error_body().unwrap().rule.as_ref().unwrap().id,
        "module.not-installed"
    );
}

/// A module's command that only the job may run is refused to anyone else, `job.only`, as the core's are; and describe
/// leaves it out for them.
#[tokio::test]
async fn a_module_s_job_only_command_is_the_job_s() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (g, b, _, _) = with_alpha(&db).await;
    install_alpha(&db, &b).await;
    let reply = g
        .run(
            "alpha.note",
            &request(json!({"note": "x"})),
            Some("n1"),
            false,
        )
        .await;
    let error = reply
        .error_body()
        .cloned()
        .unwrap_or_else(|| panic!("{reply:?}"));
    assert_eq!(error.code, ErrorCode::Forbidden);
    assert_eq!(error.rule.unwrap().id, "job.only");
    let reply = g
        .run_as(
            &Principal::built_in("job"),
            "alpha.note",
            &request(json!({"note": "x"})),
            Some("n2"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
}

/// The jobs are a registry: the core's four, then the modules'; a module's job runs by its word, recorded as any run
/// is; a word that is no kind is refused, naming the kinds.
#[tokio::test]
async fn a_module_s_job_runs_by_its_word() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (g, _, tidy, _) = with_alpha(&db).await;
    let mut kinds = CORE_JOB_KINDS.to_vec();
    kinds.extend(["alpha.tidy", "alpha.feed"]);
    assert_eq!(g.job_kinds(), kinds);
    match g.run_job("alpha.tidy", "test").await.unwrap() {
        JobRun::Ran {
            status, outcome, ..
        } => {
            assert_eq!(status, "done");
            assert_eq!(outcome, json!({"count": 1}));
        }
        JobRun::Busy => panic!("busy"),
    }
    assert_eq!(tidy.load(Ordering::SeqCst), 1);
    let runs: i64 = sqlx::query_scalar(
        "select count(*) from control.job_run where kind = 'alpha.tidy' and status = 'done'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap();
    assert_eq!(runs, 1);
    let unknown = g.run_job("nonesuch", "test").await.unwrap_err();
    assert_eq!(unknown.code, ErrorCode::Invalid);
    assert!(
        unknown.message.contains("alpha.tidy") && unknown.message.contains("verify"),
        "{}",
        unknown.message
    );
    // a pass runs the module's jobs after the core's
    let pass = g.run_due_jobs(&["alpha.tidy", "expire"], "test").await;
    let order: Vec<&str> = pass.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(order, ["expire", "alpha.tidy"]);
}

async fn notes(db: &TestDb) -> Vec<String> {
    sqlx::query_scalar(
        "select idempotency_key from kernel.event where command = 'alpha.note' order by seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
}

/// A party added: the number of its event.
async fn party(g: &Gate, db: &TestDb, code: &str) -> i64 {
    let reply = g
        .run(
            "party.add",
            &request(json!({"code": code, "name": code, "kind": "person", "roles": ["customer"]})),
            Some(code),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    sqlx::query_scalar::<_, i64>(
        "select seq from kernel.event where command = 'party.add' and idempotency_key = $1",
    )
    .bind(code)
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

async fn cursor(db: &TestDb) -> i64 {
    sqlx::query_scalar(
        "select last_event_no from control.feed_cursor where consumer = 'alpha.feed'",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
}

/// A feed consumer acts once on each event of the commands it names, through the gate as the job, and moves its cursor
/// past what it read; a second run reads nothing new. A failure stops the run with the cursor before the failed event;
/// an action repeated after a crash is a replay, by its key.
#[tokio::test]
async fn a_feed_consumer_acts_once_per_event() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (g, b, _, fail_at) = with_alpha(&db).await;
    install_alpha(&db, &b).await;
    let first = party(&g, &db, "C1").await;
    let second = party(&g, &db, "C2").await;
    let JobRun::Ran {
        status, outcome, ..
    } = g.run_job("alpha.feed", "test").await.unwrap()
    else {
        panic!("busy")
    };
    assert_eq!(status, "done", "{outcome}");
    assert_eq!(outcome["acted"], 2, "{outcome}");
    assert_eq!(
        notes(&db).await,
        [
            format!("alpha.feed-{first}-0"),
            format!("alpha.feed-{second}-0")
        ]
    );
    assert_eq!(
        cursor(&db).await,
        second,
        "the last event it read; its own actions come after"
    );
    let JobRun::Ran { outcome, .. } = g.run_job("alpha.feed", "test").await.unwrap() else {
        panic!("busy")
    };
    assert_eq!(outcome["acted"], 0, "{outcome}");

    // a failure: the events before it done, the cursor before it, and it is read again next time
    let third = party(&g, &db, "C3").await;
    let fourth = party(&g, &db, "C4").await;
    fail_at.store(fourth as usize, Ordering::SeqCst);
    let JobRun::Ran { status, .. } = g.run_job("alpha.feed", "test").await.unwrap() else {
        panic!("busy")
    };
    assert_eq!(status, "failed");
    assert_eq!(notes(&db).await.len(), 3, "C3 done, C4 not");
    assert_eq!(
        cursor(&db).await,
        third,
        "the last event done before the failure"
    );
    fail_at.store(0, Ordering::SeqCst);
    // a crash between C4's action and the cursor's move: the action was done, the cursor not moved
    let done = g
        .feed_command("alpha.feed", fourth, 0, "alpha.note", json!({"note": "C4"}))
        .await;
    assert!(done.is_ok(), "{done:?}");
    let JobRun::Ran { status, .. } = g.run_job("alpha.feed", "test").await.unwrap() else {
        panic!("busy")
    };
    assert_eq!(status, "done");
    let all = notes(&db).await;
    assert_eq!(
        all.len(),
        4,
        "C4's action is a replay, not a second note: {all:?}"
    );
}

/// MOD-007: more events than one page holds, as after an import. One run reads on until nothing is left, and acts once on
/// each. A page for each round of the worker left a consumer sixty thousand events behind (M8).
#[tokio::test]
async fn a_feed_consumer_reads_on_while_there_is_more() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (g, b, _, _) = with_alpha(&db).await;
    install_alpha(&db, &b).await;
    let mut last = 0;
    for n in 0..130 {
        last = party(&g, &db, &format!("C{n}")).await;
    }
    let JobRun::Ran {
        status, outcome, ..
    } = g.run_job("alpha.feed", "test").await.unwrap()
    else {
        panic!("busy")
    };
    assert_eq!(status, "done", "{outcome}");
    assert_eq!(outcome["acted"], 130, "{outcome}");
    assert!(cursor(&db).await >= last, "{outcome}");
    let mut all = notes(&db).await;
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 130, "once each");
}

/// Begin a pack's removal as the installer does (`control.retire_pack`, the pack's row taken `for update`), in `tx`.
async fn retire_in(tx: &mut sqlx::PgConnection, business: &str) -> String {
    sqlx::query("select set_config('ledger.business_id', $1, true)")
        .bind(business)
        .execute(&mut *tx)
        .await
        .unwrap();
    let done: Value = sqlx::query_scalar("select control.retire_pack($1)")
        .bind(json!({"code": "alpha"}))
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    done["state"].as_str().unwrap().to_string()
}

/// MOD-003, held: the installed check is read in the command's own transaction, the pack's row locked until it ends.
/// A removal waits for a module command under way; a module command waits for a removal under way, and is then
/// refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mod_003_a_removal_and_a_module_command_wait_for_each_other() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let state = Arc::new(AtomicUsize::new(0));
    let module = Test {
        wait: Some(state.clone()),
        ..alpha(Arc::default(), Arc::default())
    };
    let modules = Modules::new(vec![Box::new(module)]).unwrap();
    let (g, b) = gate_on(&db).await;
    let g = Arc::new(g.with_modules(Arc::new(modules)));
    install_alpha(&db, &b).await;
    let pause = || tokio::time::sleep(std::time::Duration::from_millis(500));
    let send = |g: Arc<Gate>, key: &'static str| {
        tokio::spawn(async move {
            g.run("alpha.wait", &request(json!({})), Some(key), false)
                .await
        })
    };

    // a module command under way: the removal waits until it commits
    let command = send(g.clone(), "w1");
    within("alpha.wait's handler to begin", async {
        while state.load(Ordering::SeqCst) != 1 {
            // ended without beginning (refused, or not there at all): no use waiting
            assert!(
                !command.is_finished(),
                "alpha.wait ended before its handler began"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
    let removal = {
        let (owner, b) = (db.owner.clone(), b.clone());
        tokio::spawn(async move {
            let mut tx = owner.begin().await.unwrap();
            let state = retire_in(&mut tx, &b).await;
            tx.commit().await.unwrap();
            state
        })
    };
    pause().await;
    assert!(
        !removal.is_finished(),
        "the removal waits for the module command under way"
    );
    state.store(2, Ordering::SeqCst);
    let reply = within("alpha.wait to end", command).await.unwrap();
    assert!(reply.is_ok(), "{reply:?}");
    assert_eq!(
        within("the removal to end", removal).await.unwrap(),
        "removing"
    );

    // a removal under way: the module command waits before its handler, then is refused
    sqlx::query("update control.pack set state = 'installed' where code = 'alpha'")
        .execute(&db.owner)
        .await
        .unwrap();
    state.store(0, Ordering::SeqCst);
    let mut removing = db.owner.begin().await.unwrap();
    assert_eq!(
        within("the removal to begin", retire_in(&mut removing, &b)).await,
        "removing"
    );
    let command = send(g.clone(), "w2");
    pause().await;
    assert!(
        !command.is_finished(),
        "the module command waits for the removal under way"
    );
    assert_eq!(state.load(Ordering::SeqCst), 0, "its handler has not begun");
    sqlx::query("update control.pack set state = 'removed' where code = 'alpha'")
        .execute(&mut *removing)
        .await
        .unwrap();
    removing.commit().await.unwrap();
    let reply = within("alpha.wait to be refused", command).await.unwrap();
    assert_eq!(
        reply.error_body().unwrap().rule.as_ref().unwrap().id,
        "module.not-installed",
        "{reply:?}"
    );
}

/// A limit on a module's group counts that module's commands (M8, task 2c, found on the way): the gate gives the
/// limits its own catalogue's groups, not the core's, where a module's command has none.
#[tokio::test]
async fn a_limit_on_a_module_s_group_counts_its_commands() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (g, b, _, _) = with_alpha(&db).await;
    install_alpha(&db, &b).await;
    for (command, inputs, key) in [
        ("actor.add", json!({"code": "mgr", "kind": "person"}), "a1"),
        (
            "role.grant",
            json!({"actor": "mgr", "role": "manager", "units": ["ROOT"]}),
            "g1",
        ),
        (
            "permission.set",
            json!({"role": "manager", "resource": "group:alpha", "scope": "all", "limits": {"per_day": "1"}}),
            "limit",
        ),
    ] {
        let reply = g.run(command, &request(inputs), Some(key), false).await;
        assert!(reply.is_ok(), "{command}: {reply:?}");
    }
    let mgr = Principal {
        actor: "mgr".into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    let (m1, m2) = (
        request(json!({"note": "m1"})),
        request(json!({"note": "m2"})),
    );
    let ping = |key: &'static str| {
        let inputs = if key == "m1" { &m1 } else { &m2 };
        g.run_as(&mgr, "alpha.ping", inputs, Some(key), false)
    };
    let first = ping("m1").await;
    assert!(first.is_ok(), "{first:?}");
    let second = ping("m2").await;
    assert_eq!(
        second
            .error_body()
            .and_then(|error| error.rule.as_ref())
            .map(|rule| rule.id.as_str()),
        Some("access.limit-per-day"),
        "{second:?}"
    );
}

/// The job's grant to `event.list`, taken away or given back as the owner would, the gate's cache told by the epoch.
/// A gate with alpha, its feed consumer keeping what it saw; a party with a personal value no other field holds, and
/// the consumer run once over it. What it saw, and the value it must not find in the feed.
async fn followed(db: &TestDb) -> (Gate, Vec<Value>, &'static str) {
    const PHONE: &str = "+65 8123 4567";
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let module = Test {
        seen: Some(seen.clone()),
        ..alpha(Arc::default(), Arc::default())
    };
    let (g, b) = gate_on(db).await;
    let g = g.with_modules(Arc::new(Modules::new(vec![Box::new(module)]).unwrap()));
    install_alpha(db, &b).await;
    let reply = g
        .run(
            "party.add",
            &request(
                json!({"code": "C-QUILL", "name": "Zed Quill", "phone": PHONE, "kind": "person",
                             "roles": ["customer"]}),
            ),
            Some("quill"),
            false,
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    let JobRun::Ran {
        status, outcome, ..
    } = g.run_job("alpha.feed", "test").await.unwrap()
    else {
        panic!("busy")
    };
    assert_eq!(status, "done", "{outcome}");
    let seen = seen.lock().unwrap().clone();
    (g, seen, PHONE)
}

/// MOD-005: the feed carries no personal value (M2's redaction, M5's field classes), so a consumer's read of the feed
/// logs none: that is why MOD-006 follows the event to its record. Read as the job, which holds the class `personal`:
/// the party's phone and name are nowhere in the events the consumer was given, nor in the whole listing. If a change
/// ever puts a personal value in an event, this fails.
#[tokio::test]
async fn mod_005_the_feed_carries_no_personal_value() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (g, seen, phone) = followed(&db).await;
    let given: Vec<&Value> = seen.iter().step_by(2).collect();
    assert_eq!(
        given.len(),
        1,
        "the consumer was given the party's event: {seen:?}"
    );
    assert_eq!(given[0]["command"], "party.add", "{seen:?}");
    let mut inputs = Map::new();
    inputs.insert("after".into(), json!(0));
    inputs.insert("limit".into(), json!(100));
    let listed = g
        .read_as(&Principal::built_in("job"), "event.list", &inputs)
        .await;
    assert!(listed.is_ok(), "{listed:?}");
    let listed = listed.result_value().unwrap().to_string();
    assert!(
        listed.contains("C-QUILL"),
        "the listing has the party's event: {listed}"
    );
    for text in [given[0].to_string(), listed] {
        for value in [phone, "Zed Quill"] {
            assert!(
                !text.contains(value),
                "a personal value ({value}) in the feed: {text}"
            );
        }
    }
    // the value is there to be found, by a read that may show it
    assert_eq!(seen[1]["record"]["phone"], phone, "{seen:?}");
}

/// MOD-006 (answer 8): a consumer that follows an event to its party reads it as the job, through the ordinary read;
/// the personal value it was shown is in the personal-read log as the job's, naming the party.
#[tokio::test]
async fn mod_006_a_consumer_s_personal_read_is_logged_as_the_job() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (_g, seen, phone) = followed(&db).await;
    assert_eq!(seen[1]["record"]["phone"], phone, "{seen:?}");
    let rows: Vec<(String, String)> = sqlx::query(
        "select coalesce(l.subject, ''), coalesce(l.field_classes, '') from control.access_log l \
           join foundation.actor a on a.business_id = l.business_id and a.id = l.actor_id \
          where l.what = 'read-personal' and a.code = 'job' order by l.seq",
    )
    .fetch_all(&db.owner)
    .await
    .unwrap()
    .iter()
    .map(|row| (row.get(0), row.get(1)))
    .collect();
    assert_eq!(rows.len(), 1, "one personal read, the job's: {rows:?}");
    assert!(
        rows[0].0.contains("C-QUILL") && rows[0].1.contains("personal"),
        "{rows:?}"
    );
}

async fn event_list_granted(db: &TestDb, business: &str, granted: bool) {
    let sql = if granted {
        "insert into control.permission (business_id, role_code, resource, scope_kind) \
         values ($1::uuid, 'job', 'read:event.list', 'all')"
    } else {
        "delete from control.permission where business_id = $1::uuid and role_code = 'job' \
           and resource = 'read:event.list'"
    };
    for sql in [
        sql,
        "update foundation.access_epoch set value = value + 1 where business_id = $1::uuid",
    ] {
        sqlx::query(sql)
            .bind(business)
            .execute(&db.owner)
            .await
            .unwrap();
    }
}

/// A feed consumer reads the feed through the ordinary read, as the job, with the grant its module gives the job
/// (section 17.2.3): without it, the run fails, nothing is done and the cursor stays; with it back, the events are read.
/// The module's grants come with the role `job`, so a business made after the module's migration has them.
#[tokio::test]
async fn a_feed_consumer_reads_with_its_grant() {
    let db = TestDb::fresh_with(&alpha_db()).await;
    let (g, b, _, _) = with_alpha(&db).await;
    install_alpha(&db, &b).await;
    let granted: Vec<String> = sqlx::query_scalar(
        "select resource from control.permission where business_id = $1::uuid and role_code = 'job' \
           and resource in ('command:alpha.note', 'read:event.list') order by resource",
    )
    .bind(&b)
    .fetch_all(&db.owner)
    .await
    .unwrap();
    assert_eq!(
        granted,
        ["command:alpha.note", "read:event.list"],
        "a business made after the module's migration: the job's rights came with its role"
    );

    event_list_granted(&db, &b, false).await;
    party(&g, &db, "C1").await;
    let JobRun::Ran {
        status, outcome, ..
    } = g.run_job("alpha.feed", "test").await.unwrap()
    else {
        panic!("busy")
    };
    assert_eq!(status, "failed", "{outcome}");
    assert!(
        outcome["error"]
            .as_str()
            .is_some_and(|error| error.contains("event.list")),
        "{outcome}"
    );
    assert!(notes(&db).await.is_empty(), "nothing done");
    let moved: i64 = sqlx::query_scalar("select count(*) from control.feed_cursor")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(moved, 0, "the cursor did not move");

    event_list_granted(&db, &b, true).await;
    let JobRun::Ran {
        status, outcome, ..
    } = g.run_job("alpha.feed", "test").await.unwrap()
    else {
        panic!("busy")
    };
    assert_eq!(status, "done", "{outcome}");
    assert_eq!(outcome["acted"], 1, "{outcome}");
}
