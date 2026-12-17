# Phase 2: Connected. Detailed Design

| | |
|---|---|
| Status | Draft v0.1. No code exists yet. |
| Date | 23 November 2026 |
| Parents | `../PRD.md`, `../ARCHITECTURE.md`, `../VERIFICATION.md`, `README.md`, `phase-0-foundation.md`, `phase-1-first-shop.md` |

## 1. Scope and exit test

Phase 2 connects the shop to its suppliers, its bank, its sales channels and its accountant.

| In | Out (phase 3) |
|---|---|
| The connector interface: inbox, deliveries, cursors, service actors | Hosted service |
| Purchases: order, goods receipt, bill, payment, three-way match | Partner packs and the pack registry |
| Accounts: account classes, journals, payables, period close | Malaysia pack |
| Bank statements and matching | People module |
| The first marketplace connector: orders in, stock out | |
| Direct sync to the accountant's package | |
| E-invoice submission for Singapore | |
| The counter till: one screen for scanning, payment and receipts | Groups of businesses; sign-in set up per hosted business |
| Single sign-on through the business's own identity provider; access scoped by dimension | |

**Exit test:** a pilot shop runs four weeks live with matching counts, and its month-end figures are accepted by its
accountant.

## 2. Development plan

| No. | Work package | Size | Depends on | Done when |
|---|---|---|---|---|
| P2-01 | Connector interface: inbox, deliveries, cursors, service actors, secret references | L | Phase 1 | A test connector survives duplicates, restarts and a dead endpoint |
| P2-02 | Purchases module and three-way match | L | P2-01 | Order, receipt and bill cases pass, including variances |
| P2-03 | Accounts module: classes, journals, payables, period close and reopen | L | P2-02 | A closed period refuses entries; the trial balance equals the answer key |
| P2-04 | Bank statements: import, rule matching, agent proposals | L | P2-03 | The invoice-matching fixtures pass: exceptions found, near matches right |
| P2-05 | First marketplace connector | L | P2-01 | The same order delivered twice is recorded once; stock pushed out matches |
| P2-06 | Accounting sync connector | M | P2-03 | The accountant's package and Ledger agree on a month's entries |
| P2-07 | E-invoice submission, Singapore | M | P2-01 | Submitted, accepted, rejected and cancelled cases pass against a test network |
| P2-08 | Simulator: delivery notes against orders, bank statements, marketplace feed, period ends | M | P2-02 | The phase-2 planted cases have their right outcomes |
| P2-09 | Reporting: purchases, payables, trial balance, profit and loss | M | P2-03 | Each new report equals the answer key |
| P2-10 | Pilot live for four weeks; month end; phase exit | M | all | The exit test above |
| P2-11 | The counter till: one screen in React, sessions, the cash drawer, receipts | L | Phase 1 | A cashier completes a sale by scanner in seconds with no model; everything the till does is a command `tql` can also run |
| P2-12 | Single sign-on (OpenID Connect), roles that follow the provider's groups, access scoped by dimension | M | Phase 1 | A person signs in through a test provider and holds exactly the mapped roles; a project lead sees only their own projects |

Estimated effort: 6 M, 6 L, about 72 working days. The numbers are names, not an order; "Depends on" gives the
order. The till (P2-11) comes before the pilot runs live.

## 3. Design overview

```mermaid
flowchart LR
  subgraph outside["Outside systems"]
    MKT["Marketplace"]
    BANK["Bank statement files"]
    ACCT["Accountant's package"]
    EINV["E-invoice network access point"]
    IDP["The business's identity provider"]
  end
  TILL["Counter till, in a browser"]
  subgraph conn["Connectors: separate processes, one service actor each"]
    CM["Marketplace connector"]
    CA["Accounting sync connector"]
    CE["E-invoice connector"]
  end
  subgraph led["ledgerd"]
    API["API and gate"]
    INBOX["Inbox"]
    FEED["Event feed and deliveries"]
    PUR["Purchases"]
    ACC["Accounts and bank matching"]
  end
  MKT --> CM --> INBOX --> API
  FEED --> CM --> MKT
  BANK --> API --> ACC
  FEED --> CA --> ACCT
  FEED --> CE --> EINV
  CE --> API
  API --> PUR
  TILL --> API
  IDP -. proves who signs in .-> API
```

A connector is a small separate program. It holds its own outside credentials, signs in to Ledger as a service
actor with narrow permissions, reads the event feed, and writes only through commands. Ledger never calls an outside
system itself, so an outside failure cannot block a sale.

