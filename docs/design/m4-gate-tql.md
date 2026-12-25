# M4 Gate and `tql`: detailed design and task plan

| | |
|---|---|
| Milestone | M4 Gate and `tql` (`DEV-PLAN.md`, section 4): the rest of work packages P0-07 (the gate) and P0-10 (`tql`) |
| Builds on | M3 (`m3-access-structure.md`, `../../verification/M3/SUMMARY.md`) |
| Re-read for this design | `../PRD.md` (sections 7.2, 7.8, 7.9), `../ARCHITECTURE.md` (sections 3, 6, 7, 8, 12), `phase-0-foundation.md` (sections 5, 9.1, 9.2, 9.4, 10.1, 11, 12), `DEPENDENCIES.md` (sections 3, 4), `test-cases/phase-0-foundation.md` (sections 2, 5.1, 6, 7.3) |
| Decision record | `../decisions/0007-gate-rules-approvals.md` |
| Estimate | 2 of the lead's days (`../../verification/M1/RE-ESTIMATE.md`); this plan has ten build tasks |
| Status | Design, written before the first test of M4 (30 November 2026) |

## 1. What M4 is for

M1 to M3 built a gate that signs a caller in, authorizes, validates, plans, writes and answers. M4 completes it:
**the state token** (a commit refused if what its preview read has changed), **holding a command for approval**
(approve, reject, expire; the approval commits on the state as it is then), the **seam where rules decide**, and the
**failure modes** (a crash, a timeout, the database away). And it completes `tql`: every command reachable and
described, files of commands, paging, tables for people.

Two things M3 left are done here first: the gate is split into modules behind one handler interface, and the cache
of principals that M3 designed but did not build (`../../verification/M3/SUMMARY.md`, "What changed from the plan").

**Exit test.** Through `tql` and the real service:
- a preview's token is refused after another actor changes what it read (GAT-011, GAT-016);
- a manager's journal over the business's limit is held, then approved by the owner and committed on the state at
  that moment (GAT-012, GAT-017), or refused if it is no longer valid (GAT-018);
- every registry command is reachable and described (CLI-010, CLI-011);
- a file of commands is applied with one report (CLI-012);
- the approval cells of the can-and-cannot table hold (ACC-010, 011, 014, 015).
Every earlier case still passes.

**Checkpoint for the founder.** A hand-check sheet (`verification/M4/HAND-CHECK.md`), rehearsed as written: a
preview and a stale token; a held journal, approved; an agent refused at approval; `tql describe`; a file of commands.

## 2. Requirements this milestone serves

