# Phase 3: Platform. Detailed Design

| | |
|---|---|
| Status | Draft v0.1. No code exists yet. The furthest phase; expect the most change before it is built. |
| Date | 23 November 2026 |
| Parents | `../PRD.md`, `../ARCHITECTURE.md`, `../VERIFICATION.md`, `README.md`, `EXPLORATION.md`, phases 0 to 2 |

## 1. Scope and exit test

Phase 3 makes Ledger a platform: a hosted service for businesses that do not want to run a machine, and a way for
partners to ship packs.

| In | Still later |
|---|---|
| The hosted service: sign-up, provisioning, isolation, limits, live push | Payroll for a second country; sending filings through a government's API |
| Redis for caches, rate limits and live push | Manufacturing, multi-company consolidation |
| The pack registry: publishers, signing, review, distribution | A mobile app |
| The partner toolkit: pack linter and pack test harness | |
| The Malaysia country pack | |
| The People module (HR): employees, leave, hours; calendars and working days | |
| People in depth (M12, decision 0020): clock times; the Time and Payroll modules; the Singapore payroll pack; the first filing adapters as files | |
| Groups: several businesses under one owner; one person in several businesses; sign-in set up per business | Combined reports, shared master data and transactions across a group; a Projects module |

**Exit test:** a partner ships a pack without our help, and a business runs on the hosted service.

## 2. Development plan

| No. | Work package | Size | Depends on | Done when |
|---|---|---|---|---|
| P3-01 | Control plane: accounts, businesses, provisioning, routing | L | Phase 2 | A new business is ready minutes after sign-up; a failed provisioning leaves nothing behind |
| P3-02 | Cells: shared and separate databases, placement, moving a business between them; export and deletion for one business | L | P3-01 | One business cannot reach another in any test, in a shared cell or across cells; export, deletion and a move are complete |
| P3-03 | Redis: caches, rate limits, live push | M | P3-01 | Stopping Redis slows the service and loses nothing |
| P3-04 | Pack registry: publishers, signing, review, distribution | L | P3-01 | An unsigned or altered pack cannot be installed |
| P3-05 | Partner toolkit: pack linter, pack test harness on the simulator, guide | M | P3-04 | A sample partner pack passes the harness with no help from us |
| P3-06 | Malaysia pack | M | P3-04 | Tax and e-invoice format cases pass; an accountant has reviewed it |
| P3-07 | People module: employees, leave from calculations, hours; the office world of the simulator | L | Phase 1 shared services | Leave balances equal the answer key, through a promotion and a corrected join date; an employee sees only their own records |
| P3-08 | Operations at scale: observability, support access, limits, status | M | P3-02 | A support grant is time-boxed, read-only and visible to the owner |
| P3-09 | Phase exit | M | all | The exit test above |
| P3-10 | Groups of businesses; one person in several businesses; sign-in per business | M | P3-01 | An owner of two businesses switches between them with one sign-in; nothing of one is visible from the other |
| P3-11 | Clock times and durations: a time-of-day field type and its functions (M12) | S | P3-07 | Minutes worked equal the answer key across midnight, breaks inside and outside a shift, and a public holiday |
| P3-12 | The Time module: shift types, rosters, clock records, attendance policies (M12) | L | P3-11 | A roster that breaks a rule is refused naming the rule; a year of the office world's attendance equals the answer key |
| P3-13 | The Payroll module: pay runs, payslips, posting (M12) | L | P3-07, P3-12 | A year of pay runs equals the answer key to the cent, through a promotion, a rate change and a reversed run |
| P3-14 | The Singapore payroll pack (M12) | M | P3-13 | Its cases pass; a payroll professional has reviewed it |
| P3-15 | The first filing adapters, as files: IR8A with its appendices, the CPF contribution file (M12) | M | P3-14 | The files equal the answer key's and the government's published format, field by field |

Estimated effort: 6 M, 4 L, about 56 working days for P3-01 to P3-10. P3-11 to P3-15, added on 17 December 2026 as
milestone M12 (`DEV-PLAN.md`), are about 36 more. The numbers are names, not an order.

P3-07 needs only the shared services of phase 1 (P1-01, P1-07, P1-09, P1-11). It stands in this phase because of
the order of the first niche, not because of any dependency, and can be pulled forward if a customer needs HR
first.