**Commands added in phase 2**

| Group | Commands |
|---|---|
| Connectors | `connector.add`, `connector.pause`, `connector.resume`, `inbox.receive`, `inbox.ignore` |
| Channel orders | `order.accept` (places holds on stock), `order.fulfil` (posts them as a sale), `order.cancel` (voids them) |
| Purchases | `po.create`, `po.approve`, `po.send`, `po.cancel`, `goods.receive`, `bill.enter`, `bill.approve`, `bill.pay`, `match.accept` |
| Accounts | `account.classify`, `period.close`, `period.reopen` (`journal.post` exists since phase 0) |
| Bank | `bankstatement.import`, `bankline.match`, `bankline.unmatch`, `bankline.ignore` |
| E-invoice | `einvoice.submit`, `einvoice.update`, `einvoice.cancel` |
| The till | `session.start`, `session.end`, `till.open`, `till.close` (a cash count against the takings) |
| Sign-in | `idp.add`, `idp.update`, `idp.disable`, `rolemap.set`, `rolemap.remove` (`identity.link` exists since phase 1) |

## 4. Database design

### 4.1 New tables

| Schema and table | Key columns | Notes |
|---|---|---|
| `kernel.period_lock` | `locked_through`, `event_id` | `post_entry` refuses an `effective_at` on or before it |
| `foundation.connector` | `id`, `kind`, `name`, `actor_id`, `status`, `config` | One service actor per connector |
| `foundation.connector_secret_ref` | `connector_id`, `name`, `vault_ref` | A reference only. Secret values are never stored in Ledger |
| `foundation.connector_cursor` | `connector_id`, `stream`, `cursor` | Where the connector is in the event feed and in the outside system |
| `foundation.inbox_message` | `id`, `connector_id`, `external_id`, `payload`, `payload_sha256`, `status`, `event_id`, `error` | Unique on (`connector_id`, `external_id`). The raw outside message, kept for audit |
| `foundation.delivery` | `id`, `connector_id`, `event_seq`, `status`, `attempts`, `next_try_at`, `last_error` | Optional push to a connector's endpoint, with retries |
| `mod_purchase.three_way_match` | `po_line_id`, `receipt_line_id`, `bill_line_id`, `qty_variance`, `price_variance_minor`, `status`, `event_id` | Matched, variance, accepted |
| `mod_purchase.supplier_terms` | `party_id`, `payment_days`, `currency` | |
| `mod_accounts.account_class` | `account_id`, `class` (asset, liability, equity, income, expense), `report_line` | Classes for the trial balance and profit and loss |
| `mod_accounts.period` | `id`, `from_date`, `to_date`, `status`, `closed_event_id`, `trial_balance_sha256` | |
| `mod_accounts.bank_account` | `id`, `money_account_id`, `bank_name`, `number_masked` | |
| `mod_accounts.bank_statement` | `id`, `bank_account_id`, `attachment_id`, `from_date`, `to_date`, `opening_minor`, `closing_minor`, `status` | Opening plus lines must equal closing |
| `mod_accounts.bank_line` | `id`, `statement_id`, `line_no`, `date`, `description`, `amount_minor`, `status` | Unmatched, proposed, matched, ignored |
| `mod_accounts.bank_match` | `bank_line_id`, `document_id`, `entry_id`, `method` (rule, agent, person), `confidence`, `proposed_by`, `confirmed_event_id` | Who proposed and who confirmed |
| `mod_einvoice.submission` | `id`, `document_id`, `format`, `payload_attachment_id`, `status`, `network_ref`, `response`, `event_id` | |
| `foundation.session` | `id`, `actor_id`, `identity_id`, `device`, `expires_at`, `ended_at` | A signed-in person on a screen. Bound to one actor; every request is still authorized at the gate |
| `foundation.identity_provider` | `id`, `kind` (local, oidc), `issuer`, `client_ref`, `allowed_domains`, `auto_join_role_id`, `status` | The business's own sign-in service. Client secrets are references, never values. `foundation.identity` (phase 1) gains `provider_id` |
| `foundation.role_map` | `provider_id`, `claim`, `value`, `role_id`, `org_unit_ids` | Roles that follow the provider's groups. Set by the Owner; each change is an event |
| `mod_sales.till_session` | `id`, `location_account_id`, `opened_by`, `opening_float_minor`, `counted_minor`, `expected_minor`, `status` | A cash drawer from open to close |

