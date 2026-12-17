# Phase 0: Foundation. Detailed Design

| | |
|---|---|
| Status | Draft v0.1. No code exists yet. |
| Date | 23 November 2026 |
| Parents | `../PRD.md`, `../ARCHITECTURE.md`, `../VERIFICATION.md`, `README.md` (conventions) |

## 1. Scope and exit test

Phase 0 builds what every later phase stands on, and the tools that prove it.

| In | Out (later phases) |
|---|---|
| The business simulator (first world: a shop), the answer-key model, the case format and the suite runner | Modules (Stock, Sales, Customers): phase 1 |
| The kernel: parties, items, accounts, documents, entries, events | Packs: phase 1 |
| The command gate, dry run, idempotency, approvals, reversal | The reporting model: phase 1 |
| Actors, roles, permissions, row-level security | The agent tools: phase 1 |
| Organisation units, and dimensions such as project, cost centre and channel | The counter till and single sign-on: phase 2 |
| The data dictionary and custom fields | Connectors: phase 2 |
| The rules engine with effective dates, on our own expression evaluator | Hosted service and groups of businesses: phase 3 |
| `tql`, generated from the command registry | |

**Exit test:** invariant tests pass; no write path exists outside the gate; the simulator's phase-0 scenarios run end
to end through `tql` and match the answer key.

## 2. Development plan

Test design comes first (`VERIFICATION.md`, section 2), so the simulator and the case format are built before the
kernel. The build order across all phases, by milestone and task, is in `DEV-PLAN.md`; the rules of the build are in
`../DEV-RULES.md`; **the test cases of this phase, 233 of them, are in `test-cases/phase-0-foundation.md`**.

| No. | Work package | Size | Depends on | Done when |
|---|---|---|---|---|
| P0-01 | Repository, build, continuous integration, commit guardrails | S | | A change cannot merge without the suite |
| P0-02 | Case file format and suite runner | M | P0-01 | A hand-written case runs and reports pass or fail |
| P0-03 | Business simulator (first world: a shop) and answer-key model, phase-0 subset (master data, quantity and money journals) | L | P0-02 | Same seed gives the same inputs and the same answer key |
| P0-04 | Kernel schema, kernel functions, invariants, holds | L | P0-01 | Property tests cannot unbalance an entry, oversell through a hold, or alter history |
| P0-05 | Event store: idempotency, hash chain, reversal | M | P0-04 | A replayed key changes nothing; a reversal restores the prior state |
| P0-06 | Actors, credentials, roles, permissions, row-level security | M | P0-04 | The can-and-cannot table passes for the starter roles |
| P0-07 | Command registry and gate pipeline, dry run, state token | L | P0-05, P0-06 | Dry run and commit agree on every case; a stale state token is refused |
| P0-08 | Data dictionary and custom fields | M | P0-07 | A custom field is added, validated, renamed and retired by commands |
| P0-09 | Rules engine, effective dates, approvals | L | P0-07, P0-14 | Inside, on and outside each limit behave as the cases say |
| P0-10 | `tql`: generated commands, describe, apply, exit codes | M | P0-07 | Every registry command is reachable; exit codes match the cases |
| P0-11 | Jobs: reconciliation, approval expiry, audit verification | S | P0-05 | A tampered row is detected; a stale approval expires |
| P0-12 | Phase exit: bypass tests, simulator end to end, documentation | M | all | The exit test above |
| P0-13 | Organisation units and dimensions: the tree, scope by unit, tags on lines, validation | M | P0-06, P0-08 | A manager of one unit cannot read or change another; a line with an unknown or closed dimension value is refused |
| P0-14 | Rule expression evaluator: parser, type check against a command's facts, exact numbers, rendering in words | M | P0-01 | The reference expressions evaluate as the cases say; no expression can loop, write or use floating point |
| P0-15 | Rate tables, calculations with declared inputs, and the record of what each computed value came from | M | P0-08, P0-14 | A calculation gives the same value for the same inputs and date; a changed input is found and handled by the calculation's stated policy |

Estimated effort: 2 S, 9 M, 4 L, about 71 working days. The numbers are names, not an order; "Depends on" gives
the order.

## 3. Design overview

```mermaid
flowchart TB
  TQL["tql (generated from the registry)"]
  API["ledgerd: HTTP API"]
  GATE["Gate pipeline"]
  REG["Command registry"]
  ACC["Access checker"]
  DICT["Data dictionary"]
  RULES["Rules engine and expression evaluator"]
  ORG["Organisation tree and dimensions"]
  KW["Kernel writer"]
  JOBS["Job worker"]
  PG[("PostgreSQL: kernel and foundation schemas")]
  FS["File store"]
  SIM["Simulator, answer key, suite runner"]
  TQL --> API --> GATE
  GATE --> REG
  GATE --> ACC
  GATE --> DICT
  GATE --> RULES
  GATE --> ORG
  GATE --> KW --> PG
  JOBS --> PG
  API --> FS
  SIM --> TQL
```

One process, `ledgerd`, holds the gate and the job worker. `tql` is a client. The simulator drives `tql` exactly as a
shop or an agent would.

**Commands shipped in phase 0**

| Group | Commands |
|---|---|
| Setup | `business.init` |
| Access | `actor.add`, `actor.disable`, `credential.issue`, `credential.revoke`, `role.add`, `role.grant`, `role.revoke`, `permission.set` |
| Organisation | `unit.add`, `unit.update`, `unit.move`, `unit.close`, `dimension.define`, `dimension.retire`, `dimvalue.add`, `dimvalue.update`, `dimvalue.close` |
| Dictionary | `field.add`, `field.rename`, `field.retire` |
| Rules | `rule.set`, `rule.retire` |
| Calculations | `ratetable.define`, `raterow.set`, `calculation.define`, `calculation.retire`, `calculation.recheck` |
| Master data | `party.add`, `party.update`, `party.merge`, `item.add`, `item.update`, `variant.add`, `variant.update`, `account.add`, `externalid.map` |
| Entries | `journal.post` (a balanced money or quantity entry as a `journal` document; with `--pending` it places a hold), `hold.post`, `hold.void` |
| History | `event.reverse`, `approval.approve`, `approval.reject`, `party.redact` (the gate itself writes `approval.request` and `approval.expire`) |
| Read | `record.get` (with `--as-of`), `event.list`, `audit.verify`, `commands`, `describe` |

## 4. Database design

