# M6 Foundation exit: detailed design and task plan

| | |
|---|---|
| Milestone | M6 Foundation exit (`DEV-PLAN.md`, section 4): work packages P0-11 (jobs), the rest of P0-03 (both worlds over weeks), P0-12 (the exit of phase 0) |
| Builds on | M5 (`m5-dictionary-rules-calculations.md`, `../../verification/M5/SUMMARY.md`) |
| Re-read for this design | `../PRD.md` (section 8, non-functional requirements; F-CM-3, F-CM-4, F-ID-1, F-HI-1, F-HI-3, F-VE-1), `../ARCHITECTURE.md` (section 14, security), `phase-0-foundation.md` (sections 12 to 16), `test-cases/phase-0-foundation.md` (section 8) |
| Decision record | `../decisions/0010-jobs-and-the-foundation-release.md` (written with this design) |
| Estimate | 10 working days in the plan; the pace of M1 to M5 says less (`../../verification/M5/SUMMARY.md`, "The pace") |
| Status | Design, written before the first test of M6 (5 December 2026). Each task's detail is added here before its tests ("Task N in detail") |

## 1. What M6 is for

M1 to M5 built the foundation piece by piece, each piece proved on its own and through `tql`. M6 proves the
foundation as a whole, and makes it safe to hand to someone else:

- **The jobs** (P0-11). Work nobody asks for by a command, done on time by the service itself, each as the actor `job`:
  - holds and requests past their time expire;
  - follow-ups and rechecks run;
  - **new:** every night, the balances are reconciled with the entries they summarise;
  - **new:** every night, the hash chain is verified and its latest hash recorded.

  A job run by a worker that dies is run again by another, and its effect happens once.
- **Both worlds over weeks** (the rest of P0-03). The shop and the office are each run for four weeks through `tql`,
  and compared with their answer keys at **every day end**, not only at the last. The office also runs for a year
  that holds a promotion and a corrected join date.
- **The exit of phase 0** (P0-12):
  - attempts to get round the gate, each refused;
  - the budgets of `phase-0-foundation.md` section 13, measured;
  - a backup restored and verified;
  - the service killed and restarted mid-run;
  - the operator notes;
  - the plan from M7 on, re-estimated in calendar time.
- **The repository opens.** The founder decided on 30 November that the repository becomes public at M6. Before it
  does, a release gate of its own:
  - the whole history scanned for secrets and private information;
  - the files a public project needs;
  - the trademark check of the name the PRD asks for before any public use (`../PRD.md`, section 12 and open
    decision 4). The name goes public with the repository.

  Making it public is an outward step, so it waits for the founder's go, given at the time.

**Exit test.** Through `tql` and the real service:
- a tampered balance is found and raised as a task, and clean data writes nothing (JOB-001, JOB-005);
- holds and requests past their time expire as events of the job (JOB-002, JOB-006);
- the nightly verification records the latest hash (JOB-003);
- a job whose worker is killed is run by another, once (JOB-004);
- the attempts to get round the gate are refused (BYP-001 to BYP-007);
- a backup restores to a database whose chain verifies and whose balances are equal (OPS-001);
- the budgets are measured and reported against their targets (OPS-002);
- the operations cases hold (OPS-003 to OPS-007);
- the shop's four weeks equal the answer key at every day end; the same seed gives the same tables, and the same file
  applied twice changes nothing (W1-010 to W1-012);
- the office's four weeks and its year equal its answer key (W2-010, W2-011);
- every foreign key points to its own schema or a lower one (DEP-002).

Every earlier case still passes.

**Checkpoint for the founder.** A hand-check sheet (`verification/M6/HAND-CHECK.md`), rehearsed as written:
- tamper with a balance, run the job, and see the task;
- kill the service mid-run and see the run finish;
- restore last night's backup and verify it;
- read the budgets.

Then the founder's go for the repository to become public.

## 2. Requirements this milestone serves

| Requirement | What M6 builds or proves | Cases |
|---|---|---|
| PRD 8, Correctness: "a daily job proves that derived figures equal the entries" | Nightly reconciliation of every balance with its entries; a difference raises a task | JOB-001, JOB-005 |
| F-ID-1 Every actor has an identity | Every write of a job names the actor `job` | JOB-006 |
| F-HI-1 Nothing changed in place; PRD 8, Auditability | Nightly verification of the hash chain, its latest hash recorded; a tampered row found | JOB-003, JOB-001 |
| F-CM-3 A key; a repeat changes nothing | A killed worker's job run again, once; 100 keys sent ten times each, at once; a command file applied twice | JOB-004, BYP-003, W1-012 |
| F-CM-4 In full or not at all | The service killed three times mid-run; nothing half-written | OPS-006 |
| PRD 8, Security: "no write can bypass the invariants, even from the service itself" | SQL as the service; forged headers; two events in one transaction; injection; the posting function called directly; inputs too large | BYP-001 to BYP-007 |
| F-HI-3 Erasure | The logs of a whole run hold no fixture phone number or credential | OPS-004 |
| PRD 8, Reliability: "backup and restore, documented and tested" | A backup restored in a clean database, its chain verified, its balances equal | OPS-001 |
| PRD 8, Performance | The budgets of `phase-0-foundation.md` section 13, measured with a busy-shop profile on a capped machine | OPS-002 |
| `phase-0-foundation.md` section 15, operations | The schema version checked at start; a wrong address stops with a clear error; health and status | OPS-003, OPS-005, OPS-007 |
| F-VE-1 The simulator | Both worlds over four weeks, checked at every day end; the office over a year | W1-010, W1-011, W2-010, W2-011 |
| F-MD-5 Roles and item kinds are data | The office runs with no change to the kernel | W2-010 |
| `DEPENDENCIES.md` | Foreign keys point to their own schema or a lower one | DEP-002 |
| PRD 8, Openness: Apache-2.0 | The release gate: history scan, licence, public files | Section 11 |

## 3. What already exists, and what M6 adds

M6 starts from more than a blank page. The table separates what is built and proved from what this milestone adds,
so that no task rebuilds what passes.