`foundation.permission.scope_kind` gains `dimension`, and `foundation.actor_role` gains `dimension_value_ids`: a
grant can be limited to named values, for example a project lead's own projects.

**Document types added:** `purchase_order`, `goods_receipt`, `bill`, `bill_payment`, `order` (a channel order),
`till_session`.

### 4.2 Entity-relationship diagram (additions)

```mermaid
erDiagram
  IDENTITY_PROVIDER ||--o{ IDENTITY : vouches_for
  IDENTITY_PROVIDER ||--o{ ROLE_MAP : maps
  ROLE ||--o{ ROLE_MAP : granted_by
  ACTOR ||--o{ IDENTITY : known_as
  ACTOR ||--o{ SESSION : signs_in
  ACCOUNT ||--o{ TILL_SESSION : drawer_at
  CONNECTOR ||--|| ACTOR : acts_as
  CONNECTOR ||--o{ CONNECTOR_CURSOR : tracks
  CONNECTOR ||--o{ INBOX_MESSAGE : receives
  CONNECTOR ||--o{ DELIVERY : is_sent
  INBOX_MESSAGE }o--o| EVENT : became
  DELIVERY }o--|| EVENT : carries
  DOCUMENT ||--o{ THREE_WAY_MATCH : matched_in
  PARTY ||--o| SUPPLIER_TERMS : trades_on
  ACCOUNT ||--o| ACCOUNT_CLASS : classified_as
  ACCOUNT ||--o| BANK_ACCOUNT : is
  BANK_ACCOUNT ||--o{ BANK_STATEMENT : has
  BANK_STATEMENT ||--|{ BANK_LINE : has
  BANK_LINE ||--o{ BANK_MATCH : matched_by
  BANK_MATCH }o--o| DOCUMENT : to
  PERIOD ||--o| EVENT : closed_by
  DOCUMENT ||--o{ EINVOICE_SUBMISSION : submitted_as
  INBOX_MESSAGE {
    uuid id PK
    uuid connector_id FK
    text external_id
    jsonb payload
    bytea payload_sha256
    text status
  }
  BANK_LINE {
    uuid id PK
    uuid statement_id FK
    date date
    text description
    bigint amount_minor
    text status
  }
  PERIOD {
    uuid id PK
    date from_date
    date to_date
    text status
    bytea trial_balance_sha256
  }
```

### 4.3 Postings added

| Command | Stock entry | Money entry |
|---|---|---|
| `goods.receive` | Suppliers boundary −n; location +n | Inventory + cost; Goods received not invoiced − cost |
| `bill.enter` | | Goods received not invoiced + cost; GST input + tax; Payables − total; price variance to its own account |
| `bill.pay` | | Payables + amount; Bank − amount |
| A channel order | On `order.accept`: a hold on the fulfilment location. On `order.fulfil`: the hold is posted, as a sale | On `order.fulfil`: Marketplace receivable + net; Sales − net of tax; GST output − tax; Marketplace fees + fee |

## 5. Services design

```mermaid
classDiagram
  class ConnectorRuntime {
    <<interface>>
    +pull_outside() Message[]
    +handle_event(event)
  }
  class Inbox {
    +receive(connector, external_id, payload) InboxMessage
    +mark(id, status, event)
  }
  class DeliveryWorker {
    +due() Delivery[]
    +send(delivery) Result
    +backoff(attempts) Duration
  }
  class PurchasesModule
  class ThreeWayMatcher {
    +match(po, receipt, bill) Match[]
    +variances(match) Variance[]
  }
  class AccountsModule
  class PeriodCloser {
    +checks(period) Finding[]
    +close(period, ctx) Outcome
    +reopen(period, ctx) Outcome
  }
  class StatementImporter {
    +parse(file) BankLine[]
    +verify_totals(statement) Result
  }
  class BankMatcher {
    +rule_matches(lines) Proposal[]
    +candidates(line) Candidate[]
  }
  class EInvoiceBuilder {
    +build(document, format) Payload
    +validate(payload) Result
  }
  class SignIn {
    +start(provider) Redirect
    +complete(token) Session
    +roles_from(claims) Role[]
  }
  class TokenVerifier {
    +verify(token, provider) Claims
  }
  class TillSessions {
    +open(location, float) TillSession
    +close(session, counted) Variance
  }
  class MarketplaceConnector
  class AccountingSyncConnector
  class EInvoiceConnector
  ConnectorRuntime <|.. MarketplaceConnector
  ConnectorRuntime <|.. AccountingSyncConnector
  ConnectorRuntime <|.. EInvoiceConnector
  MarketplaceConnector --> Inbox
  PurchasesModule --> ThreeWayMatcher
  AccountsModule --> PeriodCloser
  AccountsModule --> StatementImporter
  AccountsModule --> BankMatcher
  EInvoiceConnector --> EInvoiceBuilder
  DeliveryWorker ..> ConnectorRuntime : pushes events
  SignIn --> TokenVerifier
```