All tables carry `business_id`, `created_event_id` and the two times unless noted. The core has three rings, each
with its own schema (`DEPENDENCIES.md`, section 3): `foundation` (identity and structure), `kernel` (the record) and
`control` (access, rules, calculations, approvals, jobs). A foreign key points to its own schema or a lower one.

The lists below group the tables as they are used. Their schemas are:

| Schema | Tables |
|---|---|
| `foundation` | `actor`, `credential`, `org_unit`, `dimension`, `dimension_value`, `record_type`, `field_def`, `attachment` |
| `kernel` | Every table of section 4.1 except `pending_command`, `derivation` and `job`; and `workflow_move` and `numbering` of section 4.2 |
| `control` | `role`, `permission`, `actor_role`, `rule`, `rate_table`, `rate_row`, `calculation`, `access_log`; and `pending_command`, `derivation`, `job` |

**One business, one database.** That is the scope now. The tables still carry `business_id`, every unique key and
index begins with it, and the business is read from the session, so a hosted service with many businesses can be
added later without rewriting the foundation (`DEPENDENCIES.md`, section 9). Isolation between businesses is not
built or tested in this phase.

### 4.1 Kernel tables

| Table | Key columns | Notes |
|---|---|---|
| `event` | `seq`, `id`, `command`, `inputs`, `result`, `actor_id`, `on_behalf_of`, `reason`, `source`, `idempotency_key`, `correlation_id`, `reverses_event_id`, `prev_hash`, `hash` | Append-only. Unique on (`business_id`, `idempotency_key`). Written last in its transaction; foreign keys to it are deferred. Personal inputs are replaced by record ids before the event is stored, so the hash chain holds no personal data |
| `party` | `id`, `kind` (person, organisation), `status` | Identity only; content is in versions |
| `party_version` | `party_id`, `version`, `name`, `contacts`, `custom`, `superseded_by_event_id` | The current version has no `superseded_by_event_id`. Personal fields live only here, and can be blanked by `redact_party` |
| `party_role` | `party_id`, `role` | One party, several roles. The roles are data: customer, supplier, employee and own business ship with the core; a pack adds others, such as patient or member |
| `item` | `id`, `kind`, `status` | Anything the business counts or sells. `kind` is data: a good, a service, an hour of work, a day of leave |
| `item_version` | `item_id`, `version`, `name`, `unit`, `custom`, `superseded_by_event_id` | |
| `item_variant` | `id`, `item_id`, `sku`, `barcode`, `attributes`, `status` | The thing counted. Every item has at least one. Attributes such as size and colour are optional and come from a trade pack. Unique `sku` and `barcode` per business |
| `account` | `id`, `kind` (money, quantity, boundary), `code`, `name`, `parent_id`, `currency`, `allow_negative`, `org_unit_id` | A quantity account holds counts of items: a stockroom holds goods (a location, which belongs to an organisation unit), a leave account holds days. Boundary accounts stand for the outside: suppliers, customers, adjustments, entitlements granted |
| `document` | `id`, `doc_type`, `number`, `status`, `party_id`, `org_unit_id`, `location_account_id`, `effective_at`, `currency`, `total_minor`, `custom` | The header is immutable except `status`, which moves only through `set_document_status` |
| `document_line` | `document_id`, `line_no`, `variant_id`, `description`, `quantity`, `unit_price_minor`, `discount_minor`, `tax_code`, `tax_minor`, `total_minor`, `dims`, `custom` | Immutable. `dims` holds one value per dimension, for example the project and the channel |
| `document_status` | `document_id`, `status`, `event_id`, `at` | History of status moves |
| `entry` | `id`, `document_id`, `event_id`, `kind` (money, quantity), `phase` (posted, pending, void), `resolves_entry_id`, `expires_at`, `effective_at`, `reverses_entry_id` | Append-only. A pending entry is a hold. It is never changed: it is resolved once, by a new entry with phase `posted` or `void` whose `resolves_entry_id` points to it |
| `entry_line` | `entry_id`, `account_id`, `variant_id`, `party_id`, `org_unit_id`, `dims`, `quantity`, `amount_minor`, `currency` | Signed. Append-only. Per entry: amounts sum to zero per currency; quantities sum to zero per variant. `party_id` is the sub-ledger: which customer owes, which supplier is owed |
| `balance` | `account_id`, `variant_id`, `party_id`, `currency`, `quantity_posted`, `quantity_pending_out`, `amount_posted_minor`, `amount_pending_out_minor`, `version`, `updated_event_id` | A cache maintained by `post_entry`; proven by the reconciliation job. Available is posted minus pending out. `version` rises on every change and feeds the state token |
| `external_id` | `record_type`, `record_id`, `source`, `external_id` | Unique on (`source`, `external_id`) |
| `pending_command` | `id`, `command`, `inputs`, `proposed_by`, `rule_id`, `status`, `decided_by`, `decided_event_id`, `expires_at` | Commands waiting for approval |
| `derivation` | `id`, `target_kind` (entry line, document line), `target_id`, `calculation_code`, `calculation_version`, `inputs`, `as_of`, `event_id` | What a computed value came from: the calculation, its version, and the record versions and rate rows it read. Append-only |
| `job` | `id`, `kind`, `run_at`, `payload`, `status`, `attempts`, `locked_by`, `locked_until` | The work queue (`FOR UPDATE SKIP LOCKED`) |

### 4.2 Foundation tables