| Requirement (PRD) | What M4 builds | Cases |
|---|---|---|
| F-CM-2 A dry run returns exactly what would be written | Unchanged; a dry run of a command that would be held answers as the commit would (exit 3), and writes nothing | GAT-001, 005 (kept) |
| F-CM-4 All or nothing | One transaction per command, proven against a crash and a timeout | GAT-014, 022, 024 |
| F-CM-6 The state token | The read set of each command, its versions in the token, checked under lock at commit | GAT-011, 015, 016 |
| F-RU-2 Effects: refuse, require approval, warn | The verdict seam and the rule store; one condition kind now (a threshold), expressions in M5 | GAT-012, 023 |
| F-WF-2 Approvals are commands by named actors | `approval.approve`, `approval.reject`; `approval.request` and `approval.expire` written by the gate and the job | GAT-012, 013, 017, 018, 019 |
| F-AG-5 The agent proposes configuration for approval | A permission that only proposes: the command is held for a person | ACC-015 ("propose only") |
| F-AG-6 An agent cannot approve | Approval commands refused to agents whatever their role | ACC-007 |
| F-CL-1 Every command in `tql` | Generated from the registry; a test walks the registry | CLI-010, 017 |
| F-CL-2 JSON for machines, tables for people | Tables on a terminal, JSON when piped or asked | CLI-003 |
| F-CL-4 Exit codes | Each of 0 to 6 shown by a case | CLI-014 |
| F-CL-5 `tql describe` | Inputs, permission, rules in words, an example, error codes, registry version | CLI-011, 016 |
| F-CL-6 A file of commands, one report | `tql apply -f`; carry on, or `--stop-on-error`; the worst outcome is the exit code | CLI-012, 018 |
| NFR Reliability | A crash mid-command, a statement time limit, the database away: nothing half-written; retry is safe | GAT-014, 024, 025, CLI-022 |
| NFR Performance | The cache of principals (one query fewer per request), measured at M6 | (M3's deferral) |

## 3. In and out

| In M4 | Not in M4, and where it comes |
|---|---|
| The state token for balances and records | Tokens over reports (a read is not committed): never |
| The rule store with layers, units and dates; one condition kind, a threshold on a fact | Expressions (the evaluator), rate tables, calculations: M5. Follow-up effects: M5 |
| Holding, approving, rejecting, expiring; who may approve; propose-only permissions | Approval buttons in chat (the agent's gateway): phase 1. Several approvers in a row: later |
| `tql describe`, `commands`, `apply -f`, `status`; `--fields`, `--limit`, `--cursor`; tables | Commands published as tools over MCP: phase 1, from the same registry |
| The gate in modules behind a handler interface | Module crates (`ledger-mod-*`): M7 onward; the interface is made for them now |
| The cache of principals | A shared cache for a hosted service: phase 3 |

**Cases: none moved.** The catalogue's section 6 already holds every gate and command-line case of M4, GAT-023 (a
warning) and SIM-006 (waiting for the command line) among them. Placed, with the reason:

| Case or piece | Where | Why |
|---|---|---|
| GAT-023 A warning | M4, task 4 | The threshold rule can warn; the case needs no expression |
| SIM-006 Generated commands against the contracts | M4, task 9 | `tql commands --json` gives the contracts it compares with |
| The cache of principals | M4, task 2 | Not built in M3; proven by its own tests |
| RUL-001, RUL-002, RUL-005 (around 500.00, on a date, at a unit) | M5, unchanged | They prove the rules engine; M4's own tests touch the same edges with the threshold kind, and M5 runs RUL-* on the expression kind |
| DIC-011 An agent proposes a field | M5, unchanged | `field.add` arrives in M5; M4 proves "propose only" on `role.add` (ACC-015) |

## 4. Architecture: modules and their dependencies

### 4.1 Crates

No new crate. `ledger-gate` (ring 2) is split into modules; `ledger-control` (ring 1C) gains the rules and the
approvals' checks, which use no input or output beyond the session they are given.

```mermaid
flowchart TB
  TQL["tql: commands from the registry, describe, apply, tables"] --> API["ledger-api: the contract"]
  D["ledgerd: HTTP, auth, job worker"] --> G
  subgraph G["ledger-gate (ring 2)"]
    P["pipeline: the fixed order"] --> R["registry: definitions and handlers"]
    P --> T["token: read sets and versions"]
    P --> A["approvals: hold, approve, reject, expire"]
    P --> C["principals: the cache"]
    R --> H["handlers: entries, records, structure, access, history"]
  end
  G --> CTL["ledger-control (ring 1C): access, rules, approvers"]
  G --> K["ledger-kernel (ring 1B)"]
  CTL --> K
  G --> API
  CTL --> API
```

The graph check (DEP-001) is unchanged: no new edge. `ledger-expr` (M5) will sit under `ledger-control`; nothing in
M4 depends on it.

### 4.2 The handler interface

Today one function of the gate matches 39 command names. M4 replaces the match with a registry of definitions, each
with its handler. The pipeline knows only the interface; adding a command adds a handler and touches nothing else
(open for extension, closed for change).

```mermaid
classDiagram
  class Handler {
    <<trait>>
    +definition() CommandInfo
    +reads(inputs) ReadSet
    +landing(inputs, tx) Units
    +facts(inputs, tx) Facts
    +execute(inputs, ctx, tx) Outcome
  }
  class Registry {
    +register(handler)
    +get(name) Handler
    +infos() CommandInfo[]
    +version() text
  }
  class Pipeline {
    +run(principal, name, request, key, mode) Reply
  }
  class ReadSet {
    +balances
    +records
    +documents
  }
  class StateToken {
    +issue(command, inputs, versions) text
    +check(token, command, inputs, versions_now) Conflict?
  }
  class RuleSet {
    <<trait>>
    +evaluate(facts, at) Verdict
  }
  class ThresholdRules
  class Verdict {
    <<enum>>
    Allow
    Warn(rules)
    Hold(rule, approvers)
    Refuse(rules)
  }
  class Approvals {
    +hold(request, verdict, tx) Pending
    +approve(id, approver) Reply
    +reject(id, approver, reason) Reply
    +expire_due(tx) count
  }
  class PrincipalCache {
    +get(credential_id, epoch) Principal?
    +put(credential_id, epoch, principal)
  }
  Pipeline --> Registry
  Pipeline --> StateToken
  Pipeline --> RuleSet
  Pipeline --> Approvals
  Pipeline --> PrincipalCache
  Registry o-- Handler
  RuleSet <|.. ThresholdRules
  RuleSet ..> Verdict
  Approvals ..> Pipeline : runs the held command again
```

- **`reads`** says which balances, records and documents a command's outcome depends on, from its inputs alone. It
  is what the state token covers. A handler that reads nothing returns an empty set; its token still binds the
  command and its inputs.
- **`landing`** gives the units a command lands in (M3's write-scope check, moved out of the pipeline's match).
- **`facts`** gives what rules may judge: the command, its group, the actor's roles, the unit, and per currency the
  sum of the positive amounts and quantities. M5 adds facts as its rules need them.
- **`execute`** does what the match arm does today, unchanged: kernel functions in the transaction, a result.
- **`RuleSet`** is the seam where rules decide. M4 has one implementation, `ThresholdRules`; M5 adds the expression
  rules behind the same trait, and the pipeline does not change.

### 4.3 Where each piece lives

| Piece | Crate, module | Ring |
|---|---|---|
| The pipeline, the registry, the handlers, the token, the cache | `ledger-gate`: `pipeline`, `registry`, `handlers/*`, `token`, `principals` | 2 |
| Rules (store access, verdicts), who may approve | `ledger-control`: `rules`, `approvers` | 1C |
| `control.rule`, `control.pending_command`, their doors | migrations `0018_rules`, `0019_approvals` | 1C |
| The event's approver | `kernel.event.approved_by`, in the hash only where set (as `on_behalf_of` in M3) | 1B |
| Expiry of held commands | `ledgerd`'s job worker, beside the expiry of holds | 2 |

## 5. Data design

### 5.1 Entity relationships

```mermaid
erDiagram
  BUSINESS ||--o{ RULE : has
  ORG_UNIT ||--o{ RULE : "applies under"
  RULE ||--o{ PENDING_COMMAND : "held by"
  ACTOR ||--o{ PENDING_COMMAND : proposes
  ACTOR ||--o{ PENDING_COMMAND : decides
  PENDING_COMMAND ||--|| EVENT : "approval.request"
  PENDING_COMMAND |o--o| EVENT : "approval.approve, reject or expire"
  PENDING_COMMAND |o--o| EVENT : "the command, committed"
  EVENT }o--o| ACTOR : approved_by
  RULE {
    uuid business_id
    text code
    text layer
    uuid org_unit_id
    text applies_to
    text kind
    jsonb condition
    text effect
    text expires_after
    date valid_from
    date valid_to
  }
  PENDING_COMMAND {
    uuid business_id
    text number
    text command
    jsonb inputs
    bytea inputs_digest
    uuid proposed_by
    uuid on_behalf_of
    text rule_code
    text status
    jsonb approvers
    uuid decided_by
    timestamptz expires_at
  }
```

### 5.2 Tables, keys and constraints

| Table | Key | What it holds | Constraints |
|---|---|---|---|
| `control.rule` | (`business_id`, `id`); `code` unique in the business while live | A rule: `layer` (module, country, trade, business; the invariants are code), the unit it applies under (the root when none), `applies_to` (a command, a group, or `*`), `kind` (`threshold` now; `expression` in M5), `condition`, `effect` (`refuse`, `approval`, `warn`), `expires_after` (for `approval`; 7 days when not given), `valid_from`, `valid_to`, the roles it is for (none: everyone) | A rule is changed by a new version: dated, never updated in place; `kind = 'threshold'` needs `{fact, currency?, over}` with `over` a whole number of minor units or a quantity |
| `control.pending_command` | (`business_id`, `id`); `number` `APR-000001` | A held command: name, inputs, their digest, the proposer and the person an agent acted for, the rule (or `propose-only`), the unit it lands in, who may approve (actor codes at the time of holding), `status` (`pending`, `committed`, `refused`, `rejected`, `expired`), who decided, the events, `expires_at` | One row per held command; the status moves only out of `pending`, once (a trigger); never deleted |
| `kernel.event` | (unchanged) | Gains `approved_by` | In the hash only where set, so every earlier event keeps its hash |

Row-level security on `control.pending_command`, as on documents: a session sees a request whose unit its grants
reach, or one it proposed. The approval commands run in the approver's session.

### 5.3 The threshold rule

A `threshold` condition names one fact and a bound: `{"fact": "amount_minor", "currency": "SGD", "over": 50000}`
holds a money command whose positive lines in SGD add up to more than 500.00. The facts in M4: `amount_minor` (per
currency) and `quantity`. The rule applies when its command or group matches, the command lands in its unit or under
it, the date is inside its validity, and (when it names roles) the actor holds one of them. It reads in words as "a
`journal` command over SGD 500.00 by a manager needs approval". M5's expression rules replace none of this: they add
a second kind.

All the rules that apply are evaluated. The strictest effect wins: refuse, then approval, then warn (F-RU-5's order
of layers arrives with M5; in M4 every rule is of the business layer).

*As built, task 4:* the database judges (`control.judge`, migration 0019): it gives every live rule that applies and
whose condition holds, taking the sums from the command's lines, so the seam is one function, and M5 adds the
expression kind behind it. The bound is a decimal string, as limits are. Where a command lands is found for every
command, and the rules are judged after the check of reach, before the preview or the commit.

## 6. Service layer

### 6.1 The pipeline, in order

1. **Sign in** from the credential, through the cache (section 6.3).
2. **Find** the handler and **authorize** the command for this actor (M3). Nothing about the inputs is read before.
3. **Validate** the inputs against the definition.
4. **Replay check** by actor and key (M1, M3).
5. **Open the transaction**, set the session (M3); **limits** (M3).
6. **Read the versions** of the handler's read set, with row locks on the balances in their fixed order.
7. **Check the token**, when the request carries one: if any version differs, `conflict`, exit 6, naming what
   changed, before anything is written (GAT-011, 016). No token: judged on the state as it is (GAT-015).
8. **Facts and rules:** the handler's facts; the rule set's verdict. `Refuse`: exit 2, every rule that refused named.
   `Hold`: see 6.2. `Warn`: carried into the reply. A permission that only proposes is a `Hold` by itself.
9. **Execute** the handler; the write-scope check (M3).
10. **Dry run:** the preview, with the token of step 6, rolled back. **Commit:** the event (with `on_behalf_of` and
    `approved_by` where set), and the commit.

A dry run and a commit share steps 1 to 9, so they cannot disagree; a dry run of a command that would be held answers
exit 3 as the commit would, and holds nothing.

*As built, task 3:* the versions are read by `kernel.lock_versions` (migration 0018) right after the limits, in the
kernel's lock order; the token is `tqs1.` and the hex of its JSON (command, inputs digest, versions). `journal.post`,
`party.update`, `item.update` and `document.move` name what they read; the other commands bind command and inputs
only. A token that is not one is invalid input (exit 4); of another command or other inputs, `gate.token-mismatch`.

### 6.2 Holding and deciding

**Hold.** In the command's transaction the gate writes `control.pending_command` and the event `approval.request`,
which names the command, the proposer (and the person, for an agent), the rule, and who may approve. Nothing else is
written: no balance moves. The reply is `needs_approval`, exit 3, with the request's number.

**Who may approve**, worked out when the command is held and checked again when it is decided:
- a person, never an agent (ACC-007, F-AG-6);
- not the proposer, and not the person an agent proposer acted for, unless the hold came from "propose only", whose
  purpose is that person's approval (GAT-013);
- holding `command:approval.approve` at a unit that reaches the command's unit;
- allowed to run the held command themselves: their own permission for it, and their own limits covering it
  (ACC-018). The rule that held it does not apply to its approver.

**Approve.** `approval.approve {request}`, in one transaction: lock the request; it must be `pending` (else exit 2,
`approval.not-pending`); check the approver as above (else exit 5); run the held command again **as its proposer, on
the state as it is now**, through steps 2 to 9 with that rule set aside (every other rule, limit and invariant still
applies). If that refuses, the request closes as `refused` and the approval answers with that refusal (GAT-018). If it
passes, the command commits with its event naming the proposer and `approved_by`, the request closes as `committed`,
and `approval.approve` is an event of its own. Two approvals at once: the lock lets one through; the other finds the
request decided.

**Reject.** `approval.reject {request, reason}`: the same checks of the approver; the request closes as `rejected`;
an event.

**A dry run of a decision** (M8, GAT-030) decides nothing, as any dry run: the same checks, then a preview, and no
event, no request closed, no refusal kept, nothing under its key. An approval shows the held command's preview, run as
above and rolled back; a rejection shows the request it would reject; an approval that would be refused answers that
refusal, with the code the decision would give. The decision sent after it, with the same key, decides.

*As built, task 5:* a transaction writes one event (M1), so an approval does not write an `approval.approve` event
beside the command's: the event of an approval is the held command's own, with the proposer as its actor and the
approver in `approved_by`. A hold writes `approval.request` (in a transaction of its own, the command's work undone); a
rejection `approval.reject`; an approval that is refused on the state at that moment `approval.approve`, with the
status refused. The request is locked by `control.open_request` inside the command's transaction. **Expire.** The job worker (which already expires holds) closes every `pending` request past `expires_at` as
`expired`, with an event `approval.expire` by the job actor (GAT-013).

**Reading one's own request** (M8, GAT-029). `approval.get` is for those who hold the approval right and, for that one
request, for whoever made it: the actor that proposed it (an agent, while it acts for the same person) and the person
an agent proposed it for. So a clerk's agent can tell "approved" from "still waiting". Anyone else is refused
(`access.not-permitted`), in the same words whether or not the request exists. To read is not to decide: who may
approve is unchanged. To take it back is theirs, though (M8): `approval.reject` by whoever made the request, an agent only what
it proposed itself, needs no approval right, and the answer and the request say `withdrawn_by`. The answer names the event that decided the request, `event {seq, command, key}` (null
while it waits): of an approval, the held command's own. A request past its time reads `pending`, with its
`expires_at`, until the job closes it.

*As built, task 6:* the job's round runs `approval.expire {request}` (key `expire:<request>`) for each pending request
past its time; the command is refused before that time (`approval.not-due`) and once decided. A request past its time
is never decided, even before the round closes it: the gate answers `approval.not-pending`, and the table's trigger
refuses the same, whatever calls it. **Propose only** is a flag on a permission (`permission.set ... propose: true`, an
input added at the end of an M3 command, not required, so every M3 call means what it did). A command allowed only by
such permissions where it lands (or, landing on no unit, by no permission that runs) is held after the rules' verdict
with the rule `propose-only` and the default wait. An agent may propose only what its person may run or propose (the
M3 intersection holds for proposing too). The person an agent acted for may decide its proposal when that person may
run the command; a rule's hold still excludes that person. A decision is never proposed: one whose permission to
decide only proposes is refused, and the list of who may decide counts only permissions that run. ACC-015 is proven on
`role.add`, whose group is `access` (section 11 says `group:config`).

### 6.3 Caching

| Cache | Where | Key | Kept fresh by |
|---|---|---|---|
| The registry | Inside `ledgerd`, built at start | The registry version | Code |
| Principals: the actor, its person, its credential's digest and expiry, its live grants with units, limits and classes | Inside `ledgerd`, at most 1,000, least recently used out | The credential id | **The access epoch**: each request reads the epoch and the database clock in one query; an entry made under another epoch is rebuilt. Time windows are checked against that clock on every request |
| Rules | Not cached in M4 | | Read in the command's transaction (a handful of rows) |

The test that holds the cache to account: a revoke, a disabled actor, a changed grant and a moved unit each take
effect on the very next request with the cache on.

*As built, task 2:* two caches, credentials (by id, with a digest of the secret and the expiry) and holdings (by actor
and person: every permission of their unrevoked grants, with the grants' dates and units). `authorize` and `sight` run
on holdings at the database's clock; the three grant queries of M3 became one load. Each request reads the epoch and
the clock where it needs them (three small reads); one read a request is left for M6's measurements.

### 6.4 Transactions, failures and concurrency

| Case | What happens |
|---|---|
| A crash in the middle (GAT-014) | One transaction per command, so nothing is half-written. The test stops the service at a fault point inside the transaction (built only into test binaries, under the feature `fault-points`), then retries the key: it commits once |
| Two entries in one plan, the second unbalanced (GAT-022) | The kernel refuses the second; the whole transaction rolls back |
| A statement time limit (GAT-024) | `statement_timeout` set for each command's transaction (10 s by default, `LEDGER_STATEMENT_TIMEOUT`); past it, `error`, retry true, exit 1 |
| The database away (GAT-025, CLI-022) | `error`, retry true, exit 1; nothing queued |
| The token and a concurrent writer | The versions are read under the same row locks the kernel takes, so no write can slip between the check and the commit |

**Task 7 in detail** (written before its tests, 30 November 2026):

- **Fault points** (`ledger_gate::fault`): a feature `fault-points` of `ledger-gate`, off in every normal build.
  `ledgerd` passes it on with a feature of its own, for its tests only. A point fires when the variable
  `LEDGER_FAULT_POINT` names it, and only in a build with the feature. A normal build never reads the variable: a test
  runs the normal `ledgerd` with it set, and the command just works. There are two points, each inside the command's
  transaction:
  - `before-event`: the handler's work is done, the event not yet written, and the process aborts (no unwinding, no
    rollback sent; the database drops the connection and undoes the transaction).
  - (`slow`, a sleep inside the transaction, was dropped while writing the tests: a test holds the event table instead,
    so the command waits past its limit with no test-only code.)
  - `second-entry`: after a journal's entry, a second entry whose lines do not balance is posted, a plan of two
    entries as GAT-022 describes.
- **The statement time limit** (GAT-024): every transaction the gate opens sets `statement_timeout`, 10 seconds by
  default. `ledgerd serve` reads `LEDGER_STATEMENT_TIMEOUT` (whole milliseconds, or a number with `ms`, `s` or `min`;
  anything else stops it at start, exit 78) and gives it to `Gate::with_statement_timeout`. Past the limit, PostgreSQL
  cancels the statement (57014) and the reply is `error`, retry true, exit 1, with nothing written.
- **The database away** (GAT-025): a request whose connection cannot be had, or is lost, is answered `error`, retry
  true, exit 1. The gate keeps nothing to send later. Tested on the gate with its pool closed, then the record read
  through a new pool: nothing written.
- **A crash in the middle** (GAT-014): through the real service, built with the feature. Start it with
  `before-event`; a journal under a key is sent and the service dies; nothing is written. Start it again without the
  point; the same key is sent; it commits once (one event, one movement).
- **CLI-022** (the service away) is already tested since M1 (`crates/tql/tests/tql.rs`). Its report row is kept.

### 6.5 The API

| Endpoint, command or read | What it does |
|---|---|
| `POST /v1/commands/{name}` with `state_token` | As before; the token is checked at step 7 |
| `approval.approve {request}`, `approval.reject {request, reason}` | Decide a held command (group `approval`) |
| `approval.list {status?}`, `approval.get {request}` | Reads (group `approval`). `approval.get` also answers whoever made the request (section 6.2, "Reading one's own request") |
| `rule.set {code, applies_to, effect, over, currency?, fact?, roles?, unit?, valid_from?, valid_to?, expires_after?}`, `rule.retire {code}`, `rule.list` | The business's rules, threshold kind (group `config`) |
| `status.get` | Schema version, the last event, the last chain verification, the last backup (none yet) |
| `event.list {after?, limit?, fields?}` | Paged by event number; the cursor is opaque. A page looks at 5,000 numbers at most and says how far (`through`) and whether there is `more`: read on while it is true, after an empty page too (M8) |
| `GET /v1/commands` | Each definition with its inputs, permission resource, rules in words, examples, error codes |

## 7. Sequences

### 7.1 A preview, a change by someone else, the stale token

```mermaid
sequenceDiagram
  participant M as mgr (tql)
  participant G as Gate
  participant D as PostgreSQL
  participant S as staff (tql)
  M->>G: journal.post --dry-run
  G->>D: read versions of the read set (LOC-BUGIS/SHOE-38-BLK v7)
  G-->>M: preview, token {journal.post, inputs digest, LOC-BUGIS v7}
  S->>G: a sale from LOC-BUGIS
  G->>D: post_entry: the balance becomes v8
  M->>G: journal.post --state-token ...
  G->>D: lock and read versions: v8
  G-->>M: conflict, exit 6: LOC-BUGIS/SHOE-38-BLK was v7, is v8
```

### 7.2 Held, approved, committed on the current state

```mermaid
sequenceDiagram
  participant M as mgr
  participant G as Gate
  participant C as Control (rules, approvers)
  participant O as owner
  M->>G: journal.post SGD 600.00
  G->>C: facts: journal, SGD 60000, manager, SHOP-BUGIS
  C-->>G: Hold(journal.limit), approvers [owner]
  G->>G: pending_command APR-000001, event approval.request
  G-->>M: needs_approval, exit 3, APR-000001
  O->>G: approval.approve APR-000001
  G->>C: is owner a person, not the proposer, allowed to run it, within limits
  C-->>G: yes
  G->>G: run journal.post as mgr on the current state, journal.limit set aside
  G-->>O: committed, exit 0, the event names mgr and approved_by owner
```

### 7.3 Approved, but no longer valid

```mermaid
sequenceDiagram
  participant P as proposer
  participant G as Gate
  participant O as owner
  P->>G: sale of the last pair (held)
  G-->>P: needs_approval, APR-000002
  Note over G: meanwhile the pair is sold
  O->>G: approval.approve APR-000002
  G->>G: run again on the current state
  G-->>O: refused, exit 2, account.no-negative, APR-000002 closed as refused
```

### 7.4 Expiry

```mermaid
sequenceDiagram
  participant J as Job worker
  participant D as PostgreSQL
  J->>D: pending requests past expires_at (every 15 s, as for holds)
  D-->>J: APR-000003
  J->>D: status expired, and the event approval.expire by job
```

### 7.5 A file of commands

```mermaid
sequenceDiagram
  participant U as Person or agent
  participant T as tql
  participant G as Gate
  U->>T: tql apply -f day.tql
  loop each line
    T->>T: split the line into words, key from the file digest and the line number unless the line has --key
    T->>G: the command
    G-->>T: its reply
  end
  T-->>U: one report, each line's outcome, the exit code is the worst
```

The key from the file's digest and the line number makes a file safe to apply twice: the second run replays.

**Task 9 in detail** (written before its tests, 30 November 2026):

- **The file.**
  - One command or read per line, in the words a person types after `tql`, quoted as in a shell: single quotes keep
    everything, double quotes keep everything but `\"` and `\\`, and a backslash outside quotes keeps the next
    character. Nothing is expanded (no `$`, no `~`, no globs).
  - A line that is empty or starts with `#` is skipped. A `#` inside a line is text.
  - `apply`, `commands`, `describe` and `status` are not allowed in a file: that line is invalid, and nothing on it is
    sent.
  - An unclosed quote is also invalid.
- **The key.** A command line without `--key` or `--dry-run` gets `f<digest>-<line>` as its key. The digest is the
  first 16 hex of the SHA-256 of the file's bytes; the line counts from 1, comments and blank lines included. The same
  file applied again replays every command: nothing is written twice. A changed file is a new digest, so new keys.
  `tql` takes the `sha2` crate for this.
- **Each line runs as `tql` would run it alone**, with the registry asked once for the whole file. A line that is
  invalid before anything is sent (an unknown word, a missing input) is reported as invalid; the file goes on.
- **The report.** One envelope, kind `result`:
  - `file` and its `digest`;
  - `lines`: for each line run, its `line` number, its `words`, the `key` sent, its `exit` code, and its `reply` (the
    service's envelope, or `tql`'s own error);
  - `counts` by outcome (`done`, `replayed`, `refused`, `needs_approval`, `invalid`, `forbidden`, `conflict`, `error`);
  - `stopped_at`: the line where `--stop-on-error` stopped, or null.

  As a table: one row per line (line, outcome, words cut to 60 characters, the rule or message), then the counts.
- **The exit code is the worst outcome.** Worst, in this order: 1 (an error: what happened is not known), 6, 5, 4,
  2, 3, 0. A file of commands that all succeed, replays included, exits 0.
- **`--stop-on-error`**: stops after the first line whose exit is not 0. The report lists only the lines run.
- **SIM-006 and the file of a day.** `ledger-sim` writes a world, setup included, as such a file
  (`ledger-sim tql-file`). Its test applies one day of the shop through the real service, twice:
  - first, each line ends as the answer key says;
  - then every command replays.

  Before applying, every command the file uses is checked with `tql describe <name> --json`: each flag must be an
  input, and each required input must be given (SIM-006). The simulator still depends on no crate of the workspace.

*As built, task 9:* `tql apply` opens one session (the credential, the client, the registry asked for once) and runs
each line through the same code as a single command (`run_in`), so a line means exactly what it means alone. The key
`f<digest>-<line>` is added only to a line that names a command of the registry and has neither `--key` nor
`--dry-run`; a read has no key. A line `tql` finds invalid itself (its own words, an unclosed quote, an unknown
command, a missing input) reports no key, as nothing was sent. `commands` and `status` are `tql`'s own words only
alone: `status get` is the read itself and runs. A line whose first non-space character is `#` is a
comment, so a comment may be indented. The report counts all eight outcomes, zeros included, so a program reads every
count without a default. As a table, a line that cannot be read shows its message and no words. The error envelope
`tql` makes when it stops is shared by a single command and a line (`stopped`). `ledger-sim tql-file` writes a heading
comment, then each step of the replay quoted for a shell (`shell_word`: plain when only letters, digits and
`-_.,:=/+@%`, else in single quotes); a step the answer key refuses follows the comment `# expect: refused by <rule>`.
The writing of steps is its own function (`steps_file`), so it is tested with words no profile holds yet.
The end-to-end test applies **two** days of the shop, not one: the first day holds no refusal, the second holds the
planted one, so the file's worst outcome (exit 2) and a refused line's rule are both checked against the answer key.

## 8. States

### 8.1 A held command

```mermaid
stateDiagram-v2
  [*] --> Pending : a rule holds it, or a propose-only permission
  Pending --> Committed : approved, and still valid
  Pending --> Refused : approved, but refused on the state at that moment
  Pending --> Rejected : rejected
  Pending --> Expired : not decided by expires_at
  Committed --> [*]
  Refused --> [*]
  Rejected --> [*]
  Expired --> [*]
```

### 8.2 A command, through the gate (phase-0 design, section 10.1, as M4 builds it)

```mermaid
stateDiagram-v2
  [*] --> SignedIn
  SignedIn --> Forbidden : not permitted, out of scope, over a limit
  SignedIn --> Invalid : inputs
  SignedIn --> Replayed : same actor, same key
  SignedIn --> Conflict : a stale token, or a key reused differently
  SignedIn --> Refused : a rule or an invariant refuses
  SignedIn --> Held : a rule asks for approval, or propose only
  SignedIn --> Previewed : dry run
  SignedIn --> Committed : allowed
  Held --> Committed
  Held --> Refused
  Held --> Rejected
  Held --> Expired
  Committed --> Reversed : event.reverse
```

## 9. `tql`

| Feature | Design |
|---|---|
| Commands from the registry | As now: `tql <noun> <verb>` maps to `noun.verb`; inputs from `--name value`; nothing is hard-coded. A changed registry is used on the next run (CLI-017) |
| `--state-token <token>` | On any command: sent with it; a preview prints its token, so `tql journal post ... --dry-run` then the same with `--state-token` is the agent's loop of F-AG-2 |
| `tql commands [--json]` | Every command with its one line (CLI-016) |
| `tql describe <command>` | Inputs with kinds and whether required; the permission resource and its group; the rules that apply, in words, with their layer; an example; the error codes it can give; the registry version (CLI-011) |
| `tql apply -f <file> [--stop-on-error]` | One command per line in `tql`'s own words, quoted as in a shell (single and double quotes, backslash), never expanded; `#` starts a comment. A line without `--key` gets the file's digest and its line number as its key. One report; the exit code is the worst outcome (CLI-012, 018) |
| `--fields a,b`, `--limit n`, `--cursor c` | On the reads that list: only those fields, n rows, and an opaque cursor that continues without a gap or a repeat (CLI-013) |
| Tables | On a terminal, reads print a table and commands a short summary; piped, or with `--json`, the envelope (CLI-003) |
| `tql status` | The read `status.get` (CLI-021) |
| It never asks | No prompt anywhere; a missing input is exit 4 naming it (CLI-004) |
| The credential stays private | Never printed, in any error (CLI-019; M3's refusal fix holds) |

**Task 8 in detail** (written before its tests, 30 November 2026):

- **Output.** `--output table` or `--output json` on any command or read. With neither, `tql` asks the system whether
  standard output is a terminal: a table for a person, the envelope for a pipe or a program (CLI-003). `--json` keeps
  its M1 meaning (all the inputs as one object); on `tql commands`, `describe` and `status`, which take no inputs, it
  is a short form of `--output json`. The exit code is the same in both forms.
  - A read as a table: its list (the first list in the result) as rows, one column per field. A single record is
    shown as "field: value" lines.
  - A command as a table: one line (`done: journal.post (event 12)`, `held: APR-000003, approvers owner, mgr`,
    `refused: rule journal.limit: ...`), then the warnings.
- **`tql commands`**: every command and read from the registry, each with its words (`journal post`) and its one line,
  made by `tql` from `GET /v1/commands` (CLI-016).
- **`tql describe <name>`** (`journal.post` or `journal post`): `GET /v1/commands/{name}`, a new route of the service,
  answered by `Gate::describe`. It gives:
  - the definition with its inputs;
  - the permission (`command:<name>`, `group:<group>` or `group:*`);
  - every live rule that applies (its command or its group), with its layer and its words;
  - one example in `tql`'s words, made from the required inputs;
  - the error codes it can give, with their exit codes (a read: 0, 1, 4, 5; a command: 0 to 6);
  - the registry version (CLI-011).
- **`tql status`**: the read `status.get` (CLI-021). It gives:
  - the schema version;
  - the registry version;
  - the last event (number, command, time);
  - the last chain verification;
  - the last backup ("none yet" until backups exist).

  The gate remembers the time and outcome of the last `audit.verify` it answered (none since the service started:
  null).
- **Paging.** `event.list` gains `cursor` (opaque: `tqc1.` and hex) and `fields` (only those fields of each event).
  Its result gains `next_cursor` when there may be more. `tql` passes them as it passes any input, from the registry
  (CLI-013).
- **Every command reachable** (CLI-010): a test walks the real registry and sends each command through `tql`, by its
  words, with placeholder inputs, as a preview.
- **Each exit code** (CLI-014): one case for each of 0 to 6, through `tql`.

## 10. Design principles, applied

| Principle (the founder, 30 November 2026) | Where |
|---|---|
| Detailed design before code | This document, merged before task 1's tests |
| Modular, decoupled | The gate's match becomes a registry of handlers; rules and approvers live in ring 1C and know nothing of HTTP or `tql` |
| Open for extension, closed for change | A new command is a new handler; a new kind of rule is a new `RuleSet`; a new fact is added by a handler. The pipeline is not edited for any of them |
| The service layer: API and cache | Sections 6.3 and 6.5 |
| A hand-check sheet per milestone | `verification/M4/HAND-CHECK.md`, rehearsed as written (M3's lesson) |

## 11. Fixtures

As `test-cases/phase-0-foundation.md`, section 2, with what M4 needs:
- The rule `journal.limit`: a money `journal` command over SGD 500.00 by a manager needs approval; business layer;
  expires after 7 days.
- `mgr`'s permission limits stay as in M3 (SGD 2,000.00 a journal, ten a day).
- For ACC-018, the accountant's role is given `group:journal` without a limit in that test, and a rule holds every
  journal over SGD 2,500.00: the accountant proposes 3,000.00 and it is held; `mgr` (limit 2,000.00) may not approve
  it (exit 5); the owner may (exit 0).
- For "propose only" (ACC-015), `back-office-agent` holds `group:config` as propose only: its `role.add` is held for
  its person or the owner.

## 12. Verification and the task plan

Each task: tests first and their failing run kept; the code; the passing run; deliberate breaks with their script;
the whole check; a report; one pull request, rebase-merged.

| Task | Builds | Cases | Proof, end to end |
|---|---|---|---|
| T0 Design | This document; decision 0007; the note in the catalogue | | Merged before any test |
| T1 The gate in modules | `Handler`, `Registry`, `Pipeline`; every command moved out of the match, unchanged | The whole suite, unchanged; a test that every registry entry has a handler and every handler is in the registry | 321 tests pass before and after; the breaks of earlier tasks still caught |
| T2 The cache of principals | `PrincipalCache` keyed by credential, checked by the epoch | A revoke, a disabled actor, a changed grant, a moved unit: each seen on the next request | Through the service, the cache on |
| T3 The state token | `reads` for each handler; `StateToken`; the check under lock | GAT-011, 015, 016; GAT-002 again with the token | Through `tql`: a preview, another actor's sale, the stale commit |
| T4 Rules | `control.rule`, `rule.set/retire/list`, `ThresholdRules`, the verdict in the pipeline | GAT-023; refuse and warn and hold, each just under, on and over its bound; a rule's dates and unit | Through `tql` |
| T5 Approvals | `pending_command`, hold, `approval.approve/reject`, who may approve, `approved_by` in the event and the chain | GAT-012, 013 (the proposer), 017, 018, 019; ACC-007, ACC-018 | The held journal approved through `tql` |
| T6 Expiry and propose only | The job worker expires requests; propose-only permissions | GAT-013 (expiry); ACC-015's "propose only" | The job's event, seen in `event list` |
| T7 Failures | Fault points (test builds only), the statement time limit, the database away | GAT-014, 022, 024, 025; CLI-022 | The service stopped mid-command, the key retried |
| T8 `tql` for people and for agents | `commands`, `describe`, `status`, tables, `--fields/--limit/--cursor`, never asking | CLI-003, 004, 010, 011, 013, 014, 016, 017, 019, 021 | Each through the real service |
| T9 Files of commands | `apply -f`, the report, the keys from the file | CLI-012, 018; SIM-006 | A day of the shop as a file, applied twice |
| T10 Exit | The approval cells of the table through `tql`; summary; the hand-check sheet, rehearsed; the pace | ACC-010, 011, 014, 015 (approval column) | The exit test of section 1 |

**Task 10 in detail** (written before its tests, 1 December 2026):

- **The approval column, through `tql`** (`crates/ledgerd/tests/access_table.rs`). The shop and its people are set up
  exactly as for ACC-001 (one setup, shared by both tests). The owner sets the rule `journal.big`: a journal over
  SGD 500.00 needs approval, whoever posts it.
  - The manager posts SGD 600.00: held, exit 3. Staff, the accountant, the assistant agent and the back-office agent
    each try to approve it and to reject it: exit 5 each time, nothing written, the request still pending. The owner
    approves it: exit 0, and its event names the manager and `approved_by` the owner (Owner: decide).
  - The owner posts SGD 600.00: held. The manager approves it: exit 0 (Manager: decide, within its limit).
  - The owner posts SGD 3,000.00: held. The manager approves it, then rejects it: exit 5 both times (over its limit
    of SGD 2,000.00).
  - ACC-015's "propose only", as task 6 proved it at the gate: managers and back-office agents may only propose
    access changes. The back-office agent adds the role `cashier`: held, exit 3, rule `propose-only`. Its person, the
    manager, may not decide it (exit 5); the owner approves it: exit 0, and the role is there.
- **The held journal, end to end** (GAT-012, 017, 018 through `tql`): the shop of GAT-011 (five pairs at Bugis), and
  the rule `sale.big` (a manager's journal of more than two pairs needs approval).
  - The manager sells three: held, exit 3, the stock still five. The owner approves: exit 0, the stock two, the event
    names both.
  - The manager sells three again: held. The owner sells two: the stock is zero. The owner approves the held sale: it
    is refused on the stock as it is then, exit 2 with the rule that refused it, nothing moves, and the request is
    closed as refused.
- **The exit test of section 1** is the sum of the tests that prove each of its lines, named in the summary
  (`verification/M4/SUMMARY.md`): GAT-011 and 016 (task 3, through `tql`), the two tests above, CLI-010 and 011
  (task 8), CLI-012 (task 9), and the whole suite.
- **The hand-check sheet** (`verification/M4/HAND-CHECK.md`), with its rehearsal script built as M3's: every command
  line of the sheet appears in the script word for word, and the script is run and kept as evidence. It covers a
  preview and a stale token; a held journal, approved; an agent refused at approval; `tql describe`; a file of
  commands.
- **The summary**: what was built, the cases proven, what changed from the plan, what was found, and the pace.

*As built, task 10:* both tests share the shop of ACC-001 (`shop_with_people`). A held command must be valid when it
is held (the gate checks the plan before holding), so GAT-018 holds two sales while the stock allows each, and the
first approval leaves too little for the second. The approval column also gives the back-office agent's role the
permission to decide, so that "agents never decide" is shown on its own, not hidden behind a missing permission. The
first rehearsal of the sheet found three faults in task 8's tables against the real service's answers, fixed before
this task closed (`../../verification/M4/fix-tql-tables.md`, #49).

**Breaks that the tests must catch**, at least: the token check skipped; a token that binds versions but not the
command's inputs; a version read without its lock; a held command that moves a balance; an approver who is the
proposer; an agent approving; an approver over their own limit; the approval committing on the old state; the rule
that held a command also applied to its approval (no approval could ever commit); an expired request still approvable;
a cache entry kept across an epoch change; a fault point compiled into the release build; a line of a file applied
under another line's key.

## 13. Open points and risks

| Point | Plan |
|---|---|
| T1 is a large move of code | No behaviour changes in T1; the whole suite and every earlier break script must pass on it unchanged. If a break script's anchor moves with the code, the script is updated in the same task and run again |
| Who may approve when nobody qualifies | The command is still held, with an empty list of approvers, and the owner (who holds everything) can always decide. The reply says so |
| A rule changed while a command is held | The approval runs the command on the state at that moment with the rules of that moment, the holding rule set aside; a stricter rule can still refuse it |
| Several approvals in a row (two people) | Not in v1. One approval decides |
| The token's size | Versions of tens of rows; base64 text; no signature, because a forged token can do no more than a commit without one (judged on the state as it is) |
| `apply -f` syntax | `tql`'s own words, so a person learns one syntax. A JSON-lines form for agents can be added later without changing the report |