- **Purchases and Accounts** are modules like those of phase 1: handlers plan, the kernel writes.
- **The bank matcher is deterministic.** It proposes a match only on fixed rules: exact amount, a reference found in
  the description, a date window. Everything else is listed with candidates. The agent may propose a match for those
  through `bankline.match`; above a limit a person confirms. A match never posts money by itself: it links a bank
  line to entries that already exist, or to a payment command that is then run.
- **The period closer** runs checks first: no unmatched bank lines without a reason, no pending approvals in the
  period, balances reconciled. `period.close` then moves the kernel's lock and stores the trial balance and its hash.
- **The counter till** is one screen in React with TypeScript: scan or search, the basket, payment, the receipt, and
  opening and closing the cash drawer. It has no rules of its own. Prices, discount limits, stock and tax come back
  from the dry run of `sale.record`, and the commit carries the state token. It needs no model and costs no model
  call. Anything it does, `tql` can do.
- **Sign-in.** Ledger checks the identity provider's signed token (issuer, audience, expiry, signature against the
  provider's published keys), finds the linked identity and starts a session for that actor. Roles are Ledger's own
  grants plus the role map. An unknown person gets nothing unless the Owner has switched on automatic joining with a
  default role. The provider proves who someone is; Ledger alone decides what they may do. Agents and connectors
  never sign in this way: they keep their own credentials.
- **Connectors** implement two functions: pull from the outside and turn each message into an inbox message and a
  command; handle events from the feed and push them out. They keep their own cursors in Ledger.

## 6. Messages and communication

**Inbound (outside to Ledger)**

1. The connector fetches outside messages (orders, status replies).
2. It calls `inbox.receive` with the outside id and the raw payload. A repeat of the same outside id changes nothing.
3. It issues the domain command (`order.accept`, `einvoice.update`) with key `connector:external_id` and the inbox
   message as source. The gate judges it like any other command.
4. On refusal, the inbox message is marked failed with the rule, and a follow-up task is created for a person or the
   agent.

**Outbound (Ledger to outside)**

| Mode | How | Use |
|---|---|---|
| Pull (default) | The connector reads `GET /v1/events?after={cursor}` for the topics it handles and stores its cursor | Works on a shop's machine behind a router |
| Push (optional) | The delivery worker posts each event to the connector's endpoint, signed, with retries | Hosted or always-on connectors |

Push retries back off (1, 5, 25 minutes, then hourly, for 24 hours) and then stop with an alert task. Deliveries are
at least once, in order per connector; a connector must ignore an event id it has seen.

**Topics used:** the marketplace connector reads `ledger.stock.*`, `ledger.sale.record`, `ledger.refund.record`;
accounting sync reads every event that posts a money entry; the e-invoice connector reads `ledger.invoice.issue`
and `ledger.refund.record`.

**Secrets.** A connector holds its outside credentials in its own environment or in the agent gateway's vault.
Ledger stores only a reference name.

**The till and sign-in.** New endpoints: `GET /v1/signin/{provider}` and `POST /v1/signin/callback` (the OpenID
Connect code flow), `POST /v1/sessions` (local sign-in) and `DELETE /v1/sessions/{id}`. The till reads the event
feed by long polling to refresh stock. Nothing else is new: a sale at the till is `sale.record`.

**Agent channels.** Messaging channels such as WhatsApp are channels of TensorQuay Agent, not Ledger connectors. In
Ledger they appear as the `source` of commands and are subject to the consent rules of phase 1.

## 7. Audit