| Table | Key columns | Notes |
|---|---|---|
| `actor` | `id`, `kind` (person, agent, service), `display_name`, `principal_actor_id`, `status` | An agent's principal is the person or role it works for |
| `credential` | `id`, `actor_id`, `kind`, `secret_hash`, `expires_at`, `revoked_at` | Only hashes are stored |
| `role` | `id`, `code`, `name`, `origin` (core, pack, business) | |
| `permission` | `id`, `role_id`, `resource_kind` (command, subject, field_class), `resource`, `scope_kind` (all, unit, location, own; dimension joins in phase 2), `limits` | `limits`: amount, quantity, count per period |
| `actor_role` | `actor_id`, `role_id`, `org_unit_ids`, `location_account_ids`, `valid_from`, `valid_to` | The scope of a grant. A unit in the list covers everything under it |
| `org_unit` | `id`, `parent_id`, `kind`, `code`, `name`, `path`, `status` | The tree inside a business: division, branch, department, shop. One root, created by `business.init`. `kind` is a label from a list the business can extend. `path` makes "this unit and everything under it" one indexed comparison |
| `dimension` | `code`, `name`, `value_source` (own list, record type), `record_type`, `applies_to` (documents, entries, both), `origin`, `status` | Tags the business defines, such as project, cost centre or channel. A pack can ship some |
| `dimension_value` | `id`, `dimension_code`, `code`, `name`, `parent_id`, `record_id`, `valid_from`, `valid_to`, `status` | Values can form a tree and carry dates. When the source is a record type, each value is a record, for example a project with its customer and dates |
| `record_type` | `code`, `kind` (party, item, variant, document, line), `origin` | Custom document types arrive with packs |
| `field_def` | `id`, `record_type`, `name`, `data_type`, `required`, `default_value`, `allowed_values`, `field_class`, `editable_by`, `personal_data`, `groupable`, `origin`, `status`, `version` | The data dictionary |
| `workflow_move` | `doc_type`, `from_status`, `to_status`, `permission` | Allowed status moves |
| `rule` | `id`, `layer`, `code`, `applies_to`, `org_unit_id`, `condition`, `effect`, `params`, `valid_from`, `valid_to`, `origin`, `status`, `version` | Layers: module, country, trade, business. Invariants are code and constraints. A business rule may be set at one unit; it then applies to that unit and below |
| `rate_table` | `code`, `name`, `key_columns`, `value_columns`, `origin` | A dated lookup table: tax rates, contribution bands, leave days by grade |
| `rate_row` | `table_code`, `keys`, `values`, `valid_from`, `valid_to`, `origin`, `event_id` | One row, valid between two dates. A change adds a row; old rows stay for old dates |
| `calculation` | `code`, `version`, `inputs`, `expression`, `output`, `on_input_change` (adjust, keep, flag), `valid_from`, `valid_to`, `origin`, `status` | A named formula with declared inputs: record fields and rate tables. Data from a pack or the business |
| `numbering` | `doc_type`, `prefix`, `next_no` | A locked counter: numbers have no gaps |
| `attachment` | `id`, `sha256`, `media_type`, `size`, `storage_ref` | The file itself is in the file store |
| `access_log` | `seq`, `actor_id`, `subject`, `field_classes`, `purpose`, `at` | Reads of sensitive or personal data. Append-only |

### 4.3 Entity-relationship diagram

```mermaid
erDiagram
  ACTOR ||--o{ EVENT : makes
  ACTOR ||--o{ ACTOR_ROLE : holds
  ROLE ||--o{ ACTOR_ROLE : granted_as
  ROLE ||--o{ PERMISSION : has
  EVENT ||--o{ DOCUMENT : creates
  EVENT ||--o{ ENTRY : posts
  EVENT ||--o| EVENT : reverses
  DOCUMENT ||--|{ DOCUMENT_LINE : has
  DOCUMENT ||--o{ DOCUMENT_STATUS : moves_through
  DOCUMENT ||--o{ ENTRY : causes
  DOCUMENT }o--o| PARTY : with
  DOCUMENT_LINE }o--o| ITEM_VARIANT : of
  ENTRY ||--|{ ENTRY_LINE : has
  ENTRY ||--o| ENTRY : resolves
  ENTRY_LINE }o--|| ACCOUNT : moves
  ENTRY_LINE }o--o| ITEM_VARIANT : counts
  ENTRY_LINE }o--o| PARTY : sub_ledger
  ACCOUNT ||--o{ BALANCE : summarised_in
  BALANCE }o--o| ITEM_VARIANT : per_variant
  BALANCE }o--o| PARTY : per_party
  ITEM ||--|{ ITEM_VERSION : versioned_as
  ITEM ||--o{ ITEM_VARIANT : has
  PARTY ||--|{ PARTY_VERSION : versioned_as
  PARTY ||--o{ PARTY_ROLE : plays
  RECORD_TYPE ||--o{ FIELD_DEF : defines
  ORG_UNIT ||--o{ ORG_UNIT : contains
  ORG_UNIT ||--o{ DOCUMENT : owns
  ORG_UNIT ||--o{ ACCOUNT : runs_location
  ORG_UNIT ||--o{ ENTRY_LINE : booked_to
  ACTOR_ROLE }o--o{ ORG_UNIT : scoped_to
  DIMENSION ||--o{ DIMENSION_VALUE : has
  RATE_TABLE ||--o{ RATE_ROW : has
  CALCULATION ||--o{ DERIVATION : produced
  ENTRY_LINE ||--o| DERIVATION : explained_by
  RULE }o--|| RECORD_TYPE : applies_to
  PENDING_COMMAND }o--|| ACTOR : proposed_by
  EVENT {
    bigint seq PK
    uuid id UK
    text command
    jsonb inputs
    jsonb result
    uuid actor_id FK
    text idempotency_key UK
    bytea prev_hash
    bytea hash
  }
  ORG_UNIT {
    uuid id PK
    uuid parent_id FK
    text kind
    text code UK
    text path
    text status
  }
  DIMENSION_VALUE {
    uuid id PK
    text dimension_code FK
    text code
    uuid parent_id FK
    date valid_from
    date valid_to
  }
  ENTRY {
    uuid id PK
    uuid document_id FK
    uuid event_id FK
    text kind
    text phase
    uuid resolves_entry_id FK
    timestamptz expires_at
    timestamptz effective_at
  }
  BALANCE {
    uuid account_id FK
    uuid variant_id FK
    uuid party_id FK
    text currency
    numeric quantity_posted
    numeric quantity_pending_out
    bigint amount_posted_minor
    bigint amount_pending_out_minor
    bigint version
  }
  ENTRY_LINE {
    uuid entry_id FK
    uuid account_id FK
    uuid variant_id FK
    uuid party_id FK
    uuid org_unit_id FK
    jsonb dims
    numeric quantity
    bigint amount_minor
    text currency
  }
  DOCUMENT {
    uuid id PK
    text doc_type
    text number UK
    text status
    timestamptz effective_at
    jsonb custom
  }
```

### 4.4 Kernel functions and constraints

`ledger_app` cannot insert, update or delete in `kernel` tables. It calls these functions, owned by `ledger_owner`:

| Function | Does | Enforces |
|---|---|---|
| `kernel.post_entry` | Inserts an entry and its lines, posted or pending; updates `balance` under row locks taken in a fixed order (account, then variant, then party) | Lines balance; for an account with `allow_negative = false`, available cannot go below zero |
| `kernel.add_record` | First writes a master record: an account, an item with its variants, a party, with its first version where the record has versions | Codes and SKUs are unique in the business; an item has at least one variant; a money account has a currency |
| `kernel.resolve_hold` | Posts or voids a pending entry with a new entry that points to it | A hold is resolved once; a post cannot exceed the hold |
| `kernel.add_version` | Adds a version of a party or item and marks the previous one superseded | One current version |
| `kernel.create_document` | Inserts a document and its lines; takes the next number | No gaps in numbers; custom fields were validated |
| `kernel.set_document_status` | Moves a status and records it | The move exists in `workflow_move` |
| `kernel.append_event` | Writes the event last, with its result; computes `seq` and the hash | Unique idempotency key; hash chain; one event per transaction |
| `kernel.redact_party` | Blanks personal fields in every version of a party | Only personal fields change; an event records who asked and why |

Every document names its organisation unit, and its entry lines copy it, so row-level security filters both by unit.
Entries balance for the business as a whole, not per unit: a unit's result is a report, not a separate set of books.

Constraints: a deferred constraint trigger re-checks every entry's balance at commit; triggers refuse `UPDATE` and
`DELETE` on `event`, `entry`, `entry_line`, `document_line` and `access_log`; foreign keys are deferred to the end
of the transaction so the event can be written last.

`append_event` takes a transaction-level advisory lock per business, so events of one business are strictly ordered.
A small shop commits far fewer than one command per second; the lock is not a bottleneck.

## 5. Services design

```mermaid
classDiagram
  class Gate {
    +execute(request, ctx) Outcome
    +dry_run(request, ctx) Preview
  }
  class CommandRegistry {
    +get(name) CommandDefinition
    +list() CommandDefinition[]
    +describe(name) Contract
  }
  class CommandDefinition {
    +name
    +input_schema
    +permission
    +examples
    +handler
  }
  class CommandHandler {
    <<interface>>
    +load(inputs, tx) State
    +plan(inputs, state) Plan
  }
  class Plan {
    +documents
    +entries
    +holds
    +versions
    +status_moves
    +facts
  }
  class StateToken {
    +balance_versions
    +record_versions
    +still_current(tx) bool
  }
  class AccessChecker {
    +authenticate(credential) Actor
    +authorize(actor, definition, inputs) Decision
    +set_session(tx, actor)
  }
  class Dictionary {
    +validate(record_type, custom) Result
    +visible_fields(actor, record_type) Field[]
  }
  class RuleEngine {
    +evaluate(definition, plan, at) Verdict
  }
  class Rule {
    +layer
    +org_unit
    +condition
    +effect
    +valid_from
    +valid_to
  }
  class ExpressionEvaluator {
    +parse(text) Expression
    +check(expression, facts_schema) Result
    +evaluate(expression, facts) Value
    +in_words(expression) Text
  }
  class OrgTree {
    +subtree(unit) Unit[]
    +unit_of(location) Unit
    +move(unit, new_parent)
  }
  class Dimensions {
    +validate(dims, at) Result
    +values(dimension, at) Value[]
  }
  class RateTables {
    +lookup(table, keys, at) Values
  }
  class Calculator {
    +run(calculation, facts, at) Value
    +record(target, calculation, inputs) Derivation
    +affected_by(changed_input) Derivation[]
  }
  class KernelWriter {
    +apply(plan, tx)
    +resolve_hold(hold, outcome, tx)
    +redact_party(party, tx)
    +append_event(event, tx)
  }
  class Approvals {
    +hold(request, rule) PendingCommand
    +approve(id, actor) Outcome
    +reject(id, actor)
  }
  class EventStore {
    +find_by_key(key) Event
    +feed(after_seq) Event[]
    +verify_chain() Report
  }
  Gate --> CommandRegistry
  Gate --> AccessChecker
  Gate --> Dictionary
  Gate --> RuleEngine
  Gate --> KernelWriter
  Gate --> Approvals
  Gate --> EventStore
  Gate ..> StateToken : issues and checks
  CommandRegistry o-- CommandDefinition
  CommandDefinition --> CommandHandler
  CommandHandler ..> Plan : produces
  RuleEngine o-- Rule
  RuleEngine --> ExpressionEvaluator
  AccessChecker --> OrgTree
  Gate --> Dimensions
  Calculator --> ExpressionEvaluator
  Calculator --> RateTables
  CommandHandler ..> Calculator : computes with
  KernelWriter ..> Plan : applies
```

**The gate pipeline**, in order:

1. **Authenticate** the credential to an actor. The actor comes from the credential only, never from anything the
   caller writes.
2. **Find** the command in the registry and **check permission to run it** at all (an agent never has more than the
   person it acts for). A caller who may not run a command learns nothing about its inputs.
3. **Validate** the inputs against the command's schema and the data dictionary, including the organisation unit and
   any dimension values on the date.
4. **Replay check:** if the idempotency key exists for the same actor with the same inputs, return the stored result,
   marked as replayed. With different inputs, or from another actor, refuse with `conflict`.
5. **Authorize scope and limits** for these inputs. Limits are counted from committed events, so they are exact; a
   command that was later reversed still counts.
6. **Open a transaction**, set the business, actor, units and locations for this transaction only (the scope is read
   by row-level security; the business is read by the kernel functions, and no function takes it as an argument),
   and let the handler **load** the state it needs, with row locks on the balances it will change.
7. **Plan:** the handler returns a plan (documents, entries, versions, status moves) and the facts rules may use.
   Handlers do not write.
8. **Evaluate rules** against the plan at the document's effective date: refuse, hold for approval, warn, start a
   follow-up, or allow. Every rule that applies is evaluated. A rule that cannot be evaluated refuses.
9. **Dry run:** return the plan as a preview, with a **state token** (the versions of the balances and records it
   read), and roll back. **Commit:** if the request carries a state token and that state has changed, answer
   `conflict`. Otherwise the kernel writer applies the plan through the kernel functions and appends the event; the
   database re-checks the invariants at commit.

Because a dry run and a commit share steps 1 to 8, they cannot disagree.

**Settled while the test cases were written** (`test-cases/phase-0-foundation.md`, section 10):

- A refusal names every rule that refused, the stricter layer first.
- A follow-up effect runs after the commit, once, as its own command with its own event, which names the first as
  its cause.
- `tql apply -f` carries on after a bad line and reports every line; its exit code is the worst outcome;
  `--stop-on-error` stops at the first.
- After a field is renamed, its old name is refused with a pointer to the new one.