## 3. Design overview

```mermaid
flowchart TB
  U["People, agents, connectors"]
  GW["Gateway: TLS, sign-in, routing by business, rate limits"]
  CP["Control plane: accounts, businesses, provisioning, usage"]
  LD["ledgerd pool (the same binary as on a shop's machine)"]
  WK["Job workers"]
  RD[("Redis: caches, rate limits, live push")]
  PGC[("Control database")]
  PGB[("Cells: shared databases, and separate ones")]
  OBJ["Object store: files, backups"]
  REG["Pack registry: signed manifests and index"]
  U --> GW
  GW --> CP --> PGC
  GW --> LD --> PGB
  LD --> RD
  GW --> RD
  WK --> PGB
  LD --> OBJ
  CP --> REG
  LD --> REG
```

- **The same `ledgerd`** runs hosted and on a shop's own machine. Hosting adds a gateway, a control plane and Redis
  around it; nothing in the kernel changes.
- **Cells.** A cell is one database with the Ledger schema. A shared cell holds many businesses, kept apart by
  row-level security by business, built and tested in this phase on the seams the foundation kept; a separate cell holds one. A business is placed in a shared cell by default
  and in a cell of its own when it needs one, and can be moved between them (`EXPLORATION.md`, E10;
  `DEPENDENCIES.md`, section 9). The control database holds no business records, only which business lives where.
- **Redis is never the truth.** Every key can be rebuilt from PostgreSQL.
- **Packs** are fetched from the registry, verified, previewed with a dry run and installed by the ordinary
  `pack.install` command. A shop without internet installs the same signed file by hand.

**Commands added in phase 3**