| Added in phase 2 | Design |
|---|---|
| Outside messages | The raw payload and its hash are kept in `inbox_message`, linked to the event it became |
| Outbound deliveries | Every attempt, result and error in `delivery` |
| Bank matching | Each match records the method (rule, agent, person), the proposer and the confirmer |
| Period close | The trial balance and its hash at close; who closed; `period.reopen` needs two named approvers and keeps both events |
| Three-way match | Variances and who accepted them |
| E-invoices | The payload as sent, the network's reference and every status reply |
| Connector identity | Each connector's actions carry its service actor, so "the marketplace did it" is always traceable |
| Sign-in | Every sign-in, failure and session end, with provider and device, in `access_log` |
| Roles from the provider | Role map changes are events; a role held through the map names the claim that gave it |
| The cash drawer | Float, count, expected takings, variance and who counted; the variance is posted with a reason |

## 8. Roles, permissions and data access control

**New roles:** Purchaser, Bookkeeper, and one service role per connector kind.

| Command group | Owner | Manager | Purchaser | Bookkeeper | Accountant | Connector actor |
|---|---|---|---|---|---|---|
| `po.create`, `po.send` | Yes | Yes | Yes | | | |
| `po.approve` | Yes | Limit | Not own orders | | | |
| `goods.receive` | Yes | Yes | Yes | | | |
| `bill.enter` | Yes | Yes | | Yes | | |
| `bill.approve`, `match.accept` | Yes | Limit | | Not own bills | | |
| `bill.pay` | Yes | Limit | | Not bills they entered | | |
| `bankstatement.import`, `bankline.*` | Yes | | | Yes | Read | |
| `period.close` | Yes | | | Proposes | Approves | |
| `period.reopen` | Proposes | | | | Approves | |
| `connector.*` | Yes | | | | | |
| `inbox.receive` and its domain commands | | | | | | Only its own kind |
| `einvoice.submit`, `einvoice.cancel` | Yes | Yes | | Yes | | Updates status only |
| `till.open`, `till.close`, sales at the till | Yes | Yes | | | | |
| `idp.*`, `rolemap.*` | Yes | | | | | |

**Separation of duties** (rules, tested): the approver of an order is not its creator; the payer of a bill is not the
one who entered it; reopening a period needs the Owner and the Accountant.

Staff sell at the till under their phase-1 permissions; a till session belongs to the person who opened it, and
closing with a variance above a limit needs a Manager.

**Data access:** grants can now be scoped to dimension values (F-OR-4), so a project lead reads and posts only
lines tagged with their own projects. A new field class `bank` covers account numbers (stored masked) and statement lines; only Owner,
Bookkeeper and Accountant hold it. A connector actor can read only the events of its topics and write only its own
commands; row-level security limits it to documents of its channel.

## 9. Sequence diagrams

### 9.1 A marketplace order arrives

```mermaid
sequenceDiagram
  participant M as Marketplace
  participant C as Connector
  participant G as Gate
  participant W as Shop staff
  M-->>C: new order 9001
  C->>G: inbox.receive external id 9001, raw payload
  G-->>C: stored, or already seen
  C->>G: order.accept for the channel, key marketplace and 9001
  alt stock available
    G-->>C: accepted, stock held
    C->>M: acknowledge
    W->>G: order.fulfil when packed
    G-->>W: the hold is posted as a sale, stock leaves the shop
    C->>M: mark shipped
  else last pair already sold at the till
    G-->>C: refused by rule, or back-ordered by rule
    C->>G: followup.add for a person
  end
```

### 9.2 Order, receipt and bill

```mermaid
sequenceDiagram
  participant P as Purchaser
  participant W as Shop staff
  participant B as Bookkeeper
  participant G as Gate
  P->>G: po.create, then po.approve by another person
  W->>G: goods.receive against the order, 10 of 12 arrived
  G-->>W: receipt posted, 2 outstanding on the order
  B->>G: bill.enter for 12 at a higher price
  G-->>B: match shows a quantity and a price variance
  B->>G: match.accept needs approval above the limit
  G-->>B: waiting for approval
  P->>G: approval.approve
  G-->>B: bill matched, payables updated
```

### 9.3 Matching a bank statement

```mermaid
sequenceDiagram
  participant B as Bookkeeper
  participant G as Gate
  participant X as Bank matcher
  participant A as Agent
  B->>G: bankstatement.import the file
  G->>G: opening plus lines equals closing
  G->>X: rule matches
  X-->>G: exact matches proposed, the rest listed with candidates
  A->>G: bankline.match for a near match, dry run
  G-->>A: preview, confidence, above the limit
  A-->>B: three lines need your decision
  B->>G: bankline.match confirmed, bankline.ignore with a reason
  G-->>B: statement fully matched
```