**Holding for approval.** When a rule asks for approval, the gate stores the request in `pending_command` and
appends an event, `approval.request`, naming the command, the proposer, the rule and who may approve. It changes no
balance. A waiting request is therefore part of the history and appears in the event feed, where a notifier can
pick it up (phase 1). Expiry is an event too (`approval.expire`), written by a job.

**Rules engine.** A condition is written in a small subset of a CEL-style expression language (`EXPLORATION.md`,
E6) over the plan's facts: comparisons, `and`, `or`, `not`, arithmetic, `in`, `sum`, `count`, `min`, `max` over
lines, a `lookup` in a rate table, and differences between dates. It has no loops, no side effects and no access to anything outside the facts. Evaluation order follows the
layers; all applicable rules are evaluated and the strictest effect wins (refuse over approval over warn).

The evaluator is our own (`EXPLORATION.md`, E6): a parser, a type check against the command's declared facts when a
rule is saved, an interpreter with exact integers and decimals and no floating point, and a renderer that shows the
rule back in plain words from the same tree. It has a size limit and a step limit.

A business rule applies to the whole business or to one organisation unit and everything under it. Because the
strictest effect wins, a unit's rule can only tighten what the business allows.

**Calculations.** Rules judge; calculations compute. A value that depends on other data is produced by a
calculation: a named, versioned, dated formula in the same expression syntax, with **declared inputs** (fields of
records, and rate tables). A handler or a pack's composite command asks the calculator for the value; the
calculator reads the inputs as of the effective date, evaluates, and records a derivation: which calculation and
version, and which record versions and rate rows it read. Three consequences:

- The logic is data. A tax, a leave entitlement or a contribution is changed by a new version of a calculation or a
  new row of a rate table, with a date, by a command. Nothing is hidden in code for one customer, and no model works
  anything out.
- Every computed figure can explain itself: `tql explain` shows the formula, the inputs and their values.
- Dependencies are known. When an input changes later (an employee's grade, a join date corrected, a rate), the
  calculator finds the derivations that read it and applies the calculation's own policy: **adjust** (run again and
  post only the difference, as a new entry linked to the change), **keep** (history stands; the change applies from
  its date on), or **flag** (a task for a person). Tax on a past sale is `keep`; a leave entitlement is `adjust`.
  Nothing is recomputed silently.

**`tql`** asks `ledgerd` for the registry and builds its sub-commands from it, so a new command needs no new CLI code.
The registry is cached locally with its version. It follows the seven principles of `EXPLORATION.md`, E7: one reply
envelope (`ok`, `type`, `schema_version`), no prompts, a key on every write, `--dry-run` with the state token,
stable exit codes, `--fields`, `--limit` and `--cursor` to save context, and `tql describe` for the contract.

**Simulator.** A separate program with three parts: the generator (catalogue, people, calendar), the answer-key
model (a plain in-memory ledger that shares no code with `ledgerd`), and the suite runner (feeds cases through `tql`,
then compares the database with the answer key). A world is a set-up, commands in time order, the outcome each must
have, and the answer key at every day end. A day ends at midnight by the business's own clock. A world checks itself:
a command that must be recorded and that the answer key refuses, or a planted refusal the answer key would accept, is
a fault of the world, and none is produced (`../decisions/0004-simulator-worlds.md`).

## 6. Messages and communication