| Part | Built in | State at the start of M6 | M6 adds |
|---|---|---|---|
| A job loop in `ledgerd serve` | M2 task 4; M4 task 6; M5 tasks 7 and 9 | Every 15 s: holds past their time voided as `hold.void` by `job`; requests past their time expired; follow-ups run once by key; rechecks due per command | One record of each job's runs (kind, worker, start, end, outcome); one worker at a time per kind; the nightly kinds; a dead worker's job taken over |
| Idempotent effects | M1, M2 (keys); M5 task 7 (a follow-up's key) | Each expiry and follow-up is a command with a key, so a second run of the same work changes nothing | A test that kills a worker mid-job and proves it (JOB-004) |
| `audit verify` | M2 task 6; M5 task 1b (the algorithm per row) | Verifies the chain on demand | Run nightly by the job; the latest verified hash recorded; a break raises a task |
| Balances | M2 | Kept by the kernel with each entry | Reconciliation: each balance recomputed from its entries; a difference raises a task and writes nothing else |
| The service's role | M1 task 3 | Cannot write kernel tables (BYP-001, `schema.rs`) | The rest of the bypass cases |
| The crate graph and the seams | M1 (DEP-001); M1, M3 (EXT-001) | Checked in `scripts/check` | DEP-002, the schema order of foreign keys |
| The worlds | M1 to M5 task 10 | The shop's and the office's 28 days through `tql`, compared at the end | A comparison at every day end; the office's leave as holds and posts, its hours; a year |
| Limits on expressions | M5 task 3 | Size and step limits | Limits on a request's body and nesting (BYP-007), if the service lacks them |

## 4. Architecture: where the jobs live

No new crate. The jobs are the gate's work, run by `ledgerd`.

| Piece | Crate | Why there |
|---|---|---|
| The job kinds and what each does | `ledger-gate`, a new module `jobs` | Every write of a job is a command through the gate, judged as any other, with the actor `job` (F-ID-1). The gate already holds `expire_due` and `follow_up_due`; they move into the module unchanged in effect |
| The worker: when a kind is due, one at a time, recording each run | `ledgerd` (`serve.rs`, the loop it has) | The worker is the service's own clock; `tql` and the tests can also start a run with the command `job.run` |
| Reconciliation and the chain's checkpoint | Migrations (`kernel.reconcile`, `kernel.verify_chain`, which exists) | The figures are recomputed where they live, in one statement, at the database's own isolation |
| `tql job run`, `tql job list` | `tql` | Through the catalogue, as every command |

The dependency rule holds: `ledger-gate` does not depend on `ledger-expr` for any of this, and `ledgerd` reaches the
database only through the gate's pool.

## 5. Data design

### 5.1 Entity relationships

```mermaid
erDiagram
  BUSINESS ||--o{ JOB_RUN : "runs of"
  JOB_RUN }o--|| JOB_KIND : "of kind"
  JOB_RUN ||--o{ EVENT : "wrote (by actor job)"
  JOB_RUN ||--o| TASK : "raised"
  EVENT ||--o| CHAIN_CHECKPOINT : "the latest verified"
  BALANCE }o--o{ ENTRY_LINE : "summarises (posted)"
  JOB_RUN {
    uuid business_id
    uuid id
    text kind
    text worker
    timestamptz started_at
    timestamptz finished_at
    text status
    jsonb outcome
  }
  CHAIN_CHECKPOINT {
    uuid business_id
    bigint seq
    text hash
    text hash_alg
    timestamptz verified_at
  }
```

### 5.2 Tables, keys and constraints

| Table | What | Keys and constraints |
|---|---|---|
| `control.job_run` (new) | One row per run of a job: its kind, the worker (host and process id), start, end, status (`running`, `done`, `failed`, `abandoned`) and an outcome (counts, the task raised, the error) | Primary key (`business_id`, `id`); `kind` in the catalogue of kinds; a run `running` has no end. It is the service's bookkeeping, not business data: `ledger_app` writes it directly, and it is not in the chain |
| `control.task` (exists) | Gains two kinds: `reconcile` (a balance that differs from its entries) and `chain` (a break in the hash chain) | The `kind` check is widened; a task is still created by an event and closed by `task.close` |
| The checkpoint | NOT a table. The nightly verification writes an event `audit.checkpoint` by `job`, whose payload holds the last sequence number and hash verified. The next night verifies from there and the whole chain once a week | So the record of the verification is itself in the chain, and cannot be rewritten without breaking it |

**Why the checkpoint is an event and not a row:** a row could be edited by someone who can edit rows. An event
cannot be edited without the chain showing it (F-HI-1). The price is one event a night, which is nothing.

### 5.3 The kinds

| Kind | When | What it does | Writes |
|---|---|---|---|
| `expire` | Every tick (15 s) | Holds past their time are voided; requests past their time expire (M2 task 4, M4 task 6) | One command each, keyed by the hold or the request |
| `follow-up` | Every tick | Due follow-ups and rechecks run, each once (M5 tasks 7 and 9) | One command each, keyed by the follow-up |
| `reconcile` | Nightly, 02:00 business time | Every balance is recomputed from its posted entry lines; balances with no lines and lines with no balance are found too | Nothing when all agree (JOB-005); else one command `reconcile.report` by `job`, raising one task per difference (JOB-001) |
| `verify` | Nightly, 02:30 business time | `kernel.verify_chain` from the last checkpoint; the whole chain on Sundays | One `audit.checkpoint` event (JOB-003); on a break, a `chain` task as well |

A kind is due when it has no run since its time today in the business time zone (the nightly ones), or at every tick
(the others). A run `running` for longer than its limit (the statement limit times ten) is marked `abandoned` by the
next worker that takes the kind.

## 6. Service layer

### 6.1 One worker at a time per kind

A worker takes a kind with `pg_try_advisory_lock(<the business>, <the kind>)` on a connection it holds for the
whole run. The lock belongs to the database session:
- if the worker's process dies, its connection closes, the server ends the session, and the lock is free;
- a second worker that asks while the first runs gets `false` and moves on;
- no lease table, no clock to trust, no lock to clean up.

**The effect happens once,** whoever runs it and however often:
- every write of a job is a command with an idempotency key made from what it acts on (`expire:<hold>`,
  `follow-up:<key>`, `reconcile:<business date>`, `checkpoint:<business date>`);
- a second run of the same work replays the recorded result and writes nothing new (EVT-002);
- a run killed halfway leaves the commands it finished, and the next run does the rest.

That is JOB-004.

**A hung worker,** alive but stuck, is bounded by the statement limit the gate already sets on every transaction
(M4 task 7). Task 1 adds `idle_in_transaction_session_timeout` on the worker's session, so a transaction left open is ended too.

### 6.2 Reconciliation

`kernel.reconcile(b uuid) returns jsonb`, one read-only statement at REPEATABLE READ, so the balances and the lines are
seen at one moment:
- for each (account, variant or currency), the sum of posted lines' quantity or amount against the balance row;
- rows on one side with no partner on the other;
- the answer: a list of differences, each with the account's code, the item or currency, the balance, the sum, and
  the event that last touched the balance.

An empty list means nothing is written. A non-empty one goes to the command `reconcile.report` (built-in, run only by
`job`), whose event names the differences and opens one task each. A difference is never "fixed" by the job:
it is a fact for a person, because the only way a balance can differ is a write that went round the kernel.

### 6.3 The nightly verification

`kernel.verify_chain` exists. The job calls it from the last checkpoint's sequence, and the whole chain on Sundays.
It then writes `audit.checkpoint` with the last sequence number, the hash and the algorithm. A break writes the
checkpoint up to the last good event, and raises a `chain` task naming the first bad sequence number. The command
`audit.verify` for a person is unchanged.

### 6.4 Transactions and failures

| Failure | What happens |
|---|---|
| The worker dies mid-run | Its lock is freed with its session; the run row stays `running` until the next worker marks it `abandoned` and runs the kind again; keyed commands make the second run finish the work once (JOB-004) |
| A job's command is refused by the gate | It is recorded as a refusal (as any command); for a follow-up a task is raised (M5 task 7); the run goes on with the next item |
| The database is down | The run fails, its row says why, and the next tick tries again; no endless fast retry: the tick is the pace |
| Two `ledgerd` on one database | Each kind runs on one of them at a time (the lock); both serve commands |

## 7. Sequences

### 7.1 The nightly reconciliation finds a tampered balance

```mermaid
sequenceDiagram
  participant W as ledgerd worker
  participant G as gate
  participant DB as PostgreSQL
  participant P as a person (tql)
  W->>DB: pg_try_advisory_lock(business, 'reconcile')
  DB-->>W: true
  W->>DB: insert job_run (running)
  W->>DB: kernel.reconcile(business)
  DB-->>W: [ {account CASH-BUGIS, SGD, balance 10500, lines 10000} ]
  W->>G: reconcile.report, key reconcile:2026-12-20, actor job
  G->>DB: event + task (kind reconcile)
  W->>DB: update job_run (done, 1 difference, task id)
  W->>DB: pg_advisory_unlock
  P->>G: tql task list
  G-->>P: "CASH-BUGIS SGD: the balance says 105.00, its entries 100.00"
```

### 7.2 A worker killed mid-run

```mermaid
sequenceDiagram
  participant A as worker A
  participant B as worker B
  participant DB as PostgreSQL
  A->>DB: lock 'expire' (true); job_run 1 running
  A->>DB: hold.void key expire:H1 (recorded)
  Note over A: killed
  DB-->>DB: A's session ends; the lock is free
  B->>DB: lock 'expire' (true)
  B->>DB: job_run 1 -> abandoned; job_run 2 running
  B->>DB: hold.void key expire:H1 (replay: nothing new)
  B->>DB: hold.void key expire:H2 (recorded)
  B->>DB: job_run 2 done
```

## 8. States

### 8.1 A run of a job

```mermaid
stateDiagram-v2
  [*] --> running: a worker takes the kind
  running --> done: every item handled
  running --> failed: the database or the gate failed the run
  running --> abandoned: the next worker finds it past its limit
  done --> [*]
  failed --> [*]
  abandoned --> [*]
```

### 8.2 A task of the jobs

Same as M5's task (`m5-dictionary-rules-calculations.md`, 8.4): `open`, then `closed` by a person with `task.close`
and a note. A `reconcile` task is closed when someone has found why the balance differed. The job does not close it;
the next night raises a new task only for a difference not already open.

## 9. The attempts to get round the gate (bypass)

Each case is an attack a careless or hostile caller could try. Most are already refused by what M1 to M5 built; M6
proves it with a test each, and adds what is missing.

| Case | The attempt | Why it fails | M6 adds |
|---|---|---|---|
| BYP-001 | SQL as the service's role writes a kernel table | `ledger_app` has no write grant on any kernel table (M1 task 3) | Nothing: the test exists (`schema.rs`) |
| BYP-002 | A request claims another actor in a header (`X-Ledger-Actor`, `On-Behalf-Of`, a second `Authorization`) | The actor comes from the bearer credential only (`signed_in`); no other header is read | A test: staff's credential plus a header naming the owner. The event names staff, and staff's refusals still apply |
| BYP-002 | One transaction writes two events | `kernel.append_event` refuses the second (`event.one-per-transaction`, M4 task 5) | A test as `ledger_app` |
| BYP-003 | The same 100 keys sent ten times each, at once | The key is unique per business; a repeat replays the first answer | A test through `ledgerd`: 1,000 requests from 50 tasks; 100 events, each key once, every answer for a key equal |
| BYP-005 | SQL text in a custom field's value, in a rule's condition, in a `tql` argument | Inputs are bound parameters; a condition is parsed by our grammar, never handed to SQL | A test: each is stored as text or refused by the parser; the kernel's tables and counts are unchanged |
| BYP-006 | The service's role calls `kernel.post_entry` directly with an unbalanced entry | The function checks the balance itself; the constraint triggers check it again | A test as `ledger_app` |
| BYP-007 | A body beyond the size limit; JSON nested a thousand deep | Today axum refuses a body over 2 MB with its own plain-text 413, which `tql` reports as a failure, not exit 4; `serde_json` stops at 128 levels | **A limit of our own:** 1 MiB, refused as `invalid` (exit 4) in our answer shape. Nesting refused as `invalid`. A test that the service answers the next request |

## 10. Operations, the budgets and the worlds

### 10.1 At start and at rest

| Case | What happens now | M6 makes it |
|---|---|---|
| OPS-003, a newer schema | `ledgerd serve` does not look at the schema version | `serve` reads `_sqlx_migrations` and compares it with the migrations it carries. **Newer:** it refuses to start, naming both versions. **Older:** it refuses too, and says to run `ledgerd migrate`. `ledgerd migrate` moves an older database forward once (a second run applies nothing) and refuses a newer one. `serve` runs as `ledger_app`, which cannot migrate: migrating stays a step of the owner's role (decision 0010) |
| OPS-005, health | `GET /v1/health` answers service and database; `tql status` exists (M4 task 8) | A test of both, and `tql status` gains the last job runs and the last checkpoint |
| OPS-007, a wrong address | `connect` gives up after ten seconds with the address and the reason, without the password | A test: a closed port and an unknown host each stop within 15 s with a clear message and exit 1 |
| OPS-004, logs | Logs carry correlation ids and command names | A test: both worlds run in full with the service's output captured. Searched for every fixture phone number, name and credential: none found |

### 10.2 The backup and restore drill (OPS-001)

- **Back up:** `scripts/backup`, as `ledger_owner`, runs `pg_dump --format=custom` of the business database to a file,
  then writes its SHA-256 beside it.
- **Restore on a clean machine:** `scripts/restore` starts a NEW PostgreSQL container with an empty data folder (the
  stand-in for a clean machine; the report says so), restores the file, and runs `ledgerd serve` against it.
- **Checks after the restore:**
  - `audit.verify` passes over the whole chain;
  - `kernel.reconcile` finds nothing;
  - a digest of every balance and every document equals the digest taken before the backup;
  - a new command is accepted, and its event follows the last one.
- **Not drilled:** continuous archiving of the write-ahead log. The operator notes say how to set it up, and that the
  drill covers the nightly dump only.

### 10.3 The hard stop (OPS-006)

A world's command file is applied through `tql apply`. The service is killed (`SIGKILL`) three times at random
points, and restarted each time; `tql apply` is run again after each. The keys make every finished command a replay.
At the end:
- the record equals the answer key;
- the chain verifies;
- reconciliation finds nothing;
- no command is recorded twice.

### 10.4 The budgets (OPS-002)

**The busy-shop profile** is a simulator world, `shop-busy`. It follows the PRD's performance line:
- 20,000 item variants;
- 500 sales a day;
- the shop's other movements in proportion.

It is generated by the simulator, not hand-written.

**The machine** is the shared development machine, capped to stand in for a small one: PostgreSQL in a container with 2
CPUs and 2 GB, `ledgerd` in a scope with 2 CPUs and 1 GB. The report states the machine and the caps; the figures are
indicative, not a benchmark of the hardware.

| Budget | How it is measured |
|---|---|
| A command under 300 ms at the 95th percentile | 5,000 sales through `ledgerd` one after another, a release build, each timed at the client |
| At least 50 commands a second | The same sales from 16 concurrent clients for 60 s; commands recorded per second |
| A read "as of" under 200 ms | 1,000 reads of a balance and of a party as of random dates in the year |
| One year's chain verified under 2 minutes | A year of `shop-busy` (about 200,000 events), then `audit.verify` timed |
| The service under 300 MB | The peak resident memory of `ledgerd` during the concurrent run |

**Each figure is recorded, met or not** (the case says so). A budget missed is reported with what limits it, and goes to
the re-estimate, not hidden.

### 10.5 The worlds over weeks

- **Every day end (W1-010, W2-010).** The replay stops after the last command of each business day. It compares the
  service's balances (every account, by variant and currency, through the read `balance.list`) with the answer key's
  state at that day end. The first day that differs is named, with the account and the two figures.
- **The same seed twice (W1-011).** Two fresh databases, the same seed. A content digest of the tables must be equal:
  every row by its natural key (codes, document numbers, sequence numbers), without its generated ids and times.
- **The same file twice (W1-012).** The command file of W1-010 applied again to the same database: every command a
  replay, the content digest unchanged.
- **The office (W2-010, W2-011).**
  - Leave is taken as a hold when it is asked for, then posted when it is taken, as the design of phase 0 has it.
  - Hours are quantity journals on an hours account.
  - The year holds a promotion in July and a corrected join date.
  - The leave balances equal the answer key at each month end and at the year's end, with no change to the kernel.

## 11. The release gate: the repository opens

The founder decided on 30 November that the repository becomes public at M6. Before it does:

| Check | How |
|---|---|
| No secret anywhere in the history | `scripts/scan-history` reads every commit's patch and fails on:<br>• key and token shapes (cloud keys, GitHub and model tokens, private key blocks, bearer strings of the credential format);<br>• the guard-deny list;<br>• private paths;<br>• e-mail addresses other than the project's;<br>• phone numbers outside the fixtures' made-up ranges. |
| No private information | The same scan, for the names of people and teams that are not public, and the shared machine's paths and names |
| The files a public project needs | The licence (Apache-2.0, present); a README for a stranger; CONTRIBUTING (the rules of the build, the one door, how to run the check); SECURITY (how to report a problem privately); a code of conduct; issue and pull request templates |
| The PRD's status line | Still "Draft v0.1 ... No code exists yet": made true |
| The name | A trademark search on the name, for the founder's decision (PRD, section 12, and open decision 4) |
| Protection of `main` | A pull request, the check passing, no force-push, set in GitHub |

**Making the repository public is the founder's go,** given when the gate is green, never assumed from the earlier
decision.

## 12. Tasks

Each task: its detail written into this design ("Task N in detail") before its tests; the tests red; the code; green;
its breaks; a verification report; one pull request. The build folder is cleaned after each task. Break runs use
`CARGO_INCREMENTAL=0`, and builds wait while the shared machine's disk is under 65 GB.

| Task | What | Cases |
|---|---|---|
| T0 | This design and decision 0010 | |
| T1 | The job table and the worker: one worker at a time per kind; the existing loops as kinds; a killed worker's job taken over, its effect once | JOB-002, JOB-004, JOB-006 |
| T2 | Reconciliation and the nightly verification; a difference or a break raises a task | JOB-001, JOB-003, JOB-005 |
| T3 | The bypass cases, with a body size and nesting limit if missing | BYP-002 to BYP-007 |
| T4 | Operations at start and at rest: the schema version, a wrong address, health and status, logs without secrets | OPS-003, OPS-004, OPS-005, OPS-007 |
| T5 | The backup and restore drill; the hard stop | OPS-001, OPS-006 |
| T6 | The replay checks every day end; the shop's four weeks, the same seed twice, the same file twice | W1-010, W1-011, W1-012 |
| T7 | The office's four weeks (leave as holds and posts, hours) and its year (a promotion, a corrected join date) | W2-010, W2-011 |
| T8 | The busy-shop profile and the budgets, measured on a capped machine | OPS-002 |
| T9 | DEP-002 (planned from M2 in `DEV-PLAN.md` section 9, never built: found on re-reading the plan, 5 December); the operator notes; the release gate (history scan, licence and public files, the PRD's stale status line); the name's trademark search, for the founder's decision | DEP-002 |
| T10 | Exit: the summary, the hand check rehearsed, the re-estimate of M7 onward; then the founder's go to make the repository public | |

## Task 1 in detail: the job table and the worker

Written before the tests of task 1 (5 December 2026).

**Migration 0031 (`0031_jobs.sql`):**
- `control.job_run` as in section 5.2: kind in (`expire`, `follow-up`). Task 2 widens it with `reconcile` and `verify`.
- Status in (`running`, `done`, `failed`, `abandoned`); a `running` row has no `finished_at`, and the others have one.
- No direct grant: as every control table, `ledger_app` reaches it only through security-definer functions scoped by
  `foundation.current_business()`. They are `control.job_begin(kind, worker)` (abandons this kind's `running` rows, inserts
  the new run, returns its id), `control.job_end(run, status, outcome)` and `control.job_runs(most)`.

**The gate (`ledger-gate`, module `jobs`):**
- `pub enum JobKind { Expire, FollowUp }`, with `as_str()` and `parse()`.
- `Gate::run_job(kind, worker) -> Result<JobRun, ErrorBody>`. `JobRun` is `Busy` (another worker holds the kind) or
  `Ran { id, outcome }`. The steps:
  1. Take one connection of its own from the pool. On it, `pg_try_advisory_lock` on a key made from the business and the
     kind (`hashtextextended('ledger-job:' || business || ':' || kind, 0)`). `false`: release the connection; `Busy`.
  2. **Every `running` row of this kind is from a dead worker:** this worker holds the kind's lock, so no other runs it.
     Each is marked `abandoned`, with `finished_at` now. No time limit is needed for that.
  3. Insert this run as `running`, with the worker's name (`ledgerd:<process id>`).
  4. Do the kind's work: `expire_due` or `follow_up_due`, unchanged. Every write is a command of `job` with its key.
  5. Mark the run `done` with `{"count": n}`, or `failed` with the error's words.
  6. `pg_advisory_unlock`. If the unlock fails, the connection is detached and closed, so the lock cannot outlive it.
- The worker's connection sets `idle_in_transaction_session_timeout` to ten times the statement limit.

**The fault point `job.after-one`** (a build with `fault-points` only): the run stops the process with
`std::process::abort()` after the first item of the kind's work, leaving its row `running` and its lock held by a
session that dies with the process. JOB-004's test uses it.

**`ledgerd`:**
- **The loop in `serve` calls `run_job` for each kind at every tick,** in place of calling `expire_due` and `follow_up_due`
  directly. `Busy` is silent. A run that did something is logged with its kind and count.
- **`ledgerd job run <kind>`,** a subcommand for the operator. It signs in as `ledger_app` as `serve` does, runs one kind
  once and prints the run as JSON: `{"kind", "status", "outcome"}`, or `{"status": "busy"}`, exit 0. An unknown kind
  exits 2 with the kinds named.

  This refines section 4: running a job is an operator's act on the service, not a command of the business, so it is a
  `ledgerd` subcommand, not a `tql` command (a command would write an event for something that is not a business fact).
  `tql status` shows the last runs in task 4.

**Tests (`crates/ledgerd/tests/jobs.rs`), written first:**

| Test | Case | What it proves |
|---|---|---|
| `held_commands_and_holds_past_their_time_expire_as_events_of_the_job` | JOB-002, JOB-006 | A hold and a held journal, both past their time; `ledgerd job run expire`. Each is closed by an event whose actor is `job`; the run row is `done` with a count of 2 |
| `a_second_worker_finds_the_kind_busy` | One at a time | A test holds the kind's advisory lock from its own connection; `ledgerd job run expire` prints `busy` and writes no run row |
| `a_killed_worker_s_job_is_run_by_another_once` | JOB-004 | Two holds past their time. A fault-points `ledgerd job run expire` with `job.after-one` aborts after voiding the first: its row stays `running`. A normal `ledgerd job run expire` then marks it `abandoned`, voids the second, and replays the first. Exactly one `hold.void` event per hold |
| `every_write_of_a_job_names_the_job` | JOB-006 | After a run of each kind with work, every event whose source is a job, and every event of `hold.void` by expiry, `approval.expire` and the follow-ups, has actor `job` |
| `an_unknown_kind_is_named` | | `ledgerd job run nightly` exits 2 and names `expire` and `follow-up` |

The serve loop keeps its existing proofs (M2's expiry test, M5's follow-up test), which now go through `run_job`.

**As built (task 1, 5 December 2026):** as above. Two details:
- the `job.after-one` abort is written `use std::process::abort; abort();`, so its text is not that of M4's break;
- `ledgerd job run` reads its settings as `serve` does, worded apart from `serve`'s line for the same reason.

Seven breaks, seven caught (`verification/M6/T1-jobs.md`).

## Task 2 in detail: reconciliation and the nightly verification

Written before the tests of task 2 (5 December 2026).

**Migration 0032 (`0032_nightly.sql`):**
- `control.job_run.kind` gains `reconcile` and `verify`; `control.task.kind` gains `reconcile` and `chain`.
- **`kernel.reconcile(b uuid) returns jsonb`,** stable, security definer, run at REPEATABLE READ by its caller. For each
  balance key (account, variant or currency, party) it compares two pairs of figures:
  - the posted quantity and amount with the sum of the lines of every `posted` entry;
  - the pending-out quantity and amount with the sum of the outgoing (negative) lines of every open hold (a `pending`
    entry that no entry resolves).

  A key with lines and no balance row, or a balance row with figures and no lines, is a difference too. The answer is
  a list, each item with:
  - the account's code, the SKU or the currency, and the party's code;
  - which figure differs (`posted` or `pending_out`);
  - what the balance says, and what the lines say.
- **`control.report_differences(d jsonb)`,** for the command `reconcile.report`: opens one task (kind `reconcile`) per
  difference that has no open `reconcile` task with the same subject. Its sentence names the account, the item or
  currency, and both figures. Returns the differences and the tasks opened.
- **`control.record_checkpoint(d jsonb)`,** for `audit.checkpoint`: returns what was verified (events, latest hash) and,
  on a break, opens a `chain` task naming the event where the chain breaks. Its event's inputs are the checkpoint.
- **`control.nightly_due(kind text, at_local time, now timestamptz) returns boolean`:** true when `now` is from today's
  `at_local` in the business's time zone until four hours after it, and no run of the kind ended `done` since then. A
  service down for a while at night catches up; one started in the day waits for the night. (Found by the full check:
  without the window, a service started in the day wrote last night's checkpoint into whatever it served first.)

**The gate:**
- **Two built-in commands, `reconcile.report` and `audit.checkpoint`,** run by the job only. The gate refuses them to any
  other actor with the rule `job.only` (exit 5), whatever its permissions: a person must not be able to write a
  checkpoint that says the chain was verified. The job role gets both permissions.
- **`JobKind` gains `Reconcile` and `Verify`, and `run_job` does their work:**
  - **Reconcile:** `kernel.reconcile`. An empty list writes nothing (JOB-005; the run's outcome says `{"count": 0}`).
    Otherwise `reconcile.report`, key `reconcile:<business date>:<run id>`; outcome `{"count": differences,
    "opened": tasks}`.
  - **Verify:** `kernel.verify_chain`, the whole chain every night. A change from the design's "from the last checkpoint,
    whole on Sundays": one verifier, never a second copy of it, and the budget (a year in under 2 minutes, task 8) says
    whether the whole chain fits a night. Then `audit.checkpoint`, key `checkpoint:<business date>:<run id>`, with
    `{ok, events, latest_hash}` or `{ok: false, at, problem}`; outcome the same.
- **`Gate::job_due(kind)`:** `expire` and `follow-up` are always due. `reconcile` is due at 02:00 business time and
  `verify` at 02:30, through `control.nightly_due`.

**`ledgerd`:**
- the serve loop runs a kind only when `job_due` says so;
- `ledgerd job run <kind>` runs it whatever the time, for the operator and the hand check.

**Tests (`crates/ledger-gate/tests/nightly.rs`), written first:**

| Test | Case |
|---|---|
| `job_005_clean_data_reconciles_with_nothing_written` | A shop with posted journals and an open hold: the run is done with a count of 0; no event, no task |
| `job_001_a_tampered_balance_is_found_and_raised_as_a_task` | The owner adds 5.00 to CASH's posted amount by SQL. The run finds it: an event `reconcile.report` by `job`, one task naming CASH, SGD and both figures. A second run opens no second task |
| `a_tampered_hold_and_a_missing_balance_are_found_too` | Pending-out changed on one balance, and another balance row deleted: two differences, each named |
| `job_003_the_nightly_verification_records_the_latest_hash` | The run writes `audit.checkpoint` by `job` with the number of events and the latest hash `audit.verify` gives |
| `a_broken_chain_is_recorded_and_raised_as_a_task` | An event changed by the administrator: the checkpoint says not ok, at that event, and a `chain` task opens |
| `only_the_job_writes_a_report_or_a_checkpoint` | The owner's `audit.checkpoint` and `reconcile.report` are refused, rule `job.only` |
| `a_nightly_kind_is_due_once_a_night_within_four_hours_of_its_hour` | `nightly_due` at 01:59 local: false; 02:00 and 05:59: true; 06:00: false; after a done run: false until tomorrow's 02:00 |

`ledgerd job run reconcile` and `verify` are run in the task's green log.

**As built (task 2, 5 December 2026):** as above, with these changes:
- the keys are `reconcile:<run id>` and `checkpoint:<run id>` (the run id is unique; the date added nothing);
- the figures of a difference are given as text, as the inputs of a list of records are;
- the nightly window of four hours, found by the full check.

Twelve breaks, twelve caught (`verification/M6/T2-nightly.md`).

## Task 3 in detail: the attempts to get round the gate

Written before the tests of task 3 (5 December 2026).

**What changes in the service (`serve.rs`):**
- **Two `Authorization` headers are refused** as if there were none (exit 5). Today `bearer` takes the first and ignores
  the second, so which one counts depends on the order. A request must carry exactly one.
- **The body limit is 1 MiB, refused in the service's own answer** (`invalid`, HTTP 400, exit 4 in `tql`): the body
  limit is set on the router, and the command handler takes `Result<Bytes, BytesRejection>`, so a body over the limit
  reaches it as an error it answers in its own shape. JSON nested deeper than `serde_json`'s limit (128) is already
  refused as `invalid`: a test holds it.

**Tests, written first:**

| Test | Where | Case |
|---|---|---|
| `byp_002_a_transaction_that_writes_two_events_is_refused` | `ledger-kernel/tests/functions.rs` | As the service's role, a second `kernel.append_event` in one transaction is refused (`event.one-per-transaction`); nothing is written |
| (BYP-006) | `ledger-kernel/tests/functions.rs`, `ker_003_...` | KER-003 already calls `kernel.post_entry` as the service's role with an unbalanced entry and is refused (`entry.balances`). The report names it as BYP-006 |
| `byp_005_sql_in_a_custom_field_and_a_name_is_stored_as_text` | `ledger-gate/tests/bypass.rs` | `'); drop table kernel.event; --` as a custom text field's value and as a party's name: stored and read back exactly; the events are all there |
| `byp_005_sql_in_a_rule_s_condition_is_refused_by_the_grammar_or_kept_as_a_string` | `ledger-gate/tests/bypass.rs` | A condition with `; drop table` is refused when saved (exit 4); one comparing a field with a string holding SQL is saved, judges as data, and nothing else runs |
| `byp_002_the_actor_comes_from_the_credential_only` | `ledgerd/tests/bypass.rs` | Staff's credential with `X-Ledger-Actor`, `On-Behalf-Of` and `X-Forwarded-User` naming the owner: the journal is refused (403); the party staff may add is recorded as staff's, on behalf of no one |
| `byp_002_two_credentials_in_one_request_are_refused` | `ledgerd/tests/bypass.rs` | Staff's and the owner's credentials as two `Authorization` headers, in either order: refused as unsigned; nothing written |
| `byp_003_the_same_keys_at_once_are_recorded_once` | `ledgerd/tests/bypass.rs` | 100 keys, each sent ten times, from 50 threads at once: 100 journals; every answer for a key the same document |
| `byp_005_sql_in_a_tql_argument_is_stored_as_text` | `ledgerd/tests/bypass.rs` | `tql party add --name "Robert'); DROP TABLE kernel.event;--"`: stored exactly |
| `byp_007_a_body_too_large_or_too_deep_is_invalid_and_the_service_stays_up` | `ledgerd/tests/bypass.rs` | 1 MiB + 1 byte, and a body nested 1,000 deep: each 400 with code `invalid`; then health answers |

**As built (task 3, 5 December 2026):** as above, and two faults found by BYP-003 and fixed:
- **a writing session takes the business's write lock first** (`Gate::writer`). Concurrent journals deadlocked between
  the state token's balance locks and the numbering row;
- **the loser of a race on a key answers as a replay** (`Gate::replay_of`, on the kernel's `event.key-unique`).

Five breaks, five caught (`verification/M6/T3-bypass.md`).

## Task 4 in detail: operations at start and at rest

Written before the tests of task 4 (5 December 2026).

**OPS-003, the schema at start (`ledgerd serve` and `ledgerd job run`):**
- After signing in, before listening, `foundation.schema_version()` is compared with the highest migration the program
  carries.
- **Newer:** "the database is at schema version N, newer than this program knows (M): run the release that made it,
  or a newer one". Exit 1, without listening.
- **Older:** "… older than this program needs: run `ledgerd migrate` first". Exit 1.
- **Equal:** it goes on.
- `ledgerd migrate` already moves an older database forward once (a second run applies nothing, `migrate.rs`). On a
  database newer than it knows, it must refuse in words naming both versions, not with sqlx's message.

**OPS-005, health and status:**
- `GET /v1/health` answers `{"service": "up", "database": "up"}` without a credential (exists).
- `status.get` (`tql status`) gains:
  - `last_verification`: the latest `audit.checkpoint` event (when, ok, events), read from the chain. It replaces the
    gate's memory of the last `audit.verify` answered, which a restart forgot.
  - `jobs`: the latest run of each kind (kind, status, when it ended, outcome).
  - `last_backup` stays null until task 5.

**OPS-007, a wrong address:** `connect` already gives up after ten seconds with the address and the reason, without the
password. A test holds it for a closed port and an unknown host: each stops within 15 s, exit 1, the message names the
address and no password.

**OPS-004, logs without secrets:**
- The test service can keep its output: `Service::start_logged`, with stdout and stderr to a file.
- The shop's 28 days run through `tql` against it, and a test reads the file.
- Then the office's month, for its people's details.
- **The search:** none of the fixtures' phone numbers, e-mail addresses or personal names, and none of the credentials
  issued. Only codes, ids and command names may appear.

**Tests (`crates/ledgerd/tests/operations.rs`), written first:**

| Test | Case |
|---|---|
| `ops_003_a_newer_schema_stops_the_service` | `_sqlx_migrations` gains version 9999 (as the owner): `serve` and `job run` exit 1 naming 9999 and the version they know; nothing listens |
| `ops_003_an_older_schema_stops_the_service_until_it_is_migrated` | A database migrated to version 30 only: `serve` exits 1 saying to run `ledgerd migrate`; after `migrate`, `serve` starts; a second `migrate` applies nothing |
| `ops_003_migrate_refuses_a_newer_schema_in_words` | With version 9999 applied: `ledgerd migrate` exits 1 naming both versions |
| `ops_005_health_and_status_say_how_the_service_stands` | Health without a credential: up. After `job run verify` and `job run reconcile`: `status.get` shows the checkpoint (ok, events) and a run of each kind |
| `ops_007_a_wrong_address_stops_with_a_clear_error` | A closed port; an unknown host: exit 1 within 15 s, naming the address, without the password |
| `ops_004_the_logs_of_both_worlds_hold_no_personal_data_or_credential` | Both worlds run through `tql` against a service whose output is kept; none of the fixtures' personal values nor the credentials appear |

**As built (task 4, 5 December 2026):** as above. Two additions:
- **the registry's version is `m6.4`,** held by a test that pairs it with a digest of the registry. Found: task 2 had
  added two commands without changing it.
- **`status.get`'s `last_verification` reads the latest checkpoint,** and falls back to the gate's memory before the first.

Five breaks, five caught (`verification/M6/T4-operations.md`).

## Task 5 in detail: the backup and restore drill, and the hard stop

Written before the tests of task 5 (5 December 2026).

**`scripts/backup <file>`:**
- `pg_dump --format=custom` of the business database, signed in as the schema's owner, then the file's SHA-256 beside it
  (`<file>.sha256`).
- On this machine it runs `pg_dump` inside the development database's container (`ledger-dev-db`). On a shop's machine
  the operator notes give the same command for the PostgreSQL there.
- The password comes from the settings file and is passed in the environment, never on a command line.
- **Roles are not in a dump:** they belong to the cluster. The restore makes them.

**`scripts/restore <file> <name>`:** the clean machine's stand-in.
- Checks the file against its `.sha256`.
- Starts a NEW PostgreSQL container `<name>` from the same pinned image, with an empty data folder, on a free port of
  this machine only.
- Makes the two roles with new passwords, written to `.dev/<name>.env` (readable by its owner only, ignored by git).
- Creates the database owned by `ledger_owner` and restores the file with `pg_restore --no-owner --role=ledger_owner`.
- The grants come back with the dump.
- Prints the settings file's path.
- `scripts/restore --remove <name>` stops and removes the container and its settings.

**The drill (`verification/M6/T5-restore-drill.sh`), run in the green log (OPS-001):**
1. A fresh business: the shop's first 7 days through `tql` (`ledger-sim replay`).
2. Before the backup: a digest of every balance and every document by its natural key (account code, SKU or currency,
   party code, figures; document number and status), and the last event's sequence number and hash.
3. `scripts/backup`, then `scripts/restore` into `ledger-restore-drill`.
4. `ledgerd serve` against the restored database.
5. The checks:
   - `ledgerd job run verify`: ok, and its event count is the last sequence number plus its own checkpoint;
   - `ledgerd job run reconcile`: count 0;
   - the same digest, equal;
   - one new journal through `tql`, accepted, with an event at the next sequence number.
6. `scripts/restore --remove`.

The drill is a script, not a test of the check: it starts a second database server, which `scripts/check` should not do
on every commit. Its log is the evidence.

**The hard stop (OPS-006), `crates/ledgerd/tests/hard_stop.rs`:**
- The shop's 14 days through `ledger-sim replay` against a test service.
- The service is killed with SIGKILL at three moments (after 1.0, 2.5 and 4.0 s of the run), and started again on the
  same database after each.
- The replay is run again after each kill. Every finished command is a replay by its key.
- At the end: the replay says PASSED (the record equals the answer key); `audit.verify` is ok; reconciliation finds
  nothing; no key appears on two events.
- `Service` gains `kill_now()`: SIGKILL, no clean stop.

**As built (task 5, 5 December 2026):** as above, with these changes:
- the drill also restores a damaged copy and expects it refused;
- the hard stop kills when the record reaches 20, 50 and 80 events, not at set times (the replayed part outran the
  timer);
- **a fault found by the hard stop is fixed:** a held command sent again with its key is held still, by the same
  request, where it had been answered as a conflict. The request's event now records its rule's layer.
  **Since M8 (core 0105)** that holds while the request waits. Approved and booked, the command sent again answers as done: a replay (exit 0) with
  the request, who approved it, the event and the documents it made as far as who asks reaches them, and no amount. Ended otherwise, it is
  refused (exit 2, `approval.not-pending`) and says how, and by whom.

## Task 6 in detail: the shop over four weeks, checked at every day end

Written before the tests of task 6 (5 December 2026).

**`ledger-sim`, the replay (`replay.rs`):**
- **Steps know their day:** `Step` gains `day: Option<Date>`. Set-up steps have none; a command's day is its business
  day (`zone.date_of(at)`).
- **Every day end is compared:** before a step of day D runs, every day end of the world dated before D is compared
  with the record (`balance list`): those are the days already over, including days with no command. After the last
  step, the remaining day ends are compared, the last of them as before.
- **The first day that differs is named:** "day 2026-12-03: CASH-BUGIS money SGD -: the answer key holds X, the record
  Y". Its differences are all reported, and no later day is compared (they would only repeat it). The last day's
  comparison is the one counted in `balances_compared`, as before.
- **The report says how many day ends were compared:** "… balances compared with the answer key, at N day ends".

**Tests, written first:**

| Test | Where | Case |
|---|---|---|
| `steps_carry_their_business_day` | `ledger-sim/tests/replay.rs` | Set-up steps have no day; each command's step has its business day, in order |
| `w1_010_four_weeks_of_the_shop_agree_with_the_answer_key_at_every_day_end` | `ledgerd/tests/worlds.rs` | `shop-tiny`, seed 7, 28 days through `tql`: PASSED, at 28 day ends |
| `a_day_that_differs_is_named` | `ledgerd/tests/worlds.rs` | Days 1 to 3 run, then one balance is changed by SQL, then the full run again (the first three days a replay). The first day end compared after the change, day 3's, differs, and the problem names that day and the account |
| `w1_011_the_same_seed_in_a_fresh_database_gives_the_same_tables` | `ledgerd/tests/worlds.rs` | Two fresh databases, the same 28 days: an equal content digest of the tables (every row by its natural key, without generated ids and times) |
| `w1_012_the_same_file_applied_twice_changes_nothing` | `ledgerd/tests/worlds.rs` | The 28 days as a `tql` file (`ledger-sim tql-file`) applied, then applied again: every command the second time a replay; the content digest unchanged |

**The content digest** is a SQL query in the test: an md5 over sorted rows. Rows are accounts by code; items and
variants by code and SKU; parties by code with their current version's fields; every balance by its natural key;
every document by number and status; every event by sequence number, command, key and the digest of its inputs.
Generated ids, times and hashes (which contain the times) are left out.

**Found while writing task 6's tests, and decided before the fix (5 December 2026): a refusal is kept under its key.**
- **What W1-012 found.** The shop's file applied a second time recorded two sales that had been refused the first time
  (`account.no-negative`: the shoe was out of stock that day). By the end of the month the stock had come in, so the same
  command, with the same key, was judged afresh and recorded, dated weeks in the past. F-CM-3 says a repeat changes
  nothing; it did. An operator running yesterday's import again would have backdated sales that were refused at the time.
- **The decision:**
  - a command refused by a rule or an invariant (exit 2) is kept under its key in `control.refused_key`: the command,
    the digest of its inputs, its actor and the refusal;
  - the same request again, by the same actor with the same inputs, gets the same refusal, marked as replayed, and
    nothing is judged or written;
  - other inputs, or another actor, under that key get a conflict (exit 6), as for a recorded key (EVT-003, GAT-021);
  - a corrected command takes a new key.
- **Since M8 (28 December 2026) not for a row of an import:** a platform's order was really paid on its day, whether the shelf had been filled in the books by then or not. A refused row
  is judged afresh each time its file is applied. A file of commands, which is what W1-012 is about, keeps its refusals.
- **What is not kept:**
  - a failure of the service (exit 1, retryable), which says nothing about the command;
  - an invalid request (exit 4), which never reached a judgement;
  - a refusal of permission (exit 5), so that a person may grant the permission and the same request run;
  - a dry run.
- **Migration 0033:** `control.refused_key` (business, key unique, command, inputs digest, actor, the refusal as JSON,
  when). It is written by `control.keep_refusal(jsonb)` in a transaction of its own after the command's transaction
  has rolled back, and read by `control.refusal_of(key)`. It is the service's bookkeeping, outside the chain: a refusal
  is not a fact of the business.
- **Tests, written first, in `ledger-gate/tests/keys.rs`:**
  - `a_refused_command_sent_again_is_refused_again_even_when_it_would_pass_now`: a sale refused for want of stock; the
    stock arrives; the same key and inputs get the first refusal, replayed, and nothing is written;
  - `other_inputs_or_another_actor_under_a_refused_key_conflict`;
  - `a_refusal_of_permission_is_not_kept`: forbidden, then granted, then the same key runs.

**As built (task 6, 5 December 2026):** as above, and the refusal kept under its key, decided above. Three additions:
- **a resumed run** (its first answer a replay) compares only the last day end. Found by task 5's hard stop, which runs
  the world again over its own record.
- **the test of a differing day** uses the replay's fake program, not a balance changed between two runs (which fails for
  the same reason).
- **the answer to a used key is one function** (`key_conflict`).

## Task 7 in detail: the office over four weeks and over a year

Written before the tests of task 7 (5 December 2026).

**What the office does at the start of task 7 (M5 task 10):**
- day 1 credits each person's leave by `calculation.post`;
- day 2 promotes P-MEI from July and rechecks;
- from day 2, on working days, a person may take leave (a direct journal) or work hours (a journal on HOURS);
- every third day a planted case: leave overdrawn, or hours that do not balance.

**W2-010, leave taken as holds and posts:**
- **The answer key learns holds,** in its own code, shared with nothing of the service:
  - a hold is a movement kept apart from the posted balances, under its key, with the outgoing quantity it reserves;
  - posting it moves it into the posted balances; voiding it drops it;
  - what is available is the posted balance less what open holds reserve.
- **A leave request is a hold,** made in the morning two working days before the leave: `journal post --pending` on
  LEAVE-ANNUAL for the person, keyed `<world>-<seq>`. On the day, `hold post` of that key.
- **One request in five is cancelled** the day before (`hold void`): a planted change of mind, each its own command.
- **The overdraw plant asks for one day more than is AVAILABLE,** not than is posted. The kernel refuses on what is
  available, and so does the answer key.
- **The replay** compares the posted balances at every day end, as for the shop. An open hold shows in what is
  available, which the replay does not compare: the posting that follows it does show.

**W2-011, a year in the office:**
- `office-tiny` run for 365 days (2027).
- Besides the July promotion, a planted correction of P-MEI's join date, on the first working day of March:
  `party.update joined=2024-03-15`, then `calculation.recheck`.
- **What the answer key works out, by its own `leave_days` and `prorated`:**
  - the year's entitlement with one more year of service;
  - the difference from what was credited, credited by the recheck (CAL-015).
- **The test:** the year through `tql` and the real service, PASSED at every day end, with leave balances equal to the
  answer key's at each month end.

**Tests, written first:**

| Test | Where | Case |
|---|---|---|
| `the_answer_key_keeps_a_hold_apart_until_it_is_posted` | `ledger-sim/tests/answer_key.rs` (or the world's tests) | A hold reserves and posts nothing; posting moves it; voiding drops it; available = posted - reserved |
| `leave_is_asked_for_as_a_hold_and_posted_on_the_day` | `ledger-sim/tests/m6_office.rs` | In four weeks of the office: each leave command is a pending journal two working days before, then a `hold.post` on the day, or a `hold.void` the day before |
| `an_overdraw_asks_for_more_than_is_available` | `ledger-sim/tests/m6_office.rs` | Each overdraw plant asks for available + 1 |
| `the_year_corrects_a_join_date_and_rechecks` | `ledger-sim/tests/m6_office.rs` | In a year: the correction on the first working day of March, the recheck after it, its movement the answer key's own difference |
| `w2_010_four_weeks_of_the_office_at_every_day_end` | `ledgerd/tests/office_world.rs` | Through `tql`: PASSED at every day end |
| `w2_011_a_year_in_the_office` | `ledgerd/tests/office_world.rs` | 365 days through `tql`: PASSED at every day end; the leave balances at each month end equal the answer key's |

## Task 7a in detail: a change before a scheduled version is carried into it

Written before the tests of task 7a (5 December 2026). Found by W2-011 (task 7): a year in the office, where P-MEI's
promotion from July is recorded in January, refused the correction of her day of joining in March. The kernel refused
any version that takes effect before the latest one: a party with a scheduled change could not be changed at all
until that change took effect. Decision 0011 records the choice.

**What every reader already does.** The version of a record on a date is the highest-numbered version whose start is
on or before that date. That holds for:
- the gate's reads as of a date;
- `kernel.lock_versions`;
- the calculations' parts;
- the custom values: the latest row at or below that version.

So a change can be added by APPENDING versions, without touching any reader.

**`kernel.add_version` and `kernel.add_item_version` (migration 0034), when the change takes effect before the latest
version:**
1. **Refused** if it takes effect before the record's first version: nothing was there to change.
2. **The version from the change's date:** a copy of the version in force then (the base), with the change applied.
3. **Each version that starts after the change's date, oldest first:** a new version with the same start, a copy of it
   with the change applied, except for a field that version set itself. A field was set by a version when its value
   differs from that of the version before it. So a promotion to G3 from July stays G3, and a join date corrected now
   is carried into July.
4. **The numbers rise in order of start,** so the highest-numbered version on any date is the right one. Each new
   version supersedes the one before it in number; the last is the current.

A change that takes effect at or after the latest version is unchanged: one new version, as before.

**`kernel.set_custom` and `kernel.set_custom_personal` (0034):**
- They write the custom values of EVERY version this event made, not only of the last.
- Each takes the values of the version it stands for: the highest-numbered version not made by this event that is in
  force at its start. The base for the first new version; the scheduled version for each copy.
- The change is merged over those values, except for a field the scheduled version set itself (its value differs from
  that of the version before it).

**Tests, written first (`crates/ledger-gate/tests/versions.rs`):**

| Test | Case |
|---|---|
| `a_change_before_a_scheduled_version_is_carried_into_it` | P-MEI a G2 who joined 2025-03-15. G3 scheduled from July 2027; then, now, her join date and phone corrected. As of now: G2, joined 2024, the new phone. As of July: G3, joined 2024, the new phone. Before the correction: as it was |
| `a_scheduled_version_keeps_what_it_set_itself` | G3 scheduled from July; then G1 from now: G1 until July, G3 from July |
| `a_change_before_the_record_existed_is_refused` | `effective_at` before the first version: exit 4 |
| `an_item_s_scheduled_name_keeps_a_unit_changed_before_it` | An item renamed from July; its unit changed now: from July, the new name and the new unit |
| `a_join_date_corrected_before_a_scheduled_promotion_counts_in_every_part` | The office of task 9: 2027 posted (15.0); G3 scheduled from July (recheck +1.0); the join date corrected now (recheck +1.0): the year is 17.0 |

**As built (task 7a, 5 December 2026):** as above. Two details:
- each new version is marked superseded when the next one is made (the history guard allows a mark to be set, never
  cleared);
- a change that went back writes a custom row for every version it made, an empty one included.

Five breaks, five caught; seven earlier breaks re-pointed to 0034 and their three scripts run again
(`verification/M6/T7a-versions.md`).

**As built (task 7, 5 December 2026):** as above, with these changes:
- the correction is dated at its moment of the world's time (the service's clock is not the world's);
- a world rebuilt from another's commands renames the hold keys it carries;
- the overdraw against what is available is held by W2-010 and a break, not by a test of its own.

The year found the kernel's fault fixed in task 7a. Five breaks, five caught (`verification/M6/T7-office.md`).

## Task 8 in detail: the budgets, measured

Written before task 8's measurements (5 December 2026). OPS-002 asks for each budget to be measured and recorded, met or
not.

**The machine:**
- **The shared development machine,** a 24-core Intel Core Ultra 7 270K Plus with 62 GB, capped to stand in for a small
  shop's machine:
  - **PostgreSQL:** a new container from the pinned image, 2 CPUs and 2 GB (`docker run --cpus 2 --memory 2g`), not the
    development database, so that no other test shares it;
  - **`ledgerd`:** a release build, in a `systemd-run --user --scope` with `CPUQuota=200%` and `MemoryMax=1G`.
- **The load generator** runs outside both caps.
- **The report states the machine and the caps;** the figures are indicative, not a benchmark of the hardware.
- **The machine's heat guard** (it powers off at 95 °C for five minutes) is watched during the runs; two capped CPUs
  stay far below it.

**`ledger-sim bench` (new):** a load generator speaking HTTP directly, over plain TCP from the standard library, so that the
simulator gains no dependency on the service (DEP-001). A `tql` process for each command would measure process starts,
not the service.
- **`bench setup --variants 20000`:** the busy shop:
  - 2,000 items of 10 variants each (`item.add` with its variants);
  - the shop's accounts;
  - stock for every variant;
  - 200 customers.
- **`bench latency --commands 5000`:** sales one after another (a quantity journal and a money journal, alternating),
  each timed at the client: p50, p95, p99, max.
- **`bench throughput --clients 16 --seconds 60`:** the same sales from 16 clients at once; commands recorded a second;
  refusals and errors counted.
- **`bench reads --count 1000`:**
  - `record.get` of a random party as of a random date of the year;
  - `balance.list` of a random account.

  p95 of each.
- **The chain:** a year of the busy shop is 500 sales a day for 365 days, about 182,500 commands. They are written by the
  throughput client run for as long as it takes, then `ledgerd job run verify` is timed.
- **Memory:** the peak resident memory of `ledgerd` (`VmHWM` in `/proc/<pid>/status`) after the throughput run.

**`scripts/bench`** runs it all, start to end:
1. starts the capped database server (as `scripts/restore` does, with no dump);
2. migrates it, makes the business, starts the capped service;
3. runs the steps above;
4. writes `verification/M6/evidence/T8-budgets.json` and `.log`;
5. stops and removes the server.

**What is checked by tests (`ledger-sim/tests/bench.rs`), written first:**
- **The generator's commands are well formed:** each sale balances; quantities are whole; keys never repeat.
- **The percentiles are computed right** on known samples.
- **`bench` against a tiny shop** (100 variants, 50 commands) through the real service, in the check: the report names
  every figure, and nothing is refused.

**The figures are reported against their budgets in `verification/M6/T8-budgets.md`.** A budget missed is reported with
what limits it (the write lock of task 3 is the expected limit on throughput), and goes to the re-estimate.

**As built (task 8, 5 December 2026):** as above. The busy shop is the load generator's, not a simulator world (a world
replays through `tql`, a process for each command). Two more things:
- `scripts/bench` gained `--profile` and `--keep` to find what limited the first run;
- with `--year` it times sales and reads again after the year.

Every budget is met after task 8a (`verification/M6/T8-budgets.md`).

## Task 8a in detail: what grew with the shop

Written before task 8a's tests (5 December 2026), from task 8's first capped run of the busy shop (20,000 variants).

**What the run found:**

| Budget | Measured | |
|---|---|---|
| A command, p95 | 193 ms | met |
| 50 commands a second | 12 | missed |
| A read as of a date, p95 | 11 ms | met |
| The service's memory | 192 MB | met |
| A year's chain verified | refused by the 10 s statement limit at 8,161 events | missed |

A profile (`scripts/bench --profile`) and the plans of a few sales (`auto_explain`) named four causes. Each makes a
command's work grow with the size of the shop, not with the size of the command:

1. **A journal's answer lists every balance of every account it touched,** not the balances it touched. A sale from the
   shop floor answered with all 20,000 of the floor's balances: up to 4.9 MB, stored in the event, hashed, and read
   again by every verification. `touched_balances` (gate) must read the balances of the entry's own lines.
2. **Balances are found by `is not distinct from`,** which no index serves. Every balance a sale touches is found by
   scanning all the balances of its account, three times (`write_entry`, `lock_versions`, `resolve_hold`). An index on
   `(business, account, coalesce(variant, nil), coalesce(currency, ''), coalesce(party, nil))` with predicates written
   the same way serves them. The unique key stays as it is.
3. **The state token's reads look a variant up by `x.sku = ...`.** The index is on `upper(sku)`, so it scanned every
   variant. The lookup is written as the index is: by `upper(sku)`, and the SKU exactly.
4. **`units_written` and the follow-up's search compare a column with `kernel.current_event_id()`.** That function is
   volatile (it makes the id on first use), so it is called for every row and no index serves the comparison. Every
   entry and document status the business ever made was read on every command. The call sites use
   `(select kernel.current_event_id())`, evaluated once. `document_status` gains an index on `(business, event)`.

**The verification:**
- **It runs as one statement under the commands' 10 s limit.** A year of a busy shop's chain cannot be checked in one
  statement within any limit a command should have.
- **It goes in parts instead:** `kernel.verify_chain_part(business, after_seq, prev_hash, switched, max_events)` checks
  up to `max_events` events after `after_seq`, continuing from `prev_hash`. It answers where it stopped, the hash it
  reached, whether SHA-512 had begun, and whether the chain ended.
- **The job calls it part by part,** each part its own statement, up to the last event at the job's start. The events
  are immutable, so parts read in turn check the same chain one statement would.
- **`kernel.verify_chain(b)` stays,** as all parts in one statement, for the hand check.
- **A part is 20,000 events,** set on the gate (`with_verify_part`).

**What is tested, written first:**
- **`ledger-gate/tests/hot_path.rs`:**
  - a journal answers with the balances it touched, and only those;
  - a sale in a shop of 2,000 variants reads no more than a few rows of the balances, variants, entries and document
    statuses, counted by `pg_stat_xact_user_tables` in the sale's own transaction (through the kernel).
- **`ledger-gate/tests/verify_parts.rs`:**
  - a chain verified in parts of 7 gives the same answer as in one;
  - a changed event in a later part is found and named;
  - events written after the job began are left for the next night.

Then `scripts/bench` runs again, and the year as well (`--year`).

**As built (task 8a, 5 December 2026):** as above, with these changes:
- **`write_entry` answers with the balances its lines touched,** and the gate takes them from there. A query of the
  gate's own could not use the new index: under row-level security only "leakproof" conditions reach an index, and
  PostgreSQL counts `coalesce` as possibly leaky. The kernel's functions run as the tables' owner.
- **`lock_versions` looks each name up with a subquery of its own.** A join over the list let the planner read every
  variant, since it guesses a hundred names.
- **The test of a sale's reads runs on a new connection with sequential scans priced out.** A table of a thousand rows
  is small enough for the planner to read whole by choice. The question is whether every statement has an index it can
  use.
- **The job's outcome adds the number of parts;** the checkpoint does not take it.
- **BLD-013 named 34 earlier breaks** on the functions this migration replaces (nine scripts). They were re-pointed to
  0035 and their scripts run again.

Ten breaks, ten caught (`verification/M6/T8a-hot-path.md`).

## Task 9 in detail: the schema order, the release gate, the operator notes

Written before task 9's tests (5 December 2026).

**DEP-002, the schema order of the foreign keys** (`DEPENDENCIES.md`, section 7). It was planned from M2 and never built;
it was found on re-reading the plan.
- **The rule:** a foreign key points to its own schema or a lower one. The order is `foundation` < `kernel` <
  `control` < `mod_<name>`, and never from one module's schema to another's. `reporting` holds no table.
- **The check:** `TestDb::foreign_keys_out_of_order` reads the catalog (`pg_constraint`) after the migrations and names
  each key that breaks the rule. It is a function of the test support, so that a later module's tests can call it too.
- **Tests (`ledger-kernel/tests/dependencies.rs`):**
  - the migrations as they are break nothing;
  - a key planted from `foundation` to `kernel` is named;
  - a key from `mod_a` to `mod_b` is named, while one from `mod_a` to `control` is allowed;
  - a table in `reporting` is named.

**The release gate (section 11):**
- **`scripts/scan-secrets --publish-check` learns three more things to refuse in the history:**
  - a private path (`/home/<name>`, `/srv/`, `/Users/<name>`);
  - an e-mail address other than the project's (`dev@tensorquay.com`) and the reserved example domains
    (`example.com`, `.org`, `.net`, `.invalid`);
  - a phone number written with its country code, outside the fixtures' made-up ranges (`+65 8000 xxxx`,
    `+65 9000 xxxx`).

  It reads this machine's list of private names from the repository's common folder, so that it works in a worktree
  too.
- **`scripts/release-gate`** runs every check of section 11 that a script can make, and names each one that fails:
  - the publish check;
  - the licence is Apache-2.0;
  - the public files are present: README, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, the issue and pull request
    templates;
  - the PRD's status line no longer says that no code exists.
- **Tests (`scripts/tests/tools_test.sh`):**
  - each new refusal of the scan, planted in a throwaway repository;
  - the gate, in a throwaway repository, failing on each missing piece and passing when all are there.
- **The public files are written for a stranger:**
  - **CONTRIBUTING:** the rules of the build, the one door, how to run the check, the commit identity of a change;
  - **SECURITY:** how to report a problem privately;
  - **the code of conduct;**
  - **the issue and pull request templates;**
  - **the README,** reread as someone who has never heard of the project.
- **The PRD's status line** says what is true: the foundation is built (M0 to M6), and the first shop is next.

**Not scripted, for the founder:**
- **The name's trademark search,** written up for his decision.
- **The protection of `main` on GitHub,** set when the repository is public: GitHub offers it on a private repository
  of a free organisation only through rulesets, which are checked first.

**The operator notes (`docs/OPERATING.md`):** what someone running `ledgerd` for a business needs:
- install, migrate and init, the first credential;
- serve, health and status, the logs;
- the nightly jobs and what a raised task means;
- backup and restore, with the drill as the proof;
- upgrading (a newer schema is refused by an older binary);
- the limits measured in task 8.

Each command in it is one the tests or drills run.

**As built (task 9, 5 December 2026):** as above, with these additions:
- the phone rule needs a number standing alone, with a country code that does not begin with 0 (the history's digests
  and step numbers were false hits);
- the service's refusal of an outside address now gives its real reason, until TLS.

Eleven breaks, eleven caught (`verification/M6/T9-gate.md`). The gate passes. The trademark screen is written up for
the founder.

**As built (task 10, 5 December 2026):** the exit test through `tql` (`crates/ledgerd/tests/m6_exit.rs`) found that
the status did not show the hash the nightly verification recorded. It now shows it, and for a broken chain the event
and the problem. The hand-check sheet was rehearsed as written. M6 passed (`verification/M6/SUMMARY.md`). The
repository opens with the founder's go.

## Correction (7 December 2026): a test service followed the time of day

**Found** in M7, task 6b, by the first break run made between 02:30 and 06:30 Singapore time. The test
`a_command_its_preview_and_a_read_over_http` counted two events where it writes one. The second was `audit.checkpoint`
by the actor `job`: the test's own service ran the nightly verification, because the night's four hours had begun.

**The fault is in the tests of task 2, not in the service.** A service runs the nightly kinds when they are due; that is
right. But:
- every test service ran them too, so a test that counts events or compares a record with its answer key passed by day
  and could fail by night;
- the break "the service's loop runs a nightly kind whenever" was caught by `w1_001` only: by a record that has one
  event too many. By night the same test fails on the code as it is, and a break run says `NOT RESTORED`;
- the decision "is this kind due" lived in `ledgerd`'s loop, where no test could reach it without a real clock.

**What changes:**

| What | Before | Now |
|---|---|---|
| One pass over the kinds | A loop in `ledgerd serve` | `Gate::run_due_jobs(kinds, worker)`: each of `kinds` that is due is run once, in the order of `JobKind::ALL`; the answer says what each did. `ledgerd` ticks, calls it and writes its log lines |
| Which kinds a service runs | All four, always | All four, unless `LEDGER_JOBS` names some: the kinds with a comma between them, such as `expire,follow-up` |
| A test service | Ran all four | Runs `expire` and `follow-up` only. One function builds the command of every test service: `support::service_command` |
| The nightly kinds in tests | By `ledgerd job run`, and by chance of the hour | By `ledgerd job run`; by `run_due_jobs` at the gate; and by a service told `LEDGER_JOBS=verify` |

**`LEDGER_JOBS`:**
- unset: the service runs every kind, as before;
- a list: only those kinds, in the usual order whatever the order written; a kind written twice counts once, and a
  space beside a comma is not counted;
- an empty value or a word that is no kind: the service does not start, exit 78, naming the kinds;
- when it is set, the service says so at start, on its error output: an operator who left the nightly checks out must
  see it at every start. The kinds left out are run by `ledgerd job run <kind>`, from a timer for instance;
- `ledgerd job run <kind>` is not affected: it runs the kind whatever the setting and the hour.

**A test that does not depend on the hour.** The business's time zone decides what "night" is, and a test chooses the
zone of its business. From the hour of the database's clock in UTC it takes the fixed zone (`Etc/GMT...`) where it is
now 04:00 to 04:59 (inside both nightly windows, and still inside if the hour turns), or 12:00 to 12:59 (outside both).

**Tests, written first:**

| Test | Where | What it shows |
|---|---|---|
| `one_pass_runs_each_kind_that_is_due_once` | `ledger-gate/tests/nightly.rs` | At noon a pass over all four runs `expire` and `follow-up` only and writes no event. At four in the night it runs all four, in order, and the verification writes one checkpoint. A second pass that night runs the two of every tick only |
| `a_pass_runs_only_the_kinds_it_is_given` | the same | At four in the night a pass given `verify`, `expire`, `verify` runs `expire` then `verify`, each once; a pass given no kind runs nothing |
| `a_kind_whose_hour_cannot_be_read_is_not_run_and_says_so` | the same | The service's role loses the function that says whether a nightly kind is due: the two of every tick run; the nightly kinds are not run, and each says why |
| `a_wrong_value_of_the_jobs_setting_is_refused_at_start` | `ledgerd/tests/jobs.rs` | An empty value, a word that is no kind and a list with one: exit 78, the setting and the kinds named |
| `the_service_runs_the_jobs_it_is_told_and_no_other` | the same | At four in the night, with a hold past its time, a service told `verify, verify` records the verification once and leaves the hold; it says at start which jobs it runs |
| `without_the_setting_the_service_runs_every_kind_that_is_due` | the same | The same night and hold, no setting: the hold is voided and the verification recorded |
| `a_test_service_runs_the_jobs_of_every_tick_only` | the same | The command every test service starts from carries `LEDGER_JOBS=expire,follow-up`, a port the system chooses and the stop with its input |

In the service tests the verification is the last kind of a pass: once its run is `done`, the pass is over, and what
the pass did not do can be said without waiting.

**Not changed:** when a kind is due (`control.nightly_due`), what the jobs do, `ledgerd job run`. `scripts/bench` starts
its service with the jobs of every tick only: it times the verification itself.

## 13. Decisions to settle in this design (decision 0010)

| Question | Decision | Why |
|---|---|---|
| Where a job's run is recorded | `control.job_run`, written directly by `ledger_app`, outside the chain | It is the service's bookkeeping, not a fact of the business. What a job changes in the business goes through the gate as commands, by `job`, in the chain |
| The nightly verification's record | An `audit.checkpoint` event, not a row | A row could be edited; an event cannot without the chain showing it |
| One worker at a time | A session advisory lock per (business, kind), not a lease table | The lock dies with the worker's session: nothing to expire or clean. Idempotent keys make a second run harmless anyway |
| Migrations at start | `serve` refuses a version it does not carry, newer or older; `ledgerd migrate` moves forward | `serve` runs as `ledger_app`, which must not own the schema. `phase-0-foundation.md` section 15 said "run at start-up"; this separates the two roles, and the design document is updated |
| A difference found by reconciliation | A task for a person; never corrected by the job | A balance that differs from its entries means a write went round the kernel. The answer is an investigation, not an automatic fix |
| The body limit | 1 MiB per request, refused in our own shape | Large enough for a command file's biggest line; small enough that a hostile body costs nothing |
| A "small machine" for the budgets | 2 CPUs and 2 GB for PostgreSQL, 2 CPUs and 1 GB for `ledgerd`, on the shared machine | The machine a small shop might run it on. The figures are stated as indicative |
| A "clean machine" for the restore | A new container with an empty data folder on the same machine | Honest stand-in; stated in the report |