| Group | Commands |
|---|---|
| Support access (in the business's own ledger) | `support.grant`, `support.revoke` |
| People | `employee.add`, `employee.update`, `employment.end`, `leave.request`, `leave.approve`, `leave.reject`, `leave.cancel`, `leave.accrue`, `timesheet.submit`, `timesheet.approve`, `timesheet.return` |
| Business | `business.export`, `business.delete` |
| Packs | `pack.install` gains signature verification |

Control-plane actions (sign-up, provisioning, publishing a pack) are not Ledger commands; they are control-plane
API calls with their own audit trail.

## 4. Database design

### 4.1 Control database (`control` schema)

| Table | Key columns | Notes |
|---|---|---|
| `account` | `id`, `email_hash`, `sign_in_ref`, `status` | A person who signs in to the hosted service |
| `business` | `id`, `slug`, `name`, `group_id`, `plan`, `region`, `status`, `cell_id` | A business is one tenant; `cell_id` says where it lives |
| `cell` | `id`, `kind` (shared, separate), `region`, `db_ref`, `backup_key_ref`, `status`, `load` | One database. A separate cell has its own backup key |
| `business_group` | `id`, `name`, `owner_account_id` | Several businesses under one owner. A group grants nothing by itself |
| `sign_in_route` | `domain`, `business_id`, `provider_ref`, `verified_at` | Sends a person to their own business's identity provider from the shared sign-in page. The domain must be proven first |
| `membership` | `account_id`, `business_id`, `actor_id` | Maps a hosted account to an actor inside a business |
| `provisioning_step` | `business_id`, `step`, `status`, `attempts`, `error` | The steps of setting a business up |
| `usage` | `business_id`, `period`, `commands`, `agent_calls`, `storage_bytes` | For plans and limits |
| `platform_staff` | `id`, `role`, `status` | Platform admin, Support, Registry reviewer |
| `support_grant` | `id`, `business_id`, `staff_id`, `reason`, `approved_by_actor`, `expires_at`, `status` | Mirrors the business's own `support.grant` event |
| `control_audit` | `seq`, `who`, `action`, `subject`, `at`, `prev_hash`, `hash` | Hash-chained, like events |
| `publisher` | `id`, `name`, `public_key`, `status` | A partner who publishes packs |
| `pack_listing` | `code`, `publisher_id`, `kind`, `summary` | |
| `pack_release` | `code`, `version`, `manifest_sha256`, `publisher_signature`, `registry_signature`, `status`, `published_at` | |
| `pack_review` | `code`, `version`, `finding`, `severity`, `status`, `reviewer_id` | Linter and reviewer findings |

### 4.2 Business database additions

| Schema and table | Key columns | Notes |
|---|---|---|
| `mod_people.employment` | `party_id`, `position`, `grade`, `org_unit_id`, `start_date`, `end_date`, `status` | An employee is a party with the employee role. Grade and join date are fields of the record, versioned with dates |
| `mod_people.leave_type` | `code`, `item_id`, `account_id`, `entitlement_calculation`, `carry_forward_calculation`, `origin` | A leave type is an item (a day of annual leave), the account that holds it, and the calculations that grant it. From the country and domain packs |
| `foundation.support_access` | `grant_id`, `staff_ref`, `scope`, `expires_at`, `event_id` | The business's own record of who may look |

**Leave is kept as entries, with no new mechanism in the core.** A leave type is an item whose unit is a day. A
quantity account holds it, and the employee is the party on each line, so a leave balance is an ordinary balance per
employee: exact, auditable and reversible. A request places a hold; an approval posts it.

**Where the logic that depends on the employee lives.** Nothing is written in code for one customer:

| Part | Where | Example |
|---|---|---|
| The facts | The employee's record: fields from the data dictionary, versioned with dates | Grade G2; joined 15 March 2025 |
| The figures | A rate table, with the statutory floor from the country pack and the business's own table above it | G2: 14 days, plus 1 for each full year of service, at most 18 |
| The formula | A calculation of the People domain pack, with declared inputs | Look up the days for the grade and the years of service on the date; pro-rate the first year |
| The result | An entry crediting the employee's leave balance, with its derivation | 15 days for 2027: calculation version 3, record version 5, rate row 12 |
| A later change | The calculation's policy, here `adjust` | Promoted to G3 from 1 July: the difference for the rest of the year is credited, linked to the promotion |

A rule of the country pack refuses a business table that falls below the statutory floor.

**Document types added:** `leave_request`, `timesheet`. Timesheet lines carry dimensions like any other line, so
hours by project are a report from the first day (the project tag exists since phase 0).

**Calendars and working days (M9).** Leave is counted in working days, so M9 adds calendars to the foundation
(decision 0020): a weekly pattern, the country pack's public holidays and the business's own closures, one calendar
per unit if needed, and three functions of the expression language: "is a working day", "working days between" and
"add working days". Due dates and delivery dates use the same calendars.

**The HR family (decision 0020).** HR is several modules, each installed alone: People (profile, employment, leave,
hours) in version 1; Time (shift types, rosters, clock records, attendance policies) and Payroll (pay runs, payslips,
contributions) in M12. They share no code: an employee is a party with the employee role; Payroll reads hours through
a measure that Time registers and leave through balances. A policy such as "breaks by project" is a rate table keyed
by project with dates, read by one calculation. A country's rates and filings are its pack and its adapters, never
code in a module.

**Structure in the hosted service.** A business is a tenant, isolated in a shared cell or alone in its own. A group links the businesses of
one owner; each still has its own books, tax registration and numbering. One account can be a member of several
businesses, as a separate actor with its own roles in each (`membership`). Each business may connect its own
identity provider (phase 2), and the shared sign-in page routes a person to it by their proven domain.

### 4.3 Redis keys

| Key | Holds | Rebuilt from | Expiry |
|---|---|---|---|
| `reg:{business}:{version}` | The command registry and contracts | The registry tables | Until the version changes |
| `perm:{business}:{actor}` | Effective permissions | Roles and grants | 5 minutes, and on any access event |
| `rl:{business}:{actor}:{window}` | Rate-limit counters | Nothing: they are limits, not facts | The window |
| `sess:{id}` | Web sessions | `foundation.session` | The session's life |
| Channel `evt:{business}` | A nudge that new events exist | The event table | Not stored |

### 4.4 Entity-relationship diagram (additions)

```mermaid
erDiagram
  ACCOUNT ||--o{ MEMBERSHIP : belongs
  BUSINESS_GROUP ||--o{ BUSINESS : links
  BUSINESS ||--o{ SIGN_IN_ROUTE : signs_in_through
  CELL ||--o{ BUSINESS : holds
  BUSINESS ||--o{ MEMBERSHIP : has
  BUSINESS ||--o{ PROVISIONING_STEP : set_up_by
  BUSINESS ||--o{ USAGE : measured_by
  BUSINESS ||--o{ SUPPORT_GRANT : allows
  PLATFORM_STAFF ||--o{ SUPPORT_GRANT : receives
  PUBLISHER ||--o{ PACK_LISTING : owns
  PACK_LISTING ||--|{ PACK_RELEASE : released_as
  PACK_RELEASE ||--o{ PACK_REVIEW : reviewed_in
  PARTY ||--o{ EMPLOYMENT : employed_as
  ORG_UNIT ||--o{ EMPLOYMENT : works_in
  LEAVE_TYPE }o--|| ITEM : counted_as
  LEAVE_TYPE }o--|| CALCULATION : granted_by
  LEAVE_TYPE ||--|| ACCOUNT_LEDGER : kept_in
  BUSINESS {
    uuid id PK
    text slug UK
    text plan
    text region
    text status
    uuid cell_id FK
  }
  PACK_RELEASE {
    text code PK
    text version PK
    bytea manifest_sha256
    bytea publisher_signature
    bytea registry_signature
    text status
  }
  EMPLOYMENT {
    uuid party_id FK
    text position
    date start_date
    date end_date
    text status
  }
```

`ACCOUNT` here is a hosted sign-in account; `ACCOUNT_LEDGER` is the kernel's `account` table.

## 5. Services design

```mermaid
classDiagram
  class Gateway {
    +authenticate(request) Session
    +route(business) LedgerdAddress
    +limit(business, actor) Decision
  }
  class ControlPlane {
    +sign_up(account, business) BusinessRef
    +suspend(business, reason)
    +usage(business, period) Usage
  }
  class Provisioner {
    +steps() Step[]
    +run(business) Outcome
    +undo(business)
  }
  class TenantRouter {
    +database_for(business) DbRef
  }
  class Cache {
    <<interface>>
    +get(key) Value
    +put(key, value, ttl)
    +invalidate(pattern)
  }
  class RedisCache
  class LocalCache
  class RateLimiter {
    +allow(business, actor, cost) Decision
  }
  class LiveStream {
    +subscribe(business, after_seq) Stream
    +nudge(business)
  }
  class PackRegistry {
    +submit(release, signature) Review
    +publish(release) Listing
    +fetch(code, version) SignedManifest
  }
  class SignatureVerifier {
    +verify(manifest, publisher_key, registry_key) Result
  }
  class PackLinter {
    +lint(manifest) Finding[]
  }
  class PackHarness {
    +run(manifest, scenarios) Report
  }
  class SupportAccess {
    +request(business, staff, reason) Grant
    +active(business, staff) Grant
  }
  class PeopleModule
  class LeaveAccrual {
    +due(date) Accrual[]
  }
  Cache <|.. RedisCache
  Cache <|.. LocalCache
  Gateway --> TenantRouter
  Gateway --> RateLimiter
  RateLimiter --> Cache
  ControlPlane --> Provisioner
  LiveStream --> Cache
  PackRegistry --> PackLinter
  PackRegistry --> SignatureVerifier
  PackHarness ..> PackLinter
  PeopleModule --> LeaveAccrual
  Gateway --> SupportAccess
```

- **`Cache` is an interface** with a Redis and a local implementation, so a shop's own machine runs the same code
  without Redis.
- **The provisioner is a list of steps, each with an undo:** create the database, run migrations, `business.init`,
  install the chosen packs, create the owner's actor, mark active. A failure runs the undos in reverse.
- **Pack trust has two signatures.** The publisher signs the manifest; the registry countersigns after the linter and
  a review. `pack.install` verifies both and the hash before the dry run.
- **The pack linter** checks that a manifest is data only, uses only kernel steps, loosens nothing, declares its
  origin on every object, and has tests. **The pack harness** runs the partner's scenarios on the simulator with and
  without the pack.
- **The People module** is a module like any other: handlers plan, the kernel writes. It works nothing out itself:
  entitlement, accrual and carry-forward are calculations of the country and domain packs. Leave accrual is a scheduled job
  that issues `leave.accrue` commands.

## 6. Messages and communication

| Path | Design |
|---|---|
| Client to service | The same HTTP API as before, behind the gateway. The business is taken from the host name or a header and checked against the session's memberships |
| Live push | `GET /v1/stream` (server-sent events). `ledgerd` nudges the business's channel after each commit; the stream then reads the event feed. On a shop's machine the nudge is PostgreSQL `LISTEN/NOTIFY` |
| Cache invalidation | Access and configuration events publish an invalidation; expiries are the safety net |
| Rate limits | A token bucket per business and per actor, with a cost per command; a limited request gets `error` with `retry` true and a wait time |
| Provisioning | Control plane to database servers and to `ledgerd`, step by step, each idempotent |
| Pack distribution | A signed index and signed manifests over HTTPS; installable from a file without the network |
| Control plane to business | Only through Ledger commands as a service actor (`business.init`, `pack.install`); it never writes a business database directly |
| Billing | Through an outside payment provider's hosted pages; Ledger stores a customer reference, never card data |

## 7. Audit

| Added in phase 3 | Design |
|---|---|
| Control-plane actions | `control_audit`, hash-chained: sign-ups, plan changes, suspensions, provisioning, registry decisions |
| Support access | Off by default. The owner runs `support.grant` (reason, scope, time limit) in their own ledger; every read by support is in the business's `access_log`; the grant and its expiry are events the owner can see |
| Pack provenance | Publisher, both signatures, the review record and the manifest hash, stored at install |
| Export | `business.export` gives the owner everything: the database, the files and the hash chain, in open formats |
| Deletion | `business.delete` starts a stated waiting period; then the database, files and the business's backup key are destroyed, and the control audit keeps only that it happened |
| People records | Leave and hours are entries and documents, with the same history as money and stock. Every credited day names the calculation and the inputs it came from |

## 8. Roles, permissions and data access control

**Platform roles** (control plane; none can read business data by default)

| Role | May |
|---|---|
| Platform admin | Manage servers, plans and suspensions |
| Support | Read one business, only under an active grant from its owner, read-only, time-boxed |
| Registry reviewer | Review and publish pack releases |
| Publisher (partner) | Submit and withdraw their own packs |

**Groups.** A group gives no access. It lists businesses, and lets one account hold a membership in each; what that
person may do in a business is decided by that business's own roles. Nothing reads across businesses in phases 0
to 3.

**Business roles added**

| Command group | Owner | HR manager | Manager | Employee |
|---|---|---|---|---|
| `employee.add`, `employment.end` | Yes | Yes | | |
| `leave.request`, `timesheet.submit` | Yes | Yes | Yes | Own only |
| `leave.approve`, `timesheet.approve` | Yes | Yes | Their team, not their own | |
| `leave.accrue` | | | | Job actor only |
| `support.grant`, `business.export`, `business.delete` | Yes | | | |

**Data access**

| Control | Design |
|---|---|
| Between businesses | Row-level isolation by business in every cell (built in this phase), and separate cells where chosen; the gateway routes only to businesses in the session's memberships and sets the business of each transaction |
| Employees | Scope `own`: an employee reads and writes only documents where they are the party |
| HR data | A new field class `hr` (employment terms, leave reasons): Owner and HR manager only |
| Support | The grant sets the session to read-only with the field classes the owner allowed |
| Regions | A business's database and files stay in the region chosen at sign-up |

## 9. Sequence diagrams

### 9.1 Sign-up and provisioning

```mermaid
sequenceDiagram
  participant P as Person
  participant CP as Control plane
  participant PR as Provisioner
  participant L as ledgerd
  P->>CP: sign up, business name, country, trade
  CP->>PR: provision
  PR->>PR: create the database, run migrations
  PR->>L: business.init, pack.install for the country and trade, owner actor
  alt every step succeeds
    PR-->>CP: active
    CP-->>P: your business is ready
  else a step fails
    PR->>PR: undo in reverse order
    CP-->>P: could not set up, nothing was kept
  end
```

### 9.2 A partner publishes a pack and a shop installs it

```mermaid
sequenceDiagram
  participant A as Partner
  participant H as Pack harness
  participant R as Registry
  participant V as Reviewer
  participant S as Shop owner
  participant L as ledgerd
  A->>H: run my scenarios with the pack
  H-->>A: passed
  A->>R: submit the release, signed
  R->>R: lint
  R->>V: review
  V-->>R: publish
  R->>R: countersign
  S->>L: pack.install the pack, dry run
  L->>R: fetch the signed manifest
  L->>L: verify both signatures and the hash
  L-->>S: preview of what it adds
  S->>L: pack.install, commit
```

### 9.3 Support access

```mermaid
sequenceDiagram
  participant O as Owner
  participant L as ledgerd
  participant CP as Control plane
  participant S as Support
  O->>L: support.grant, reason, read-only, two hours
  L->>CP: the grant event
  S->>CP: open the business
  CP->>L: a read-only session bound to the grant
  S->>L: read records
  L->>L: write each read to access_log
  L-->>O: the owner can see every read
  L->>CP: the grant expired
```

### 9.4 A leave request

```mermaid
sequenceDiagram
  participant E as Employee
  participant G as Gate
  participant M as Manager
  E->>G: leave.request three days, dry run
  G-->>E: preview, balance after
  E->>G: leave.request, commit
  G->>G: place a hold of three days on the leave balance
  G-->>E: requested
  M->>G: leave.approve
  G->>G: post the hold
  G-->>M: approved, balance reduced
```

### 9.5 A live update on a second till

```mermaid
sequenceDiagram
  participant T1 as Till 1
  participant L as ledgerd
  participant R as Redis
  participant T2 as Till 2
  T2->>L: open the stream after seq 9000
  T1->>L: sale.record
  L->>L: commit, seq 9001
  L->>R: nudge the business channel
  R-->>L: stream handlers wake
  L-->>T2: event 9001
  T2->>T2: refresh stock for the variant
```

### 9.6 One person, two businesses

```mermaid
sequenceDiagram
  participant P as Owner of two businesses
  participant GW as Gateway
  participant CP as Control plane
  participant L1 as Ledger of the retail business
  participant L2 as Ledger of the wholesale business
  P->>GW: sign in once
  GW->>CP: which businesses is this account a member of
  CP-->>GW: retail as Owner, wholesale as Owner
  P->>GW: open retail
  GW->>L1: a session for the retail actor
  L1-->>P: only retail records
  P->>GW: switch to wholesale
  GW->>L2: a session for the wholesale actor
  L2-->>P: only wholesale records
```

### 9.7 A promotion changes a leave entitlement

```mermaid
sequenceDiagram
  participant H as HR manager
  participant G as Gate
  participant C as Calculator
  participant E as Employee
  H->>G: employee.update, grade G3 from 1 July
  G-->>H: done, a new version of the record
  G->>C: which computed values read this employee's grade
  C-->>G: the annual leave entitlement for the year
  C->>C: run again as of 1 July, the policy is adjust
  G->>G: post only the difference, linked to the promotion
  G-->>E: notice of the new balance, with the reason
```

## 10. State diagrams

### 10.1 A hosted business

```mermaid
stateDiagram-v2
  [*] --> Requested : sign-up
  Requested --> Provisioning
  Provisioning --> Active : all steps done
  Provisioning --> Failed : a step failed, undone
  Active --> Suspended : unpaid or abuse
  Suspended --> Active : resolved
  Active --> Leaving : business.delete, waiting period
  Leaving --> Active : cancelled by the owner
  Leaving --> Deleted : waiting period over
  Failed --> [*]
  Deleted --> [*]
```

### 10.2 A pack release

```mermaid
stateDiagram-v2
  [*] --> Draft
  Draft --> Submitted : signed by the publisher
  Submitted --> InReview : lint passed
  Submitted --> Rejected : lint failed
  InReview --> Published : countersigned
  InReview --> Rejected : review failed
  Published --> Deprecated : a newer release replaces it
  Published --> Withdrawn : a serious finding
  Deprecated --> [*]
  Withdrawn --> [*]
  Rejected --> [*]
```

### 10.3 A support grant

```mermaid
stateDiagram-v2
  [*] --> Granted : support.grant by the owner
  Granted --> Active : support opens the business
  Granted --> Expired : time limit passed unused
  Active --> Expired : time limit passed
  Granted --> Revoked : support.revoke
  Active --> Revoked : support.revoke
  Expired --> [*]
  Revoked --> [*]
```

### 10.4 A leave request

```mermaid
stateDiagram-v2
  [*] --> Requested : leave.request places a hold
  Requested --> Approved : leave.approve posts the hold
  Requested --> Rejected : leave.reject voids the hold
  Requested --> Cancelled : leave.cancel voids the hold
  Approved --> Cancelled : leave.cancel reverses it before the leave starts
  Approved --> Taken : the dates pass
  Rejected --> [*]
  Cancelled --> [*]
  Taken --> [*]
```

### 10.5 A timesheet

```mermaid
stateDiagram-v2
  [*] --> Draft
  Draft --> Submitted : timesheet.submit
  Submitted --> Approved : timesheet.approve
  Submitted --> Returned : timesheet.return
  Returned --> Submitted : timesheet.submit
  Approved --> [*]
```

## 11. API and command contracts

**Signing in to a business** returns a session bound to one business and one actor:

```json
{
  "ok": true,
  "type": "session",
  "schema_version": 1,
  "business": "lian-shoes",
  "actor": "act_01...",
  "roles": ["manager"],
  "expires_at": "2027-03-01T18:00:00+08:00"
}
```

**A signed pack index entry:**

```json
{
  "code": "fashion-retail",
  "version": "1.3.0",
  "kind": "trade",
  "publisher": "pub_01...",
  "manifest_sha256": "9c1e...",
  "publisher_signature": "ed25519:...",
  "registry_signature": "ed25519:...",
  "requires": {"ledger": ">=1.2", "packs": ["sg"]}
}
```

**A rate-limited reply:**

```json
{
  "ok": false,
  "type": "error",
  "schema_version": 1,
  "error": {"code": "error", "message": "Too many requests for this business.", "retry": true, "facts": {"wait_seconds": 4}}
}
```

## 12. Concurrency, transactions and failure modes

| Situation | What happens |
|---|---|
| Redis is down | Caches fall back to the database, limits fall back to a conservative local limit, the stream falls back to polling; nothing is lost |
| A cache holds stale permissions | Access events invalidate at once; the 5-minute expiry bounds any miss; the gate re-checks limits from events at commit |
| Provisioning fails half-way | Undo steps run in reverse; the business is marked Failed; sign-up can be retried |
| A database server is lost | The cells on it are restored from their backups; businesses in other cells are unaffected |
| One business floods the service | Its token bucket empties; others keep their share |
| A pack release is withdrawn | Installed copies keep working; owners are told; the registry refuses new installs |
| Two approvals of the same leave request | The hold resolves once; the second caller is told it is decided |
| The registry is unreachable | Installed packs are unaffected; installs from a signed file still work |
| A person leaves one business of a group | Their membership and actor there are disabled; their other businesses are untouched |
| A business's identity provider is down | Its people cannot start new sessions; other businesses are unaffected; the Owner's own hosted account still works |

## 13. Performance and capacity

| Budget | Target |
|---|---|
| Added latency of the gateway | Under 20 ms |
| Provisioning a business | Under 2 minutes |
| A live update reaching another screen | Under 1 s |
| Businesses per database server | Measured before launch; the design does not depend on a number |
| Restoring one business from backup | Under 30 minutes for the busy-shop profile |

## 14. Security and privacy

| Threat | Response |
|---|---|
| One business reaching another | Forced row-level security by business in every cell; a role that cannot bypass it; routing checked against memberships; tests try every cross-business path, in a shared cell and across cells |
| Platform staff reading business data | No standing access; owner-approved, time-boxed, read-only grants; every read logged where the owner sees it |
| A malicious or altered pack | Two signatures and a hash; data-only manifests; linter and review; withdrawal |
| A stolen hosted account | Sign-in protections at the gateway; sessions per business; owners see active sessions and grants |
| Backups after deletion | A separate cell's backups are encrypted under its own key, and deletion destroys the key. In a shared cell, a deleted business leaves the backups when they expire; the period is stated |
| Data leaving its region | Database, files and backups stay in the business's region |
| Employee data | Scope `own`, field class `hr`, access log |
| A group used to reach across businesses | A group grants nothing; each business's own roles decide, inside its own isolation |
| A false claim to a company's domain | A sign-in route works only after the domain is proven; until then people of that domain use hosted accounts |

## 15. Operations

| Topic | Design |
|---|---|
| Deployments | Rolling; `ledgerd` is stateless; migrations run per business database with a canary set first |
| Observability | Per-business metrics and traces by correlation id; no personal data in logs |
| Backups | Per cell: daily dumps and write-ahead logs, encrypted; a separate cell under its own key. Restore drills monthly, including the restore of one business out of a shared cell |
| Limits and plans | Token buckets and storage quotas from `usage`; a clear message before a limit bites |
| Status | A public status page fed by health checks |
| Parity | Every release is tested on a shop's own machine and on the hosted service with the same scenario suite |
| Moving in or out | `business.export` from a shop's machine imports into the hosted service, and the reverse |

## 16. Verification for the phase

| Level | Phase-3 content |
|---|---|
| 1. Invariants | Leave balances never go below zero without a rule allowing it; a hold on leave resolves once |
| 1. Isolation | Every API path tried across businesses; a session for one business cannot read another; an owner of two businesses sees each only in its own session |
| 2. Scenarios | The suite runs unchanged on the hosted service. The office world: accruals, requests, cancellations, a promotion in mid-year, a corrected join date, a leaver, a public holiday inside a leave, a business table below the statutory floor |
| 2. Packs | An unsigned, altered or loosening pack is refused; the sample partner pack passes the harness |
| 2. Resilience | Redis stopped, a failed provisioning, a rate-limited business, a restore from backup |
| 2. Malaysia pack | Tax cases and the e-invoice format against the answer key |
| 3. Agent runs | The agent handles leave requests and questions about hours within an employee's own scope |
| 4. Real use | One business on the hosted service; one partner pack published |

## 17. Requirements covered, risks and open points

**PRD items designed here:** the partner half of F-DD-3; F-ID-4 (one person in several businesses); F-OR-5 (groups);
F-OR-7 (isolation between businesses in one database, built and tested here) and F-OR-8 (shared and separate
databases, and moving between them);
the hosted half of F-ID-3 (each hosted business connects its own identity provider); the hosted service of the
non-functional requirements (deployment, privacy, upgrades); the Malaysia pack; and People: F-PE-1, F-PE-2 and
F-PE-3. F-PE-4 to F-PE-7 (payroll, calendars, time and attendance, filings) were added on 17 December 2026 as
P3-11 to P3-15 and milestone M12 (decision 0020); how payroll fits is described below. Like phase 2, the
hosted-service requirements are not yet numbered in the PRD; this document is their first statement.

| Risk or open point | Response |
|---|---|
| A shared cell grows too large or one tenant too busy | Limits for each business; new shared cells are added and businesses are placed by load; a busy tenant moves to a cell of its own |
| Restoring or erasing one tenant of a shared cell | A restore goes through a scratch database and an export of that business; erasure leaves old backups until they expire. Both are stated in the service terms; a business that needs more takes a cell of its own |
| Running a hosted service is a business decision as well as a design | The founder decides whether and when; nothing in phases 0 to 2 depends on it |
| Pack review does not scale by hand | The linter and harness do most of it; reviewers look at findings, not whole manifests |
| Payroll (F-PE-4) | Planned as P3-13 and P3-14 (M12, decision 0020), and nothing new is needed in the core to carry it beyond calendars and clock times. A pay run is a document with a line per employee. Each figure on it (gross, each contribution, tax, net) is a calculation of the country pack over the employee's record and the country's rate tables. A person approves the run; posting writes money entries with the employee as the party and the cost centre or project as dimensions; a payslip is a rendered page. What it does need is one country's rules entered and checked by a payroll professional, so it is a separate step per country. Until then Ledger exports hours and leave to a payroll provider |
| Malaysia tax and e-invoice rules | Confirmed with an accountant there before the pack ships |
| MongoDB | Still not needed (`README.md`, section 2.1) |
| People created and removed automatically from the provider's directory | Later. Until then a person removed at the provider can no longer sign in, and the Owner disables the actor |
| Combined reports and transactions across a group (F-OR-6) | Later. Each business's books stand alone, so nothing built now has to change |