### 9.4 Closing a period

```mermaid
sequenceDiagram
  participant B as Bookkeeper
  participant G as Gate
  participant P as Period closer
  participant Ac as Accountant
  B->>G: period.close for October, dry run
  G->>P: checks
  P-->>G: no open bank lines, no pending approvals, balances reconciled
  G-->>B: preview of the trial balance
  B->>G: period.close, commit
  G-->>B: waiting for the Accountant
  Ac->>G: approval.approve
  G->>G: move the period lock, store the trial balance and its hash
  G-->>Ac: closed
```

### 9.5 Submitting an e-invoice

```mermaid
sequenceDiagram
  participant G as Gate
  participant F as Event feed
  participant C as E-invoice connector
  participant N as Network access point
  G->>F: ledger.invoice.issue
  F-->>C: the event
  C->>C: build and validate the payload
  C->>G: einvoice.submit with the payload
  C->>N: send
  N-->>C: accepted, network reference
  C->>G: einvoice.update accepted
```

### 9.6 Signing in through the business's identity provider

```mermaid
sequenceDiagram
  participant U as Person at the till
  participant T as Till
  participant L as ledgerd
  participant I as Identity provider
  U->>T: sign in
  T->>L: start sign-in with the business's provider
  L-->>T: redirect, with a one-time value
  T->>I: the person signs in
  I-->>T: a code
  T->>L: the code
  L->>I: exchange the code for a signed token
  I-->>L: token with subject and groups
  L->>L: verify signature, issuer, audience, expiry and the one-time value
  alt the subject is linked to an actor
    L->>L: roles from grants and the role map
    L-->>T: a session for that actor
  else unknown person and automatic joining is off
    L-->>T: refused, ask the Owner for an invitation
  end
```

## 10. State diagrams

### 10.1 A purchase order

```mermaid
stateDiagram-v2
  [*] --> Draft : po.create
  Draft --> Approved : po.approve by another person
  Approved --> Sent : po.send
  Sent --> PartReceived : goods.receive, some lines
  PartReceived --> PartReceived : more received
  PartReceived --> Received : all lines received
  Sent --> Received : all lines received
  Received --> Billed : bill matched
  Draft --> Cancelled : po.cancel
  Approved --> Cancelled : po.cancel
  Sent --> Cancelled : po.cancel, nothing received
  Billed --> [*]
  Cancelled --> [*]
```

### 10.2 A bill

```mermaid
stateDiagram-v2
  [*] --> Entered : bill.enter
  Entered --> Matched : three-way match with no variance
  Entered --> Variance : quantity or price differs
  Variance --> Matched : match.accept
  Matched --> Approved : bill.approve
  Approved --> PartPaid : bill.pay below the total
  PartPaid --> Paid : balance reaches zero
  Approved --> Paid : bill.pay in full
  Paid --> [*]
```

### 10.3 A period

```mermaid
stateDiagram-v2
  [*] --> Open
  Open --> Closing : period.close proposed, checks pass
  Closing --> Open : rejected
  Closing --> Closed : approved, lock moved
  Closed --> Open : period.reopen with two approvers
```

### 10.4 A bank line

```mermaid
stateDiagram-v2
  [*] --> Unmatched : bankstatement.import
  Unmatched --> Proposed : a rule or the agent proposes
  Proposed --> Matched : confirmed
  Proposed --> Unmatched : proposal rejected
  Unmatched --> Matched : matched by a person
  Unmatched --> Ignored : bankline.ignore with a reason
  Matched --> Unmatched : bankline.unmatch
  Matched --> [*]
  Ignored --> [*]
```

### 10.5 An inbox message and a delivery

```mermaid
stateDiagram-v2
  state "Inbox message" as inbox {
    [*] --> New : inbox.receive
    New --> Processed : its command committed
    New --> Failed : its command refused
    Failed --> Processed : fixed and run again
    New --> Ignored : inbox.ignore
    Failed --> Ignored : inbox.ignore
  }
  state "Delivery" as delivery {
    [*] --> Due
    Due --> Sent : endpoint accepted
    Due --> Retrying : endpoint failed
    Retrying --> Sent
    Retrying --> Stopped : 24 hours of failures
  }
```

### 10.6 An e-invoice submission

```mermaid
stateDiagram-v2
  [*] --> Built : einvoice.submit
  Built --> Submitted : sent to the access point
  Submitted --> Accepted
  Submitted --> Rejected
  Rejected --> Built : corrected by a credit and a new invoice
  Accepted --> Cancelled : einvoice.cancel
  Accepted --> [*]
  Cancelled --> [*]
```

