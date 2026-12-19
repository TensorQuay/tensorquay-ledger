# Verification report: M8, T2c: the module seam

| | |
|---|---|
| Milestone | M8 |
| Task | T2c: the module seam (design `docs/design/m8-shop-track.md`, section 17; decision 0018) |
| Cases | MOD-001: a name claimed twice stops the wiring, naming both owners. MOD-002: a module's sections load only where the module is installed, and the plan says what it skipped. MOD-003: a module's command where its domain pack is not installed is refused, `module.not-installed`, exit 2. MOD-004: no core function names a module's schema. DEP-003: `ledgerd` builds and passes its modules' cases with each module alone and with none |
| Date | 19 December 2026 |
| Base | `c44e976` (main, T2b merged), the design section committed first (`e6b51ce`) |
| Verdict | **Done.** Every promise of section 17 and every answer and review point has a test that passes; red first for each; 22 T2c breaks and the 23 moved ones all caught; the whole check passes on main after T2b (c44e976) |

## What it is

Before this task the gate knew one static catalogue, and nothing outside it could add a command, a read or a job. The
kinds of task, job and import were closed lists, and the installer's sections a constant of the services. This task
turns each into a registry that a domain module fills, as section 17 decided. A module is a crate,
`ledger-mod-<name>`, that implements `ledger_gate::module::Module`. Only `ledgerd` names the modules, each behind a
feature. Three shells (stock, sales, customers) are wired, each with its schema, its kinds and its domain pack; tasks
4, 5 and 6 fill them.

## What was changed

- **Migration 0060** (core):
  - `control.task_kind`, `job_kind` and `import_kind`, the core's kinds shipped to every business by a trigger and a
    backfill; the closed checks on `task`, `job_run` and `import_batch` replaced by foreign keys to them.
  - `task.subject_key`, the unique index `task_open_once` (one open task per kind and subject) and
    `control.open_task`, which answers whether it opened one or found it open.
  - `control.feed_cursor`, `feed_cursor_of`, and `move_feed_cursor`, a compare-and-set (`feed.cursor-moved`); a
    consumer that is not a kind of job, and a cursor moved past the business's newest event, are refused in words.
  - `control.open_task` refuses a call outside a command (the gate names the command in its transaction,
    `ledger.command`), in words, before anything is written.
  - `control.module_pack_held`, the module's pack row read and locked `for share` in the caller's transaction.
  - `public._ledger_module_migrations`, where module migrations are recorded.
- **Kernel:** `migrate_modules` (after the whole core, by module name, each migration in its own transaction under
  one advisory lock, the record looked at again under it, so two runs at once take turns; a changed or unknown
  migration stops the run; one marked `-- no-transaction` is refused before anything runs), `migrate_all`, `modules_fit`, `module_migrations_applied`, and
  `TestDb::fresh_with`.
- **Gate:**
  - `ledger_gate::module`: the `Module`, `Job` and `FeedConsumer` traits, `FeedJob`, and `Modules::new`, which refuses
    a name, group, kind, section or module claimed twice, and a module's section that refers to another module's kind.
  - The catalogue is the gate's own (`Gate::catalogue`): the core's handlers, then each module's. Its registry
    version is `m8.4+customers.1+sales.1+stock.1`; `describe` gives each command's `owner`.
  - MOD-003 is checked in the command's own transaction, with the pack's row held until it ends.
  - The kinds of job are words (`CORE_JOB_KINDS`, `Gate::job_kinds`); the `JobKind` enum is gone. A module's job runs
    by its word; a feed consumer reads `event.list` as `job` with its module's grant.
  - `ImportKind` (control) replaces the string kinds of the import planner; the gate's kinds are the core's and its
    modules'.
  - The installer's section definitions moved from the services to `ledger_gate::packs` (`SectionDef`,
    `CORE_SECTIONS`, `Sections`).
  - The daily limits read the gate's own groups (found on the way, below).