**Synchronous: HTTP with JSON** (`tql`, later the agent's tools and the counter till)

| Method and path | Purpose |
|---|---|
| `POST /v1/commands/{name}` with `?dry_run=true` | Run or preview a command. Header `Idempotency-Key` |
| `GET /v1/commands`, `GET /v1/commands/{name}` | The registry and one command's contract |
| `POST /v1/approvals/{id}/approve`, `.../reject` | Decide a held command |
| `GET /v1/records/{type}/{id}?as_of=` | A record now, or as it was |
| `GET /v1/events?after={seq}&wait=30` | The event feed, with long polling |
| `GET /v1/audit/verify` | Verify the hash chain |
| `GET /healthz` | Liveness |

Authentication is a bearer credential per actor. Every response carries the `correlation_id`.

**Asynchronous, inside PostgreSQL**

| Mechanism | Use |
|---|---|
| The `event` table as an ordered feed | Consumers read after their last `seq`. At least once, in order |
| `LISTEN/NOTIFY` on `ledger_event` | Wakes long polls and the job worker; carries no data |
| The `job` table | Reconciliation, approval expiry, hold expiry, hash-chain verification |

There is no broker in phase 0. Messages use the envelope of `README.md`, section 2.4.

## 7. Audit

| What is recorded | Where | Notes |
|---|---|---|
| Every change: command, inputs, result, actor, on whose behalf, reason, source, times | `event` | The source names the chat message, file hash or outside order |
| Every status move | `document_status` | Linked to its event |
| Every request for approval, approval, rejection and expiry | `pending_command` and its events | Proposer and approver are both named |
| Every configuration change (fields, rules, roles, permissions) | `event` | Configuration is changed only by commands |
| Reads of sensitive or personal data | `access_log` | Who, what, which field classes, when |
| Sign-in and credential use | `access_log` | Failures included |

- **Tamper evidence.** Each event's `hash` covers the previous hash and its own content. `tql audit verify` and a
  nightly job recompute the chain. The latest hash can be printed on a period report, so an outside copy exists.
- **Reconstruction.** Any record "as it was on a date" is rebuilt from versions and events.
- **Reversal, not deletion.** A reversal is a new event that points to the original; both remain.
- **Personal values are outside the chain by design.** A change to a personal field is still an event that names the
  record and the fields changed; the values themselves are not hashed, so they can be erased later.
- **Who may read the audit trail:** Owner and Accountant by default.

## 8. Roles, permissions and data access control

**Model.** Actor, role, permission, grant with scope.

| Concept | Design |
|---|---|
| Permission | (`resource_kind`, `resource`, `scope_kind`, `limits`). A command, a report subject, or a field class |
| Scope | `all`, `unit` (the grant lists organisation units; each covers everything under it), `location` (the grant lists stock locations), `own` (records the actor created) |
| Limits | Amount per command, quantity per command, count per day; counted from events |
| Field classes | `public`, `internal`, `cost`, `personal`. A role sees a field only if it holds that class |
| Agent binding | An agent's effective permissions are the intersection of its own role and its principal's. Events record `on_behalf_of` |
| Separation of duties | A rule on approval commands: the approver is not the proposer |
| Approvals come from people | `approval.approve` and `approval.reject` are refused for actors of kind agent, whatever their role |

**Starter roles in phase 0** (the module commands join in phase 1)

| Role | Master data | Journals | Configuration | Approvals | Audit trail | Field classes |
|---|---|---|---|---|---|---|
| Owner | All | All | All | All | Read | All |
| Manager | All | Post, with limits | Fields | Up to the business's limit | | public, internal, cost, personal |
| Staff | Read; add customers | | | | | public, internal, personal |
| Accountant | Read | Read | | | Read | public, internal, cost |
| Assistant agent | Read; add customers | | | | | As its principal, at most Staff |
| Back-office agent | As its principal | As its principal, with limits | Propose only | | | As its principal |

**Levels.** Access follows the structure, and a grant at one level applies to everything below it.

| Level | What it is | Example | From |
|---|---|---|---|
| Group | Several businesses under one owner | A retail company and a wholesale company | Phase 3 |
| Business | One legal entity: its own books, tax registration and numbering. The unit of isolation | Lian Shoes Pte. Ltd. | Phase 0 |
| Organisation unit | A node of the tree inside a business | Retail division, then the Bugis shop | Phase 0 |
| Location | A place where stock is kept | The Bugis stockroom | Phase 0 |
| Dimension | A tag across the tree | Project "December pop-up"; channel "online" | Phase 0 as a tag; as an access scope in phase 2 |

Master records (parties, items) are shared by all units of a business. A unit that needs its own books is not a
unit: it is a separate business in a group.

**Reversal.** An actor may reverse an event it made itself, within a time limit the business sets; reversing someone
else's event needs Manager or Owner. The same holds for an agent and its own events.

**Enforcement at three levels**

1. **The gate** checks permission, scope and limits before a command is planned.
2. **Row-level security** on every table uses the session's actor, units and locations, so a read cannot return
   another unit's or location's rows even if a query is wrong. The service's role does not own the tables.
3. **Field visibility** is applied in the database: read views pass custom fields through `foundation.visible`, which
   removes fields whose class the session's actor does not hold.

## 9. Sequence diagrams

### 9.1 Dry run, then commit

```mermaid
sequenceDiagram
  participant C as Caller
  participant G as Gate
  participant H as Handler
  participant R as Rules
  participant K as Kernel functions
  C->>G: journal.post, dry run
  G->>G: authenticate, check permission, validate, check replay, check scope and limits
  G->>H: load and plan
  H-->>G: plan and facts
  G->>R: evaluate at the effective date
  R-->>G: allow
  G-->>C: preview of documents, entries and balances, with a state token
  C->>G: journal.post, commit, same key and the state token
  G->>H: load with row locks, plan
  G->>R: evaluate
  G->>K: create_document, post_entry, append_event
  K-->>G: committed, invariants hold
  G-->>C: result with event id and document number
```

### 9.2 A command held for approval

```mermaid
sequenceDiagram
  participant S as Staff
  participant G as Gate
  participant R as Rules
  participant O as Owner
  S->>G: journal.post over the limit
  G->>R: evaluate
  R-->>G: needs approval, rule id
  G->>G: append the approval.request event
  G-->>S: waiting for approval, pending id
  O->>G: approval.approve pending id
  G->>G: approver is not the proposer
  G->>G: plan again on the current state
  G->>R: evaluate again without the approval rule
  G-->>O: committed, proposer and approver recorded
```

### 9.3 Reversal

```mermaid
sequenceDiagram
  participant C as Caller
  participant G as Gate
  participant K as Kernel functions
  C->>G: event.reverse EV-000482, reason
  G->>G: authorize, load the original event
  G->>G: plan mirror entries and status moves
  G->>K: post_entry with reverses_entry_id, append_event with reverses_event_id
  K-->>G: committed
  G-->>C: balances equal the state before the original
```

### 9.4 A repeated request

```mermaid
sequenceDiagram
  participant C as Caller
  participant G as Gate
  participant E as Event store
  C->>G: command with key K
  G->>E: find K
  E-->>G: not found
  G-->>C: committed
  C->>G: the same command with key K, after a lost reply
  G->>E: find K
  E-->>G: found, same inputs
  G-->>C: the stored result, marked as replayed
```

### 9.5 A command and a read, scoped by organisation unit

```mermaid
sequenceDiagram
  participant M as Manager of the Retail unit
  participant G as Gate
  participant O as Organisation tree
  participant P as PostgreSQL
  M->>G: journal.post for the Bugis shop, channel shop
  G->>O: is the Bugis shop under Retail
  O-->>G: yes
  G->>G: check the dimension value is open on the date
  G->>P: write, with the session's units set
  G-->>M: done
  M->>G: record.get for a document of the Wholesale unit
  G->>P: read under row-level security
  P-->>G: no rows
  G-->>M: not found
```

### 9.6 A computed value, and a later change to one of its inputs

```mermaid
sequenceDiagram
  participant H as Handler or pack command
  participant C as Calculator
  participant R as Rate tables
  participant K as Kernel writer
  participant J as Job worker
  H->>C: run the calculation as of the date
  C->>R: lookup with the record's fields
  R-->>C: the row valid on that date
  C-->>H: the value, with the inputs it read
  H->>K: post the entry and record its derivation
  Note over J: later, a command changes one of those inputs
  J->>C: which derivations read this input
  C-->>J: the affected values
  alt policy is adjust
    J->>C: run again as of each date
    J->>K: post only the difference, linked to the change
  else policy is keep
    J->>J: nothing in the past changes
  else policy is flag
    J->>K: a task for a person
  end
```

## 10. State diagrams

### 10.1 A command

```mermaid
stateDiagram-v2
  [*] --> Received
  Received --> Invalid : schema or dictionary fails
  Received --> Forbidden : permission, scope or limit
  Received --> Previewed : dry run
  Received --> Refused : a rule refuses
  Received --> PendingApproval : a rule asks for approval
  Received --> Committed : allowed
  PendingApproval --> Committed : approved and still valid
  PendingApproval --> Refused : approved but no longer valid
  PendingApproval --> Rejected : rejected
  PendingApproval --> Expired : not decided in time
  Committed --> Reversed : event.reverse
  Invalid --> [*]
  Forbidden --> [*]
  Previewed --> [*]
  Refused --> [*]
  Rejected --> [*]
  Expired --> [*]
  Reversed --> [*]
```

### 10.2 A master record

```mermaid
stateDiagram-v2
  [*] --> Active
  Active --> Active : update adds a version
  Active --> Merged : merged into another record
  Active --> Retired : retired, history kept
  Retired --> Active : restored
  Merged --> [*]
```

### 10.3 A field definition

```mermaid
stateDiagram-v2
  [*] --> Active : field.add
  Active --> Active : field.rename keeps the id
  Active --> Retired : field.retire, data kept
  Retired --> Active : restored
```

### 10.4 A credential

```mermaid
stateDiagram-v2
  [*] --> Issued
  Issued --> Revoked : credential.revoke
  Issued --> Expired : past its date
  Revoked --> [*]
  Expired --> [*]
```

### 10.5 A hold

```mermaid
stateDiagram-v2
  [*] --> Pending : journal.post with pending
  Pending --> Posted : hold.post, all or part
  Pending --> Voided : hold.void
  Pending --> Expired : time limit reached
  Posted --> [*]
  Voided --> [*]
  Expired --> [*]
```

A part post releases the rest. Each resolution is a new entry that points to the hold. Expiry is not silent: a job
voids the hold as a service actor, with the reason "expired", so the release is an event like any other. Until that
event exists the hold still counts, which keeps the result the same on every run.

### 10.6 An organisation unit

```mermaid
stateDiagram-v2
  [*] --> Open : unit.add
  Open --> Open : unit.update or unit.move
  Open --> Closed : unit.close, when it has no open documents
  Closed --> [*]
```

A closed unit keeps its history and takes no new documents. A dimension value has the same two states
(`dimvalue.add`, `dimvalue.close`), and may also carry dates outside which it cannot be used.

## 11. API and command contracts

**A command request** (`POST /v1/commands/journal.post?dry_run=true`, header `Idempotency-Key`):

```json
{
  "inputs": {
    "kind": "quantity",
    "effective_at": "2026-12-01T10:15:00+08:00",
    "unit": "SHOP-BUGIS",
    "lines": [
      {"account": "LOC-SHOP", "variant": "SHOE-38-BLK", "quantity": "-2", "dims": {"channel": "shop"}},
      {"account": "BND-CUSTOMERS", "variant": "SHOE-38-BLK", "quantity": "2"}
    ]
  },
  "reason": "walk-in sale",
  "source": {"kind": "chat", "ref": "msg-8841"},
  "state_token": null
}
```

**A reply** uses one envelope for success and failure:

```json
{
  "ok": true,
  "type": "preview",
  "schema_version": 1,
  "correlation_id": "0193...",
  "state_token": "st_7f3a...",
  "result": {
    "documents": [{"doc_type": "journal", "number": null}],
    "entries": [{"kind": "quantity", "lines": 2}],
    "balances_after": [{"account": "LOC-SHOP", "variant": "SHOE-38-BLK", "available": "3"}]
  },
  "warnings": []
}
```

```json
{
  "ok": false,
  "type": "error",
  "schema_version": 1,
  "correlation_id": "0193...",
  "error": {
    "code": "refused",
    "rule": {"id": "account.no-negative", "layer": "invariant"},
    "message": "Only 1 of SHOE-38-BLK is available at LOC-SHOP.",
    "facts": {"available": "1", "asked": "2"},
    "retry": false
  }
}
```

**Settled with the contract types** (crate `ledger-api`, milestone M1):

- A success always shows `state_token`, `result` and `warnings`; an error shows `error` and none of them.
- A reply to a request that had a key shows it as `idempotency_key`. The stored answer to a request already seen
  shows `replayed: true`.
- An error for invalid input names the field in `facts.field`, written as a path: `lines[0].quantity`.
- An error with no rule has no `rule` key.
- A request is read strictly: a field the service does not know is an error. A reply is read loosely: a reader skips
  a field it does not know, because fields are only added within a version.
- A reply of a newer `schema_version` is refused by an older reader, not guessed at.
- The registry (`GET /v1/commands`) lists the commands and the reads. Each input has a name, a kind (text, code,
  decimal, integer, time, choice, flag, records), whether it is required, a summary, and, for a choice, its words;
  for a list of records, the fields of each.

**A contract** from `tql describe journal.post` holds: the input schema, required permission, the rules that can
apply (id, layer, words), examples, the error codes it can return, and the registry version.

**Versioning.** Paths carry `/v1`. Fields are only added within a version. A command's own `version` rises when its
inputs change; the old version keeps working for one release.

## 12. Concurrency, transactions and failure modes

| Situation | What happens |
|---|---|
| Two commands want the same last item | The second waits on the row lock, then sees available is zero and is refused |
| A commit follows a dry run, but the state changed in between | With the state token: `conflict`, and the caller previews again. Without it: the rules are simply evaluated on the new state |
| The process stops in the middle of a command | The transaction rolls back; nothing is written; the caller retries with the same key |
| The reply is lost | The caller repeats with the same key and receives the stored result |
| The same key arrives with different inputs | `conflict`; nothing is written |
| Two transactions lock the same rows in different orders | Cannot happen: balance rows are always locked by account, then variant, then party |
| A command runs too long | A statement time limit ends it; the caller gets `error` with `retry` true |
| The database is down | `ledgerd` answers `error` with `retry` true; `tql` exits 1; nothing is queued silently |
| The job worker stops | Jobs stay in the table with their lock time; another worker takes them after it passes |
| A hold is never resolved | It expires at its time limit and the reserved amount becomes available again |
| A unit is moved in the tree | Documents keep the unit they were posted under; totals roll up by the tree as it is now. The move is an event, so the earlier shape can be rebuilt |
| A rule expression does not type-check | It is refused when the rule is saved, with the position of the problem; it never reaches a command |
| An input of a past calculation changes | The calculation's policy decides: the difference is posted as a new entry, or history stands, or a person is asked. `calculation.recheck` shows what would change before anything is written |
| A clock is wrong | `recorded_at` comes from the database server only; `effective_at` far in the future is refused by a rule |

One command is one database transaction at the default isolation level, with explicit row locks on the balances it
changes. Events of one business are ordered by a transaction-level advisory lock.

## 13. Performance and capacity

| Budget (to be measured in P0-12) | Target |
|---|---|
| A command without a model, 95th percentile | Under 300 ms (PRD) |
| Commands per second for one business on a small machine | At least 50 |
| Reading a record "as of" a date | Under 200 ms |
| Verifying one year of a busy shop's hash chain | Under 2 minutes |
| Memory used by `ledgerd` | Under 300 MB |
| Database growth for the busy-shop profile | Estimated 0.5 to 1 GB a year; measured by the simulator |

Indexes follow the access paths: events by (`business_id`, `seq`) and by idempotency key; entries by document and
by (`account_id`, `effective_at`); balances by (`account_id`, `variant_id`); versions by record and current flag.
`event` and `entry_line` are partitioned by month once a table passes a size limit.

## 14. Security and privacy

| Threat | Response |
|---|---|
| A stolen credential | Credentials are per actor, hashed, expiring and revocable; limits and approvals bound the damage; every use is logged |
| Text that tries to instruct the agent | The agent can only propose commands; the gate judges each one by the actor's permissions and the rules |
| Injection through custom fields or rule conditions | Inputs are bound parameters; conditions are parsed into a tree with no access to SQL |
| A rule expression written to exhaust the evaluator | No loops, no recursion, no functions of the caller's; a size limit and a step limit per evaluation |
| Someone edits the database directly | `ledger_app` cannot write kernel tables; any change by a stronger role breaks the hash chain and is found by `audit verify` |
| A replayed or forged request | Idempotency keys; bearer credentials over TLS; no ambient trust between processes |
| Personal data in history | Personal fields live outside the chain; `party.redact` erases them; logs carry ids only; reads are in `access_log` |
| A lost or copied backup | Backups are encrypted at rest; the retention period is stated; erased data leaves with the oldest backup |

## 15. Operations

| Topic | Design |
|---|---|
| Configuration | One file plus environment variables: database address, file store path, listen address, time limits, the business time zone |
| Deployment | Containers for `ledgerd` and PostgreSQL; `tql` as one binary. A one-command installer wraps them (phase 1) |
| Migrations | Forward-only, numbered, run as `ledger_owner` by `ledgerd migrate`, a step of its own; `ledgerd serve` refuses to start on a schema version it does not carry, newer or older (decision 0010) |
| Backup and restore | A nightly dump plus continuous write-ahead logs, and the file store. A restore drill is part of P0-12 |
| Logs | Structured, one line per request, with the correlation id; never personal fields or secrets |
| Metrics | Commands by name and outcome, refusals by rule, latency, queue depth, hash-chain status, reconciliation status |
| Health | `GET /healthz` for liveness; `tql status` for schema version, last event, last backup, last verification |
| Time | The database server's clock is the only clock for `recorded_at`; day ends use the business time zone |

## 16. Verification for the phase

| Level | Phase-0 content |
|---|---|
| 1. Invariants | Random sequences of `journal.post`, updates, merges and reversals: entries balance, no negative stock where forbidden, history unchanged, numbers without gaps |
| 1. Bypass | Direct SQL as `ledger_app`, forged headers, replayed and conflicting keys, a second event in one transaction |
| 2. Scenarios | The simulator's phase-0 subset: a catalogue and opening stock loaded, then weeks of stock and money journals, checked at every day end |
| 2. Access | The can-and-cannot table for the six starter roles; location scope; field classes |
| 2. Rules | Each rule inside, on and outside its limit; a rule changing on a date; approval, rejection, expiry, proposer equals approver |
| 2. Structure | A grant at a unit reaches everything under it and nothing beside it; a unit's rule tightens only that unit; a line with an unknown, closed or out-of-date dimension value is refused; an agent actor cannot approve |
| 1. Evaluator | A reference set and property tests: arithmetic is exact, nothing uses floating point, every expression ends |
| 2. Calculations | The same inputs and date give the same value; a changed input is found through its derivations; `adjust` posts only the difference; `keep` changes nothing in the past |
| 2. No trade in the core | The phase-0 suite runs a second small world with no goods at all (people, days and hours only) on the same kernel |
| 1. Dependencies and seams | The crate graph and the foreign keys follow `DEPENDENCIES.md` (DEP-001, DEP-002); every table carries the business, every unique key begins with it, and no kernel function takes a business as an argument (EXT-001) |
| 2. Determinism | The same seed gives the same table hash; dry run equals commit |
| 2. Holds and tokens | A hold reduces available, not posted; it posts, voids or expires once; a commit with a stale state token is refused |
| 2. Personal data | `party.redact` blanks personal fields everywhere; the hash chain still verifies; events hold no personal values |
| Audit | A changed row breaks `audit verify`; "as of" reads match the answer key |

Agent runs (level 3) start in phase 1, when the tools exist.

## 17. Requirements covered, risks and open points

**PRD requirements designed here:** F-ID-1, F-ID-2, F-RB-1, F-RB-2, F-RB-3, F-RB-4, F-DD-1, F-DD-2, F-MD-1, F-MD-2,
F-MD-3, F-MD-4, F-HI-1, F-HI-2, F-CM-1, F-CM-2, F-CM-3, F-CM-4, F-CM-5, F-RU-1, F-RU-2, F-RU-3, F-RU-4, F-RU-5,
F-MD-5, F-RU-6, F-RU-7, F-RU-8, F-WF-1, F-WF-2, F-CL-1, F-CL-2, F-CL-3, F-CL-4, F-CL-5, F-CL-6, F-VE-1, F-VE-6,
F-AG-3,
F-CM-6, F-HI-3, F-OR-1, F-OR-2, F-OR-9,
F-OR-3, the kernel part of F-ST-8 (holds), and the gate's part of F-AG-6 and F-AG-7 (an agent cannot approve; an
agent is limited to its principal, and events record both).

F-OR-2 and F-OR-3: grants, rules and tags by unit and dimension exist here; reports that roll up the tree and group
by dimension arrive with the reporting model in phase 1.

F-RU-1 and F-RU-5: the engine and all five layers exist in phase 0; country and trade rules arrive as data with the
packs of phase 1. F-VE-1: the simulator starts here with its phase-0 subset and grows each phase.

| Risk or open point | Response |
|---|---|
| The rule evaluator is our own code on a trust-critical path (`ARCHITECTURE.md`, decision 7) | It is small by design: no loops, no functions, no input or output. It has a reference set and property tests, and its syntax is a subset of a known language, so a library could replace it |
| Writes through database functions add work | They are few (eight) and are the last line of defence; decision 6 is taken as "yes" for the design |
| The per-business event lock limits throughput | Measured in P0-12 with the busy-shop profile; far above a shop's needs is expected |
| The answer-key model could share our mistakes | It is written separately, kept simple, and reviewed against hand-computed small cases |
| The core could still be shaped by the first trade | The second small world in the phase-0 suite has no goods; if it needs a kernel change, the kernel is wrong (`EXPLORATION.md`, E20) |
| Estimates are unmeasured | Re-estimate all later phases after P0-04 |