### 10.7 A channel order

```mermaid
stateDiagram-v2
  [*] --> Accepted : order.accept places holds
  Accepted --> Fulfilled : order.fulfil posts the holds as a sale
  Accepted --> Cancelled : order.cancel voids the holds
  Accepted --> Expired : the hold's time limit passes
  Fulfilled --> [*]
  Cancelled --> [*]
  Expired --> [*]
```

### 10.8 A session and a cash drawer

```mermaid
stateDiagram-v2
  [*] --> SignedIn : session.start
  SignedIn --> DrawerOpen : till.open with the float
  DrawerOpen --> DrawerOpen : sale.record, refund.record
  DrawerOpen --> Counted : till.close with the count
  Counted --> SignedIn : variance within the limit, posted with a reason
  Counted --> DrawerOpen : variance above the limit, a Manager must approve
  SignedIn --> [*] : session.end or expiry
```

## 11. API and command contracts

**An inbound message** (`tql inbox receive`, as the connector's actor):

```json
{
  "inputs": {
    "connector": "marketplace-main",
    "external_id": "9001",
    "payload": {"order_id": "9001", "lines": [{"sku": "SHOE-38-BLK", "qty": 1}], "buyer": "masked"}
  },
  "source": {"kind": "connector", "ref": "marketplace-main"}
}
```

The domain command that follows carries the key `marketplace-main:9001` and the inbox message as its source, so a
repeat of the same outside order can never record twice.

**A pushed event** to a connector's endpoint carries the envelope of `README.md`, section 2.4, and three headers: the
event id, a timestamp, and a signature (HMAC-SHA-256 of the timestamp and body with the connector's shared secret).
A connector rejects a stale timestamp or a bad signature.

**A bank match proposal** (`tql bankline match --dry-run`):

```json
{
  "inputs": {"bank_line": "BL-0420", "documents": ["INV-000311", "INV-000312"], "method": "agent",
             "reasoning": "One receipt of 2,140.00 equals two invoices to the same customer."},
  "state_token": null
}
```

**A role map entry** (`tql rolemap set`):

```json
{
  "inputs": {"provider": "company-sso", "claim": "groups", "value": "shop-managers",
             "role": "manager", "units": ["RETAIL"]}
}
```

## 12. Concurrency, transactions and failure modes

| Situation | What happens |
|---|---|
| The outside system is down | The connector retries on its own schedule; sales and the books are unaffected |
| The identity provider is down | Open sessions continue until they expire; new sign-ins wait. A local Owner credential always exists, so the business is never locked out |
| The till loses its connection during a sale | It repeats with the same key; the sale exists once. With the server down it cannot sell (no offline till) |
| Two tills sell the same last pair | The second commit is refused by the stock check, or by its state token |
| The same outside message arrives twice, or out of order | The inbox key makes the repeat a no-op; a status for an unknown order waits as a failed inbox message and is run again later |
| A connector crashes | Its cursors are in Ledger; it resumes from them; at-least-once delivery means it must ignore event ids it has seen |
| A pushed delivery keeps failing | Retries back off for 24 hours, then stop with a task for a person; the feed can still be pulled |
| A statement file is cut short | Opening plus lines does not equal closing; the import is refused whole |
| An entry is posted while a period is closing | `period.close` takes the period lock in its transaction; the entry either lands before the close and is included, or is refused after it |
| A held channel order is never packed | The hold expires; the order moves to Expired; a task asks a person to cancel it on the marketplace |
| The e-invoice network rejects an invoice | The submission is marked rejected with the reply; the fix is a credit and a new invoice, never an edit |
| The accountant's package and Ledger disagree | The sync connector's month report lists the differences; Ledger's entries are the reference |

## 13. Performance and capacity

| Budget | Target |
|---|---|
| Accepting a channel order, 95th percentile | Under 300 ms |
| Importing and rule-matching a statement of 5,000 lines | Under 1 minute |
| Events delivered to a connector after commit | Within 5 seconds by long polling |
| A trial balance for a year of the busy shop | Under 2 s |
| Closing a month | Under 10 s |
| A sale at the till, scan to receipt, without rendering | Under 1 s |
| The till's first load on a shop network | Under 2 s |

## 14. Security and privacy

| Threat | Response |
|---|---|
| A compromised connector | It is a service actor with only its own commands and topics; pausing it is one command; its actions are all attributed |
| A forged pushed event or a forged inbound call | Signed deliveries with a timestamp; inbound calls need the connector's own credential |
| Outside credentials leaking from Ledger | Ledger stores only reference names; the values stay with the connector or in the agent gateway's vault |
| Bank data seen by the wrong person | Field class `bank`; account numbers stored masked; statement reads are in `access_log` |
| Personal data in raw outside payloads | The connector masks buyer details before `inbox.receive`; the personal part goes to the party record |
| An invoice altered after submission | The submitted payload is stored by hash; changes are new documents |
| A forged sign-in token | Signature, issuer, audience, expiry and a one-time value are all checked; only the business's own configured providers are trusted |
| Too much access through a provider group | The role map is set by the Owner, is an event, and can only grant roles that exist; limits and approvals still apply |
| A stolen till session | Sessions are bound to a device, expire, and can be ended by a Manager; refunds and discounts above limits still need approval |
| Requests forged from another site | Same-site session cookies and a request token |

## 15. Operations

| Topic | Design |
|---|---|
| Connector health | `tql connector status`: last cursor, last success, failures, queue depth |
| Replay | A connector can be rewound to an earlier cursor; idempotency keys make the replay safe |
| Failed messages | `tql inbox list --failed` with the rule that refused each; fix and run again, or ignore with a reason |
| Month end | `tql period close --dry-run` lists what still blocks the close |
| Secrets | Rotated at the connector; Ledger is not involved |
| Upgrades | Connectors are versioned separately from `ledgerd`; the event envelope's `version` protects them from each other |
| The till | Static files served by `ledgerd`; no separate server. A tablet or a computer with a scanner is enough |
| Sign-in set-up | `tql idp add` with the provider's address; `tql rolemap set` for groups; a test sign-in before it is switched on |

## 16. Verification for the phase

| Level | Phase-2 content |
|---|---|
| 1. Invariants | Entries into a closed period are refused; statement totals must tie; an inbox id is processed once |
| 2. Scenarios | Months of purchases, receipts, bills, bank statements and marketplace orders; trial balance and payables to the cent |
| 2. Planted cases | A delivery note that differs from its order; a bill at a higher price; a duplicate marketplace order; a bank receipt for two invoices; a payment with no bill; a back-dated entry into a closed period; an outside endpoint that is down for a day |
| 2. Fixtures | The invoice-matching and bank-to-ledger sample sets, with their existing answer keys |
| 2. Till and sign-in | A day of till sales equals the same day through `tql`; drawer variances post correctly; sign-in through a test provider gives exactly the mapped roles; forged, expired and wrong-audience tokens are refused; a project lead sees only their projects |
| 3. Agent runs | The agent proposes bank matches and chases missing documents; scored from the record |
| 4. Real use | The pilot shop live for four weeks; its accountant reviews the month end |

## 17. Requirements covered, risks and open points

**PRD requirements designed here:** F-CO-3 (connector interface, marketplace, accounting sync, e-invoice network),
the e-invoice part of F-SA-7, the commands of F-ST-8 (holds, through channel orders), F-SA-8 (the counter till),
F-ID-3 (single sign-on) and F-OR-4 (access scoped by dimension). The PRD's phase-2 scope (Purchases, Accounts) has no numbered requirements yet; this
document is their first statement, to be copied into the PRD when the founder confirms the phase.

| Risk or open point | Response |
|---|---|
| Which marketplace first | Choose with the pilot shop; the interface is the same for all |
| E-invoice rules and the access point | Confirm the format and a provider before P2-07; an accountant reviews the output |
| The accountant's package differs per shop | The entries export of phase 1 always works; direct sync is added per package |
| Agent matches on bank lines | The agent only proposes; rules and a person decide above a limit; every match is traceable |
| Price lists, subscriptions, batches, expiry, serial numbers, campaigns and loyalty (F-SA-7, F-ST-7, F-CU-4) | Not planned in phases 0 to 3; they stay "later" in the PRD |
| Combined reports, shared master data and transactions across a group; a Projects module (F-OR-6) | Not planned in phases 0 to 3. Projects exist from phase 0 as a dimension; budgets, time and billing by project come later |
| The till could grow into a web application | It stays one screen. A second screen needs a reason a file or a chat message cannot meet |
| Which identity providers first | OpenID Connect covers the common ones; SAML only when a customer needs it |