- **Services:** a manifest files a module's content under the module's name (`[[stock.places]]`), and a domain pack's
  header names its module; `pack.no-module` for a module this program does not carry; the plan's `skipped` lines
  (MOD-002); a module's domain pack is kept while `Module::held` says the business holds its data.
- **The shells:** `crates/ledger-mod-{stock,sales,customers}`, each with `0001` (schema `mod_<name>`, its kinds),
  its domain pack `packs/domain/<name>-1.0.toml`, and a `registry_version` test.
- **ledgerd:** the features `mod-customers`, `mod-sales` and `mod-stock` (all on by default); `modules.rs`, the only
  place the modules are named; `migrate` applies and names the modules' migrations after the core's; `serve` refuses a
  database its modules do not fit; `pack` says what it skipped.
- **`scripts/check`:** DEP-003, `ledgerd` built with each module alone and with none, `tests/modules.rs` in each.
- **ledgerd's tests** open their databases with `support::fresh()` (155 calls changed): the service now refuses a
  database where its modules are not migrated, so `TestDb::fresh()` alone no longer serves.

## What it must do

| Promise | Test | Result |
|---|---|---|
| The core's kinds of task, job and import are shipped to every business, one made later included | `ledger-kernel` `module_seam::the_core_s_kinds_are_shipped_to_every_business` | passes |
| A module's kinds come with its migration | `…::a_module_s_kinds_come_with_its_migration` | passes |
| A task, a job run or an import batch of an unregistered kind is refused by the foreign key | `…::a_task_or_a_run_of_an_unregistered_kind_is_refused` | passes |
| `control.open_task`: one open task per kind and subject; twice, the second answers the open one; two at once, one; outside a command, refused in words | `…::open_task_opens_one_per_kind_and_subject`, `…::open_task_two_at_once_opens_one` | passes |
| The feed cursor moves only from where it was read, only forward, never past the newest event; only a kind of job has one (both refused in words) | `…::the_feed_cursor_moves_only_from_where_it_was_read` | passes |
| `ledger_app` writes no registry, cursor or module migration record | `…::the_service_writes_no_registry` | passes |
| MOD-004: no function of `kernel`, `control` or `foundation` names a `mod_` schema | `…::mod_004_no_core_function_names_a_module_schema` | passes |
| DEP-002 holds with modules | `…::dep_002_holds_with_modules` | passes |
| Module migrations: after the core, by name, recorded; a second run applies nothing | `…::module_migrations_apply_after_the_core_by_name` | passes |
| They need the whole core and the schema's owner | `…::module_migrations_need_the_core_and_the_owner` | passes |
| A changed or unknown module migration stops the run, naming it | `…::a_changed_or_unknown_module_migration_stops_the_run` | passes |
| Two runs at once both end well; each migration applied and recorded once (five rounds) | `…::two_runs_at_once_apply_each_migration_once` | passes |
| A module migration marked `-- no-transaction` is refused before anything runs | `…::a_no_transaction_module_migration_is_refused` | passes |
| `modules_fit` says what to do: a module not carried, one not migrated, one newer | `…::modules_fit_says_what_to_do` | passes |
| MOD-001: every kind of name claimed twice is refused, naming both owners, the name `core` among them (the core's own word); a section referring to another module's kind is refused at wiring | `ledger-gate` `modules::mod_001_a_name_claimed_twice_is_refused_naming_both` | passes |
| The catalogue is the gate's: its modules' commands after the core's, their owners, the registry version | `…::the_catalogue_is_the_gate_s_with_its_modules` | passes |
| MOD-003: refused where the pack is not installed, or removed; runs where it is | `…::mod_003_a_module_s_command_needs_its_pack` | passes |
| MOD-003, held: a removal waits for a module command under way; a module command waits for a removal under way, then is refused | `…::mod_003_a_removal_and_a_module_command_wait_for_each_other` | passes |
| A module's job-only command is the job's | `…::a_module_s_job_only_command_is_the_job_s` | passes |
| A module's job runs by its word, after the core's in a pass | `…::a_module_s_job_runs_by_its_word` | passes |
| A feed consumer acts once per event, keyed by it; a failure leaves the cursor before it; a crash replays | `…::a_feed_consumer_acts_once_per_event` | passes |
| A feed consumer reads with its grant; the module's grants come with the role `job` | `…::a_feed_consumer_reads_with_its_grant` | passes |
| MOD-005: the feed carries no personal value: the party's phone and name are in neither the events the consumer was given nor the job's whole listing, though the job holds the class `personal` | `…::mod_005_the_feed_carries_no_personal_value` | passes |
| MOD-006 (answer 8): a consumer that follows an event to its party reads it as the job (`Gate::feed_read`), and the personal read is logged as the job's, naming the party | `…::mod_006_a_consumer_s_personal_read_is_logged_as_the_job` | passes |
| A limit on a module's group counts its commands | `…::a_limit_on_a_module_s_group_counts_its_commands` | passes |
| A module's content is filed under its name; only a module's domain pack names a module; a module not carried is refused | `ledger-services` `pack_modules::…` (three tests) | passes |
| MOD-002: a module's sections load only where it is installed, and the plan says what it skipped | `…::mod_002_a_module_s_sections_load_only_where_it_is_installed` | passes |
| A fault names a module's section as the file files it | `…::a_module_s_fault_names_its_section_as_filed` | passes |
| `ledgerd migrate` applies the modules after the core and says so | `ledgerd` `modules::migrate_applies_the_modules_after_the_core` | passes |
| The service serves only a database its modules fit | `…::the_service_serves_only_a_database_its_modules_fit` | passes |
| A domain pack installs only where its module is carried (exit 4 otherwise) | `…::a_domain_pack_installs_only_where_its_module_is_carried` | passes |
| A job kind is named among the build's | `…::a_job_kind_is_named_among_the_build_s` | passes |
| MOD-001 at start-up: words naming both, exit 1 | `ledgerd` (bin) `modules::tests::two_modules_claiming_one_thing_stop_ledgerd` | passes |
| DEP-003: each module alone and none, `tests/modules.rs` in each | `scripts/check`, "== modules alone" | passes: none, customers, sales, stock, 4 tests each |
| Everything before as it was | the whole check (`evidence/T2c-workspace.green.log`) | passes: 1202 tests, lint, fault points, crate graph, guardrails, anchors (1809), evidence audit |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-kernel --test module_seam --test schema
scripts/capped cargo test -p ledger-gate --test modules
scripts/capped cargo test -p ledger-services --test pack_modules
scripts/capped cargo test -p ledgerd --test modules --bin ledgerd
verification/M8/T2c-module-seam-mutations.sh
verification/M8/T2c-moved-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T2c-kernel.red.log` | Before the code: `module_seam` does not build (`TestDb::fresh_with`, `ModuleMigrations`, `migrate_modules`, ... not there) |
| `evidence/T2c-schema.red.log` | Before the code: 8 passed, 1 failed (the migrations list wants 0060) |
| `evidence/T2c-gate.red.log` | Before the code: `modules` does not build (`ledger_gate::module`, `CORE_JOB_KINDS`, `ImportKind`, the sections not there) |
| `evidence/T2c-services.red.log` | Before the code: `pack_modules` does not build (`Plan.skipped`, `Header.module`, the sections' new home) |
| `evidence/T2c-ledgerd.red.log` | Before the code: `modules` does not build (`support::fresh`, `module_migrations_applied`) |
| `evidence/T2c-migrate.red.log` | Before the code: 2 passed, 1 failed (`applied 59`, not 60) |
| `evidence/T2c-review-kernel.red.log` | The early reviews' tests (19 December) against the code before them: 4 fail, each for its reason: the cursor moved to 11; `gamma`'s no-transaction migration applied; a task opened outside a command; two runs at once, a raw duplicate key |
| `evidence/T2c-answer8-gate.red.log` | Answer 8's tests against `module.rs` before `Gate::feed_read`: does not build (no `feed_read`). MOD-005 is a guard that holds on today's code; it is red here only with the rest |
| `evidence/T2c-review-gate.red.log` | The review's tests (19 December) against the code before them: 4 fail, each for its reason: a module named `core` taken; the consumer read with its grant revoked; the group's limit not counted; the removal did not wait |
| `evidence/T2c-review-ledgerd.red.log` | The exit-path unit test against the code before it: does not build (`checked`, `Unwired`) |
| `evidence/T2c-kernel.green.log` | `ledger-kernel` `module_seam`: 15 passed |
| `evidence/T2c-schema.green.log` | `ledger-kernel` `schema`: 9 passed |
| `evidence/T2c-gate.green.log` | `ledger-gate`, every test: 399 passed |
| `evidence/T2c-services.green.log` | `ledger-services` and `ledger-control`: 148 passed |
| `evidence/T2c-shells.green.log` | the three module crates: 3 passed |
| `evidence/T2c-ledgerd.green.log` | `ledgerd` `modules`, `migrate`, `tql_service`, `packs`, `serve`: 49 passed |
| `evidence/T2c-answer8-gate.green.log` | `ledger-gate` `modules`, the bounded file with MOD-005 and MOD-006: 11 passed |
| `evidence/T2c-review-ledgerd.green.log` | `ledgerd` (bin), the exit path's unit test among them: 19 passed |

The kernel's and the gate's greens were taken before the waits were bounded (Found on the way, 12); the bounded
files passed again (gate `modules` 9, kernel `module_seam` 15, not kept as evidence), and the whole check runs them.

## The tests were tested

`verification/M8/T2c-module-seam-mutations.sh`, 22 breaks, each against the tests of its promise; the files restored
after each (`evidence/T2c-module-seam-mutations.red.log`): **caught 22, missed 0.**

| # | Break | Caught by |
|---|---|---|
| 1 | the catalogue left static: a module's commands not added | `a_feed_consumer_acts_once_per_event`, `a_feed_consumer_reads_with_its_grant`, `a_limit_on_a_module_s_group_counts_its_commands`, `a_module_s_job_only_command_is_the_job_s`, `mod_003_a_module_s_command_needs_its_pack`, `mod_003_a_removal_and_a_module_command_wait_for_each_other`, `mod_005_the_feed_carries_no_personal_value`, `mod_006_a_consumer_s_personal_read_is_logged_as_the_job`, `the_catalogue_is_the_gate_s_with_its_modules` |
| 2 | the duplicate-name check removed: the later claim wins | `mod_001_a_name_claimed_twice_is_refused_naming_both` |
| 3 | module.not-installed not checked | `mod_003_a_module_s_command_needs_its_pack`, `mod_003_a_removal_and_a_module_command_wait_for_each_other` |
| 4 | a module's section loaded where the module is not installed | `mod_002_a_module_s_sections_load_only_where_it_is_installed` |
| 5 | the registry version leaves out the modules | `the_catalogue_is_the_gate_s_with_its_modules` |
| 6 | ledger-mod-sales made to use ledger-mod-stock | `scripts/check-crate-graph` |
| 7 | ledger-mod-stock made to use ledger-services | `scripts/check-crate-graph` |
| 8 | the task kind's foreign key dropped, a check left as true | `a_task_or_a_run_of_an_unregistered_kind_is_refused` |
| 9 | the open-task index dropped (not unique) | `open_task_two_at_once_opens_one` |
| 10 | the consumer moves its cursor past the event it failed on | `a_feed_consumer_acts_once_per_event` |
| 11 | move_feed_cursor without its compare-and-set | `the_feed_cursor_moves_only_from_where_it_was_read` |
| 12 | a module migration's checksum not compared | `a_changed_or_unknown_module_migration_stops_the_run` |
| 13 | module migrations run before the core's | `module_migrations_apply_after_the_core_by_name` |
| 14 | the service's schema check ignores the modules | `the_service_serves_only_a_database_its_modules_fit` |
| 15 | a core function made to read mod_stock | `mod_004_no_core_function_names_a_module_schema` |
| 16 | the installed check without its for share: a removal does not wait | `mod_003_a_removal_and_a_module_command_wait_for_each_other` |
| 17 | the limits given the core's groups, where a module's command has none | `a_limit_on_a_module_s_group_counts_its_commands` |
| 18 | the feed read as the owner, around the job's grant | `a_feed_consumer_reads_with_its_grant` |
| 19 | a feed cursor moved past the newest event | `the_feed_cursor_moves_only_from_where_it_was_read` |
| 20 | two migrate runs at once without the module migrations' lock | `two_runs_at_once_apply_each_migration_once` |
| 21 | a module named core taken for one | `mod_001_a_name_claimed_twice_is_refused_naming_both` |
| 22 | the personal-read log skipped for the job | `mod_006_a_consumer_s_personal_read_is_logged_as_the_job` |

Breaks 16–18 come from the answers to the handover (3, 8, and the limits found on the way), 19–21 from the early
review (the cursor past the newest event; two migrate runs; a module named `core`), 22 from answer 8's test. Break 1
first hung the run (Found on the way, 12): every wait in the module tests is now bounded at 30 s.

**Breaks of earlier tasks moved.** T2c rewrote lines that earlier breaks name (24 re-pointings, 23 faults): the catalogue per gate
(`self.catalogue()`), the kinds of job as words, the import kinds as values, and the section definitions moved to
`ledger-gate/src/packs.rs`. Each is re-pointed in its own script to the same fault on the new line (M1 T5, M4 T1,
M4 T4, M6 T1 two, M6 T2, M7 T1, T5f, T6b three, T6c three, T6d, T7a two, T7b, fix-night four, PCK, T8b-1); five now
name `packs.rs`, added to their scripts' files. `verification/M8/T2c-moved-mutations.sh` runs those 23 (M4 T1's is
M1 T5's) with the tests each own script runs (`evidence/T2c-moved-mutations.red.log`): **caught 23, missed 0.** `scripts/check-break-anchors`: 1809, each found on exactly one line.

## Found on the way

1. **A daily limit on a module's group never counted that module's commands.** `keep_limits` was handed the free
   `group_of`, which knows the core's catalogue only, so a module's command fell in the group "unlisted". The gate now
   hands it its own catalogue's groups. Test `a_limit_on_a_module_s_group_counts_its_commands`; a break.
2. **No event holds a personal value** (M2: the event keeps the party's id, not the phone; M5: a personal field's
   value is kept apart and stripped from the event). So `event.list` has nothing personal to log, and a feed consumer
   that needs a person's details reads the record, which logs the read as any personal read is.
3. **The registry version stays `m8.4`.** The core's catalogue does not change in T2c (no command, no input; its
   digest is the same), and the pairing test's rule moves the version only then. The composite string is already a
   new value for a client. Section 17.3 and decision 4 corrected.
4. **A cross-module section reference is refused at wiring** (`Modules::new`), not by each plan: only a module's own
   definition can make one. 17.3 corrected.
5. **A module's job rights need the role `job`**, which `business_ships_access_roles` makes. The test module grants
   them from a trigger on `control.role` (code `job`) and a backfill, so no trigger order on `foundation.business`
   matters; task 4's design says stock does the same.
6. **The free `registry()`, `catalogue()` and `group_of()` stay**, as the core's only, with a note saying so. Nothing
   in the product reads them: `tql` makes no check offline (it builds every command from the service's
   `/v1/commands`, the wired gate's registry), and the installer's plans take `gate.registry()`, the gate's own.
   Tests read them: ledgerd's MCP tool-name test (`mcp.rs`, lines 315 and 339) and the services' plan tests. `tql`'s
   own tests serve a hand-written registry of their own (`crates/tql/tests/tql.rs`), not the free one. Task 4's
   follow-up runs the MCP tool-name test over the wired catalogue and adds a `tql stock receive` test.
7. **The core section `subjects` waits for task 4**: no module has a view yet (17.2.4).
8. **`group_of`'s doc comment had drifted onto `offset_text`**; it is back on `group_of`.
9. **"Outside an event" is not a null event.** `kernel.current_event_id()` never answers null: it makes the
   transaction's event id when none is set, and the command's `append_event` uses it at the end. So a task opened
   outside a command gets an id no event will have, and fails only at commit, by its deferred foreign key, in the
   database's words. Nothing in the transaction said whether a command was running (reads set the same settings), so
   the gate now names the command (`ledger.command`) before the handler, and `open_task` refuses in words without it.
10. **The feed has no gaps because of the business's lock.** `kernel.append_event` (its latest form, 0059) takes the
    business's advisory lock before it numbers an event and holds it to commit, so events commit in number order and
    a reader by number never passes one still to commit. Written in 17.2.3 and above `FeedJob`, so the lock is not
    taken away unknowingly.
11. **A pack's upgrade takes the pack's row `for update` too** (`control.begin_pack`, 0040, before it moves the pack
    to `upgrading`), so an upgrade of a module's domain pack also waits for the module's commands under way. MOD-003
    does not need it: an upgrade keeps the module installed.
12. **A test that waited for ever.** Under break 1 (the catalogue left static) `alpha.wait` is refused at once, and the
    MOD-003 test's poll for its handler to begin never ended: the first run of the breaks hung for hours, holding the
    machine's build lock. Every wait in the module tests now has a bound: 30 s (a `tokio` timeout naming what it
    waited for; `lock_timeout` on the kernel tests' transactions, advisory locks too), and the poll fails at once if
    the command ended without beginning. A break fails a test; it does not hang it.
13. **The new tests' first runs found three faults in the tests, none in the code.** The kernel tests' `call` bound
    JSON's null as a `jsonb` value, not SQL's null, so the "no subject key" cases were not; refused transactions kept
    alive by shadowing used up the pool; and the service's door list (`holds.rs`, the functions `ledger_app` may
    call) lacked 0060's four (`feed_cursor_of`, `module_pack_held`, `move_feed_cursor`, `open_task`), which is the
    contract working as meant.
14. **Answer 8's test as first asked cannot exist, so its reason is tested.** A consumer's read of the feed logs no
    personal read because no event holds a personal value: M2's redaction keeps them out of events, and M5's field
    classes keep them in the record's own columns, read only by a holder of the class. MOD-005 keeps that true (it
    fails if a change ever puts one in an event); MOD-006 is the substitute: the consumer follows the event to its
    party by `record.get`, as the job, and the read is logged as the job's. The access log keeps the actor, not the
    module: the job's reads are all the job's. Break 22 skips the log for the job.
15. **Three lints the first whole check found** (the code had been built and tested, not linted): a function type
    named (`CheckAgainst`, `handlers/mod.rs`), `contains` for a hand-written search (`plan.rs`), and the module lists
    whose every push is under its own feature (DEP-003) allowed `vec_init_then_push`, saying why. No behaviour
    changes; every break anchor still holds (1809).

## Open

- The shells register task kinds only (stock `reorder`, customers `contact`); the import kind `customers` and the job
  `stock.low` come with tasks 6 and 4, with their code. The domain packs require no core pack (there is none).
- `subjects` (`subject.install`) is task 4's (17.2.4). tql makes no offline check (it builds commands from the
  service's registry); task 4 adds a `tql stock receive` test and runs the MCP tool-name test over the wired catalogue
  (T4 design, 18.2.12).
- Rebased on main after T2b's merge (c44e976): T2b's tree is this branch's old base, so the code and every run above
  stand; only the M8 manifest was shared, and it is regenerated from the evidence.
