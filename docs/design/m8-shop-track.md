# M8 Shop track, version 1: detailed design

| | |
|---|---|
| Milestone | M8 Shop track: version 1 (`DEV-PLAN.md`; phase 1, the shop packages) |
| Status | Proposed, 16 December 2026, with decisions 0015 to 0018 and the cases in `test-cases/phase-1-first-shop.md` (sections 12 to 19). Diagrams: class (3.3), sequence (4.4, 5.6), state (5.1), entity (6.3). No test is written yet: the cases come first (task T1) |
| Builds on | M0 to M7 (`verification/M7/SUMMARY.md`) |
| Sources | `phase-1-first-shop.md` (sections 3 to 17); `../PRD.md` (F-ST, F-SA, F-CU; D7 the first niche); `m7-shared-services.md`; the online shop platform's public help pages, read 15 December 2026 (section 3); IRAS and PDPC guidance, read 15 December 2026 (sections 7 and 6) |

## 1. Scope and exit test

M8 builds the shop on what M7 shared: stock, sales and invoices, customers, the Singapore country pack and the fashion
retail pack, proven on a complete shop world and on a simulated online shop run beside its own books.

| Order | Package | Depends on | State of its design |
|---|---|---|---|
| 1 | P1-13 The shop world, complete: cases before code | M7 | Written (section 3): four profiles; the busy shop runs through the service |
| 2 | Kernel: a sale is a document; average cost | P1-13 | Decided (section 2, decisions 0015 and 0016) |
| 3 | P1-02 Stock | the kernel's part | Written (section 4): commands, transit, counts, reorder; valuation (0016); one lock order |
| 4 | P1-03 Sales and invoices, with the orders import | P1-02 | Written (section 5): documents (0015), tax, discounts, payouts, the grouped orders import |
| 5 | P1-04 Customers | P1-01 | Written (section 6): contacts (not "follow-ups"), consent append-only and checked twice, merge and erasure rules |
| 6 | P1-05 The Singapore pack | P1-03 | Written (section 7): five new manifest sections, registered and not, F5, rounding, invoices |
| 7 | P1-06 The fashion retail pack, with measures that carry their own filter and window | P1-02, P1-04, P1-07 | Written (section 8): pack data; decision 0017 (a measure's own filter and window) |
| 8 | P1-15 The Agent as the face (added 17 December 2026) | P1-11, P1-12 | Decided (decision 0019); its tasks in section 12 (T14), each detailed before its tests |
| 9 | P1-14 Our own books, the simulated shop's two weeks in shadow mode, the exit | all | Written (section 9): own books on a real install, shadow run, exit; needs a month of papers and a second reader (decision 0021) |

**Exit test** (phase 1's, as the founder settled it on 12 December 2026):

- The shop world's scenario suite is green, with every planted case caught as its key says.
- TensorQuay's own company books run in Ledger with the Singapore pack, and a second reader has recomputed a month of them from its papers
  (decision 0021).
- A simulated online shop, shaped like a real one (products with sizes and colours, orders, discounts, refunds,
  exchanges, GST-inclusive prices, payouts), runs two simulated weeks in shadow mode. Every day's files go through
  Ledger's import, and every day's figures equal the shop's own books.
- The same shop world runs with and without the fashion pack, and its money and stock are equal.
- Every earlier case still passes.

The PRD's phase-1 exit line changes in the same pull request as this design: "one pilot shop completes two weeks in
shadow mode" becomes the simulated shop above. A real shop is the next step after version 1, not a gate of M8.

## 2. Decided, and waiting

**Decided by the founder:**
- The pilot shop is simulated, "like one from amazon or shopify" (12 December 2026).
- An accountant reviews the books, "using tensorquay company"; our own books are TensorQuay's (12 December 2026). **Replaced on 22 December 2026:**
  the maintainers' agent keeps them, with no outside review (decision 0021).
- The repository goes public at version 1, not before; "no rush, we need to deliver quality" (10 and 15 December 2026).

**Decided here (architect's decisions, each a record in `docs/decisions/`):**
- **0015 A sale is a document.**
  - The sale's two entries are written under the sale's own document, by a kernel function that does the whole sale
    as one event (`kernel.record_sale` and its siblings).
  - Documents carry an outside reference that is unique per source.
  - Documents link to each other (refund of, exchange of, payment for).
  - An event creates its documents in type order.
- **0016 Stock is valued at average cost in a table of its own.**
  - A money line may name the variant it values, but only on an account flagged for it.
  - The value is kept in `kernel.valuation` by the posting function, beside `balance`, and reconciled each night.
  - Every valued event locks its variants' valuations first, in variant order.
  - The lock order everywhere is: valuations, then counters, then balances, then the event's own lock.
- **Customers' dated tasks are contacts.** They are `contact.plan`, `contact.done` and `contact.cancel`, because "follow-up"
  already names a rule's effect since M5.
- **0017 A measure may carry its own filter and window** (`period`, `before_period`, `trailing:<n>d`). A filter is always added to the
  question's own filters and never replaces them.
- **0018 Modules plug into the gate.** Stock, Sales and Customers are crates that implement the gate's `Module` trait, with
  their own schemas and domain packs. `ledgerd` wires them, the catalogue is built per gate, and no module uses another
  (section 13).
- **0019 TensorQuay Agent is the Ledger's face** (the founder's direction, 17 December 2026). The Ledger is the Agent's
  business plugin; tools on demand through a compact MCP and a generated reference; the owner bound at install; each
  person collects their own agent's key; a requester reads their own request (task T14).
- **0020 How a business function plugs in:** building blocks, modules, packs, country adapters. It changes nothing in
  M8's packages; M9 and M12 follow from it (`DEV-PLAN.md`).

**Waiting, none of which blocks the design or the build:**
- **TLS for the Agent (decision 0019, point 6):** whether the proxy also accepts X25519 beside the hybrid. Until then the
  Agent reaches the Ledger by MCP over http on the machine's own network only.
- **Checking numbers against Singapore's Do Not Call Registry.** This is an outside service with its own account and fees, so it
  is a connector for later and the founder's call (section 6).

## 3. P1-13 The shop world, complete (cases before code)

Phase 1 asks for "full scenarios, planted cases, three profiles", done when "two years of the busy-shop profile run and
match". `VERIFICATION.md` names the three: a tiny shop (200 variants, 30 sales a day), a busy shop (20,000 variants, 500
sales a day), and two branches with transfers. The founder's decision of 12 December adds a fourth: the simulated online
shop that stands in for the pilot.

### 3.1 What exists, read at `origin/main` 7e899c4

- **Worlds:** `shop-tiny` and `office-tiny` (`world.rs`).
  - A world is generated from a seed: a set-up, commands in time order each with its right outcome, and an answer key at
    every day's end.
  - It checks itself: a command the key refuses, or a planted refusal the key accepts, is a fault, and no world is made.
  - It holds journals only: movements of quantity and money, holds and reversals. No document, sale, tax, fee or payout.
- **Replay:** one `tql` process per command, then `balance list` against the key. Right for a small world.
- **The busy shop is not a world.** M6 task 8 built it as the load generator's (`ledger-sim bench`), because replay starts
  a process per command. It measured 193 sales a second on the capped machine (M6 summary, T8a).

### 3.2 Four profiles

| Profile | Size | What it proves | Runs through |
|---|---|---|---|
| `shop-small` (new: phase 1's tiny shop) | 200 variants, 30 sales a day | Every shop command and planted case, one by one | `tql`, a process per command (as now) |
| `shop-busy` (new world) | 20,000 variants, 500 sales a day, two years | Volume: the answer key holds at every day's end for 730 days | The service, a day at a time (section 3.4) |
| `shop-branches` (new) | Two branch units, a warehouse, transfers between them | Roll-up by unit; another unit's sales refused; stock in transit | `tql` |
| `shop-online` (new) | About 60 products, 400 variants, card and wallet, weekly payouts | The pilot's stand-in: the platform's own records and its files | `tql` here; the import path in shadow mode (section 9) |

`shop-tiny` stays as it is, journals only. Its seeds and day-end digests are pinned by the tests of nine crates
(the simulator, `ledgerd`, the gate, the kernel, the API contract, `tql`), so extending it in place would change
what every earlier case proves, and M8's exit asks that every earlier case still pass. Phase 1's tiny shop is
therefore a new profile, `shop-small`, written on the shop commands from its first day; `shop-tiny` remains phase
0's world and the regression base.

### 3.3 The model

```mermaid
classDiagram
  class Profile {
    name
    seed
    days
  }
  class World {
    setup
    days: Day[]
    check() faults
  }
  class Day {
    date
    commands: Step[]
    key: DayEnd
  }
  class Step {
    command
    inputs
    outcome: accepted | refused | held | flagged
    planted: CaseId?
  }
  class DayEnd {
    balances
    holds
    figures: Figure[]
  }
  class Figure {
    measure
    filters
    value
  }
  class PlatformRecords {
    products, variants
    orders, refunds
    transactions, payouts
    stock per location
  }
  Profile --> World : generates
  World "1" *-- "many" Day
  Day "1" *-- "many" Step
  Day "1" *-- "1" DayEnd
  DayEnd "1" *-- "many" Figure
  World "1" o-- "0..1" PlatformRecords : shop-online only
  PlatformRecords ..> DayEnd : figures come from
```

- **Figures are new.** Today a day's key is balances, holds and pending. M8 adds figures: a measure, its filters and the
  value the key expects. Ledger answers each through `report.query` over the packs' measures. For example: units sold and
  on hand per variant and location; takings per payment method; GST charged on sales and paid on fees; refunds and the
  stock put back; stock at average cost.
- **The comparison is figure by figure, never one digest.** A mismatch names the day, the figure, both values, and the
  first event that made them differ (found by replaying that day a step at a time).
- **The platform's records live in the simulator only.** Ledger never reads them; it sees the commands (scenario runs) or
  the files (shadow mode), as a real owner would.

### 3.4 Two years in one sitting

- 500 sales a day for 730 days, with deliveries, counts, refunds and exchanges in proportion, is about 400,000 commands.
- A process per command is out. At M6's 193 a second through the service, the commands alone take about 35 minutes; M8's
  sale does more (a document, valuation, GST lines), so plan for under an hour.
- **Decision:** a new subcommand `ledger-sim run-world --url <service> --profile shop-busy --days 730` sends each day's
  commands to the service through the same gate as `tql` (the bench's client, with the credential in
  `LEDGER_CREDENTIAL`). At each day's end it asks the day's figures with `report.query` and compares them with the key.
- **The two paths must agree:** seven days of each simulated year are also replayed through `tql`, and the figures must
  be equal. A break that makes the two paths differ is caught.
- **Phase 1's "two years in minutes" was a proposal.** The design's target is under one hour on the capped machine,
  measured and written in the report. If M8's sale falls far below M6's rate, that is a finding to fix (as T8a was), not a
  reason to cut the years.

### 3.5 What it must do (cases SIM)

Each planted case is the file or command that carries it, with the outcome the key gives.

| Case | Profile | Planted | Right outcome |
|---|---|---|---|
| SIM-010 | small | The last pair sold twice at the same moment | One sale; the other refused, naming the stock |
| SIM-011 | small | A back-dated sale | Held for approval with its date |
| SIM-012 | small | An exchange, the new size dearer | One event; the difference charged; both stocks right |
| SIM-013 | small | A refund over the limit | Held for approval |
| SIM-014 | small | A count that finds one pair missing | A count difference recorded, valued at average cost |
| SIM-015 | small | A GST rate change on a date | Sales before at the old rate, after at the new |
| SIM-016 | branches | Branch A's staff sells from branch B | Refused, naming the unit |
| SIM-017 | branches | A transfer sent, received two days later | In transit for two days; nothing lost at either end |
| SIM-018 | branches | The owner's report rolled up | Equals A + B + the warehouse |
| SIM-019 | online | A refund that does not put stock back | Money refunded; stock unchanged; the key agrees |
| SIM-020 | online | An order paid but not shipped at the day's end | Sold, and counted as not shipped |
| SIM-021 | online | A payout that includes a refunded order | Payout total = the sum of its transactions' net |
| SIM-022 | online | An order whose Total does not add up | Flagged for a person, not booked |
| SIM-023 | online | The same orders twice, and an overlapping export | Each order once (section 9 for the file path) |
| SIM-024 | busy | 730 days | Every day's figures equal the key |

**Breaks** (each must be caught):
- the key computed from Ledger's own answers instead of the platform's records;
- a figure's filter dropped, so a branch's figure counts both branches;
- `run-world` skipping the day-end check after day 1;
- the `tql` path and the service path given different credentials, so they act as different people.

### 3.6 Size

- DEV-PLAN gives P1-13 six days.
- `shop-small` on the shop commands (a new script; `shop-tiny` untouched): 1 day. `shop-busy` as a world and
  `run-world`: 2 days. `shop-branches`: 1.5 days. `shop-online`'s records, figures and planted cases: 3 days.
- That is **7.5 days, 1.5 over.** The extra is the fourth profile (the founder's simulated pilot). M8 becomes about
  **43 working days** (41.5 before).

### 3.7 As built: `shop-online` (tasks 10a and 10b)

- **`ledger-sim export --out <folder>`** writes a folder for each week with the files as they are downloaded that evening, and `key.json`. By weeks, not by days as 9.2 has it: a shop reads its files
  when it does its books, and an export of thirty days overlaps four of them.
- **There is no `ledger-sim shadow`.** Its steps are a test of the program (`crates/ledgerd/tests/online_world.rs`), with three seeds: one shop not registered for GST, one registered, one that sells on
  when nothing is there. It names every account, article and day that differs, not the first event.
- **The key books in the ledger's order,** the newest order first, as the average cost goes by it. What stands above the refund it needs is booked by the same files a second time, and by nothing later.
- **SIM-020:** paid is sold, and which orders wait stands in the books (`shipped_on`). No report asks for it: the platform shows it itself.
- Red, breaks and what it found: `verification/M8/online-world.md`.

## 4. P1-02 Stock in detail

PRD F-ST-1 to F-ST-6 (Must). F-ST-7 (batches, expiry, serials, other costing methods) and F-ST-8 (reservations by
hold) are later.

### 4.1 What exists, read at `origin/main` 7e899c4

| Need | Already there | M8 adds |
|---|---|---|
| Items, variants, units, barcodes (F-ST-1) | `kernel.item` with versions and a unit; `kernel.item_variant` with SKU, barcode (unique), attributes and a status (0002, 0005); `item.add`, `variant.add`, `variant.close` | Nothing |
| Locations (F-ST-2) | A location is a `quantity` account, and every one belongs to an organisation unit (0011, `account_location_has_unit`). Suppliers, customers and write-offs are `boundary` accounts | `location.add` with a kind: `shop`, `stockroom` or `in-transit` |
| Never sold twice (F-ST-5) | A quantity account refuses to go below zero unless `allow_negative` (0035). Back-orders are that flag on a location | A setting that sets it, and its case |
| Counted moves (F-ST-3, F-ST-4) | Balanced quantity entries; on hand = the balance | The commands below, and the value at average cost |

### 4.2 The commands

| Command | Quantity entry | Money entry | Valued |
|---|---|---|---|
| `stock.receive` | supplier → location | Inventory + (n × the unit cost given); the pack's "received, not billed" account − | Yes: the average moves |
| `stock.move` | location → location | None | No: the business's total is unchanged |
| `stock.adjust` (a reason: damaged, lost, found) | location ↔ write-off | Inventory ∓ at average; Stock losses ± | Yes, at average. Approval needed (phase 1, section 9) |
| `stockcount.open`, `stockcount.record`, `stockcount.post` | location ↔ write-off, for each difference | As `stock.adjust` | Yes, at the post. The post needs approval |
| `reorder.set` | None | None | No |

- **A transfer that takes days** is two moves through an `in-transit` location (shop A → in transit → shop B). Stock in
  transit counts in the business's total, so it keeps its value and nothing is lost at either end (SIM-017).
- **A count:** `record` keeps the counted quantity **and** the quantity on hand at that moment, per variant. The
  difference at `post` is counted − on hand at the record. A sale between the record and the post doesn't distort it.
- **Low stock (F-ST-6):** the low-stock list is a report (on hand against `reorder_point.min_qty`). The nightly job opens one
  task of kind `flag` per variant and location below its minimum, never two while one is open.
- **Phase 1 has no Purchases.** A receipt credits the pack's "received, not billed" account; phase 2's purchase invoice
  clears it.

### 4.3 Decision 0016: stock is valued at average cost

Phase 1's sketch says a sale posts COGS and Inventory "tagged with the variant". The kernel's money lines can't name a
variant. Three ways were weighed:

- **(a) Let a money line carry `variant_id`.** Rejected. About 60 places in 14 migrations read "`variant_id` is not
  null" as "this line is a count"; each would silently become wrong.
- **(b) A kernel-kept `variant` dimension on Inventory lines.** Rejected. Two lists of the same thing, and every sale
  would sum the variant's past lines on the hot path.
- **(c) Chosen.** A new nullable column `kernel.entry_line.values_variant_id`, allowed only on a money line of an
  account flagged `valued_by_variant`. A new table `kernel.valuation` (account, variant, currency, amount, version) is kept by the
  posting function in the same transaction as `balance`, and rebuilt and compared every night by `kernel.reconcile`
  (0032). Nothing old changes meaning.

**The average cost** = the valuation's amount ÷ the variant's quantity on hand across all locations (every `quantity`
account of the business).
- It is rounded to the cent, half away from zero, and the remainder stays in the valuation. The last unit takes it, so
  value and quantity reach zero together.
- At zero on hand, the cost is the last receipt's.
- **Below zero** (back-orders on, STK-014): units sold beyond what is on hand are costed at the last cost (the average
  just before zero, else the last receipt's), and the valuation goes below zero with the quantity. The next receipt
  covers those units first: for them, the receipt's cost less the cost they were sold at goes to cost of goods, in the
  receipt's event (on the day they were sold, if that is later: section 35), valuing the variant; the rest enters the average. Once on hand is back at zero or
  above, nothing of the earlier guess is left in the valuation (STK-019).
- A refund with restock puts back the cost its sale took, not today's average.
- The cost used goes into the **event's result**: per variant, the unit cost, the quantity on hand and the valuation
  before. The hash chain covers the result, not the lines (0009), so history shows the cost and the chain proves it.

**The module works out no cost.** It asks for "COGS at average for this variant × n". The kernel fills in the amount
before its balance check, which runs before any balance is read (0035).

### 4.4 One lock order for the whole kernel

0035 locks balances in a fixed order within one entry. A sale is two entries (quantity, then money) and, from M8, a
valued event also locks valuations and a document's counter. Without one order across the event, a sale and a receipt
of the same two variants could wait on each other.

**The rule** (decisions 0015 and 0016):
1. valuations, by variant id: `kernel.lock_valuations(variants)`, before any entry is written;
2. document counters, in document type order;
3. balances: account, then variant or currency, then party (as 0035);
4. the event's own lock, last (as 0003).

**The kernel enforces step 1.** A quantity line that crosses between a `quantity` account and a `boundary` account
(received, sold, refunded, counted, written off) is refused unless the event already holds that variant's valuation lock.
A move between two locations needs none.

```mermaid
sequenceDiagram
  participant G as Gate
  participant M as Stock module
  participant K as Kernel
  participant DB as Tables
  G->>M: stock.receive (supplier, location, SKU x 10 at S$26.00)
  M->>K: lock_valuations([variant])
  K->>DB: lock valuation row (variant order)
  DB-->>K: amount S$200.00, on hand 10
  K-->>M: unit cost before S$20.00 (kept for the event)
  M->>K: write_entry: quantity, supplier -10, location +10
  K->>DB: check the boundary crossing holds the valuation lock
  K->>DB: lock balances (account, variant, party); write lines
  M->>K: write_entry: money, Inventory +S$260.00 valuing the variant, Received-not-billed -S$260.00
  K->>DB: valuation S$200.00 + S$260.00 = S$460.00 (on hand 20, average S$23.00)
  K->>DB: event row last; result names the cost before and after
  K-->>G: done: event, document, average S$23.00
```

### 4.5 What it must do (cases STK)

| Case | What happens | Right outcome |
|---|---|---|
| STK-001 | Receive 10 at S$20.00, then 10 at S$26.00; sell 4 | Average S$23.00; COGS S$92.00; Inventory −S$92.00 on the variant |
| STK-002 | Every sale of the busy shop's two years | Average to the cent against the key |
| STK-003 | A refund with restock after a dearer receipt | The sale's own cost goes back, not today's average |
| STK-004 | A count finds one missing | The difference valued at the average of the moment; approval asked |
| STK-005 | The last unit sold | Value and quantity both exactly zero |
| STK-006 | A receipt reversed | The valuation as if it never happened |
| STK-007 | A valuation row changed behind Ledger's back | The nightly rebuild opens a task |
| STK-008 | A money line naming a variant, on an unflagged account | Refused, naming the account |
| STK-009 | A quantity line naming `values_variant_id` | Refused |
| STK-010 | A sale and a receipt of the same two variants, in opposite orders, 200 rounds | No deadlock; averages equal the key |
| STK-011 | A receipt written without `lock_valuations` | Refused, naming the variant |
| STK-012 | A move between two locations | No valuation needed; the average unchanged |
| STK-013 | A held sale posted after a dearer receipt | Costed at the average when posted |
| STK-014 | Selling the last pair when back-orders are off, then on | Refused, naming the stock; then allowed |
| STK-015 | A transfer through `in-transit` over two days | On hand at A, in transit, at B: the total never changes |
| STK-016 | A count recorded, a sale, then the post | The difference ignores the sale |
| STK-017 | Stock falls below its reorder point twice in a week | One open task, not two |
| STK-018 | An event written before the migration | Still verifies; a valued event's result names its cost |
| STK-019 | Back-orders on, last cost S$20.00, nothing on hand: sell 2; then receive 10 at S$26.00 | COGS S$40.00, valuation −S$40.00; at the receipt COGS +S$12.00, valuation S$208.00 (8 × S$26.00), average S$26.00 |

**Breaks** (each must be caught):
- the sale costs at the last receipt instead of the average;
- the refund puts back today's average;
- a reversal skips the valuation;
- the nightly rebuild leaves the valuation out;
- the remainder is dropped (a cent vanishes after a third of a unit);
- the flag check is removed;
- `lock_valuations` locks in the order given instead of by id (STK-010 deadlocks);
- the boundary-crossing check is removed (STK-011 lets a receipt drift);
- a count's difference is taken at the post instead of at the record;
- the event's result leaves out the cost used.

### 4.6 Size

DEV-PLAN gives P1-02 eight days: the commands, counts and reorder about 5.5; the valuation and the lock rule 2; transit
0.5. **8 days; it holds.**

## 5. P1-03 Sales and invoices, with the orders import

PRD F-SA-1 to F-SA-6 (Must). Price lists, subscriptions and sending e-invoices (F-SA-7) and the counter till (F-SA-8)
are later. Phase 1's commands: `price.set`, `quote.create`, `quote.accept`, `sale.record`, `invoice.issue`,
`payment.record`, `refund.record`, `exchange.record`. M8 adds two: `invoice.void` (an invoice with nothing paid; section 5.1) and `payout.record` (section 5.5).

### 5.1 The documents and their moves

| Type | Number | Made by | Entries | Moves |
|---|---|---|---|---|
| Quote | `Q-` | `quote.create` | None | open → accepted, or expired |
| Sale (paid at once) | `S-` | `sale.record`, or `quote.accept` | Stock and money, one event | posted → reversed |
| Invoice (on credit) | `I-` | `invoice.issue`, or `quote.accept` | Stock and money; the customer owes (M2 "who owes") | issued → part_paid → paid, or voided |
| Payment | `P-` | `payment.record` | Money; linked `payment_for` an invoice | posted → reversed |
| Refund | `R-` | `refund.record` | Money, and stock if restocked; linked `refund_of` its sale or invoice | posted → reversed |
| Exchange | `R-` + `S-` | `exchange.record` | Two documents, four entries, one event | as each |
| Payout | `PO-` | `payout.record` | Money: bank, fees, GST on fees, payments clearing | posted → reversed |

```mermaid
stateDiagram-v2
  [*] --> issued: invoice.issue
  issued --> part_paid: payment.record (less than owed)
  part_paid --> part_paid: payment.record (still less)
  issued --> paid: payment.record (all of it)
  part_paid --> paid: payment.record (the rest)
  issued --> voided: invoice.void (nothing paid)
  paid --> [*]
  voided --> [*]
```

An invoice with a payment can't be voided. It is refunded, so the record keeps both.

### 5.2 Decision 0015: a sale is a document

Today `write_entry` gives every entry a new `journal` document (0035), nothing links documents, and nothing holds an
outside reference. The changes:

1. **`kernel.record_sale(sale)`** does the whole sale in one function and one event:
   - `lock_valuations` for the sold variants;
   - the `S-` document and its lines;
   - the quantity entry (location → customers) and the money entry (section 5.3), both under that document;
   - the links.

   `record_invoice`, `record_payment`, `record_refund`, `record_exchange`, `record_receipt`, `record_count` and
   `record_payout` have the same shape. The module checks its rules at the gate (M4) and calls one function: a half-done
   sale can't exist.
2. **`write_entry` takes a kernel-only `document_id`,** as it takes `reverses_entry_id`. Callers can't set it, and the
   document must be one made by the current event. An entry is never put under an older document.
3. **`kernel.document.source` and `outside_ref`** (e.g. `shop-export`, `#1042`), unique per business and source where
   present. The database itself refuses a second sale for one order.
4. **`kernel.document_link`** (from, to, kind, event), append-only. Kinds come from packs: `refund_of`, `exchange_of`,
   `payment_for`, `invoice_of`, `from_quote`. Answers "what is left of sale S-000123" and "what is still owed on
   I-000045".
5. **Counters in document-type order** within an event (an exchange takes its refund's number, then its sale's). This is
   step 2 of the one lock order (section 4.4).
6. **`kernel.document_line` is written for the first time.** It exists since M2 (0008): append-only (0009), with
   dimensions (0012) and row security (0015), but nothing writes it yet, and it has no tax or discount. M8 adds
   `tax_code`, `tax_rate` (the rate applied: the pack's table on the document's date), `tax_minor`, `discount_minor`
   (the line's own) and `order_discount_minor` (its share), and a `currency` on the document. Only the `record_*`
   functions write lines, in the document's own event, and the kernel checks that they add up: the lines' totals
   equal the document's money lines, and their `tax_minor` equals its tax line (SAL-010).

### 5.3 Tax, discounts and the money entry

**The worked sale** (phase 1, section 3): two pairs at S$60.00, GST included, cash.

| Account | Amount |
|---|---|
| Cash | +120.00 |
| Sales | −110.09 |
| GST output | −9.91 |
| Cost of goods sold | + 2 × average cost |
| Inventory, valuing the variant | − 2 × average cost |

- **Tax per line (F-SA-3):** each line carries a tax code from the country pack (Singapore: `SR`, `ZR`, `ES`, `TX`, `NR`;
  section 7). The rate is the pack's rate table on the sale's date (M5 rate tables), so a rate change takes effect on its
  date (SIM-015).
- **GST-inclusive prices:** tax = price × rate ÷ (100 + rate). Rounding per line or per document is the pack's setting
  (section 7). The remainder never vanishes: the document's lines add up to its total.
- **Discounts (F-SA-4):** a line discount and an order discount. The order discount is spread over the lines in
  proportion to their value, to the cent, with the remainder on the last line, so each line's tax is right. Limits are
  rules (M5): for example, a discount over 20 % is held for a manager's approval.

### 5.4 Payment methods

- **F-SA-6:** cash, card, bank transfer, and Singapore's PayNow. Each is a money account set by the pack: cash drawer, card
  clearing, bank, PayNow clearing. No payment is processed; Ledger records what happened.
- A sale may be paid by two methods (part cash, part card): one money line each, under the same document.

### 5.5 Payouts: the platform pays the shop

- An online shop's card sales land in **card clearing**. Each week the platform pays the shop the net of its charges and
  refunds, less its fees.
- **`payout.record`** (new, a `PO-` document) clears card clearing by the payout's gross. It puts the net in the bank,
  the fee less its GST to fees, and the fee's GST to input tax (fees include GST in Singapore, section 7). One event.
- **Check:** the payout's net equals the sum of its transactions' net, or the payout is refused, naming the difference
  (SIM-021).

### 5.6 The orders import

Read in M7's code (`imports.rs`) and against the platform's documented exports (section 3):

- **The kinds are the modules'.** `orders`, `refunds` and `payout_transactions` are registered by Sales, `stock_levels`
  by Stock (decision 0018); the planner names no module.
- **One row is one command today. An order is many rows, and must be one event.** M8 adds **grouped kinds**: the planner
  reads all the rows of one group key (the order's `Name`) as one plan → one `sale.record` with its lines → one event.
  The preview shows the group as one row with its row numbers. A fault on any row faults the whole order, naming the row.
- **The record's key:** `key_target("orders")` = the order's `Id`, kept as the sale document's outside reference.
  - An order the business already holds is a duplicate: shown and skipped.
  - That also catches an overlapping export (Monday's orders, then Monday to Tuesday's), which the M7 row key can't.
  - `on_duplicate: update` is refused for orders. A sale is corrected by a refund or a reversal, never by an update.
- **Changes to a known order:**
  - newly cancelled: a refund of what is left, restocked if it wasn't shipped;
  - newly shipped: a status row on the sale document (fulfilment), no entry;
  - any other change: shown in the preview, not booked.
- **What is booked:** Total, Taxes and Shipping as the platform states them. The goods, GST included = Total − Shipping (corrected on 22 December
  2026: the first draft took the Taxes away too, and would have shown every order's GST as a discount; section 27.2).
  - The order discount = the lines' (price × quantity − line discount) − the goods.
  - Each order's own figures must show that its prices include the tax; an export that adds the tax on top is refused (section 27.2).
  - A negative order discount means the order doesn't add up: flagged for a person, not booked (SIM-022).
- **Other kinds:** `refunds` (our own documented shape), `payout_transactions` (keyed by payout, date, type, order, amount
  and the position among identical rows), and `stock_levels`, applied once as the opening.

**What "On hand" means.** The platform's "On hand" counts units in paid orders not yet shipped
("Committed"). Ledger books stock out when the sale is recorded (F-SA-2). So:
- the opening is `On hand (current)` − `Committed`;
- the shadow comparison's stock figure is the platform's on hand − committed.

Otherwise every unshipped order would show as a difference.

```mermaid
sequenceDiagram
  participant O as Owner (tql)
  participant I as Import service
  participant G as Gate
  participant K as Kernel
  O->>I: import apply (orders-2027-01-05.csv)
  I->>I: group rows by Name; plan one sale per order
  loop each order
    I->>G: sale.record (lines, Id as outside_ref, source shop-export)
    G->>G: rules: discount limit, back-dating
    alt Id already held
      G-->>I: duplicate of S-000981: skipped
    else
      G->>K: record_sale
      K-->>G: S-001042, one event
    end
  end
  I-->>O: 37 orders: 35 booked, 1 duplicate, 1 flagged (row 88: does not add up)
```

### 5.7 What it must do (cases SAL and IMP)

| Case | What happens | Right outcome |
|---|---|---|
| SAL-001 | A sale of two variants | One `S-` document, two lines, two entries, one event; stock and money equal the key |
| SAL-002 | The worked sale, S$120.00 GST included | Sales 110.09, GST 9.91 |
| SAL-003 | A refund of one line, restocked | `R-` linked to the sale; stock back at the sale's cost |
| SAL-004 | An exchange, a planted crash between its two documents | Nothing written |
| SAL-005 | An entry pointed at another event's document | Refused |
| SAL-006 | Refunds over what is left of a sale | Refused, naming what is left |
| SAL-007 | An invoice paid in two parts | issued → part_paid → paid |
| SAL-008 | Two exchanges and a sale at once, 200 rounds | No deadlock; numbers without gaps per type |
| SAL-009 | A discount over the limit | Held for approval |
| SAL-010 | An order discount over three lines | Spread to the cent; the lines' tax adds up to the document's |
| SAL-011 | Part cash, part card | Two money lines, one document |
| SAL-012 | A payout whose net differs from its transactions | Refused, naming the difference |
| SAL-013 | An invoice with a payment, voided | Refused: refund it instead |
| IMP-015 | An order of three rows | One sale with three lines, one event |
| IMP-016 | The same file twice, then an overlapping file | Each order once |
| IMP-017 | An order cancelled in a later export, not yet shipped | A refund, restocked |
| IMP-018 | A fault on row 2 of a three-row order | The whole order faulted, naming row 2 |
| IMP-019 | `on_duplicate: update` on orders | Refused |
| IMP-020 | The opening from an inventory file with committed units | Opening = on hand − committed |

**Breaks** (each must be caught):
- an entry put under a document of an earlier event;
- a sale whose money entry fails after its quantity entry leaves stock moved;
- an exchange that creates its sale before its refund (SAL-008 deadlocks);
- the outside reference's unique index dropped (IMP-016 makes two sales);
- an order's lines applied as separate commands;
- the order discount put all on the first line;
- the payout check removed;
- the opening taken as on hand, committed included.

### 5.8 Size

DEV-PLAN gives P1-03 nine days:
- the documents' kernel change and `record_sale`: 2;
- invoices, payments, refunds, exchanges and quotes: 3.5;
- tax and discounts: 1;
- `payout.record`: 0.5;
- the grouped orders kind, refunds and payouts kinds, and the opening: 2.5.

That is **9.5 days, half a day over**, for `payout.record`, which phase 1 didn't have. M8 becomes about **43.5 working
days**.

## 6. P1-04 Customers in detail

PRD F-CU-1 to F-CU-3 (Must): customers with contacts, notes, sizes or preferences, and purchase history; a dated task for
a person or the agent; consent per channel with its date and source. Campaigns and loyalty (F-CU-4) are later.

### 6.1 What exists, read at `origin/main` 7e899c4

| Need | Already there | M8 adds |
|---|---|---|
| A customer | A party (0004) with versions and roles; `customer` is one of the four roles every business has | Nothing |
| Contacts | Name, phone and email are personal fields of the party, and only there, so they can be blanked (0004, 0017) | Nothing |
| Sizes, preferences | The business's own fields (M5 dictionary), e.g. `shoe_size` from the fashion pack | Nothing |
| Duplicate customers | `party.merge` (M2 task 8); a phase-1 planted case | Consent follows the merge (section 6.3) |
| Erasure | `party.redact` blanks personal fields (M2 task 8) | Notes and consent evidence are blanked with it |
| Purchase history | Documents name their party | A reporting subject, `customer`, over linked documents |

### 6.2 A name clash, settled

- "Follow-up" already means a rule's effect: a command run after the one it matched (M5: `control.rule.effect`,
  `followup.close`, task kind `follow-up`).
- Phase 1's `followup.add` and `followup.done` for customers would give one word two meanings, in commands, tasks and
  the agent's skill.
- **Decision:** a customer's dated task is a **contact**: `contact.plan`, `contact.done`, `contact.cancel`. F-CU-2 is met as
  written; only the command names differ from phase 1's draft.

### 6.3 The model

```mermaid
erDiagram
  PARTY ||--o{ PARTY_ROLE : has
  PARTY ||--o{ CUSTOMER_NOTE : "noted about"
  PARTY ||--o{ CONSENT : gives
  PARTY ||--o{ CONTACT : "is contacted"
  CONTACT ||--|| TASK : "listed as"
  PARTY ||--o{ DOCUMENT : "named on"
  CONSENT {
    uuid party_id
    text channel "email, sms, voice, whatsapp, post"
    text status "given, withdrawn, unknown"
    text source "in-shop form, online checkout, phone, import"
    text evidence "personal class"
    uuid event_id
    timestamptz at
  }
  CONTACT {
    uuid party_id
    date due_on "the business's own day"
    text channel
    uuid assignee "a person or an agent"
    text reason "marketing or service"
    text status "planned, done, cancelled, stopped"
  }
  CUSTOMER_NOTE {
    uuid party_id
    text body "personal class"
    uuid event_id
  }
```

- **Modules own their tables.** `mod_customers.consent`, `mod_customers.note` and `mod_customers.contact` are the
  module's. A contact also opens a `control.task` of kind `contact` (its subject names the contact), so "what's due
  today" is the same list as every other task (`task.list --kind contact`).
- **Task kinds become a registered list.** Today `control.task.kind` is a closed check, widened by core migrations
  only (0027: `follow-up`, `flag`; 0032: `reconcile`, `chain`). A module must not alter a control table's constraint.
  T2c replaces the check with `control.task_kind` (kind, owner), seeded with the four core kinds; the Customers
  module's migration registers `contact`. Without the module, no `contact` task can exist.
- **Consent and notes are append-only.** A trigger refuses an update or a delete. A party's consent on a channel is its
  latest row; the rows are its history.
- **After a merge,** a channel's consent is the latest row of either party. If the two disagree at the moment of the
  merge, the merge writes `withdrawn` on that channel: a merge never gives consent nobody gave.
- **After a redaction,** notes and consent evidence are blanked with the party's other personal fields. The consent
  rows' status, channel and date stay, so the record still shows what was allowed and when.
- **How the module hears of a merge or a redaction.** The kernel never calls a module. It marks the party:
  `kernel.party.merged_into_id` (0010) and `redacted_at` (0010). The module's own migration adds two triggers on those
  columns, as 0025 does for personal custom values: one blanks the party's note bodies and consent evidence, the other
  writes the merged consent. With the Customers module absent, nothing changes in the kernel (DEP-003).
- **Append-only, with one exception.** The guard on notes and consent refuses every update and delete except one: a
  blanking of the personal text of a party whose `redacted_at` is set. It checks the party, not a session setting,
  because 0010 clears `ledger.redacting` before it sets `redacted_at`. Any other update stays refused (CUS-006).

### 6.4 Consent is checked where it matters

Singapore's Do Not Call rules (PDPC guidance): before a marketing message to a Singapore number, check the national
Do Not Call Registry, unless the person's clear consent is held in a form that can be shown later.

1. **`contact.plan`** on a channel needs `given` consent on that channel. Otherwise it is refused, naming the channel.
   A contact with reason `service` (an order is ready, a repair is done) needs no marketing consent; the pack's rule says
   which reasons are service.
2. **`contact.done`** checks again. Consent withdrawn since the planning stops the contact (status `stopped`) and opens a
   task for a person: "consent withdrawn on <date>; contact not made".
3. **An imported customer list** needs an evidence column to record consent as given. Without it, consent imports as
   `unknown`.
4. **Ledger does not call the Do Not Call Registry.** That needs an account with the regulator and has fees: a connector for
   later, and the founder's call. Until then, a phone or SMS marketing contact with no recorded consent is refused unless
   a person records that the registry was checked, with the date.

### 6.5 What it must do (cases CUS)

| Case | What happens | Right outcome |
|---|---|---|
| CUS-001 | Consent given in the shop on 1 Mar; an SMS contact planned on 2 Mar | Allowed |
| CUS-002 | Consent withdrawn on 5 Mar; the contact due on 6 Mar | Stopped; a task for a person |
| CUS-003 | Email consent only; an SMS contact | Refused, naming SMS |
| CUS-004 | A service contact with no consent | Allowed; its reason kept |
| CUS-005 | A customer list imported with no evidence column | Consent `unknown` on every row |
| CUS-006 | Three consent changes | Three rows in date order; none ever changed |
| CUS-007 | Two duplicate customers merged; one gave email consent, one withdrew it | Email `withdrawn` after the merge |
| CUS-008 | A customer redacted | Notes and evidence blank; consent status and dates kept |
| CUS-009 | A customer's purchase history | Their sales, refunds and exchanges, equal to the key |
| CUS-010 | The agent plans a contact | The gate's rules apply as to any command; the task names the agent |

**Breaks** (each must be caught):
- `contact.done` doesn't re-check consent;
- the channel isn't matched (email consent lets SMS through);
- a blank evidence column imports as consent given;
- the append-only trigger removed (a consent row changed in place);
- a merge keeps the newer `given` when the other party withdrew.

### 6.6 Size

DEV-PLAN gives P1-04 four days. Parties, personal fields, merge, redaction, tasks and import already exist (M2 to M7).
This adds:
- the notes, the consent and contact tables, and their triggers;
- the three contact commands and the two consent checks;
- merge and redaction rules for consent;
- purchase history as a reporting subject.

**4 days; it holds.**

## 7. P1-05 The Singapore pack in detail

A country pack: Singapore's GST, its return, its invoices, and the accounts and settings a Singapore business needs.
IRAS is the authority: each rule quotes its page. Until a qualified accountant has reviewed the pack, it says so itself, and we claim no compliance
(decision 0021). Nothing below is a final ruling. The IRAS pages were read on 15 December 2026.

### 7.1 What the pack holds

The installer already knows 13 manifest sections (`plan.rs`: units, dimensions, dimension values, roles, permissions,
accounts, fields, measures, reports, rate tables, rate rows, calculations, rules).

**M8 adds five sections.** Each is one more row in the installer's section table, which is open to new sections without
changing the others:
- `tax_codes`;
- `numbering` (the document types and their prefixes);
- `link_kinds`;
- `templates`;
- `settings` (checked against M7's set-up answers before the task, so there is one place for a business's answers).

The section table (`plan.rs`, `SECTIONS`) is a constant in a shared crate today. M8 makes it a registry like the import
kinds (decision 0018): each row names its owner. The 13 sections and these five are the core's, because documents of
any module use them. A module registers only sections for data no one else reads: Stock `location_kinds`, Customers
`contact_reasons`. Content a pack files under a module loads only when that module is installed (MOD-002).

| Section | The Singapore pack's content |
|---|---|
| `rate_tables`, `rate_rows` | GST by date: 7 % to 31 Dec 2022, 8 % in 2023, 9 % from 1 Jan 2024 |
| `tax_codes` | `SR` standard-rated, `ZR` zero-rated, `ES` exempt, `OS` out of scope, `NR` not registered; on purchases `TX` (claimable) and `BL` (blocked), and `NR` |
| `accounts` | GST output, GST input, card clearing, PayNow clearing, received-not-billed, cash rounding, fees |
| `numbering`, `link_kinds` | **Moved to the domain packs** (section 13): `Q-`, `S-`, `I-`, `P-`, `R-`, `PO-` and the link kinds are Sales'; `GR-`, `C-`, `A-` are Stock's |
| `templates` | Simplified tax invoice, full tax invoice, credit note, receipt |
| `measures`, `reports` | The F5 boxes and the saved report "GST return (F5)" |
| `rules` | Simplified or full invoice by total; service contact reasons; the Do Not Call note |
| `settings` | `tax.registered` (from a date), `tax.rounding` (`document`, IRAS's subtotal method, or `line`, each line's sum), `sales.cash_rounding` (to 5 cents, cash only) (section 26); the value of `customers.registry_valid_days`, the customers pack's setting (how long a Do Not Call check stays valid, from the regulator's current text, cited) |

### 7.2 Two kinds of business: registered for GST, and not

**Phase 1's sketch assumed registration.** A business with taxable supplies under S$1M a year need not register, and many small
shops don't. TensorQuay's own books, version 1's first real user, may well be one.

**With `tax.registered` false:**
- sales carry no GST and the codes are hidden;
- GST paid on purchases is part of the cost, not input tax (so a stock receipt's GST raises the average cost);
- there is no F5, and invoices are plain invoices, never "tax invoices".

**Switching on registration** takes effect from a date, never backwards. From that date, sales are taxed and purchases'
GST is claimable. The set-up asks for the first return's pre-registration claims (Box 12).

### 7.3 Tax codes and the return

| Code | Box (value) | Box (tax) |
|---|---|---|
| `SR` sale | 1 | 6 |
| `ZR` sale | 2 | none |
| `ES` sale | 3 | none |
| `OS` | none | none |
| `TX` purchase | 5 | 7 |
| `BL` purchase (blocked) | none | none: the GST is a cost |

- **Box 4** = 1 + 2 + 3. **Box 8** = 6 − 7. Under S$5, Box 8 is neither payable nor refundable and not carried forward:
  the report shows "not payable" and why. This is a rule of the return, not of the books.
- **Box 13, revenue:** from the pack's revenue accounts.
- **Boxes 9 to 21** (import schemes, tourist refunds, bad debt relief, reverse charge, e-marketplace, deferment) are
  answered No in M8, each with the pack's note why. A business that needs one is told it is out of scope; nothing is
  guessed.
- **The return is a saved report** (M7) over the period's postings by the business's own day. Fee GST is booked on the
  business's day, while the payment platform's monthly invoice is in UTC, so a month's input tax can differ from that
  invoice. The report says which it follows.

### 7.4 Rounding

- IRAS allows the total GST to be rounded to the nearest cent.
- **Line or invoice level, confirmed** (IRAS, "Invoicing Customers", last updated 2 November 2026, read 16 December):
  "Item-by-item method: Apply 9% to the value of each item (excluding GST), and then sum the GST computed for each
  item"; "Subtotal method: Apply 9% to the sum of the value of each item (excluding GST)"; "Both methods are acceptable
  and you must apply the chosen method consistently." Its example: three pens at $1.28 give $0.36 item by item and $0.35
  on the subtotal. So the setting `tax.rounding` is `document` (its subtotal method, the default) or `line` (each line's sum rounded:
  neither of the two, as three pens on one line give $0.35), chosen once; a change takes effect from a date. A credit note always reverses exactly what its invoice
  charged, by the invoice's own method.
- **GST in a GST-inclusive price** = price × 9 ÷ 109, rounded the same way.
- **Imported orders** book the platform's `Taxes`. A difference over one cent from the pack's own computation is flagged
  for a person, never corrected.
- **Cash rounding** to 5 cents is separate from GST and optional; up or down is the business's choice, applied
  consistently (the same IRAS page). The difference goes to the cash rounding account.

### 7.5 Invoices

- **A simplified tax invoice** is allowed up to S$1,000 **including** GST. Above that, a full tax invoice. The template is
  chosen by the total after GST: S$950 + GST = S$1,035.50 needs a full invoice.
- **The fields of each, word for word from IRAS,** are read before the templates are written.
- **What a template is.** Today a document's layout is code (`exports/voucher.rs`, `page.rs`), and M7's `Template` is
  only the page's geometry. A pack template is data, never code or markup:
  - the document types it serves and a condition that picks it (an M5 expression over the document's fields, e.g.
    `total_with_tax <= 1000.00`); the first template whose condition holds is used, and none holding is an error;
  - a title, the header fields in order and the line columns in order, each from a fixed list the core knows (number,
    date, the business's GST number, the customer and UEN; description, SKU, a variant attribute such as size or
    colour, quantity, unit price, tax code, tax, line total);
  - the totals block (before GST, discount, GST by rate, total, cash rounding) and fixed lines of text.
  One generic document layout in `ledger-services` renders it, beside the voucher and the report page, with M7's
  geometry and fit rules. A pack can name only fields the core knows, so a template can't run anything or read
  outside the document.
- **InvoiceNow** (IRAS e-invoicing, phased in from 2025 to 2031): sending e-invoices is phase 2, as the PRD says. M8's
  documents already keep what a Peppol invoice needs, so phase 2 adds a sender, not a data migration:
  - numbers without gaps;
  - the customer's UEN or Peppol ID when given;
  - the tax code and rate per line;
  - credit notes linked to their invoice.

### 7.6 What it must do (cases SGP)

| Case | What happens | Right outcome |
|---|---|---|
| SGP-001 | The shop world's quarter | Boxes 1 to 8 and 13 equal the key |
| SGP-002 | A quarter with net GST S$4.99 | Box 8 "not payable", with the reason |
| SGP-003 | Three lines of S$3.84, by invoice and by line | S$1.04 and S$1.05; each credit note reverses its own |
| SGP-004 | Invoices of S$999.99 and S$1,000.01, GST included | Simplified, then full |
| SGP-005 | A sale on 31 Dec 2023 and on 1 Jan 2024 | 8 %, then 9 % |
| SGP-006 | A business not registered buys stock with GST | The GST is in the stock's cost; no input tax |
| SGP-007 | Registration switched on from 1 Mar | Sales taxed from 1 Mar only; nothing earlier changes |
| SGP-008 | An imported order whose `Taxes` differs by 3 cents | Flagged for a person |
| SGP-009 | A cash sale of S$12.32 | S$12.30 paid; 2 cents to cash rounding |
| SGP-010 | The pack installed, then upgraded with a new rate row | The new rate from its date; earlier sales unchanged |

**Breaks** (each must be caught):
- the invoice threshold compared before GST;
- a credit note rounded by the other method;
- Box 8's S$5 rule applied in the books instead of the return;
- a blocked purchase's GST claimed as input tax;
- registration applied backwards.

### 7.7 Questions for a qualified reviewer, or for the shop's own accountant

They no longer hold M8's exit (decision 0021). Until each is answered, the pack takes the plainest reading of IRAS's page and says so.

1. Which rounding method do they prefer?
2. Do they want the platform's fee GST as input tax per transaction, or from the monthly invoice?
3. The pack's box mapping (section 7.3) and the two invoice templates.

### 7.8 Size

DEV-PLAN gives P1-05 four days. The five new manifest sections take 1.5, the codes, rates, accounts and return 1.5, the
templates and rounding 1, and the not-registered mode 0.5. That is **4.5 days, half a day over**. M8 becomes about
**44 working days**.

## 8. P1-06 The fashion retail pack in detail

PRD: "size and colour variants; season and collection fields; exchange and return flows; sell-through measures". The
first niche is small fashion and shoe sellers in Singapore (D7). Phase 1 asks that variants, seasons, exchanges and
sell-through "work from pack data alone", and that the same shop runs with and without the pack.

### 8.1 What the pack holds

| Section | The fashion pack's content |
|---|---|
| `pack` | `fashion-retail`, kind `trade`; requires the Stock, Sales and Customers domain packs (section 25) |
| `fields` | On an item: `category` (choice: apparel, footwear, bag, accessory), `season` (choice, e.g. `SS27`, `AW27`, `core`) and `collection` (text), all groupable. On a variant: `size` and `colour`, as variant attributes (M2, 0005) |
| `settings` | The exchange window, `sales.exchange_window_days` (14 days by default; the business may set 7 to 30). An exchange is for the same item in another size or colour, `sales.exchange_same_item` (on by default). Both are read by the sales module (section 25). A return names its sale: `exchange.record`'s `of` is required |
| `measures`, `reports` | Section 8.2 |
| `templates` | A receipt that prints size and colour per line; the label "Exchange" on the refund half of an exchange |

**Three changes from phase 1's sketch of the pack,** each to use what exists rather than add sections:
- **Item kinds** become the `category` choice field. The kernel's item `kind` stays as it is, and no new manifest section is
  needed.
- **Advice for the agent** goes in the refusals' own messages. For example, an exchange for another item is refused
  with: "an exchange is for the same item; record a refund and a new sale". The agent reads refusals already (M7 T9f:
  describe before guessing).
- **Store credit** for an exchange to a cheaper size is later. In M8 the difference is refunded by the sale's payment
  method.

**A trade pack can't loosen a country pack's rule** (M7, PCK-007). The fashion pack's exchange checks are
settings of the sales module, not rules, so they narrow nothing the Singapore pack decides.

**What the pack doesn't hold:** code, or the exchange flow itself. That is the Sales module's `exchange.record` (two
documents, four entries, one event; section 5).

*As built, task 8b-2 (FSH-005):* a variant's attribute is a field of the dictionary, `field.add` with `record_type`
`variant`, made by a pack as any field is. Its values stay in the variant's `attributes`, by name. Migration 0058 holds
it in the database, below every command (a trigger on the dictionary and one on the variants):
- a variant field is a text or a choice, never required, with no default, public or internal;
- it keeps its name, and its type while a variant holds it;
- an item field and a variant field never share a live name: at add, rename and restore, either way round;
- it is not added while variants already hold, under its name, values it would not take (named, up to three);
- a new variant's attribute fits its live field, takes no value of a retired one, and is never named like a live item
  field ("season is a field of the item, not of a variant"); an attribute with no field is free, as before;
- a pack's variant field held by variants holds the pack back ("it holds values in 2 variants").

Grouping a report by a variant field is task 8b-3; the exchange settings and the pack are 8b-4 (section 25).

### 8.2 Decision 0017: a measure may carry its own filter and window

M7's measures (0041 to 0045) are an aggregate of one column with a sign, or an expression over other measures. **Which
accounts and which days are the question's.** A measure carries no filter or period of its own. Sell-through needs three
quantities in one answer, each over different accounts or days, so it can't be one measure today. Weeks of cover has
the same problem.

**The change, in M7's own model and open to any pack:**
1. **A fixed filter** on a grouping value of the subject, e.g. `account in (customers)` or `account_kind = quantity`. It is
   added to the question's own filters with AND, never replacing them. So a person limited to one shop (M3) still sees
   only that shop.
2. **A window:** `period` (the default, as today), `before_period` (from the beginning to the period's start: the
   opening), or `trailing:<n>d` (the n days ending at the period's end; since 24 December 2026, today while the period is
   running).

**The fashion pack's measures, as data** (account codes from the country pack; names illustrative):

```
units_sold       = quantity_total   where account in (customers)    window period          -- net: sales less returns
units_received   = -quantity_total  where account in (suppliers)    window period          -- net: receipts less returns to supplier
on_hand_start    = quantity_total   where account_kind = quantity   window before_period   -- every location, in transit too
on_hand_change   = quantity_total   where account_kind = quantity   window period
on_hand_end      = on_hand_start + on_hand_change
sell_through     = units_sold / (on_hand_start + units_received)    -- 0 below -> "no stock in the period"
weekly_sales_4w  = quantity_total   where account in (customers)    window trailing:28d, then / 4
weeks_of_cover   = on_hand_end / weekly_sales_4w                    -- 0 below -> "no sales in 4 weeks"
size_curve       = units_sold, grouped by size, as shares of the item's total
stock_at_cost    = the valuation (section 4.3), grouped by season, item or variant
slow_stock       = variants with on_hand_end > 0 and no sale in the last 60 days (a setting)
```

**Two points to get right:**
- **Sold and received are net.** A return to the shop (customers −1) and a return to a supplier come off. An exchange
  counts as a return of one size and a sale of the other, so per variant it is right, and per item it is zero.
- **A location is a `quantity` account** (0011). "On hand" sums every one, in transit included.

*As built, task 8a:* a base measure keeps its filter and window as words (`control.report_measure.filter` and
`window_words`, migration 0056; `window` is a word of SQL). `measure.install` takes `filter` and `window` and reads them
against the subject before anything is written; the database checks their shape again. The filter is on one of the
subject's own groupings, a column's or a unit's: not a dimension, a field or a day. Each such measure is summed with its
own `FILTER (WHERE ...)`; the question's filters stay in the statement's `WHERE`, for every measure, so a measure's
filter only narrows. The statement's days are the period's, reaching back as far as its measures do (from the
beginning, with a `before_period` one). A window needs its side of the period, and a question that groups by a day, a
month or a year is refused with one. A question of measures without either builds the statement it built before.
`measure.define` takes `empty_note`: the words beside an empty value when the measure divides by zero ("No stock in the
period" is the pack's). The registry's version moves to `m8.3`. A pack's business measures (`sell_through`,
`weeks_of_cover`) are T8b's: a pack's `measures` section installs base measures only.

*As built, task 8b-1:* a pack's business measures are its manifest's `business_measures`, each the inputs of
`measure.define`, which the installer runs after the measures its expression reads (the plan reads the expression's
names: one of the pack, of a pack it requires, or of the core). Run by the installer, `control.define_measure`
(migration 0057) keeps the measure as the pack's (origin `pack`), as a pack's saved report is kept (0046): the business
can't define one under its code or retire it, and it goes when the pack is removed, before the measures it reads; an
upgrade that changes it makes its next version. A pack's measures don't hold back their own pack's removal; the
business's own measures that read them do. One code is one measure in a manifest, whichever section names it. A
business measure reads base measures only (M7, 5b), so `weeks_of_cover` is written over them, not over `on_hand_end`.

**Starter reports** (saved reports, M7): sell-through by season; sell-through by size for one item; the size curve of the
best sellers; slow stock; stock at cost by season.

### 8.3 "From pack data alone": what proves it

1. **The same shop world with and without the pack** (phase 1, section 16).
   - Without it: no seasons, no sell-through, no exchange window, and an exchange is a refund plus a sale.
   - With it: the same figures, plus the pack's.
   - Both runs' money and stock balances are equal, entry by entry.
2. **Removing the pack:** refused while documents of its types exist; the items holding season values are counted and
   named (M7).
3. **A dated change:** the window set to 30 days from a date (`setting.set`). Exchanges dated before it keep the old
   window, however late they are recorded.

### 8.4 What it must do (cases FSH and RPT)

| Case | What happens | Right outcome |
|---|---|---|
| FSH-001 | An exchange 15 days after the sale, with a 14-day window | Refused, naming the window and the sale's date |
| FSH-002 | An exchange for a different item | Refused as an exchange; the message says to record a refund and a sale |
| FSH-003 | An exchange to a dearer size | The difference charged; the net GST is the new line's less the returned line's |
| FSH-004 | An exchange to a cheaper size | The difference refunded (by the sale's method in the test; any method may be used, 23.2.1) |
| FSH-005 | A season field put on a variant | Refused by the pack's field definition |
| FSH-006 | The pack removed while season values exist | Refused, naming how many items hold one |
| FSH-007 | The same shop world with and without the pack | Money and stock equal, entry by entry |
| FSH-008 | The window set to 30 days from 1 Mar | Earlier exchanges keep 14 days |
| RPT-016 | Sell-through for a season | Equals the key to 0.1 % |
| RPT-017 | Sell-through with nothing on hand and nothing received | "No stock in the period", not an error |
| RPT-018 | A person limited to one shop asks for sell-through | That shop only: the fixed filter never widens the scope |
| RPT-019 | A `before_period` measure with no lines before the period | 0 |
| RPT-020 | A season with an exchange of sizes | Per size, one return and one sale; for the item, net zero |

**Breaks** (each must be caught):
- the fixed filter replaces the question's filter, widening scope;
- `before_period` includes the period's first day;
- units sold counted gross, ignoring returns;
- the exchange window read on the day recorded, not the exchange's own day.

### 8.5 Size

DEV-PLAN gives P1-06 four days. The pack's data, measures, reports and cases are 4. The measure's own filter and window
(decision 0017, a reporting task) add 1.5. **5.5 days**, as already counted in the total.

Tasks 8b-3 and 8b-4 add 4.5 days (section 25.5), 2.5 more than this count left.

## 9. P1-14 Our own books, the shadow run, and the exit

Phase 1's exit, as the founder settled it on 12 December 2026 (section 1): the scenario suite is green; TensorQuay's own
books run in Ledger and a second reader has recomputed a month of them (decision 0021); a simulated online shop runs two simulated weeks in shadow mode
with matching figures.

### 9.1 Our own books

- **Where:** an install of Ledger (M7: `ledgerd install`, with HTTPS through the local proxy) on the development
  machine, used only for TensorQuay's books. It is a real business, not a test: its data never enters the repository,
  the evidence or any shared folder. Its backups stay with the install.
- **Who:**
  - the founder is the owner, signed in with his authenticator;
  - the maintainers' agent keeps the books as an agent acting for him, with a bookkeeper's role;
  - a second reader, who entered none of them, gets the accountant's read-only file (M7), which names no people, and the month's papers.
- **TensorQuay is a one-person business.** Every rule that asks for approval meets the question in section 2: with the
  "confirm" rule, the founder confirms what the agent asks; without it, the books need a rule set with no approvals.
  **This is the first real case of that decision.**
- **What goes in:**
  - opening balances at the start date (from its papers and ACRA's facts);
  - the company's costs from the spend log and the receipts the founder sends;
  - any income.
  The Singapore pack runs as registered or not registered for GST, as the company is (section 7.2). A company that is not registered never
  touches the GST return: the simulated shop proves that part (section 9.2). Paper
  originals stay with whoever the founder names.
- **What counts as done:**
  - at least one full calendar month entered from its papers (a past month will do);
  - the nightly reconciliation is clean, and the history verifies;
  - the second reader has recomputed the month's balances from the papers alone and got the same figures; each difference is closed,
    either by a fix with a test that failed first, or by a pack change with its case;
  - the founder has read the month's statement and says it is the company's.

### 9.2 The shadow run

The simulator's design is in section 3. This is the part that runs the files:

- **`ledger-sim export --profile shop-online --days 14 --out <dir>`** writes each simulated day's files in the platform's
  shapes:
  - products and inventory once;
  - each day's orders, with every few days an export that overlaps the day before;
  - refunds, in our own shape;
  - payout transactions when a payout is made;
  - a manifest of file, day and digest.
- **`ledger-sim shadow --program <tql> --profile shop-online --days 14`:**
  1. sets up a fresh business from the Singapore and fashion packs (M7 set-up), and imports the opening;
  2. for each day: uploads, maps by the proposed mapping, previews and applies each file, in the order products,
     orders, refunds, payouts;
  3. asks the day's figures through `report.query` and compares them, one by one, with the key;
  4. stops at the first mismatch, naming the day, the figure, both values, and the first event that made them differ.
- **It fails, not warns,** when:
  - a preview proposes a mapping other than the documented one;
  - a row lands as a fault;
  - an apply holds a row for approval with no planted reason.
- **The simulator's records are never read by Ledger,** only the files (section 3.3). A break proves it: a shadow run
  that still passes with the import switched off.
- **Three seeds,** two weeks each, so one lucky world can't pass for all.

**Built otherwise: section 3.7.**

### 9.3 The exit

- **The scenario suite** (section 3) is green, with every planted case caught as its key says, including the busy shop's
  two years (target under an hour on the capped machine, measured).
- **Our own books** (section 9.1) are done, with the second reader's differences closed.
- **The shadow run** (section 9.2) passes for its three seeds.
- **The same shop world** with and without the fashion pack has equal money and stock (FSH-007).
- **Every earlier case** still passes, and every planted break is caught.
- **Evidence:** `verification/M8/SUMMARY.md` and `HAND-CHECK.md`, rehearsed in a real browser as M7's was. The founder
  deferred his hand checks until the product is fully functional (5 December 2026). Version 1 is that point, so M8's
  sheet is written for him to run once, with M9's added.
- **The PRD's exit line** changes in the same pull request as this design (section 1).

### 9.4 Time

- **Work:** DEV-PLAN gives P1-14 five days: exports 1, shadow 1.5, our own books' install and flow 1.5, the exit 1.
  **5 days; it holds.**
- **Calendar:** the two shadow weeks are simulated and run in minutes. Our own books need one month's papers and a second reader, and a past
  month can be entered at once, so **M8's exit depends on the code and on the papers,** not on an outside review (decision 0021).

## 10. The cases

`test-cases/phase-1-first-shop.md` (started in M7) grows with this design, always before the tests.

| Prefix | Package | New in M8 |
|---|---|---|
| SIM | The shop world | SIM-010 to SIM-024 |
| STK | Stock | STK-001 to STK-019 |
| SAL | Sales and invoices | SAL-001 to SAL-013 |
| IMP | Import (the orders kinds) | IMP-015 to IMP-020 |
| CUS | Customers | CUS-001 to CUS-010 |
| SGP | The Singapore pack | SGP-001 to SGP-010 |
| FSH | The fashion pack | FSH-001 to FSH-008 |
| RPT | Reporting (a measure's own filter and window) | RPT-016 to RPT-020 |

## 11. Design principles, applied

- **Modular:**
  - Stock, Sales and Customers are each a crate (`ledger-mod-stock`, `ledger-mod-sales`, `ledger-mod-customers`) with its
    own schema and its own domain pack, plugged into the gate's module seam (section 13, decision 0018).
  - No module uses another's code or tables. Sales asks Stock nothing: the kernel's valuation answers the cost. DEP-003
    proves each module alone.
- **Decoupled:**
  - The simulator's platform records are never read by Ledger (section 3.3).
  - The import knows only commands.
  - A pack knows only its manifest.
- **Open-closed:**
  - The five new manifest sections are rows of the installer's registry; a module adds its own rows (decision 0018).
  - The orders kinds are rows of the import's registry, added by Sales.
  - Document types, link kinds, tax codes and numbering are data.
  - The valuation is a new column and a new table: nothing old changes meaning (decision 0016).
- **One door:**
  - Every change goes through the gate, then a `kernel.record_*` function: one function, one transaction, one event.
  - No module writes a kernel table.
- **Nothing rewritten:**
  - A sale is corrected by a refund or a reversal, never an update.
  - Consent and notes are append-only.
  - A pack's rate, window or rounding change takes effect from a date.
- **One lock order everywhere:** valuations, counters, balances, the event (section 4.4).

## 12. Verification and the task plan

Each task: its detail complete in this design before its tests; the tests red; the code; green; its breaks; a
verification report; one pull request.

| Task | What | Cases |
|---|---|---|
| T0 | This design; decisions 0015 to 0018; the cases above in the catalogue; the PRD's exit line | |
| T1 | The shop world first: `shop-small` on the shop commands (`shop-tiny` untouched), the key's figures, the planted cases as expected outcomes (red until their packages land) | SIM-010 to 015 |
| T2a | Kernel, documents: the kernel-only `document_id`, `source` and `outside_ref`, `document_link`, counters in type order, document lines with tax and discounts | SAL-005, SAL-008 (kernel part) |
| T2b | Kernel, valuation: `values_variant_id`, the account flag, `kernel.valuation`, `lock_valuations`, the boundary-crossing check, the nightly rebuild, the cost in the event's result | STK-001, 005 to 013, 018 |
| T2c | The module seam (decision 0018): the `Module` trait, the catalogue per gate, three crates and their domain packs, module-scoped pack sections; task, import and job kinds as registries; the feed cursor | MOD-001 to MOD-004, DEP-003 |
| T3 | The installer's five new sections: tax codes, numbering, link kinds, templates (data, rendered by one generic layout), settings | SGP-010 (part) |
| T4 | Stock: `location.add`, receive, move, adjust, counts, reorder and its task, back-orders | STK-003, 004, 014 to 017, 019 |
| T5a | Sales (section 21): `kernel.record_sale`, `sale.record`, tax per line (the line's tax code checked against the business's codes), discounts and their limits, payment methods | SAL-001, 002, 009 to 011 |
| T5b | Invoices, payments, quotes, `invoice.void` (section 22) | SAL-007, 013 |
| T5c | Refunds and exchanges (section 23) | SAL-003, 004, 006, 008 |
| T5d | `payout.record` (section 24) | SAL-012 |
| T6 | Customers: notes, consent, contacts, merge and redaction rules, purchase history | CUS-001 to 010 |
| T7a | The Singapore pack: rates, codes, accounts, the F5 return, rounding, registered and not (section 26) | SGP-001 to 003, 005 to 007, 009, 010 |
| T7b | The Singapore pack's invoice templates, after reading IRAS's field lists word for word | SGP-004 |
| T8a | A measure's own filter and window (decision 0017) | RPT-016 (part), RPT-017 to 019, RPT-020 (with T8b-3) |
| T8b-1 | A pack's business measures | |
| T8b-2 | Variant fields | FSH-005 |
| T8b-3 | Grouping by a variant's field and the item's code; the pack's words count items (section 25) | RPT-020, FSH-006 (the words) |
| T8b-4 | The exchange settings in the sales module; the fashion pack (section 25) | FSH-001 to 004, 006 to 008 |
| T9a | The grouped orders kind: one order, one event; the key; changes to known orders; the opening | IMP-015 to 020, SGP-008 |
| T9b | The refunds, payout transactions and stock levels kinds | SAL-012 (by file), IMP |
| T10a | The worlds `shop-branches`, `shop-online` (the platform's records and figures) and `shop-busy` with `run-world` | SIM-016 to 024, STK-002 |
| T10b | `ledger-sim export` and `ledger-sim shadow`, three seeds | Section 9.2 |
| T11 | A business of one person and a rule that asks for approval (section 34) | GAT-031 to GAT-033 |
| T12 | Our own books: the install, the opening, a month, the second reader's differences closed (decision 0021) | Section 9.1 |
| T14a | The compact MCP at `/mcp/compact`: `ledger_commands`, `ledger_describe`, `ledger_run`, through the same gate and envelope (decision 0019) | With its detail |
| T14b | The reference generator: `reference/<area>.md` from `describe`. **Not built:** `ledger_describe` and `tql describe` answer it from the installed Ledger (decision 0019, the note at point 4) | None |
| T14c | `scripts/agent-plugin` (section 38). The static `tql` and the environment image wait for the TLS answer | With its detail |
| T14d | "Connect my agent" on the approval page. The owner bound at install from their Agent account is **not built**: the owner collects their key there too (decision 0019, the note at point 8) | With its detail |
| T14e | A person and their agent read the requests they made (`approval.get`); the TLS change if the founder agrees | With its detail |
| T14f | The joint test with TensorQuay Agent: owner and clerk, each case judged from what the Ledger recorded | With its detail |
| T13 | Exit: DEP-003 (each module alone), the summary, the hand-check sheet rehearsed, the re-estimate | DEP-003 |

**The founder's part:**
- T14e's TLS part waits for his answer on X25519 (decision 0019, point 6).
- T12 needs the company's papers for one month. It waits for no outside review (decision 0021).
- Nothing else in M8 waits for a decision.

## 13. Modules as crates: what `DEPENDENCIES.md` requires (decision 0018)

Found while drafting the decision records, by reading `DEPENDENCIES.md` (sections 4, 5, 6 and 10) and decision 0013 against
this design. M8 builds the first domain modules, so it builds the seam they plug into.

**What the architecture already says:**
- **Each module is a crate,** `ledger-mod-<name>` (ring 3). It uses the gate, ring 1C, the kernel and the API, and
  **never another module**. `ledgerd` is the only place where modules are listed and wired.
- **The gate "defines the interface a module implements".** Decision 0013 adds: "when the gate's catalogue opens to
  modules (M8), the read stays where it is: a module adds its subjects, not a second way to ask".
- **Modules work together only through the kernel, events and the reporting model:**
  - a sale takes goods off the shelf through the kernel (Sales posts the quantity entry and doesn't call Stock);
  - Stock learns of sales from the feed (`ledger.sale.record`);
  - Customers reads documents, which carry the party.
- **A services firm installs Sales without Stock.** Its items are simply not kept in stock.
- **Each module's data is its domain pack,** installed with it. A country pack has one section per module, loaded only
  if that module is installed.
- **Check DEP-003, due in M8:** each module builds and passes its cases with every other module absent.

**What the gate does today:** one static catalogue of built-in handlers (`handlers::catalogue()`, a `OnceLock`). Nothing
outside the crate can add a command, a read or a job.

The same holds one ring down: the import kinds are a closed list in `ledger-control` (`command_of`, `key_target`,
`update_of`, the header synonyms), task kinds a closed check (section 6.3), the installer's sections a constant (section
7.1), and job kinds a closed enum and check (0031, 0032). M8's new kinds belong to modules, so all four become registries
the modules fill (decision 0018). A feed consumer is a job with a cursor (`control.feed_cursor`): it reads the events after
its cursor, acts through the gate with keys made of its name and the event's number, then moves the cursor, so a crash
in between repeats nothing that counts. Stock's low-stock consumer is the first (section 4.2).

**What the crate graph allows** (`DEPENDENCIES.md` section 4, enforced by `scripts/check-crate-graph` in `scripts/check`,
tests included): a module may use the gate, control, the kernel and the API, **not `ledger-services`**. Two things follow.
- Everything a module hands over is a type of the gate or below. The import kinds already live in `ledger-control`. The
  installer's `SectionDef` moves from `ledger-services` (`packs/plan.rs`) to the gate's module interface, and a domain
  pack is handed over as its manifest's text. `ledger-services` reads what the modules gave from the gate.
- A module's crate can't install a pack in its tests, so the cases that need one (SAL, STK, CUS, the packs) run at the
  root, in `ledgerd`'s tests, which may use everything. Each module is an optional feature of `ledgerd`, and DEP-003 runs
  them one at a time: `cargo test -p ledgerd --no-default-features --features mod-sales`, and likewise for the other two.
  A module's own tests cover what needs no pack.

**Decision 0018, the module seam:**
1. **A trait in the gate, `Module`:** its name, its commands and reads (the existing `Handler` and `ReadHandler`), its
   report subjects, its migrations (schema `mod_<name>`), its domain pack, and its feed consumers (jobs).
2. **The catalogue is built per gate** from the core's handlers plus the modules `ledgerd` hands it, not from a static.
   A name taken twice is refused at start-up, naming both owners.
3. **Three crates:** `ledger-mod-stock`, `ledger-mod-sales`, `ledger-mod-customers`. The code of sections 4 to 6 lives there,
   except the `kernel.record_*` functions and the valuation, which are the kernel's.
4. **Three domain packs** (`stock`, `sales`, `customers`), installed with their modules. Each holds what is the module's,
   not the country's: document types and numbering, link kinds, workflow moves, location kinds, contact reasons.

**Corrections to the sections above:**
- **Section 4.2:** low stock is Stock's job reading sales from the feed, as well as the nightly check, not a call from
  Sales.
- **Section 5.2:** `kernel.record_sale` writes the quantity entry only for a line whose variant is counted and has a
  location. A sale of a service, or any sale in a business without Stock, is money only, and nothing is valued.
- **Section 7.1:** numbering, link kinds and document types move from the Singapore pack to the domain packs. The
  Singapore pack keeps the country's part: GST rates and codes, the F5 return, its accounts, rounding, PayNow, the IRAS
  invoice templates, and the Do Not Call note. It is organised in one section per module.
- **Section 11 (modular):** the modules are crates, and DEP-003 is their proof.

**Cases:**
- **DEP-003:** each of the three modules builds and passes its cases with the other two absent. Sales alone records a sale
  of a service, money only.
- **MOD-001:** two modules claiming one command name stop `ledgerd` at start-up, naming both.
- **MOD-002:** the Singapore pack installed in a business without Stock loads only its Sales and Customers sections.

**Breaks:**
- `ledger-mod-sales` made to use `ledger-mod-stock` (the crate check fails the build);
- Sales calling Stock's table for the cost;
- the catalogue left static, so a module's command is unknown to `tql describe`.

**Size:** the seam and the three crates' shells 1.5 days, module-scoped pack sections 0.5, the other three registries
(task, import and job kinds) and the feed cursor 1. That is **3 days** that DEV-PLAN's package estimates did not name.
M8 becomes about **47 working days**.

## 14. Task 2a in detail: documents in the kernel

Written before T2a's tests (section 12). It turns decision 0015's six changes (section 5.2) into tables, functions and
refusals, read against the kernel as it is at `origin/main` 8b1f971.

### 14.1 What exists

- **`kernel.document`** (0008; `org_unit_id` from 0011): type, number (unique per business), status, `effective_at`,
  `created_event_id`. **`kernel.numbering`** (business, type, prefix, `next_no`) is locked `for update` by
  `kernel.create_document(doc_type, status, effective, unit)` (0011), which also refuses a closed unit. Only `journal`
  is numbered today (`ship_documents`, 0008).
- **`kernel.entry.document_id`** exists (0008). `write_entry` (0035) puts an entry under: the reversed entry's
  document (a reversal), the hold's document (a hold's post or void), or a new `journal` document. `post_entry` (0009)
  strips `reverses_entry_id`, so only `kernel.reverse_event` can set it.
- **`kernel.document_line`** (0008): line number, variant, description, quantity, unit price, total. Unchangeable
  (0009, `kernel.refuse_change`); row security follows its document (0015). Nothing writes it.

### 14.2 The changes (migration 0055)

```mermaid
erDiagram
  numbering ||--o{ document : "numbers, by type"
  document ||--o{ document_line : "has"
  document ||--o{ entry : "is the document of"
  document ||--o{ document_link : "from"
  document ||--o{ document_link : "to"
  link_kind ||--o{ document_link : "allows"
  document {
    uuid id
    text doc_type
    text number
    text currency "new, null for a quantity-only journal"
    bigint total_minor "new, null for a journal"
    bigint tax_minor "new, null for a journal"
    text source "new"
    text outside_ref "new, unique per business and source"
  }
  document_line {
    int line_no
    uuid variant_id
    numeric quantity
    bigint unit_price_minor
    bigint total_minor
    text tax_code "new"
    numeric tax_rate "new: the rate applied"
    bigint tax_minor "new"
    bigint discount_minor "new, default 0"
    bigint order_discount_minor "new, default 0"
  }
  document_link {
    uuid from_document_id
    uuid to_document_id
    text kind
    uuid event_id
    timestamptz at
  }
  link_kind {
    text kind
    text from_doc_type
    text to_doc_type
  }
```

1. **`write_entry` takes a kernel-only `document_id`.** When the entry carries it, the entry goes under that document,
   no `journal` document is made, and the journal counter does not move. The document must have been made by the
   current event, or the entry is refused: rule `entry.own-document`, naming the document's number (SAL-005).
   `post_entry` strips `document_id` as it strips `reverses_entry_id`, so a caller can't set it.
2. **`kernel.make_document(doc jsonb) returns (id, number)`** for the `record_*` functions: type, status,
   `effective_at`, unit, currency, `total_minor`, `tax_minor`, `source`, `outside_ref`. It takes its number through
   the same step as `create_document` (point 3) and refuses a closed unit in the same way. `source` and `outside_ref`
   come together or not at all (else invalid input). A second document with the same `source` and `outside_ref` in a
   business is refused: rule `document.outside-ref-taken`, naming the first document's number. A unique index is the
   guard, so two at once can't both pass: the loser's unique violation is turned into that refusal.
3. **Counters in type order** (section 4.4, step 2). One step, `kernel.next_number(doc_type)`, locks a type's counter
   and takes its number, for `create_document` and `make_document` alike. Within one event it notes each type it has
   numbered. A type that sorts (bytewise, `collate "C"`) before one the event has already numbered is a fault of the
   caller and is refused as invalid input, naming both types. So an exchange takes its refund's number, then its sale's
   (`refund` before `sale`). Every event takes the counters it needs in one order, so two events can't wait on each
   other's counters, and a refused event rolls its numbers back, so no number is lost (SAL-008).
4. **`kernel.write_document_lines(document_id, lines jsonb)`** writes all of a document's lines in one call, numbered
   from 1:
   - only for a document made by the current event (rule `document.lines-in-own-event`), and once for each document
     (invalid input the second time);
   - their `total_minor` must add up to the document's `total_minor`, and their `tax_minor` to its `tax_minor`, or they
     are refused: rule `document.lines-add-up`, naming both sums;
   - a document with a `total_minor` and no lines when its event commits is a fault of the `record_*` function: a
     deferred constraint trigger raises it, so the event is not recorded.

   How a line's own figures are worked (the discount spread to the cent, the tax on an inclusive price) is the Sales
   module's (task 5a, SAL-010). The kernel only checks that the parts add up to the whole.
5. **`kernel.document_link`** (from, to, kind, event, at), key (business, from, to, kind). It is unchangeable
   (`kernel.refuse_change`), and its row security follows the `from` document, as lines follow theirs.
   **`kernel.link_kind`** (kind, from type, to type) says which links may exist. The installer's link-kinds section
   fills it (task 3), and packs name the kinds (`refund_of`, `exchange_of`, `payment_for`, `invoice_of`, `from_quote`).
   **`kernel.link_documents(from_id, to_id, kind)`**:
   - the `from` document must be made by the current event (rule `document.link-in-own-event`): a link is made with its
     document, never added to an old one;
   - the kind must allow the two types (rule `document.link-kind`, naming the kind and both types);
   - a document is never linked to itself (invalid input).
6. **Nothing here is granted to `ledger_app`.** `make_document`, `next_number`, `write_document_lines` and
   `link_documents` are for the kernel's own `record_*` functions (tasks 4 and 5), which are granted and check their
   rules first. A gate or a module can't make a bare document.

```mermaid
sequenceDiagram
  participant G as Gate
  participant S as Sales module
  participant K as Kernel (record_exchange, task 5c)
  participant T as Tables
  G->>S: exchange.record (of S-000070, return 43, line 44, pay S$5.00)
  S->>K: record_exchange(...)
  K->>K: lock_valuations([size 43, size 44]) (section 4.4, step 1)
  K->>T: next_number('refund'): R-000012
  K->>T: next_number('sale'): S-000131 (refund before sale)
  K->>T: write_document_lines(R-000012), write_document_lines(S-000131): each adds up
  K->>T: link_documents(R-000012 to S-000070, refund_of), (S-000131 to S-000070, exchange_of)
  K->>T: write_entry(quantity, document R-000012), write_entry(money, document R-000012), the same for S-000131
  K->>T: the event row, last
  K-->>G: one event, two documents, four entries
```

### 14.3 What it must do (the task's tests, level 1)

| Test | Expected |
|---|---|
| SAL-005: an entry pointed at a document of an earlier event | Refused, `entry.own-document`, naming its number |
| An entry pointed at a document of this event | Recorded under it; no `J-` number taken |
| `post_entry` given a `document_id` | It is stripped: a new `journal` document, as before |
| SAL-008: two exchanges and a sale at once, 200 rounds, three connections | No deadlock; `R-000001` to `R-000400` and `S-000001` to `S-000600`, no gap and no number twice |
| A `sale` number, then a `refund` number, in one event | Refused as invalid input, naming both types |
| A second document with the same source and outside reference, one after the other and two at once | Refused, `document.outside-ref-taken`, naming the first; the same reference under another source is taken |
| Lines whose totals or tax don't add up to the document's | Refused, `document.lines-add-up`, naming both sums |
| Lines for a document of an earlier event; a second call for one document | Refused (`document.lines-in-own-event`); invalid input |
| A document with totals and no lines, committed | The event is not recorded |
| A link of an unknown kind, or of a kind that does not allow the two types; from an old document; to itself | Refused (`document.link-kind`, `document.link-in-own-event`); invalid input |
| A link changed or deleted | Refused (unchangeable) |
| `ledger_app` calling `make_document`, `write_document_lines` or `link_documents` | Permission denied |
| Every earlier kernel case | Unchanged (journals, holds and reversals keep their documents) |

The tests call the internal functions as the kernel's owner, inside an event, as a `record_*` function will.

**Breaks** (each must be caught): `write_entry` taking a document of any event; `post_entry` not stripping
`document_id`; the type-order check dropped; the counter's lock dropped (SAL-008 finds a number twice or a gap); the
outside reference's index not unique; the lines' sums unchecked; the link kind unchecked; `make_document` granted to
`ledger_app`.

**Size:** about 1.5 of the 2 days section 5.8 gives the documents' kernel change and `record_sale`; `record_sale`
itself is task 5a. It holds.

## 15. Task T14d in detail, part 1: "Connect my agent"

Decision 0019, point 8: a person gives their own agent its key from a page of the ledger, with no terminal and no
message. The joint test with TensorQuay Agent needs it: a key is never sent in a message or a file, and never shown in
a terminal, so it goes from the ledger's page straight into the agent's settings. Part 2 (the owner bound at install
from their Agent account) waits for the Agent's admin API and stays in T14d's estimate.

### 15.1 What exists

- **The page's sign-in** (M7, task 10b): a name and a code from the person's authenticator app open a page session of
  10 minutes, kept as the SHA-512 digests of its token and of its form's token (`foundation.page_session`, migration
  0054). A session names one scope, the request's number, and `page_session_of` matches it exactly.
- **`credential.issue`** (M3, task 3): the owner's command. The secret is made in the handler, kept only as its
  digest, and shown once, in the reply of the commit.
- **An agent works for one person**: `foundation.actor.principal_id` (M3, task 3); its permissions are its role's
  within its person's (M3, task 4).

### 15.2 The change (no migration)

- **A command, `credential.connect`**, in the group `self`, so a role gives it to people and agents alike, and the
  handler decides the rest: the asker must be a person; the agent named, or the only one, must be an active agent that
  works for that person. Otherwise it is refused, `credential.connect-own`, exit 5. It then does what
  `credential.issue` does for that agent: the key shown once, the event naming the person and the agent, never the
  key. Through `tql` and `/mcp` an agent asking is refused like any other.
- **A page at `/connect`**: the sign-in form; with a session, the person's agents and one button. The session's scope
  is `connect`, which is never a request's number (`APR-` and six digits): a request's session does not open this
  page, and this session opens no request. The cookie's path is `/connect`.
- **`POST /connect/key`** runs `credential.connect` through the gate as the session's person, under a key of its own
  per press, so each press makes a new key; the old one works until the owner revokes it. A form from another site,
  or without the session's own form token, makes nothing (403).
- **The registry's version** moves to `m8.2` (`m8.1` is task H1's).

```mermaid
sequenceDiagram
  participant P as Person (browser)
  participant L as ledgerd /connect
  participant G as Gate
  participant K as Kernel
  P->>L: POST /connect (name, code)
  L->>G: sign_in_on_page(name, code, "connect")
  G-->>L: session token (10 minutes)
  L-->>P: 303, cookie (Path=/connect)
  P->>L: GET /connect
  L->>G: page_session(token, "connect"), page_agents(person)
  L-->>P: the agents, a button with the form's token
  P->>L: POST /connect/key (form token)
  L->>G: connect_on_page: credential.connect as the person
  G->>K: issue_credential(agent, secret)
  K-->>G: the credential's id; the event (no secret)
  G-->>L: the key, shown once
  L-->>P: the key, to paste into the agent's settings
```

### 15.3 What it must do (the task's tests, level 2)

Cases CON-001 to CON-003 (`docs/design/test-cases/phase-1-first-shop.md`, section 8), in
`crates/ledgerd/tests/approval_page.rs`, through the real service, `tql` and `/mcp`.

**Breaks** (each must be caught; `verification/M8/T14d-connect-mutations.sh`): an agent makes a key; a person makes a
key for another person's agent; the key is made for the person instead of the agent; another session's form token is
taken; every press sends the same key; a connect sign-in opens a request; a request's session opens the connect page;
the cookie goes to every path; a key form from another site is taken.

**Size:** about half a day of T14d's day and a half; part 2 keeps the rest.

## 16. Task 2b in detail: valuation in the kernel

Written before T2b's tests (section 12). It turns decision 0016 (section 4.3) and the lock rule (section 4.4) into
tables, functions and refusals, read against the kernel with task 2a (migration 0055). The answer key's book
(`ledger-sim`'s `valuation.rs`, task 1a) is the oracle: the kernel must give its figures to the cent.

### 16.1 The changes (migration 0059)

```mermaid
erDiagram
  account ||--o{ valuation : "values, when flagged"
  item_variant ||--|| valuation : "has one"
  entry_line }o--o| item_variant : "values (money lines)"
  account {
    boolean valued_by_variant "new"
    uuid cost_account_id "new: where a cost goes"
  }
  entry_line {
    uuid values_variant_id "new, money lines only"
    numeric values_quantity "new: the units the amount values"
  }
  valuation {
    uuid variant_id "key, with the business"
    uuid account_id
    text currency
    bigint amount_minor
    bigint last_receipt_cost_minor "a unit's cost at the last receipt"
    bigint below_zero_cost_minor "the cost units below zero were sold at"
    bigint version
    uuid updated_event_id
  }
```

1. **The account flag.** `kernel.account.valued_by_variant` (default false), only on a money account, with
   `cost_account_id`: the account a cost goes to (cost of goods). The installer's accounts section sets both (task 3).
   A variant is valued in one account and one currency, the business's: `kernel.valuation`'s key is (business,
   variant).
2. **A valued money line** names its variant and the units it values: `"values": {"sku": "...", "quantity": "10"}`.
   - On a flagged account a money line must have it, and on any other account it is refused (STK-008), so Inventory
     moves only with a variant and Inventory's balance is always the sum of the valuations.
   - A quantity line with it is invalid input (STK-009).
   - **Three ways**: a **receipt** gives `amount_minor` and a quantity above zero; a **restock** (a refund that puts
     the goods back) gives the sale's own cost, a quantity above zero and `"restock": true`; **at cost** gives a
     quantity below zero and no amount: the kernel works the amount out, writes it on the line and adds the opposite
     line on the account's cost account. Only a receipt sets the last receipt's cost.
   - **The cost's account.** A valued line may name `values.cost_account`: the line the kernel adds for it (an at-cost
     line's cost, or a receipt's share for units sold below zero) goes there instead, so a loss goes to stock losses
     and cost of goods holds the costs of sales only (task 4; section 4.2). It must be a money account of the business
     that values no stock.
   - `post_entry` refuses valued lines: only the kernel's `record_*` functions (tasks 4 and 5) value a variant.
3. **`kernel.lock_valuations(skus jsonb)`** locks the valuation rows of the variants, sorted by variant id
   (`for update`), making a missing row, and keeps for the event, in a temporary table, each variant's book as it
   stands: on hand (the posted quantity over every `quantity` account), the amount, the last receipt's cost, the
   below-zero cost and the average. It is called before any entry; a second call in one event may only add variants
   that sort after those it holds (else invalid input), as next_number does for types.
4. **The figures, as the answer key's book**: the average is the amount ÷ on hand, rounded to the cent, half away
   from zero; the cost of n is the average × n, rounded the same way; when n is all that is on hand, the cost is the
   whole amount (the last units take the remainder). At zero on hand the cost is the last receipt's; below zero, the
   below-zero cost. A receipt covers units below zero first: its share for them less what they were sold at goes to
   the cost account, on a line the kernel adds. Each valued line moves the event's book, so two lines of one variant
   in one event see each other.
5. **The boundary-crossing check.** In a business that values its stock (an account flagged), a posted quantity line
   between a `quantity` account and a `boundary` account (received, sold, refunded, counted, written off) is refused
   unless the event holds that variant's valuation lock:
   rule `valuation.not-locked`, naming the variant (STK-011). A move between two locations needs none (STK-012). A
   hold's pending lines need none; its post does.
6. **The units agree.** When the event is appended, for each variant the event locked, the units its valued lines
   moved must equal the units its quantity lines moved across the boundary, or the event is refused: rule
   `valuation.units-agree`, naming the variant and both figures. A receipt can't value 10 and bring in 9.
7. **The event's result** gains `valuation`, written by `append_event` from the event's book before it hashes the
   event: per variant, the SKU, on hand and the amount before, the unit cost used, and the amount after (STK-018). An
   event before the migration keeps its result and still verifies.
8. **Reversal.** `reverse_event` locks the valuations of the variants it reverses (step 1 of the lock order), and each
   reversing line carries its line's `values_variant_id` and the negative of its `values_quantity` and amount, so a
   reversed receipt takes its value back exactly (STK-006). It is not re-costed. It reverses every entry of the
   event: until now it reversed only the first, and a stock or sales event writes two.
9. **The nightly rebuild.** `kernel.reconcile` compares each valuation's amount with the sum of the posted valued
   lines of its variant: a difference is reported as figure `valuation`, and the nightly job opens a task for it as
   for a balance (STK-007).
10. **Nothing granted to `ledger_app`**, as in task 2a: `lock_valuations` is for the kernel's own functions.

```mermaid
sequenceDiagram
  participant K as Kernel (record_sale, task 5a)
  participant V as Valuation
  participant T as Tables
  K->>V: lock_valuations([SHOE-43]): on hand 10, S$230.00, average S$23.00
  K->>T: write_entry(quantity): LOC-BUGIS -4, customers +4 (crosses: the lock is held)
  K->>T: write_entry(money, document S-000131): payment, sales, GST; Inventory values SHOE-43 x -4 at cost
  T->>V: cost of 4 at S$23.00 = S$92.00: Inventory -S$92.00, cost of goods +S$92.00 (added)
  V->>T: valuation S$138.00
  K->>T: append_event: units agree (-4 and -4); result names SHOE-43, 10, S$230.00, S$23.00, S$138.00
```

**Fixed by the tests** (`crates/ledger-kernel/tests/valuation.rs`, written before the code):

- the rules: `valuation.account-not-valued` and `valuation.needs-variant` (STK-008), `valuation.not-locked` (STK-011),
  `valuation.units-agree`; a valued line through `post_entry`, or a quantity line with `values`, is invalid input;
- `write_entry`'s answer gains `valued`: per valued line, the SKU, the units (`values_quantity` as text, `10.0000`) and
  the amount written, so a `record_*` function keeps each sale line's cost for its refund;
- a receipt that covers units below zero writes the cost account's share on a line of its own and the rest on the
  valued line (S$260.00 in: Inventory S$248.00, cost of goods S$12.00);
- the event's `valuation` result: `sku`, `on_hand_before` (text), `amount_before_minor`, `unit_cost_minor`,
  `amount_after_minor`;
- a reversing line carries an amount and a quantity below zero: written only by `reverse_event`, it is not re-costed;
- the hold of a sale holds no cost line: the post's event locks the variant and writes the cost at that moment
  (STK-013).

### 16.2 What it must do (the task's tests, level 1)

| Test | Expected |
|---|---|
| STK-001: receive 10 at S$20.00, 10 at S$26.00, sell 4 | Average S$23.00; cost of goods S$92.00; Inventory −S$92.00 on the variant; valuation S$368.00 |
| STK-005: the last unit sold, after an average with a remainder (3 for S$100.00, sell 1, 1, 1) | S$33.33 (average of S$100.00 over 3), S$33.34 (S$66.67 over 2, half up), S$33.33 (the last takes the rest); valuation and quantity both zero |
| STK-006: a receipt reversed | The valuation as before the receipt; the reversal's lines value the variant |
| STK-007: a valuation row changed behind Ledger's back | `reconcile` reports it as figure `valuation` |
| STK-008: a valued line on an unflagged account; a flagged account's line with no variant | Refused, naming the account |
| STK-009: a quantity line with `values` | Invalid input |
| STK-010: a sale and a receipt of the same two variants, in opposite orders, 200 rounds, two connections | No deadlock; the averages equal the answer key's |
| STK-011: a receipt written without `lock_valuations` | Refused, `valuation.not-locked`, naming the variant |
| STK-012: a move between two locations, no lock | Recorded; the average unchanged |
| STK-013: a sale held, a dearer receipt, the hold posted with its cost at that moment | Costed at the average when posted |
| STK-018: a valued event's result; an event from before | The result names the cost; both verify |
| STK-019 at the kernel: last cost S$20.00, nothing on hand, back-orders on: sell 2, receive 10 at S$26.00 | Cost S$40.00, valuation −S$40.00; at the receipt cost of goods +S$12.00 (added line), valuation S$208.00 |
| A restock after a dearer receipt (STK-003 at the kernel) | The sale's cost goes back; the last receipt's cost unchanged |
| Units that don't agree (value 10, bring in 9) | Refused, `valuation.units-agree`, naming both |
| `post_entry` with a valued line | Refused |
| `ledger_app` calling `lock_valuations` | Permission denied |
| 200 random receipts, sales and restocks, back-orders on | Every cost and every valuation equal the book's: decision 0016 written again in the test, since the kernel may not use `ledger-sim` (`DEPENDENCIES.md`, section 4); the key checks the same through the service in task 4 |
| Every earlier kernel case | Unchanged |

**Breaks** (each must be caught): the cost at the last receipt instead of the average; the remainder dropped; the
flag check removed; `lock_valuations` in the order given (STK-010 deadlocks); the boundary-crossing check removed;
the units check removed; a reversal without the valuation; the rebuild leaving the valuation out; the result without
the cost; a restock setting the last receipt's cost; the below-zero correction left out.

**Size:** the 2 days section 4.6 gives the valuation and the lock rule. The record functions that call it are tasks
4 (stock) and 5 (sales).

## 17. Task 2c in detail: the module seam

Written before T2c's tests (section 12). It turns decision 0018 and section 13 into a trait, registries, tables and a
migration runner, read against main with task 2b (branch `m8/t2b-valuation`). Its first two users are drafted
already: stock (section 18) and customers (section 19). The seam must serve both as they are written.

### 17.1 What exists

- **The gate's catalogue is one static list.** `handlers::catalogue()` is a `OnceLock` built from about a hundred
  `Box::new(...)` lines in `handlers/mod.rs`. Twenty places across the gate call it: the pipeline (`Gate::run_as`,
  `Gate::read_as`), `describe`, the approval page, the expression rules' judge (`command_groups`), the imports and the
  registry. Nothing outside the gate crate can add a command or a read.
- **The handler traits are ready to be shared.** `Handler` (info, group, check, reads, decision, execute, landing,
  recorded) and `ReadHandler` (info, group, own, run) are public. `Step` gives a handler the command's transaction.
  Their helpers (`kernel_call`, `database`, the `InputSpec` builders) are crate-private.
- **The registry's version** is a constant, `REGISTRY_VERSION` (`m8.4`), paired with a digest of the catalogue in
  `tests/registry_version.rs`. It must change whenever a command or an input changes.
- **Commands only the job may run** are a constant, `jobs::JOB_ONLY` (`reconcile.report`, `audit.checkpoint`).
- **Job kinds** are a closed enum, `jobs::JobKind` (`expire`, `follow-up`, `reconcile`, `verify`), with a `match`
  in `run_job` and a closed check on `control.job_run.kind` (0031, 0032). Nightly kinds have a time of day
  (`nightly_at`) and `control.nightly_due`.
- **Task kinds** are a closed check on `control.task.kind` (0027, 0032: `follow-up`, `flag`, `reconcile`, `chain`).
- **Import kinds** are a closed list in `ledger-control` (`command_of`, `key_target`, `update_of`, `SYNONYMS`:
  `parties`, `items`, `opening_balances`) and a closed check on `control.import_batch.kind` (0047).
- **The installer's sections** are a private constant, `SECTIONS` of `SectionDef`, in `ledger-services`
  (`packs/plan.rs`), in the order their objects are made. A manifest's header has `code`, `kind` (domain, country,
  trade), `version`, `publisher`, `requires`, nothing else.
- **The feed** is `event.list` (`after`, `limit`, `wait`, `cursor`): events in number order. No consumer keeps a place
  in it inside the service.
- **Migrations** are one folder, `migrations/`, embedded by `sqlx::migrate!` in `ledger-kernel` and recorded in
  sqlx's `_sqlx_migrations`. sqlx refuses a database holding a version its migrator doesn't know. `schema_fits`
  refuses to serve a database at another version than the program's. `TestDb` keeps a template database named after
  the migrations' checksums.
- **The crate rule** is already written for modules: `scripts/check-crate-graph` reads `DEPENDENCIES.md` section 4,
  whose `ledger-mod-<name>` row matches any `ledger-mod-*` crate: the gate, control, the kernel and the API, never
  another module and never `ledger-services`. `ledgerd` may use everything. DEP-002 reads the catalog for foreign
  keys that point upward or across modules.
- **Report subjects** are rows of `control.report_subject` (0041), per business, with origin `core` or `pack`, each
  naming a view of the schema `reporting`.

### 17.2 The changes

#### 17.2.1 The trait and what a module registers

```mermaid
classDiagram
  class Module {
    <<trait, ledger_gate::module>>
    name() str
    version() str
    commands() Vec~Handler~
    reads() Vec~ReadHandler~
    migrations() Migrations
    domain_pack() str
    sections() Vec~SectionDef~
    task_kinds() Vec~TaskKind~
    import_kinds() Vec~ImportKind~
    jobs() Vec~Job~
    held(tx) Vec~String~
  }
  class Modules {
    new(list) Result
    names()
  }
  class Catalogue {
    build(core, modules) Result
    command(name)
    read(name)
    owner(name)
    registry()
  }
  class SectionDef {
    owner
    name
    kind
    command
    identity
    references
  }
  class ImportKind {
    kind
    command
    key_target
    update
    synonyms
    group_key
  }
  class TaskKind {
    kind
    subject_key: bool
  }
  class Job {
    <<trait>>
    kind() str
    nightly_at() Option
    run(gate, worker) Result
  }
  class FeedConsumer {
    <<trait>>
    name() str
    commands() list
    on_event(gate, event) Result
  }
  class Gate {
    open_with(pool, modules)
  }
  Module --> SectionDef
  Module --> ImportKind
  Module --> TaskKind
  Module --> Job
  FeedConsumer ..|> Job : "run as one, by FeedJob"
  Modules o-- Module
  Gate --> Catalogue
  Catalogue --> Modules
```

- **`ledger_gate::module`** is the seam: the trait, and everything a module needs and may see. That is `Handler`,
  `ReadHandler`, `Step`, `Done`, `CommandInfo`, `InputSpec`, `ReadSet`, `kernel_call` and `database` (made public
  here), `SectionDef`, `ImportKind`, `TaskKind`, `Job` and `FeedConsumer`. A module uses nothing else of the gate.
- **`name()`** is the module's word (`stock`): its schema is `mod_<name>`, its domain pack's code is `<name>`, and its
  migrations are recorded under it.
- **`version()`** is the module's own registry version (`1`), changed whenever its commands or inputs change. Each
  module crate has its own `registry_version` test pairing it with a digest of its commands and reads.
- **`commands()` and `reads()`** are ordinary handlers. A handler gains `fn job_only(&self) -> bool` (false by
  default). `JOB_ONLY` goes: the core's two handlers say true, and so does Stock's `reorder.flag`.
- **`migrations()`**: the module's folder, embedded (17.2.5).
- **`domain_pack()`**: its manifest's text, embedded with `include_str!`. Its header has `module = "<name>"` (17.2.4).
- **`sections()`**: the installer's sections for the module's own data (Stock `location_kinds`; Customers
  `contact_reasons`, `channels`). `SectionDef` moves from `ledger-services` to the gate, with `Part` and
  `Reference`, and gains `owner` (`core` or the module's name).
- **`task_kinds()`, `import_kinds()`, `jobs()`**: the registries (17.2.3). `ImportKind` lives in `ledger-control`,
  where the pure import planner is, and the gate re-exports it.
- **`held(tx)`**: words for what the business holds in the module's tables ("12 counts, 3 open transfers"). The
  installer refuses to remove the domain pack while there are any (question 10).

#### 17.2.2 The catalogue is built per gate

- `Gate::open_with(pool, modules)` and `Gate::open_as_installer_with(...)`. `Gate::open(pool)` stays, as
  `open_with(pool, Modules::none())`, so every existing test is unchanged.
- **`Modules::new(list)`** checks the modules among themselves and against the core before anything opens. It refuses,
  naming both owners:
  - a command or read name claimed twice (MOD-001): "stock.move is claimed by stock and by sales";
  - a module name claimed twice; a name that is not `[a-z][a-z0-9]{0,30}`;
  - a group used by the core or by another module (a module's commands use their own groups, by convention its name);
  - a task kind, an import kind, a job kind or a pack section claimed twice.
  `ledgerd` stops at start-up with those words and exit 1. Nothing is half-wired.
- **`Catalogue::build(core, modules)`** puts the core's handlers first, in the contract's order, then each module's,
  modules by name. `catalogue()` and its `OnceLock` go. The twenty callers ask `self.catalogue()` of their gate; the
  free functions that used it are given the catalogue.
- **`owner(name)`** says `core` or the module's name. `describe` shows it, and so do `tql describe` and the agent's
  tool list, which read the same catalogue (decision 0013).
- **The registry's version** becomes the core's version followed by each module's, by name:
  `m8.4+customers.1+sales.1+stock.1`. A build without a module has a shorter version, so a `tql` or an agent that kept
  an old registry sees a change. The core's `registry_version` test keeps its pair, on the core alone. The core's own
  version stays `m8.4`: T2c changes no command and no input of the core, and the composite string is already a new
  value for a client.
- **A module's command in a business that has not installed the module** is refused before its handler runs: rule
  `module.not-installed`, exit 2, naming the module and the pack to install (MOD-003). "Installed" means the module's
  domain pack is installed in the business (17.2.4). It is read in the command's own transaction, the pack's row
  locked `for share` (through `control.module_pack_held`, as the service may not lock a control row itself), so a
  removal, which takes that row `for update`, waits for open module commands, and a module command waits for a
  removal under way. One indexed read; nothing is cached.

```mermaid
sequenceDiagram
  participant T as tql
  participant L as ledgerd
  participant G as Gate
  participant C as Catalogue
  participant H as Stock's handler
  participant K as Kernel
  T->>L: POST /commands stock.receive
  L->>G: run(request)
  G->>C: command("stock.receive"): handler, owner stock
  G->>G: authenticate, authorize (group stock), check inputs
  G->>G: stock installed in this business? (cached by pack epoch)
  G->>G: rules (module, country, trade, business layers); approval if one holds it
  G->>K: begin the event, in the command's transaction
  G->>H: execute(step, inputs)
  H->>K: kernel.record_stock(...)
  K-->>H: document, valuation
  H-->>G: Done
  G->>K: landing, append the event, commit
  G-->>T: the reply, with the registry version m8.4+stock.1
```

#### 17.2.3 The registries in the database

```mermaid
erDiagram
  business ||--o{ task_kind : has
  business ||--o{ job_kind : has
  business ||--o{ import_kind : has
  task_kind ||--o{ task : "kind of"
  job_kind ||--o{ job_run : "kind of"
  import_kind ||--o{ import_batch : "kind of"
  job_kind ||--o| feed_cursor : "keeps its place"
  task_kind {
    text kind
    text owner "core or a module"
  }
  job_kind {
    text kind
    text owner
  }
  import_kind {
    text kind
    text owner
  }
  task {
    text kind "now a foreign key"
    text subject_key "new: one open task per kind and subject"
  }
  feed_cursor {
    text consumer "a job kind"
    bigint last_event_no
    timestamptz moved_at
  }
```

Migration `0060_module_seam.sql` (the core's):
- `control.task_kind`, `control.job_kind`, `control.import_kind`: (business, kind, owner), key (business, kind). The
  three closed checks go; `control.task.kind`, `control.job_run.kind` and `control.import_batch.kind` become foreign
  keys to them. Each table carries the business (EXT-001), so the core's kinds are shipped to every business by a
  trigger on `foundation.business`, as 0004 ships the party roles.
- **A module's kinds** are shipped the same way, by the module's own migration: its rows for every business, and a
  trigger for a business made later. So a kind exists exactly when the module's schema does. With Customers absent,
  no `contact` task can be written: the foreign key refuses it (section 6.3).
- **`control.task.subject_key`** (nullable) and a unique index on (business, kind, subject_key) where the task is
  open and the key is not null. `control.open_task(kind, subject, subject_key, sentence)` opens one, or answers the
  task already open; a race's unique violation becomes that answer. It is the only way a module writes a task,
  granted to `ledger_app`. Stock's reorder task (section 18.2.8) is its first user.
- **`control.feed_cursor`** (business, consumer, last event number, when). `control.move_feed_cursor(consumer, from,
  to)` moves it only if it is still at `from`, else it refuses, naming where it is.
- Nothing here is granted for writing to `ledger_app` except through those two functions.

**Jobs** become a registry of `Job`s, the core's four and the modules'. `JobKind` the enum goes; `run_job(kind)`
finds the job by its word, and `run_due_jobs` runs the registry in order: the core's first, then the modules' by
name.

**A feed consumer** is a `Job` made by `FeedJob(consumer)`:
1. read its cursor (0 when it has none);
2. `event.list` after it, up to 100, as the actor `job`, through the gate's ordinary read: the module grants its job
   `read:event.list` with its other job rights, so what a consumer reads is what its grants allow, and a record it
   reads for a person's details is logged as any personal read is (no event holds a personal value);
3. for each event whose command the consumer names, `on_event`: it acts through the gate as `job`, each command keyed
   `<consumer>-<event number>-<n>`;
4. `move_feed_cursor(consumer, before, the last event read)`.
A crash between 3 and 4 runs 3 again next time, and the keys make each repeated command a replay. Reading by event
number misses nothing because `kernel.append_event` takes the business's advisory lock before it numbers an event and
holds it to commit: events commit in number order, so no lower number can still commit after a reader saw a higher
one. The feed depends on that lock. A worker holds the
job's advisory lock, as every job does, and the compare-and-set catches a second worker that got past it.

#### 17.2.4 Domain packs and module-scoped sections

- **A domain pack names its module** in its header: `module = "stock"`. Only a module may ship one, and its code is
  the module's name. The installer refuses a manifest naming a module this program doesn't carry: `pack.no-module`,
  naming it.
- **Content filed under a module** is a TOML table named after it. Core sections stay at the top level:

  ```toml
  [[accounts]]          # the core's section: always loaded
  code = "INVENTORY"

  [[stock.location_kinds]]   # loaded only where stock is installed
  code = "in-transit"

  [[sales.tax_codes]]
  code = "SR"
  ```

- **The plan** loads a module's tables only if that module's domain pack is installed in the business, or is being
  installed by the same plan, or is required by the pack. Otherwise it skips them and says so in the plan, one line per
  module: "skipped: stock is not installed here (2 location kinds)" (MOD-002). A module installed later doesn't make an
  installed country pack load its section by itself. The business upgrades (or reinstalls) the country pack, and the
  plan's skipped line says so.
- **The order of sections:** the core's in their order, then each module's in its own order, modules by name. A
  module's section may refer to the core's kinds and to its own, never another module's (the plan refuses it,
  naming both).
- **The installer's registry** is the gate's: `gate.sections()` gives the core's and the modules' together.
  `ledger-services` reads it and names no module.
- **A module's report subjects** come with its domain pack: a core section `subjects` (command `subject.install`, the
  installer only) writes `control.report_subject` with origin `pack`. Each row is the domain pack's object, so removal
  takes it away cleanly. The view itself is made by the module's migration (question 6). **The `subjects` section
  comes with task 4, not here:** no module has a view yet (the shells' migrations make a schema and their kinds
  only), so a `subjects` section built now would have nothing to install and no test that installs a real subject;
  its shape (which columns, measures and groupings a module's subject declares) is best fixed against the first real
  view, stock's on hand. T4 adds `subject.install` and the section with that view, under T4's tests.

#### 17.2.5 A module's migrations

- **A module keeps its own folder,** `crates/ledger-mod-<name>/migrations/`, numbered from `0001` on its own.
  `0001` makes the schema `mod_<name>`. The folder is embedded in the module's crate (`sqlx::migrate!`, as the kernel
  does, with the same `build.rs` line).
- **They are recorded apart:** `_ledger_module_migrations` (module, version, description, checksum, applied_at), next
  to sqlx's own table and, like it, outside the business rule. They can't share `_sqlx_migrations`: sqlx refuses a
  database holding versions it doesn't know, so the kernel's migrator would refuse every module's.
- **The kernel applies them:** `ledger_kernel::migrate_modules(pool, &[(name, &Migrator)])`. Each migration runs in its
  own transaction as the schema's owner, then is recorded. A recorded one whose checksum differs from the program's
  stops the run: "migration stock 0003 changed after it was applied".
- **Order: the core first, all of it; then each module, by name.** A core migration never reads a module's schema
  (the ring rule), so the core can always run first. A module's migration may read anything of the core, which is then
  complete. On an upgrade: the core's new migrations, then each module's new ones.
- **`ledgerd migrate`** runs both. **`schema_fits`** checks both: the core at the program's version, each wired module
  at its latest. A module in the database but not in the program stops the service: "the database holds module stock,
  which this program does not carry" (question 7). A module wired but never migrated: "run ledgerd migrate first".
- **`TestDb::fresh_with(&[(name, &Migrator)])`** makes a template database named after the core's checksums and the
  modules'. `TestDb::fresh()` stays the core alone.
- **The ring rule, checked:** a test reads every function of the schemas `kernel`, `control` and `foundation` and
  fails on any that names `mod_` (MOD-004). DEP-002 (no foreign key across modules) runs on a database with all three
  modules.

#### 17.2.6 The crates, the features and DEP-003

- `ledger-mod-stock`, `ledger-mod-sales`, `ledger-mod-customers`: shells in T2c. Each has its `Module` with no
  commands yet, its `0001` (the schema and its kinds), its domain pack (header, `module`, `requires` the core), and a
  test of its own registry version. Tasks 4, 5 and 6 fill them.
- `ledgerd` depends on the three, each behind a feature: `mod-stock`, `mod-sales`, `mod-customers`, all three by
  default. `main.rs` lists the modules under `cfg(feature)`. It is the only place that names them.
- **DEP-003, lighter.** Running all of `ledgerd`'s tests four times in every whole check would cost too much. So
  `scripts/check` builds `ledgerd` with each module alone and with none
  (`cargo build -p ledgerd --no-default-features --features mod-<name>`), and in each of those four runs only
  `ledgerd`'s `tests/modules.rs`. The full suite runs once, with every module (the default). A test that needs a
  module says so with `cfg(feature)`, so each build runs what applies to it.
- `scripts/check-crate-graph` needs no change: its `ledger-mod-<name>` row already holds the rule. Its break (below)
  proves it.

### 17.3 What it must do (the task's tests)

| Test | Expected |
|---|---|
| **MOD-001**: two modules claiming one command name (two test modules) | `Modules::new` refuses, naming the command and both owners; `ledgerd` stops at start-up, exit 1, with those words |
| A module's command named like a core command | Refused, naming `core` and the module |
| A task kind, an import kind, a job kind, a section, a group or a module name claimed twice | Refused, each naming both owners |
| **MOD-002**: the Singapore pack (with `sales`, `customers` and `stock` tables) in a business without Stock | Its Sales and Customers sections load; the plan says "skipped: stock is not installed here" |
| The same, Stock installed later, the country pack upgraded | The Stock section loads then |
| **MOD-003**: a module's command where its domain pack is not installed | Refused, `module.not-installed`, exit 2, naming the module and its pack; installed, the command runs |
| A domain pack naming a module the program doesn't carry | Refused, `pack.no-module` |
| A module's section referring to another module's kind | `Modules::new` refuses it at wiring, before any plan, naming both |
| `describe` and `tql describe` in a build with Stock | List Stock's commands, `owner: stock`; the registry version `m8.4+stock.1` |
| The same build without Stock | No Stock command; the version `m8.4` (the core's catalogue is unchanged, so its version does not move) |
| A task of a kind no one registered (straight insert) | Refused by the foreign key |
| `control.open_task` twice with one subject key; two at once | One task; the second answers the open one |
| A job-only command of a module run by a person | Refused, `job.only` |
| **Feed:** a consumer reads 3 events and acts on 2 | Two commands, keyed by event number; the cursor at the third |
| **Feed:** a failure after acting, before moving the cursor | Run again: the same commands replayed, nothing twice; the cursor moves |
| **Feed:** two workers past the lock at once | One moves the cursor; the other is refused by the compare-and-set |
| Migrations: a fresh database with all three modules | The core's, then `customers`, `sales`, `stock` in name order, each recorded in `_ledger_module_migrations` |
| A module migration's checksum changed after it was applied | `ledgerd migrate` stops, naming the module and the version |
| A database holding a module the program doesn't carry | The service refuses to start, naming it |
| A module wired, its migrations not applied | The service refuses: "run ledgerd migrate first" |
| **MOD-004**: no function of `kernel`, `control` or `foundation` names a `mod_` schema | Holds (the catalog read) |
| DEP-002 with the three modules' schemas | No foreign key across modules |
| **DEP-003**: `ledgerd` built with each module alone, and with none | Each builds; `tests/modules.rs` passes in each (the full suite runs once, with every module) |
| `ledger_app` writing `control.task_kind`, `feed_cursor` or `_ledger_module_migrations` | Permission denied |
| Every earlier test, with `Gate::open` | Unchanged |

### 17.4 Breaks

| The line broken | Caught by |
|---|---|
| The catalogue left static (modules' handlers not added) | `describe` with Stock: its commands missing |
| The duplicate-name check removed (the later module wins) | MOD-001 |
| `module.not-installed` not checked | MOD-003 |
| A module's section loaded where the module is not installed | MOD-002 |
| The registry version leaves out the modules | `describe` with Stock (the version) |
| `ledger-mod-sales` made to use `ledger-mod-stock` | `scripts/check-crate-graph` |
| `ledger-mod-stock` made to use `ledger-services` | `scripts/check-crate-graph` |
| The task kind's foreign key dropped (a check left as `true`) | A task of an unregistered kind |
| The open-task index dropped | `control.open_task` two at once |
| The consumer moves its cursor before acting | The feed failure test (an event skipped) |
| `move_feed_cursor` without its compare-and-set | Two workers |
| A module migration's checksum not compared | The checksum test |
| Module migrations run before the core's | The fresh database order test (a module's 0001 reads a core table not yet made) |
| `schema_fits` ignores modules | The not-migrated test |
| A core function made to read `mod_stock` | MOD-004 |

### 17.5 Size

| Part | Days |
|---|---|
| The trait, the seam's exports, `Modules::new` and its refusals, the catalogue per gate (twenty callers), the registry version | 1 |
| The three crates' shells, the features, DEP-003 in `scripts/check` | 0.5 |
| Module-scoped sections, `module` in the header, `SectionDef` moved (`subjects` moved to task 4) | 0.5 |
| The registries (task, job, import kinds), `open_task`, the feed cursor and `FeedJob` | 1 |
| Module migrations: the runner, its table, `schema_fits`, `TestDb::fresh_with`, MOD-004 | 0.5 |
| Breaks and the report | 0.5 |

About **4 days**. Section 13 gives 3. The day more is the migrations runner and the installed check, which section 13
did not name. M8 becomes about **48 working days**.

**Files:** `crates/ledger-gate/src/module.rs` (new), `handlers/mod.rs`, `lib.rs`, `jobs.rs`, `packs.rs`;
`crates/ledger-control/src/imports.rs`; `crates/ledger-services/src/packs/plan.rs`, `manifest.rs`;
`crates/ledger-kernel/src/lib.rs`, `testing.rs`; `migrations/0060_module_seam.sql`; `crates/ledger-mod-{stock,sales,
customers}/` (new); `packs/domain/{stock,sales,customers}-1.0.toml`; `crates/ledgerd/Cargo.toml`, `src/main.rs`,
`tests/modules.rs`; `scripts/check`; `verification/M8/T2c-module-seam-mutations.sh` and its report.

### 17.6 Decided: the questions of the draft, each answered as it proposed

1. **Where do a module's migrations go?** *Decided:* its own folder, its own record, run after the whole core, modules
   by name (17.2.5). *Why not the one folder:* a build without the module would still make its tables and run its
   triggers on kernel tables (Customers' on `kernel.party`), so DEP-003 would prove nothing. *Why not a second sqlx
   migrator:* sqlx refuses a database holding versions it doesn't know, so two migrators can't share one table.
2. **Who fills the kind registries?** *Decided:* the module's migration, for every business, with a trigger for a
   business made later, as 0004 ships the party roles. *Why not its domain pack:* a kind belongs to code. It must exist
   wherever the code and its tables do, and a pack removal must not leave tasks of an unknown kind.
3. **What does "installed" mean for a module?** *Decided:* its domain pack is installed in the business. Its commands
   are refused elsewhere (`module.not-installed`). *Why:* the schema is the database's, but the data (document types,
   numbering, settings) is the business's. A command without it would fail later, with worse words.
4. **The registry version with modules.** *Decided:* `m8.4+customers.1+sales.1+stock.1`. *Why:* a client that kept a
   registry must see that it changed when a module is added or changed, and the core's digest test stays as it is.
   The core's part stays `m8.4`, as T2c changes no core command or input (the pairing test's rule).
5. **Is moving a feed cursor an event?** *Decided:* no: a plain write, as `control.job_run` is. *Why:* it would add one
   event per batch to the chain and say nothing the consumer's own commands don't already say.
6. **A module's report subjects.** *Decided:* the view in the module's migration; the subject row by a core section
   `subjects` of its domain pack, a pack object. *Why:* the subject is per business and must go with the pack; the
   view can't be per business.
7. **A database holding a module the program doesn't carry.** *Decided:* refuse to serve, naming it. *Why:* its
   triggers on kernel tables would keep running with no code to read what they write, and its commands' data would
   sit unseen. Serving anyway would hide a wrong release.
8. **A module's command groups.** *Decided:* never a core group or another module's; by convention, the module's
   name. *Why:* a permission on a group must mean one thing, and phase 1's role table is written by group.
9. **A module section's references.** *Decided:* to the core's kinds and its own only; another module's is refused by
   the plan. *Why:* section 5 of `DEPENDENCIES.md`: modules meet only through the kernel, events and the reporting
   model, and a pack is data of its module.
10. **Removing a domain pack while its module holds data.** *Decided:* `Module::held` gives words for what the
    business holds, and the installer refuses the removal while there are any, as `pack_object_use` does for a field
    with values. *Why:* removing Stock's pack would remove its document types while counts and transfers still name
    them.

## 18. Task 4 in detail: stock

Written before T4's tests (section 12). It turns sections 4.2 to 4.5 into commands, functions, tables and refusals,
read against main at `137d11e`, with tasks 2b (section 16, migration 0059) and 2c (section 17, migration 0060, the
module seam) merged.

### 18.1 What exists

- **Locations.** A location is a `quantity` account (0002). Each belongs to an organisation unit
  (`account_location_has_unit`, 0011). Suppliers, customers and write-offs are `boundary` accounts. There is no kind of
  location: a shop, a stockroom and a van are all plain quantity accounts.
- **Back-orders.** `kernel.account.allow_negative`, set once by `account.add` (0002, 0035). No command changes it
  later. A quantity account without it refuses to go below zero: rule `account.no-negative` (0035).
- **Items and variants** (0002, 0005, 0058): SKU, barcode, attributes as fields of the dictionary. Nothing to add.
- **Documents** (0008, 0055): `kernel.make_document`, `next_number` in type order, `write_document_lines`,
  `link_documents`, `link_kind`. A status moves only by `kernel.workflow_move` (0008); the kernel's own moves have
  `by_kernel`. `write_entry` takes a kernel-only `document_id` made by the current event. Nothing here is granted to
  `ledger_app`: the kernel's `record_*` functions call them.
- **Valuation** (0059, task 2b):
  - `kernel.account.valued_by_variant` and `cost_account_id`; `kernel.valuation` (one row per variant).
  - `kernel.lock_valuations(skus)` takes step 1 of the lock order and keeps the event's book.
  - A money line values a variant in three ways: a **receipt** (an amount, units above zero), a **restock** (an
    amount, units above zero, `restock: true`; the last receipt's cost unchanged) and **at cost** (units below zero,
    no amount: the kernel works it out and writes the opposite line on the account's `cost_account_id`).
  - **The cost's account** (T2b's second commit): a valued line may give `values.cost_account`, an account code. The
    line the kernel adds (an at-cost line's cost, or the share of a receipt covering units sold below zero) goes there
    instead of the stock account's `cost_account_id`. It must exist, hold money and value no stock.
  - The boundary-crossing check (`valuation.not-locked`) and the units check (`valuation.units-agree`).
  - The event's result names the cost; `reverse_event` reverses every entry of an event, valued lines included.
- **Tasks** (0027, 0032, 0060): `control.task`; its kinds are the registry `control.task_kind`, which a module
  fills by its migration. `control.open_task(kind, subject, subject_key, sentence)` opens one, or answers the one
  already open for that subject key; it refuses outside a command.
- **The module seam** (task 2c, section 17):
  - The crate `ledger-mod-stock` is a shell: version `1`, the migration `0001` (the schema `mod_stock`, and the
    task kind `reorder` for every business, by a trigger on `foundation.business` and a backfill), and the domain
    pack `packs/domain/stock-1.0.toml` with its header only. `ledgerd` carries it by the feature `mod-stock`.
  - Module migrations are numbered on their own, apply after the whole core, and are recorded apart
    (`_ledger_module_migrations`).
  - A module's command runs only where its domain pack is installed: the gate holds the pack's row `for share` in the
    command's transaction (MOD-003), and a removal waits for it.
  - A job: `Module::jobs`, and `FeedJob` for a feed consumer. It reads `event.list` as the job, with the grants the
    module gives the job; it acts by `Gate::feed_command` and reads by `Gate::feed_read`, both as the job.
  - `Module::held` gives the words for what a business holds of the module; the installer refuses a removal of its
    domain pack while there are any.
- **Approvals** (0019, 0020): a rule of effect `approval`, limited to roles, holds a command (exit 3). When it is
  approved, it runs then, as the approver's decision on the request as it stood.
- **The answer key** (`ledger-sim`, task 1): `valuation.rs` is decision 0016's book. `shop-small` already calls the
  stock commands, which fixes their inputs:
  - `stock.receive`: `location`, `supplier`, and `line` given as many times as needed, `SKU:quantity:unit cost`;
  - `stockcount.open`: `location`;
  - `stockcount.record`: `count` (the open command's key) and `line` (`SKU:counted`);
  - `stockcount.post`: `count`. The owner posts with no approval; staff need one.
  - The world's accounts: `INVENTORY`, `RECEIVED-NOT-BILLED`, `STOCK-LOSSES`, `COGS`, `BND-SUPPLIERS`, `BND-ADJUST`.

### 18.2 The changes

**Where the code lives** (decision 0018):
- The kernel: one record function, `kernel.record_stock`, in the next core migration (`0061_stock.sql` if no task
  takes 0061 first). It owns everything that writes a kernel table: the document, the entries, the valuation, the
  links and the status moves.
- The module crate `ledger-mod-stock`, filling T2c's shell: its commands and reads, its tables in `mod_stock`
  (locations' kinds, counts, transfers, reorder points) by its migrations from `0002`, its domain pack (the shell's
  `stock-1.0.toml`, never released, filled in place), and its feed consumer `stock.low` (a job). Its version becomes
  `2` (the commands change), with its `registry_version` test.
- The module reads kernel tables under row security, as any reader does. It writes only its own schema, through
  its own functions, inside the same transaction as the kernel's call, so a command is still one event.

#### 18.2.1 The commands

| Command | Inputs (gate) | `tql` | Answer |
|---|---|---|---|
| `location.add` | `code`, `name`, `kind` (`shop`, `stockroom`, `in-transit`), `unit` (an organisation unit; the root by default), `back_orders` (default false) | `tql location add LOC-BUGIS --kind shop --unit SHOP-BUGIS` | the location, its kind, its unit |
| `location.set` | `location`, `back_orders` | `tql location set LOC-BUGIS --back-orders on` | the location as it now is |
| `stock.receive` | `location`, `supplier` (a party), `lines` [{`sku`, `quantity`, `unit_cost`}], `delivery_ref` (optional) | `--line SKU:qty:cost`, as the world writes it | the document (`GR-…`), per line the average after |
| `stock.move` | `from`, `to`, `lines` [{`sku`, `quantity`}]; or `of` (a transfer) for its arrival | `--line SKU:qty` | the document (`SM-…`); a transfer's status |
| `stock.adjust` | `location`, `reason` (`damaged`, `lost`, `found`), `lines` [{`sku`, `quantity`}], `of` (a transfer, for a loss in transit) | `--line SKU:qty` | the document (`SA-…`), per line the value |
| `stockcount.open` | `location` | | the count (`SC-…`), open |
| `stockcount.record` | `count`, `lines` [{`sku`, `counted`}] | `--line SKU:counted` | per line: counted, on hand now |
| `stockcount.post` | `count` | | the adjustment (`SA-…`), per line the difference and its value |
| `stockcount.cancel` | `count` | | the count, cancelled |
| `reorder.set` | `sku`, `location`, `min_qty`, `target_qty`; no `min_qty` removes it | | the reorder point |
| `reorder.flag` | `sku`, `location` (the job actor only: the consumer of 18.2.8) | | the task opened, or the one already open |
| `stock.low` (a read) | `location` (optional) | `tql stock low` | variants below their minimum: on hand, minimum, target, in transit |

- **Each command's `reads`** (the state token, M6) are the balances it touches: its locations and boundaries, by
  variant. `stockcount.record` also reads the count.
- **The accounts a command uses** come from the stock pack's settings (task 3's settings section):
  `stock.inventory_account`, `stock.received_account`, `stock.losses_account`, `stock.supplier_boundary`,
  `stock.adjust_boundary`, `stock.transit_location`. A command never takes an account code as an input. So staff
  can't post a loss to the wrong account, and one pack setting moves every command.
- **Permissions** are phase 1's table (phase 1, section 9): `stock.receive` and `stock.move` for staff, at their own
  location (scope by the location's unit); `stock.adjust` and `stockcount.post` held for approval for staff. The hold
  is a **rule in the stock pack** (`stock-needs-approval`, layer `module`, effect `approval`, roles `staff`), not code:
  a business may change it.

#### 18.2.2 The kernel: `kernel.record_stock(m jsonb)`

One function for every stock document, granted to `ledger_app`. It checks its own rules first, then writes, in the
lock order (section 4.4):

| `m.kind` | Document | Quantity entry | Money entry |
|---|---|---|---|
| `receipt` | `stock_receipt`, posted | supplier boundary → location, per line | Inventory values the variant (receipt way, n × unit cost); received-not-billed − the sum |
| `move` | `stock_move`, posted; `in_transit` when `to` is the transit location and `transfer` is true | location → location | none |
| `arrival` | `stock_move`, posted, linked `arrival_of` to the transfer | transit → the transfer's destination | none |
| `adjustment` | `stock_adjustment`, posted; linked `counted_by` a count, or `loss_of` a transfer | location ↔ adjust boundary | out: Inventory at cost, the cost to the losses account; in (`found`): Inventory, restock way, at the average; losses − |
| `count_open` | `stock_count`, `open` | none | none |
| `count_close` | the count moves `open` → `posted` or `cancelled` (by the kernel) | none | none |

**Step by step, for a valued kind** (receipt, adjustment):
1. **Lock the valuations** of the variants, by id: `kernel.lock_valuations`. Its answer gives each variant's on hand,
   amount and `average_minor` (none at nothing on hand). The last receipt's cost is read from the `kernel.valuation`
   row the lock now holds.
2. **Take the number**: `make_document` (step 2 of the lock order). One type per event, so no type-order fault.
3. **Write the quantity entry** under the document (`write_entry` with `document_id`). Its balances lock in 0035's
   order (step 3). Each crossing finds its valuation lock held.
4. **Write the money entry** under the same document. Each valued line moves the event's book.
5. **Link** the document (`link_documents`) and **move** an earlier document's status (`move_document`, by the
   kernel), when the kind says so.
6. `append_event`: the units agree (T2b, point 6), the result names the cost, the event's lock last (step 4).

**Its refusals** (beyond those of the functions it calls):
- `stock.not-a-location`: an account given as a location is not a `quantity` account (naming it).
- `stock.unit-cost`: a receipt line's unit cost is missing, zero or below zero. Zero is refused: a line with units and
  no money would raise the stock's units without its valuation, and the average cost would drift from then on (goods
  free with a purchase: spread the purchase's cost over all the units received).
- `stock.same-location`: a move whose `from` and `to` are one location.
- `stock.beyond-on-hand`: an adjustment `damaged` or `lost` that would take the location below zero. Back-orders let
  a **sale** run ahead of the stock, not a loss: units you don't have can't be lost. A count may (point 18.2.4).
- `stock.document-status`: an arrival of a transfer that is not `in_transit`; a close of a count that is not `open`
  (naming the document and its status).

**Found units** are valued at the average of the moment: `average_minor` from step 1. At nothing on hand or below,
the last receipt's cost. Their amount is that unit cost × n, rounded to the cent, half away from zero, as the answer
key's book rounds. The line takes the restock way, so the last receipt's cost stays a supplier's price. A variant
never received has no cost: a `found` adjustment of it is invalid input, naming the SKU (0059's words).

**A loss goes to stock losses, not cost of goods.** Every valued line of an adjustment gives
`values.cost_account` = the `stock.losses_account` setting (T2b, "the cost's account"). An "at cost" line's cost
then lands on stock losses. So does the share of a `found` line that covers units sold below zero. T4's migration
does not replace `write_entry`.

#### 18.2.3 The module's tables (schema `mod_stock`)

```mermaid
erDiagram
  account ||--o| location : "is, when a quantity account"
  location_kind ||--o{ location : "kind of"
  document ||--o| count : "is, for a stock_count"
  count ||--o{ count_line : "records"
  document ||--o| transfer : "is, for a stock_move in transit"
  transfer ||--o{ transfer_line : "sends"
  item_variant ||--o{ reorder_point : "reorders at"
  location ||--o{ reorder_point : "at"
  location_kind {
    text code "shop, stockroom, in-transit: the pack's rows"
  }
  location {
    uuid account_id "key, with the business"
    text kind
    uuid created_event_id
  }
  count {
    uuid document_id "key"
    uuid location_account_id
    text status "open, posted, cancelled: as the document's"
  }
  count_line {
    uuid document_id
    uuid variant_id
    numeric counted
    numeric on_hand_at_record "the location's posted on hand when recorded"
    uuid recorded_event_id
    timestamptz recorded_at
  }
  transfer {
    uuid document_id "key"
    uuid from_account_id
    uuid to_account_id
  }
  transfer_line {
    uuid document_id
    uuid variant_id
    numeric sent
    numeric arrived "by arrivals"
    numeric lost "by adjustments in transit"
  }
  reorder_point {
    uuid variant_id
    uuid location_account_id
    numeric min_qty
    numeric target_qty
    bigint version
    uuid updated_event_id
  }
```

- **`location`**: the kind of each location. `location.add` writes the account (`kernel.add_record('account')`, with
  `allow_negative` from `back_orders`) and this row, in one event. A quantity account made before the module (or by
  `account.add`) has no row: it is a location of kind `shop` for every read. One `in-transit` location per business is
  enough: the stock pack's settings name it.
- **`count_line`** is append-only. A variant recorded twice keeps both rows; the post takes the latest. Nothing is
  rewritten, and a recount is visible.
- **One open count per location:** a unique index on `count (business, location)` where `status = 'open'`. A second
  `stockcount.open` is refused, `stockcount.open-already`, naming the open count.
- **`transfer_line.sent − arrived − lost`** is what is still in transit for that transfer. An arrival or a loss may
  not take it below zero: `stock.transfer-beyond`, naming the SKU and what is left.
- **`reorder_point`** has one row per (variant, location), versioned like other master data. `min_qty` 0 or less is
  invalid input; `target_qty` must be at least `min_qty`.
- Row security: as the kernel's own tables, by the business; a location's rows by its unit, so staff see their shop.

#### 18.2.4 Counts: STK-004 and STK-016

```mermaid
stateDiagram-v2
  [*] --> open: stockcount.open (SC-000007)
  open --> open: stockcount.record (lines, on hand at that moment)
  open --> held: stockcount.post by staff (exit 3)
  held --> open: the request refused or expired
  held --> posted: approved: the post runs then
  open --> posted: stockcount.post by the owner or a manager
  open --> cancelled: stockcount.cancel
  posted --> [*]
  cancelled --> [*]
```

- **`record`** keeps, per variant, the counted quantity **and** the location's posted on hand at that moment, read
  from `kernel.balance`. It takes no lock: the moment is the moment it reads. On hand is taken **as committed at the
  moment of the record**: a sale committed just after a line is recorded, of a pair taken from the shelf before it
  was counted, shows as a unit missing. That is the ordinary timing of a count, not a fault the code works round:
  count a quiet shelf, or record the variant again. Lines are append-only and **the latest record of a variant wins**,
  with its own on hand.
- **`post`** works out each line's difference as **counted − on hand at its record**. A sale or a move between the
  record and the post changed on hand and the books alike, so the difference ignores it (STK-016). Lines whose
  difference is zero write nothing.
- The differences go to `record_stock` as one `adjustment` (reason `counted`), linked `counted_by` the count, and the
  count moves to `posted`. Missing units are valued **at cost when the post runs**: the average of that moment
  (STK-004). When the post was held for approval, that moment is the approval.
- A count's post may take the location below zero (a pair counted missing that was sold in between, back-ordered):
  the books then say so, as they should. `stock.beyond-on-hand` is for `stock.adjust` only.
- A variant with no record line is not counted: a count may cover part of a location.
- A count posted twice (two held posts, both approved) is refused the second time, `stock.document-status`, naming the
  count and `posted`.

```mermaid
sequenceDiagram
  participant G as Gate
  participant M as Stock module
  participant K as Kernel
  participant T as Tables
  G->>M: stockcount.record (SC-000007, SHOE-43 counted 3)
  M->>T: balance of LOC-BUGIS, SHOE-43: on hand 4
  M->>T: count_line (SHOE-43, counted 3, on hand 4)
  Note over G,T: 10:00 a sale of one SHOE-43: on hand 3
  G->>M: stockcount.post (SC-000007), by the owner
  M->>T: lock count SC-000007 (step 0); still open
  M->>M: difference 3 - 4 = -1 (not 3 - 3)
  M->>K: record_stock(adjustment, counted, SHOE-43 -1, counted_by SC-000007)
  K->>K: lock_valuations([SHOE-43]): on hand 3, S$69.00, average S$23.00
  K->>T: make_document: SA-000012
  K->>T: write_entry(quantity): LOC-BUGIS -1, BND-ADJUST +1
  K->>T: write_entry(money): Inventory SHOE-43 x -1 at cost, its cost to STOCK-LOSSES
  K->>T: link SA-000012 counted_by SC-000007; move SC-000007 to posted
  K->>T: append_event: units agree; result names S$23.00
  K-->>G: SA-000012: SHOE-43 -1, S$23.00
```

#### 18.2.5 Receive

```mermaid
sequenceDiagram
  participant G as Gate
  participant M as Stock module
  participant K as Kernel
  participant T as Tables
  G->>M: stock.receive (LOC-BUGIS, P-SUPPLY, SHOE-43:10:26.00, SHOE-44:6:26.00)
  M->>M: settings: INVENTORY, RECEIVED-NOT-BILLED, BND-SUPPLIERS
  M->>K: record_stock(receipt, lines)
  K->>K: lock_valuations([SHOE-43, SHOE-44]), by variant id
  K->>T: make_document: GR-000031 (outside ref, if a delivery note was given)
  K->>T: write_entry(quantity): BND-SUPPLIERS -16, LOC-BUGIS +16
  K->>T: write_entry(money): INVENTORY +S$260.00 (SHOE-43 x 10), +S$156.00 (SHOE-44 x 6); RECEIVED-NOT-BILLED -S$416.00
  K->>T: append_event: result names each average after
  K-->>G: GR-000031: SHOE-43 average S$23.00, SHOE-44 S$26.00
```

- A receipt of a variant whose stock was below zero covers those units first (T2b, point 4): the receipt's share for
  them less what they were sold at goes to cost of goods, on a line the kernel adds (STK-019).
- `delivery_ref` becomes the document's `outside_ref`, under source `supplier:<party code>`. The same delivery note
  from the same supplier twice is refused, `document.outside-ref-taken`, naming the first receipt (task 2a). Another
  supplier's note with the same number is taken.
- A receipt is undone by `event.reverse` (T2b, point 8). Its value goes back exactly; its document moves to `reversed`.
  The stock pack lists the move `posted → reversed` for its four types.

#### 18.2.6 Transfers: STK-015

```mermaid
stateDiagram-v2
  [*] --> in_transit: stock.move A to B, by transit (SM-000040)
  in_transit --> in_transit: an arrival or a loss of part (what is left above zero)
  in_transit --> arrived: the last units arrive or are written off
  arrived --> [*]
```

- **Sending:** `stock.move` with `from` A, `to` B and `by_transit: true`. The kernel moves A → the transit location,
  makes the `stock_move` document with status `in_transit`, and the module writes `transfer` and its lines.
- **Arriving:** `stock.move` with `of` (the transfer's number) and the lines that came (all that is left, by default).
  Transit → B. The arrival is its own `stock_move`, linked `arrival_of` the transfer. When nothing is left, the
  transfer moves to `arrived`. It may come in several arrivals.
- **Lost on the way:** `stock.adjust` at the transit location, reason `lost`, `of` the transfer: valued at cost to
  stock losses, held for approval as any loss, and counted as `lost` on the transfer.
- No valuation lock and no money: a move never crosses the boundary (STK-012). The business's total on hand is the
  same before, in transit and after (STK-015). A loss in transit does cross it, and is valued.
- `stock.low` shows in transit, per variant, what is on its way to each location.

#### 18.2.7 Back-orders: STK-014 and STK-019

- `location.add` takes `back_orders`; `location.set` changes it, as a new kernel step,
  `kernel.set_location_negative(account, allowed)` (in `0061`, granted to `ledger_app`, one event).
- **Turning it off** while the location is below zero in any variant is refused: `location.below-zero`, naming the
  location, the SKU and its on hand. Off means "never below zero", and the books would already break it.
- With back-orders off, a sale or an adjustment that would go below zero is refused by 0035's `account.no-negative`,
  naming the stock. With them on, a sale is recorded and costed as T2b says (the last cost, then corrected by the next
  receipt).
- **The sale itself is task 5a.** T4 proves the switch, its refusal, and a receipt covering units below zero. The full
  cases, with `sale.record`, run with task 5a. STK-003's refund half is task 5c. Each is a test there under the same
  case number; T2b proved the restock at the kernel.

#### 18.2.8 Reorder and its task: STK-017

- **The consumer `stock.low`** (a feed consumer, section 17.2.3, with its cursor) reads each event after its cursor that
  moved stock: a receipt, a move, an adjustment, a count's post, a sale, a refund, an exchange. It knows them **by
  command name** (`FeedConsumer::commands`, section 17.2.3), so sales, refunds and exchanges, which come with task 5,
  are read by naming their commands: tasks 5a and 5c add nothing to the consumer but those names. For each (variant,
  location) it moved that has a reorder point, it reads on hand now, through `Gate::feed_read` of the module's read
  `stock.low` (as the job, with its grant). Then:
  - below `min_qty` and no open task for that pair: it opens one, kind `reorder`, by the module's command
    `reorder.flag` (granted to the job only), which opens it by `control.open_task`;
  - at or above `min_qty` with a task open: it closes that task by `task.close`, noting the event that brought it
    back.
  Each action goes through the gate with a key made of the consumer's name and the event's number, then the cursor
  moves. A crash in between repeats nothing that counts.
- **The nightly check** does the same for every reorder point, so a change of `min_qty` (with no stock moved) is
  caught by the next morning.
- **One open task per pair** (STK-017) is kept by the database, not by the consumer's care: a unique index on
  `control.task (business, kind, subject_key)` where the task is open. `subject_key` is `<variant id>/<location id>`.
  Two consumers at once (the feed and the nightly) can't both open one: the loser's unique violation becomes
  "already open", and nothing is written. The index is T2c's (migration 0060: `task.subject_key`, the unique index
  `task_open_once`, and `control.open_task`, which answers whether it opened one); T4 opens its tasks by that function.
- The task names the SKU, the location, on hand, the minimum and the quantity to order (`target_qty` − on hand −
  in transit to it).

#### 18.2.9 One lock order, with the module's row

Some commands lock their own row in `mod_stock` (`for update`), so that two posts of one count, or two arrivals of
one transfer, can't both pass. **Step 0 of the lock order** (section 4.4 gains it): the one `mod_stock` row the command
names is locked **first, before any kernel lock**: before valuations, counters, balances, a document's row or the
event's lock.

| Path | The `mod_stock` row | Then, of the kernel |
|---|---|---|
| `stockcount.record` | its `count` | none (reads a balance, unlocked) |
| `stockcount.post` | its `count` | valuations, the `SA-` counter, balances, the count's document (status), the event |
| `stockcount.cancel` | its `count` | the count's document (status), the event |
| `stock.move` with `of` (an arrival) | its `transfer` | the `SM-` counter, balances, the transfer's document (status), the event |
| `stock.adjust` with `of` (a loss in transit) | its `transfer` | valuations, the `SA-` counter, balances, the event |
| `location.set` | its `location` | the account's row, its balances (read for "below zero"), the event |
| `reorder.set` | its `reorder_point` | the event |

**Before step 0, two locks every module command already holds**, both taken by the gate before the handler:
the business's write lock (the advisory lock the gate's writer takes, the key `append_event` takes too) and the
stock pack's row `for share` (MOD-003, task 2c). Every module command takes them in that order; a removal of the
pack takes the pack's row `for update` and locks no `mod_stock` row. They add no cycle.

**Why no cycle:** each path locks one `mod_stock` row and locks it first. No kernel function, and no trigger on a
kernel table, ever locks a `mod_stock` row. So a transaction holding a kernel lock never waits for a module row, and
two transactions can only wait on each other inside the kernel, where decision 0016's order already holds.

**The test that would catch a cycle** (as STK-010): `step_zero_holds_on_two_connections`, 200 rounds on two
connections, in opposite orders:
- an arrival and a loss in transit of the same transfer and variant: one takes the transit location's balance, the
  other the transfer's row;
- a count's post and its cancel: one takes the count's document, the other the count's row.

Through the gate, two commands of one business never run at once (the business's write lock), so the test calls the
module's and the kernel's functions on two connections directly, as the kernel's own lock-order tests do: through the
gate it would prove nothing. No deadlock; each round ends with one of the two refused or both recorded, and the
transfer's `sent − arrived − lost` and the count's status exact. The breaks that move a path's module lock after
`record_stock` (18.4) deadlock it.

#### 18.2.10 The stock pack (its domain pack)

- Document types and numbering: `stock_receipt` `GR-`, `stock_move` `SM-`, `stock_count` `SC-`, `stock_adjustment`
  `SA-`, each from 000001.
- Workflow moves (by the kernel): `stock_count` `open → posted`, `open → cancelled`; `stock_move`
  `in_transit → arrived`; `posted → reversed` for all four.
- Link kinds: `arrival_of` (`stock_move` → `stock_move`), `counted_by` (`stock_adjustment` → `stock_count`), `loss_of`
  (`stock_adjustment` → `stock_move`).
- Location kinds: `shop`, `stockroom`, `in-transit`. The task kind `reorder`. The consumer `stock.low`.
- The job's rights the module needs (`command:reorder.flag`, `command:task.close`, `read:event.list` and
  `read:stock.low`, for `stock.low`; the core's job holds none of them) are given by a trigger
  on `control.role` when the role `job` is made, plus a backfill, as T2c's test module does: they need the role, not
  the core's other triggers on the business, so nothing depends on the order triggers fire in.
- The settings of 18.2.1 and the rule `stock-needs-approval`.
- `Module::held`: an open count, a transfer in transit, a reorder point, each named. The removal of the pack is
  refused while there are any (section 12, decision 10).
- Stock on hand as of a day: no subject of its own, no view and no `subjects` section (decision 0013, item 3: "a
  balance as of a day is asked with a period that has no start"; `reporting.journal_line` has the account, its kind,
  the item, the quantity and the day). The pack's measures `on_hand_start` (the quantity of the quantity accounts,
  which are the locations, before the period) and `on_hand_change` (the same, in it), its business measure
  `on_hand_end` (their sum), and its saved report `stock-on-hand`, grouped by location and SKU, asked with the day
  wanted as its period. The value on hand per item is not in it: a money line carries its variant as
  `values_variant_id`, not as the line's item.
- The accounts are not the stock pack's: they are the country pack's (`INVENTORY`, valued by variant, with `COGS` as
  its cost account; `STOCK-LOSSES`, `RECEIVED-NOT-BILLED`). The settings name them.

#### 18.2.11 The service layer and its cache

```mermaid
classDiagram
  class Module { <<trait, the gate>> }
  class StockModule {
    commands()
    reads()
    pack()
    consumers()
  }
  class StockSettings {
    inventory
    received
    losses
    supplier_boundary
    adjust_boundary
    transit
  }
  class CountBook {
    record(count, lines)
    differences(count)
  }
  class LowStock {
    on_event(event)
    nightly()
  }
  Module <|.. StockModule
  StockModule --> StockSettings
  StockModule --> CountBook
  StockModule --> LowStock
```

| Cache | Where | Key | Kept fresh by |
|---|---|---|---|
| The stock settings and location kinds | `ledger-mod-stock`, in the process | business, and the installed stock pack's version | a pack install, upgrade or removal of `stock` or of the country pack; a change of a `stock.*` setting (task 3's settings) |
| On hand, the average, reorder points | Never cached | | Read under the kernel's locks, or read fresh by the consumer |

No figure is cached: a wrong cached average would be a wrong cost in the books.

#### 18.2.12 `tql` and the other readers of the catalogue

The free `ledger_gate::registry()` and `group_of()` are the core's only (task 2c); a gate with modules has more, in
`Gate::catalogue()` and `Gate::registry()`. Stock brings the first module commands, so this is where it matters.
Nothing in the product reads the free ones: `tql` keeps no list of commands and makes no check offline. It asks the
running service (`GET /v1/commands`) and builds each command from that registry, which the gate makes from its wired
catalogue. `ledgerd init` and `ledgerd pack` wire the modules before they plan. So task 4 changes no code for `tql`.
It adds two tests, so this stays true:

- `tql stock receive ...` is built from the service's registry and recorded (level 2, the stock pack installed);
- the MCP tool-name test (`ledgerd` `mcp.rs`, tool names one-to-one with the registry) runs over the wired
  catalogue, not the core's alone, so a module's command cannot take a name a tool already has.

### 18.3 What it must do (the task's tests)

Level 2, through the gate (`crates/ledgerd/tests/stock.rs`, with the stock and country packs installed), except
where marked level 1 (the module crate's own tests, no pack).

| Test | Expected |
|---|---|
| `location_add_kinds_and_back_orders`: a shop, a stockroom, an in-transit location; a kind the pack doesn't list | Made, with their kinds; refused, invalid input, naming the kinds there are |
| `stk_014_back_orders_switch`: back-orders off, take the last pair and one more | Refused, exit 2, `account.no-negative`, naming the location and SKU; with `location.set` on, recorded (the sale's own run: task 5a) |
| `back_orders_off_while_below_zero` | Refused, `location.below-zero`, naming location, SKU, on hand |
| `receive_values_at_the_given_cost` (STK-001's receipts through the service) | GR-000001, GR-000002; average S$23.00; Inventory and received-not-billed S$460.00 each way |
| `receive_the_same_delivery_note_twice` | Refused, `document.outside-ref-taken`, naming GR-000001; another supplier's same number is taken |
| `receive_refusals`: a boundary as the location; a negative unit cost; an unknown SKU | `stock.not-a-location`; `stock.unit-cost`; invalid input naming the SKU |
| `stk_019_receipt_covers_units_below_zero` (the stock half) | With units below zero at S$20.00, a receipt of 10 at S$26.00: cost of goods +S$12.00, valuation S$208.00, average S$26.00 |
| `move_between_locations` (STK-012 through the service) | SM-…; no valuation locked; the average unchanged; same location refused, `stock.same-location` |
| `stk_015_transfer_through_transit`: 5 from A to B, arriving two days later, in two arrivals of 3 and 2 | A −5, transit +5, then B +3, B +2; the business's total the same at every step; the transfer `arrived` after the second |
| `transfer_arrival_beyond_what_is_left` | Refused, `stock.transfer-beyond`, naming SKU and what is left |
| `transfer_lost_in_transit` | 1 of 5 lost: held for approval as a loss, then valued at cost to stock losses; the transfer arrives with 4 |
| `adjust_damaged_valued_at_cost_to_losses` | Inventory −average, `STOCK-LOSSES` +average (not cost of goods) |
| `adjust_found_valued_at_the_average` | Inventory + the average, losses −; the last receipt's cost unchanged |
| `adjust_found_never_received` | Invalid input, naming the SKU: it has no cost yet |
| `adjust_beyond_on_hand`, back-orders on | Refused, `stock.beyond-on-hand` |
| `adjust_by_staff_is_held` | Exit 3; approved by the owner, posted at the average when approved |
| `stk_004_count_finds_one_missing`: recorded by staff, posted by staff | Held (exit 3); approved: SA-… −1 at the average of that moment, linked `counted_by`, the count `posted` |
| `stk_016_difference_ignores_what_moved_between`: record at 9:00, a move out of 1 at 10:00, the post at 11:00 | The difference is counted − on hand at the record; the move is not counted twice (the sale's version runs with the world) |
| `count_recorded_twice_takes_the_latest` | Both lines kept; the post uses the second |
| `count_one_open_per_location` | Refused, `stockcount.open-already`, naming the open count |
| `count_posted_twice` (two held posts, both approved) | The second refused, `stock.document-status`, naming the count and `posted` |
| `step_zero_holds_on_two_connections`: 200 rounds, two connections, an arrival against a loss in transit of one transfer, and a count's post against its cancel | No deadlock; every round ends recorded or refused; the transfer's figures and the count's status exact |
| `count_cancelled` | `cancelled`; a record or a post after it refused |
| `count_with_no_difference` | Posted; no adjustment entry; no valuation locked |
| `stk_017_one_open_task` (level 1 and 2): min 5; falls to 4, then 3, the same week | One open `reorder` task; a receipt to 8 closes it; a fall to 4 opens a new one |
| `reorder_task_the_feed_and_the_night_at_once` | One task: the second opening refused by the index, nothing written |
| `reorder_consumer_repeats_nothing_after_a_crash` | A failure between its action and its cursor: run again, the same task, no second |
| `stock_low_read` | On hand, minimum, target, in transit, per location; staff see their own location only |
| `tql_builds_a_stock_command`: `tql stock receive ...` against the running service (18.2.12) | Built from the service's registry and recorded, exit 0 |
| `ledgerd` `mcp.rs` tool-name test over the wired catalogue (level 1) | Tool names one-to-one with every command and read, stock's included |
| `receipt_reversed` (STK-006 through the service) | The valuation as before; GR-… `reversed` |
| `the_world_s_stock_commands` | `shop-small`'s receipts and count run through the service, every cost equal to the key's |
| `ledger_app_writes_no_mod_stock_table` | Permission denied on an insert into `mod_stock.count_line` |

### 18.4 Breaks

Each must be caught by the test named.

| The line broken | Caught by |
|---|---|
| The count's difference taken at the post (`counted − on hand now`) | `stk_016_difference_ignores_what_moved_between` |
| The post uses the first record of a variant, not the latest | `count_recorded_twice_takes_the_latest` |
| The count's status not checked at the post | `count_posted_twice` |
| The count's row not locked at the post (step 0 dropped) | `count_posted_twice`, run at once on two connections |
| The post locks its count row after `record_stock` (step 0 moved) | `step_zero_holds_on_two_connections` (deadlock) |
| An arrival locks its transfer row after `record_stock` | `step_zero_holds_on_two_connections` (deadlock) |
| The one-open-count index dropped | `count_one_open_per_location` |
| A loss's cost to the account's cost account (`values.cost_account` ignored) | `adjust_damaged_valued_at_cost_to_losses` |
| Found units taken the receipt way (the last receipt's cost moves) | `adjust_found_valued_at_the_average` |
| A move locks valuations | `move_between_locations` (the lock is counted in the result) |
| The transfer's left-over not checked | `transfer_arrival_beyond_what_is_left` |
| A transfer moves to `arrived` at its first arrival | `stk_015_transfer_through_transit` |
| `location.set` doesn't check below zero | `back_orders_off_while_below_zero` |
| The reorder index dropped | `reorder_task_the_feed_and_the_night_at_once` |
| The consumer moves its cursor before it acts | `reorder_consumer_repeats_nothing_after_a_crash` |
| The consumer doesn't close a task when stock comes back | `stk_017_one_open_task` |
| The receipt's outside reference left out | `receive_the_same_delivery_note_twice` |
| `stock-needs-approval` left out of the pack | `adjust_by_staff_is_held` |

### 18.5 Size

| Part | Days |
|---|---|
| `kernel.record_stock`, `set_location_negative` (migration `0061`; `values.cost_account` is T2b's) | 1.5 |
| The module's commands, settings and reads; `mod_stock` | 2 |
| Counts (record, post, approval, cancel) | 1 |
| Transfers through transit | 0.5 |
| Reorder points, the consumer, the nightly check, the task index | 1 |
| The stock pack; the world's commands through the service; breaks and the report | 1 |

About **7 days**. Section 4.6 gives 8, of which T2b took 2 for the valuation. The 0.5 left over pays for the cancel,
the transfer's arrivals in parts and the task index, which section 4 did not name. **It holds.**

**Files:** `migrations/0061_stock.sql` (or the next free number); `crates/ledger-mod-stock/` (`lib.rs`,
`commands.rs`, `counts.rs`, `transfers.rs`, `low.rs`, its migrations for `mod_stock` from `0002`);
`packs/domain/stock-1.0.toml`; `crates/ledgerd/tests/stock.rs`; the module's own tests;
`verification/M8/T4-stock-mutations.sh` and its report.

### 18.6 Decided (the questions of the first draft, answered)

1. **A loss's cost:** `values.cost_account`, added to T2b before it merged. T4 does not replace `write_entry`.
2. **Found units:** at the average of the moment (the last receipt's cost at nothing on hand or below), × n, half
   away from zero; the restock way.
3. **STK-003, STK-014, STK-019:** T4 proves the stock half; the sale and refund halves are tests of 5a and 5c under
   the same case numbers.
4. **One open reorder task per pair:** T2c's unique partial index `task_open_once` (0060), opened through
   `control.open_task`.
5. **`stockcount.cancel`:** added.
6. **Step 0:** the module's own row before any kernel lock, on the condition that every path that locks a `mod_stock`
   row does so first (18.2.9 names them) and with the two-connection test.
7. **Module migrations:** as T2c sets them (section 17).
8. **A quantity account with no `mod_stock.location` row** is a `shop`; `location.set` adds its row the first time.
9. **`stock.adjust`** never takes a location below zero; a count's post may.

## 19. Task 6 in detail: customers

Written before T6's tests (section 12). It turns section 6 into commands, tables, triggers and refusals, read against
main at `137d11e`, with task 2c's module seam (section 17, migration 0060) merged. Purchase history
(CUS-009) reads sales, refunds and exchanges, which are tasks 5a and 5c: **the task is split** into **T6a** (everything
but the history, after T2c and T3) and **T6b** (the history, after 5c). See 19.6, question 1.

### 19.1 What exists

- **A customer is a party** (0004) with versions and roles; `customer` is one of the four roles every business has.
  `party.add`, `party.update`.
- **Contacts:** name, phone and email are personal fields of the party version (0004, 0017). The business's own fields,
  such as the fashion pack's `shoe_size`, are in the dictionary (0024, 0025). Personal custom values are guarded: only
  a redaction blanks them (`kernel.personal_custom_guarded`, 0025).
- **Merge** (0010): `kernel.merge_party` sets `kernel.party.merged_into_id` on the duplicate. It moves the duplicate's
  balances to the survivor, and a later line naming the duplicate is kept under the survivor (`write_entry`). A party
  is merged once (`party.merged-once`). A survivor may itself be merged later, so a chain is possible.
- **Redaction** (0010): `kernel.redact_party` blanks the versions' personal fields under `ledger.redacting`, clears
  the setting, then sets `kernel.party.redacted_at`. 0025's trigger `party_redaction_blanks_personal_custom` (after
  update of `redacted_at`) blanks personal custom values. **This is the pattern the module follows.**
- **Tasks** (0027, 0032, 0060): `control.task` (kind, subject, sentence, status), `task.list`, `task.close`. Kinds
  are the registry `control.task_kind`, filled by a module's migration; `control.open_task` opens one inside a
  command.
- **Imports** (0047 to 0051, 0060): a kind maps one row to one command (`parties` → `party.add`, `items`,
  `opening_balances`). Kinds are the registry `control.import_kind`; a module hands the gate its own as
  `ImportKind` values (`Module::import_kinds`: the command, the record, the key field, the update command, the
  synonyms) and registers them by its migration.
- **The module seam** (task 2c, section 17): the crate `ledger-mod-customers` is a shell: version `1`, the migration
  `0001` (the schema `mod_customers`, and the task kind `contact` for every business, by a trigger on
  `foundation.business` and a backfill), and the domain pack `packs/domain/customers-1.0.toml` with its header only.
  Its commands run only where that pack is installed (MOD-003); `Module::held` keeps the pack from being removed
  while the business holds the module's data.
- **Documents** (0008, 0055) have no party. Only entry lines carry one (`kernel.entry_line.party_id`). A cash sale to a
  known customer has no receivable line, so today nothing ties it to the customer (19.6, question 2).
- **Field classes** (0017): `personal` values are read only by roles that may read them, and blanked by a redaction.

### 19.2 The changes

**Where the code lives** (decision 0018): the crate `ledger-mod-customers`, filling T2c's shell: its tables in
`mod_customers` by its migrations from `0002`, which also register the import kind `customers` (owner `customers`, as
the shell registers the task kind `contact`); its domain pack (the shell's `customers-1.0.toml`, never released, filled
in place: channels, contact reasons, which reasons are service); its version becomes `2`. `Module::held` names what the
business holds of it (consent records, notes, planned contacts), so the pack is not removed under them. **No kernel
function changes** in T6a: the module's triggers hang on the kernel's party columns, as 0025's do. With the module
absent, the kernel is as it was (DEP-003).

#### 19.2.1 The commands

| Command | Inputs | Answer | Refusals |
|---|---|---|---|
| `customer.add` | the inputs of `party.add` (role `customer` added), and `consent` [{`channel`, `status`, `source`, `evidence`, `at`}] | the party, its consent per channel | as `party.add`; `consent.*` below |
| `consent.record` | `party`, `channel`, `status` (`given`, `withdrawn`, `unknown`), `source`, `evidence`, `at` (default now) | the row, and the channel's consent now | `consent.channel` (a channel the pack doesn't list); `consent.needs-evidence` (`given` with blank evidence); `consent.party-merged` (naming the survivor); a redacted party: `consent.party-redacted` |
| `note.add` | `party`, `body` | the note's id | blank body: invalid input; a merged or redacted party, as above |
| `contact.plan` | `party`, `due_on`, `channel`, `reason`, `assignee` (a person or an agent; the caller by default), `registry_checked_on` (phone channels only) | the contact, `planned`, and its task | `contact.needs-consent` (naming the channel and its consent now); `contact.reason` (a reason the pack doesn't list); `contact.assignee` |
| `contact.done` | `contact`, `note` (optional) | `done`, or `stopped` and the person's task | `contact.status` (not `planned`) |
| `contact.cancel` | `contact`, `why` | `cancelled` | `contact.status` |
| `customer.get` (a read) | `party` | the party, consent per channel with its history, notes, planned contacts; T6b adds the history | personal parts by field class |

- **Merged parties:** each command given a duplicate's code is refused, naming the survivor, as `party.update` would.
  A read of a duplicate shows the survivor.
- **Permissions:** group `customers`. Notes and evidence are `personal`: a role that may not read personal values sees
  that a note or evidence exists, not what it says.
- **The agent** (CUS-010) is an actor like any other: the gate's rules and permissions apply, and a contact it plans
  for itself names it as assignee on the task.

#### 19.2.2 The tables (schema `mod_customers`)

```mermaid
erDiagram
  party ||--o{ consent : gives
  party ||--o{ note : "noted about"
  party ||--o{ contact : "is contacted"
  contact ||--|| task : "listed as"
  channel ||--o{ consent : "on"
  channel ||--o{ contact : "by"
  contact_reason ||--o{ contact : "for"
  consent {
    uuid id
    uuid party_id
    text channel
    text status "given, withdrawn, unknown"
    text source "in-shop form, online checkout, phone, import, merge"
    text evidence "personal; blank after a redaction"
    timestamptz at "when the person said so"
    uuid event_id
    uuid from_consent_id "a merge's row: the row it came from"
  }
  note {
    uuid id
    uuid party_id
    text body "personal; blank after a redaction"
    uuid event_id
  }
  contact {
    uuid id
    uuid party_id
    date due_on
    text channel
    text reason
    uuid assignee_actor_id
    date registry_checked_on
    text status "planned, done, cancelled, stopped"
    uuid task_id
    uuid planned_event_id
    uuid closed_event_id
  }
  channel {
    text code "email, sms, voice, whatsapp, post: the pack's"
    boolean phone "Do Not Call applies"
  }
  contact_reason {
    text code
    boolean service "needs no marketing consent"
  }
```

- **`consent` and `note` are append-only.** A trigger refuses every update and delete, with one exception: blanking
  `evidence` or `body` of a party whose `redacted_at` is set, nothing else changed (section 6.3).
- **A channel's consent now** is its latest row by `at`, then by `event_id`. A row with an `at` before the latest is
  taken (a paper form entered late) and goes into its place in the history.
- **`contact`** changes status once: `planned` to one of the three others. A trigger refuses any other update, and
  every delete.
- Row security by the business, as the kernel's tables.

#### 19.2.3 Consent where it matters

```mermaid
stateDiagram-v2
  [*] --> planned: contact.plan (consent given, or a service reason, or a registry check)
  planned --> done: contact.done, consent still holds
  planned --> stopped: contact.done, consent withdrawn since (a task for a person)
  planned --> stopped: the party redacted, or merged with a withdrawal
  planned --> cancelled: contact.cancel
  done --> [*]
  stopped --> [*]
  cancelled --> [*]
```

1. **`contact.plan`** with a marketing reason needs the channel's consent now to be `given`. Otherwise it is refused,
   `contact.needs-consent`, naming the channel and the consent there (CUS-003). A **service** reason needs none
   (CUS-004); the pack says which reasons are service, and the contact keeps its reason.
2. **A phone channel** (`sms`, `voice`, `whatsapp`) with no `given` consent may still be planned for marketing if
   `registry_checked_on` is given: a person records that the national Do Not Call Registry was checked, and when;
   only for a check younger than the business's setting `customers.registry_valid_days` (defined by the customers
   pack, with no default). While the setting has no value, such a contact is refused, `contact.registry-off`: the
   business has not said how long a check stays valid. Ledger never calls the registry (section 6.4).
3. **`contact.done`** checks again, at that moment. Consent withdrawn since the planning: the contact moves to
   `stopped`, its own task closes, and a `flag` task opens for a person, "consent withdrawn on <date>; contact not
   made" (CUS-002). The command succeeds, so the agent's run is not an error: its answer says `stopped`.
4. **A contact's task** is a `control.task` of kind `contact` (the module's kind), subject the contact, due on
   `due_on`. Done, cancelled or stopped closes it in the same event. `task.list --kind contact` is "what's due today".

```mermaid
sequenceDiagram
  participant A as Agent
  participant G as Gate
  participant M as Customers module
  participant T as Tables
  A->>G: contact.done (contact C-17)
  G->>M: (rules and permissions passed)
  M->>T: lock contact C-17 (for update); status planned
  M->>T: consent now on sms for the party: withdrawn on 5 Mar
  M->>T: contact C-17 stopped; its task closed
  M->>T: task (flag): "consent withdrawn on 5 Mar; contact not made"
  M-->>G: stopped, with the new task
  G-->>A: done: stopped (not an error)
```

#### 19.2.4 Merge and redaction

The kernel never calls a module. The module's migration adds triggers on the party's columns, as 0025 does.

- **After a merge** (`after update of merged_into_id`), for each channel either party has a row on:
  - one side `withdrawn`: the survivor gets `withdrawn` (CUS-007);
  - one side `given`, the other `given` or `unknown` or none: the survivor gets the latest `given`;
  - otherwise the latest row.
  The row written has source `merge`, `at` the merge's moment, `from_consent_id` the row it came from, and the evidence
  stays on that row (it is not copied: one copy of personal text). A new row is written only where the survivor's
  consent now would change. The duplicate's planned contacts are left as they are, and their consent is checked on
  the survivor at `contact.done`. A merge never gives consent nobody gave (19.6, question 3).
- **After a redaction** (`after update of redacted_at`): the party's note bodies and consent evidence become blank,
  status, channel, source and dates stay (CUS-008). Its planned contacts move to `stopped` with no task: there is
  nobody left to contact.
- **Who is the survivor** after a chain of merges: a function `mod_customers.survivor(party)` follows
  `merged_into_id` to its end. Every read and every check uses it.

```mermaid
sequenceDiagram
  participant G as Gate
  participant K as Kernel (merge_party, 0010)
  participant C as Customers trigger
  participant T as Tables
  G->>K: party.merge (C-0042 into C-0007)
  K->>T: balances moved; C-0042 merged_into C-0007
  T->>C: after update of merged_into_id
  C->>T: email: C-0007 given (1 Mar), C-0042 withdrawn (4 Mar)
  C->>T: consent C-0007 email withdrawn, source merge, from C-0042's row
  K->>T: the event row, last
```

#### 19.2.5 The import: CUS-005

- The module registers the import kind `customers` (T2c's registry: a row of `control.import_kind` by its migration, and
  an `ImportKind` from `Module::import_kinds`, key field the party's code), one row to one `customer.add`. Its columns
  are `parties`' plus, per channel, `<channel> consent` and `<channel> evidence`, with synonyms ("marketing email", "SMS
  opt-in").
- A consent column with no evidence column, or a row whose evidence is blank, records `unknown`, whatever the consent
  column says (CUS-005). The preview says so per column before anything is applied, so the owner can map an evidence
  column and try again.
- Source `import`, `at` the row's date column if mapped, else the upload's moment.

#### 19.2.6 Purchase history (T6b, after 5c)

- **The tie:** task 5a's `record_sale`, and 5c's refunds and exchanges, put the customer on the document,
  `kernel.document.party_id` (new, nullable, the kernel's; `make_document` takes `party`): task 5a's, decided as an
  input to its design (19.6, 2).
- **The subject** `purchase`, a pack object (section 13's question 6, decided in T6b): the customers module's
  migration makes the view `reporting.purchase`; the customers pack's `[[subjects]]` entry makes the subject's row
  (origin `pack`) and its groupings through the core section `subjects` and the installer's own command
  `subject.install` (core migration 0068); `[[measures]]` entries make its measures. A pack removal takes them away
  (`subject.retire`, refused while a measure or saved report of the business's own reads it), an upgrade sets them
  anew. Without the customers pack there is no such subject.
- **A view gives the moment too, as `at`** (since core 0095): the `timestamptz` its row's `day` is worked out from. A question sets a bound on it beside the days, for an index to use. The name is a promise: a view that means another moment by `at` would lose rows without a word, and one
  without it is asked from the beginning.
- **Its rows:** one per document line of a posted `sale`, an `invoice` that is issued, part paid, paid or credited
  (not a voided one), a posted `refund`, and the new sale of an exchange (there is no exchange document: task 5c's
  exchange is a refund and a sale linked `exchange_of`; that sale's row says `exchange`). A reversed document is not
  counted. Each row has its document's number, day (in the business's zone), `doc_type` (`sale`, `invoice`,
  `refund`, `exchange`), units, currency, the party's survivor (resolved when read: a document written before a merge
  names the duplicate), item, SKU, and its quantity, total and tax as the document keeps them (after the line's share
  of an order discount), a refund's signed below zero. Read only in the units the caller may see, as the journal's
  view is.
- **Measures:** `bought_qty` (units of sales, invoices and exchanges), `returned_qty` (units of refunds, above zero),
  `bought_net` (total less tax over every row, signed: net of returns, before tax), `visits` (sales and invoices; an
  exchange is no visit). Groupings: party, month, year, item, SKU, `doc_type`, document, unit, currency, and the
  party's and items' groupable fields (the fashion pack's `shoe_size`).
- **`customer.get`** adds `history`, the last 20 documents of the survivor and its duplicates, newest first (day,
  then number), each with number, day, `doc_type`, `total_minor`, `tax_minor` and its count of lines; and `totals`,
  the four measures as `report.query` answers them. Both are scoped as the subject is. A redaction keeps the history.
- **CUS-009:** the history of a customer of `shop-small` equals the key's, merged duplicates included. The world
  names a customer on about one sale in four (P-ALICE, P-BEN, P-CHUA, P-ALICE-2), from a stream of its own so that
  money and stock are unchanged, and merges P-ALICE-2 into P-ALICE from day 5 once it has bought; the key's figures
  come from `ledger-sim world --purchases`.

#### 19.2.7 The service layer and its cache

```mermaid
classDiagram
  class Module { <<trait, the gate>> }
  class CustomersModule
  class ConsentBook {
    now(party, channel)
    history(party)
    allows(party, channel, reason, registry_checked_on)
  }
  class Contacts {
    plan()
    done()
    cancel()
  }
  class CustomersPack {
    channels
    reasons
    registry_valid_days
  }
  Module <|.. CustomersModule
  CustomersModule --> ConsentBook
  CustomersModule --> Contacts
  Contacts --> ConsentBook
  ConsentBook --> CustomersPack
```

| Cache | Where | Key | Kept fresh by |
|---|---|---|---|
| Channels, reasons, the registry setting | in the process | business, and the installed customers and country packs' versions | a pack install, upgrade or removal |
| Consent | Never cached | | read in the command's own transaction: a withdrawal a moment ago must stop the contact |

### 19.3 What it must do (the task's tests)

Level 2 through the gate (`crates/ledgerd/tests/customers.rs`, with the customers pack; `customers.registry_valid_days`
set by `setting.set` where a test needs it), unless marked.

| Test | Expected |
|---|---|
| `cus_001_consent_then_a_contact`: given in the shop on 1 Mar; SMS marketing planned 2 Mar | Planned; a `contact` task due that day |
| `cus_002_withdrawn_before_done`: withdrawn 5 Mar; done on 6 Mar | `stopped`; its task closed; a `flag` task with the date |
| `cus_003_wrong_channel`: email consent only; an SMS contact | Refused, `contact.needs-consent`, naming `sms` and its consent (`none`) |
| `cus_004_service_needs_no_consent` | Planned with reason `order_ready`; the reason kept |
| `cus_005_import_with_no_evidence_column` | Every row's consent `unknown`; the preview says why per column |
| `import_with_evidence_column` | `given` where evidence is written; `unknown` where blank |
| `cus_006_three_changes_three_rows` | Three rows in date order; an update or a delete of one refused |
| `consent_entered_late_takes_its_place` | A paper form of 1 Mar entered on 9 Mar, after a withdrawal on 5 Mar: consent now is `withdrawn` |
| `cus_007_merge_with_a_withdrawal` | The survivor's email `withdrawn`, source `merge`, pointing at the row |
| `merge_given_and_unknown` | The survivor `given`, the evidence still on its first row only |
| `merge_chain` | A party merged into one later merged: every read and check reaches the last survivor |
| `cus_008_redaction` | Notes and evidence blank; status, channel and dates kept; planned contacts `stopped` |
| `redaction_reaches_merged_duplicates` | A merged into B, then B redacted: A is marked redacted too (the core, 0062), so A's notes and evidence are blank and A's planned contacts `stopped` |
| `append_only_except_redaction` (level 1) | An update of a note's body refused unless the party is redacted; even then, any other column refused |
| `cus_010_the_agent_plans_a_contact` | The gate's rules as for any command (a refusing rule refuses it); the task names the agent |
| `registry_checked_instead_of_consent` | With the setting at 21: planned with a check 10 days old; refused with one 22 days old; refused on `email`; with the setting unset: refused, `contact.registry-off` |
| `withdrawn_beats_a_registry_check` | Phone consent `withdrawn`, then a fresh registry check: marketing refused, `contact.needs-consent`, naming the channel and `withdrawn` |
| `registry_check_must_last_until_due_on` | Setting 21; a check 15 days old and the contact due in 10 days: refused, `contact.registry-expired`, naming the check's last valid day |
| `registry_check_expired_before_done` | Valid when planned, expired by `contact.done`: `stopped`, its task closed, a `flag` task naming the check's date and the day it expired |
| `contact_task_closed_only_by_its_commands` | `task.close` on a contact's task: refused, `contact.task-owned`, naming the contact and the two commands |
| `consent_at_in_the_future_refused` | `consent.record` with `at` after the moment it is recorded: refused, `consent.at-future`; in an import, that row refused in the preview |
| `contact_closed_once` | A second `done` or a `cancel` after `done`: `contact.status`, naming the status |
| `a_merged_party_is_named_by_its_survivor` | `consent.record` on the duplicate: refused, naming the survivor |
| `notes_are_personal` | A role without personal reads sees a note exists, not its body |
| `without_the_module` (DEP-003, `--features` without customers) | `party.merge` and `party.redact` work as before; no `mod_customers` schema |
| `pack_held_while_data` | Consent rows exist; removing the customers pack is refused, naming what is held (`Module::held`) |
| `cus_009_purchase_history` (T6b) | Sales, refunds and exchanges of a `shop-small` customer, equal to the key's, a merged duplicate's included |

### 19.4 Breaks

| The line broken | Caught by |
|---|---|
| `contact.done` doesn't check consent again | `cus_002_withdrawn_before_done` |
| The channel not matched (any `given` lets every channel through) | `cus_003_wrong_channel` |
| A blank evidence imports as `given` | `cus_005_import_with_no_evidence_column` |
| The append-only trigger dropped | `cus_006_three_changes_three_rows` |
| The redaction exception taken without checking `redacted_at` | `append_only_except_redaction` |
| A merge keeps the newer `given` when the other side withdrew | `cus_007_merge_with_a_withdrawal` |
| Consent now taken by `event_id` only, not `at` | `consent_entered_late_takes_its_place` |
| The redaction trigger leaves the evidence | `cus_008_redaction` |
| The survivor taken one step only | `merge_chain` |
| A service reason's check applied to every reason (or to none) | `cus_004_service_needs_no_consent`, `cus_003_wrong_channel` |
| The registry check's age not checked | `registry_checked_instead_of_consent` |
| An unset registry setting treated as "any age" | `registry_checked_instead_of_consent` |
| `Module::held` leaves out consent rows | `pack_held_while_data` |
| The registry path taken before the withdrawal is looked at | `withdrawn_beats_a_registry_check` |
| The trigger on `control.task` dropped (a direct `task.close` allowed) | `contact_task_closed_only_by_its_commands` |

### 19.5 Size

| Part | Days |
|---|---|
| `mod_customers` tables, guards, the two triggers, the survivor | 1 |
| The commands and `customer.get` | 1 |
| Consent checks, the registry rule, the contact's task | 0.5 |
| The import kind | 0.5 |
| T6b: the document's party (in 5a's migration), the subject and its measures, CUS-009 | 1 |

About **4 days**, as section 6.6 gives: **3 for T6a, 1 for T6b.** **Files:** `crates/ledger-mod-customers/`
(`lib.rs`, `consent.rs`, `contacts.rs`, `notes.rs`, `import.rs`, its migrations for `mod_customers`),
`packs/domain/customers-1.0.toml` (with the setting `customers.registry_valid_days`), `crates/ledgerd/tests/customers.rs`,
`verification/M8/T6a-customers-mutations.sh` and `T6b-…`, their reports.

### 19.6 Decided (the questions of the first draft, answered)

All six as proposed.

1. **Split: T6a and T6b.** T6a (CUS-001 to 008 and 010) comes after T2c and T3; T6b (CUS-009, purchase history) after
   5c. Everything else stands alone, and holding it back for sales would leave the consent rules untested for weeks.
2. **`kernel.document.party_id` is task 5a's.** Nullable; `make_document` takes `party` (the survivor when a
   duplicate is named); 5c fills it for refunds and exchanges. It is recorded as an input to 5a's design, and T6b
   reads it. Section 13's sentence ("documents, which carry the party") becomes true when 5a lands. The document is
   what a customer bought: reading it from entry lines would miss cash sales and depend on account choices.
3. **A merge of `given` with `unknown` keeps `given`; only `withdrawn` disagrees.** The two records are one person, and
   a consent given with evidence is theirs; turning it into `withdrawn` would record a refusal nobody made. Section
   6.3's words are changed to say so when T6 lands.
4. **The registry check's age is a setting of the customers pack**, `customers.registry_valid_days`, with no default
   (changed 19 December, when T6a was handed out: the Singapore pack is task 7a, after T6a). While it has no value, a
   contact planned on a registry check alone is refused (`contact.registry-off`); a business sets it with
   `setting.set`. The Singapore pack gives Singapore's value in task 7a, taken then from the regulator's current text,
   read word for word and cited in the pack (it has changed before); never from memory. T6a puts no country's number
   anywhere.
5. **Planned contacts of a merged duplicate are left as they are**; `contact.done` checks the survivor's consent. The
   assignee planned them, and the check still stops a contact the person has refused.
6. **Notes are append-only**: a new note corrects an old one; no edit, no delete, except the blanking of a redaction
   (section 11, "nothing rewritten"; a note may be evidence of what was said).

Decided while building (questions asked on the task's issue, 20 December). These refine 19.2.3 and 19.2.4:

7. **A withdrawal beats a registry check.** A check stands in only for consent that is missing or `unknown` on that
   channel; after a `withdrawn` there, marketing is refused whatever the check says.
8. **The check's age counts on the day of each step.** At `contact.plan` it must be valid on the planning day and still
   valid on `due_on` (else `contact.registry-expired`, naming its last valid day). At `contact.done` it is checked
   again: if it has expired since, the contact is `stopped` with a `flag` task, as for a withdrawal.
9. **A redaction reaches merged duplicates, in the core.** `kernel.redact_party` erased only the party named. Migration
   0062 makes it erase the person: the last survivor and every party merged into it, named by any of their codes,
   each marked redacted, so each one's own erasure triggers run (the customers module's included). The same fix
   flattens merge chains: a party merged in its turn takes its duplicates along, so every lookup's one step reaches
   the last survivor (before it, a line naming the first duplicate of a chain landed on a merged party).
10. **A contact's task is closed only by `contact.done` or `contact.cancel`.** A trigger of the module refuses any other
    close (`contact.task-owned`), so the contact and its task always move in one event.
11. **A consent statement is something already said**: an `at` later than the moment it is recorded is refused
    (`consent.at-future`), in an import too.

## 20. Task 3 in detail: the installer's five new sections

Written before T3's tests (section 12). It turns section 7.1's five sections into tables, commands and plan rules,
read against main at `137d11e` (tasks 2a, 2b and 2c merged). T3 comes before T4, T5 and T6: their domain packs fill
these sections (stock's and sales' numbering and link kinds, their settings), and T7a's Singapore pack fills all five.

### 20.1 What exists

- **The section table** (`ledger_gate::packs::CORE_SECTIONS`, moved to the gate by T2c): 14 sections, not section
  7.1's 13 (T8b-1 added `business_measures`). Each is a command the installer runs per entry, what names an entry,
  what it refers to, and which inputs hold an M5 expression. A module hands over its own sections, filed under its
  name (MOD-002). The plan orders sections so each comes after what it refers to; install, upgrade (added, changed,
  removed entries) and removal (`pack_object_use` refuses an object still in use) work for every section alike.
- **Numbering** (0008): `kernel.numbering` (business, `doc_type`, `prefix`, `next_no`), locked `for update` by
  `kernel.next_number` (0055, step 2 of the lock order). Only the core's own row exists (`journal` `J-`), shipped by a
  business trigger. No command writes it.
- **Workflow moves** (0008): `kernel.workflow_move` (type, from, to, `by_kernel`). Only the core's own rows.
- **Link kinds** (0055): `kernel.link_kind` (kind, from type, to type); `kernel.link_documents` refuses a link of a
  kind not listed. No rows, no command: "the installer's link-kinds section fills it (task 3)" (section 14).
- **Tax codes:** nothing. `kernel.document_line.tax_code` (0055) is free text; `tax_rate` is what the writer gives.
- **Rate tables** (M5, 0028): `ratetable.define`, `raterow.set` (keys, `valid_from`), read on a date. Sections
  `rate_tables` and `rate_rows` exist. SGP-010's rate change is a `rate_rows` entry added by an upgrade.
- **Templates:** a document's layout is code (`exports/voucher.rs`, `page.rs`); M7's `Template` is only a page's
  geometry. Nothing holds a pack's template.
- **Settings:** nothing. The set-up answers (M7 task 7b, `ledger-control::setup`) become a company profile (units,
  accounts, roles, permissions) and opening journals; the currency and the first day are used, not kept as such.
- **The accounts section** runs `account.add`, which cannot set T2b's `valued_by_variant` and `cost_account_id`
  (section 16 says "the installer's accounts section sets both (task 3)"); only tests set them, by SQL.

### 20.2 The changes

**Where the code lives:** one core migration, `0061_installer_sections.sql` (T4 then takes 0062: section 18 says "the
next core migration"); the five sections in `CORE_SECTIONS`; their commands in the gate's handlers; the generic
document layout in `ledger-services::exports`. Every new table is the kernel's or `control`'s, written only by its
functions; `ledger_app` reads them under row security.

| Section | Command (installer) | Writes | Identity | Refers to | Removed with the pack |
|---|---|---|---|---|---|
| `numbering` | `doctype.define` | `kernel.numbering`, `kernel.workflow_move` | `doc_type` | | refused while a document of the type exists |
| `link_kinds` | `linkkind.define` | `kernel.link_kind` | `kind/from/to` | `from`, `to`: document types (the core's: `journal`) | refused while a link of the kind exists |
| `tax_codes` | `taxcode.define` | `kernel.tax_code` | `code` | `rate_table` | refused while a line carries the code |
| `templates` | `template.define` | `control.template` | `code` | `doc_types` | always (a template holds no record) |
| `settings` | `setting.define` | `control.setting_def` | `code` | an account or a location, when its shape says so | refused while the business has set its own value |

Order in the plan: `numbering` after `accounts`; `link_kinds` and `templates` after `numbering`; `tax_codes` after
`rate_rows`; `settings` last (a setting may name any object before it).

#### 20.2.1 `numbering`: a document type

```toml
[[numbering]]
doc_type = "stock_receipt"
prefix = "GR-"
first = "posted"                       # the status a new document starts in
moves = [{from = "posted", to = "reversed", by_kernel = true}]
```

- **The entry is the document type's whole definition**: its prefix, its counter, the status it starts in and its
  moves. One type is one entry; the section keeps section 7's name, `numbering`. It writes one row of
  `kernel.numbering` (`next_no` 1) and the type's rows of `kernel.workflow_move`. A business's own type is not this
  task's.
- **Upgrade:** a changed prefix or a move added is applied; **`next_no` is never touched**, so numbers go on without
  a gap; a move removed is refused while a document of the type is in its `from` status. A changed `first` applies
  to documents made after it.
- **A document's number is stored whole** (`kernel.document.number`) when it is numbered, and never worked out again
  from the prefix. So a prefix changed by an upgrade applies to documents numbered after it; those before keep
  theirs.
- The core's type (`journal`) can't be defined by a pack (`doctype.core`).

#### 20.2.2 `link_kinds`

`kind`, `from`, `to`: one row of `kernel.link_kind`. Both types must exist when the entry runs (a pack's own types
come first in the plan). Nothing to upgrade but adding or removing a (kind, from, to).

#### 20.2.3 `tax_codes`

```toml
[[tax_codes]]
code = "SR"
name = "Standard-rated supply"
applies_to = "sale"                    # sale, purchase or both
rate_table = "gst"                     # none: no tax (ZR, ES, OS)
rate_keys = {band = "standard"}        # the table's row for this code
rate_value = "rate"                    # the table's value that is the rate; rate when not given
claimable = true                       # purchases only: input tax; false: the tax is part of the cost (BL)
```

- `kernel.tax_code` (business, code, name, `applies_to`, rate table and keys, `claimable`).
  `kernel.tax_rate_on(code, date)` reads the rate from the table on a date, as calculations do; T5's `record_*`
  functions call it, so a line's `tax_rate` is never the writer's word. The check of `document_line.tax_code`
  against the business's codes is T5a's, with its first writer (section 12's T5a row, and the follow-ups).
- **SGP-010 (T3's part):** an upgrade that adds a rate row changes the rate from its `valid_from` only. A tax code's
  rate is always read on the document's date, never stored on the code, so earlier documents keep theirs. The test
  does it with a document made by `kernel.make_document` at level 1, as T5 does not exist yet; T7a runs the case
  whole.

#### 20.2.4 `templates`: data, rendered by one layout

```toml
[[templates]]
code = "sg-simplified"
doc_types = ["sale"]
condition = "total_with_tax <= 1000.00"
order = 1                              # the first whose condition holds is used
title = "Tax invoice"
header = ["number", "date", "business_gst_no"]
columns = ["description", "quantity", "unit_price", "tax_code", "line_total"]
totals = ["before_tax", "tax_by_rate", "total", "cash_rounding"]
text = ["Prices include GST."]
```

- `control.template`: the entry as data. Every name in `header`, `columns` and `totals` is from a fixed list the
  core knows (section 7.5); anything else is refused at the plan, naming it. `condition` is an M5 expression over the
  document's fields, checked when planned like a rule's.
- **The layout:** `ledger-services::exports::document` renders a document by its template, with M7's page geometry
  and fit rules, beside the voucher and the report page. No template holds code or markup. A document with no
  template whose condition holds is refused, naming the type (`template.none`).
- **Its read:** `document.render` (a read, the document's number and the format: `pdf`, `text`), so `tql` and the agent
  print a document. Both are T3's (section 12): T5b's invoices print from their first test, and T7b writes the
  Singapore templates after IRAS's field lists.

#### 20.2.5 `settings`

```toml
[[settings]]
code = "stock.inventory_account"
label = "The account stock is valued in"
shape = "account:money"                # text, flag, date, amount, choice:<a|b>, account:<kind>, location
default = "INVENTORY"
from_a_date = false                    # true: a change takes effect from a date, never backwards (tax.registered)
```

- `control.setting_def` (business, code, owner pack, label, shape, default, `from_a_date`) and
  `control.setting_value` (business, code, value, `valid_from`, event): **append-only**, the latest row on a date is
  the value; none: the default.
- **Commands:** `setting.define` (the installer, the section); `setting.set` (`code`, `value`, `valid_from`), in the
  group `settings` (owner and managers by default, grantable like every group). A value is checked against the shape
  (an account code of that kind, a location, one of the choices); with `from_a_date`, `valid_from` is required and
  may not be before today in the business's time zone (SGP-007: never backwards). Reads: `setting.list`,
  `setting.get` (on a date).
- **One place for a business's answers** (section 7.1): the set-up's answers stay where the set-up writes them (the
  business's own row and its profile); they are not copied into settings. Instead:
  - the prefix `business.` is reserved: a pack's setting named `business.*` is refused at the plan, naming it;
  - a pack's setting may not repeat a set-up answer under another name: the plan refuses the codes of the set-up's
    answers in every spelling the core lists (`currency`; `time_zone`, `timezone`; `first_day`, `first_day_of_year`,
    `year_start`), wherever the pack puts them (`stock.currency` too), naming the answer it repeats;
  - no setting reads a set-up answer in T3. A pack that ever needs one brings a read of it with itself.
- **One setting guarded more:** no roles per setting in v1. A business that wants one setting held adds a rule, M4's
  way: a rule `gst-registration-held`, `applies_to = "command:setting.set"`, `condition = "code = 'tax.registered'"`,
  effect `approval`, roles `owner`, holds a change of registration for the owner.
- **Upgrade:** a changed default or label applies; a business's own value stays. A changed shape is refused while a
  value is set (a pack can't make a business's answer wrong).
- **Removal:** refused while the business has set a value of the pack's setting (`pack_object_use`).
- **The service's cache** of settings (stock's, 18.2.11) is keyed by a settings epoch, moved by `setting.set` and by
  the installer, as the dictionary's.

#### 20.2.6 The accounts section: T2b's flag

`account.add` gains `values_stock` (flag) and `cost_account` (an account code). Both only on a money account, and
`cost_account` required with the flag: the kernel's check (0059) refuses otherwise; the gate says it in words first.

### 20.3 What it must do (the task's tests)

| Test | Expected |
|---|---|
| `numbering_section_installs_a_type` | the type, its prefix, its moves; a document of it numbered `GR-000001` |
| `numbering_upgrade_keeps_the_counter` | after three documents, an upgrade changing the prefix: the next is number 4 with the new prefix; the first three read back unchanged |
| `numbering_removal_refused_while_used` | refused, naming the type and how many documents |
| `a_pack_cannot_define_a_core_type` | `doctype.core` |
| `link_kind_section_allows_the_link` | `link_documents` refused before, allowed after |
| `tax_code_rate_on_a_date` | `SR` on 31 Dec 2023: 8; on 1 Jan 2024: 9 |
| `sgp_010_upgrade_adds_a_rate_row` | the new rate from its date; a document dated before keeps its rate |
| `tax_code_removal_refused_while_used` | refused, naming the code |
| `template_names_only_known_fields` | a template naming `cost` refused at the plan, naming it |
| `template_first_whose_condition_holds` | S$999.99 simplified, S$1,000.01 full (SGP-004's shape, with test data) |
| `template_none_holds` | `template.none`, naming the type |
| `document_render_by_template` | the text form: title, header, columns and totals in the template's order |
| `setting_shape_checked` | an account of the wrong kind refused; a choice not listed refused |
| `setting_from_a_date_never_backwards` | `valid_from` yesterday refused; tomorrow kept; the value on each date right |
| `setting_upgrade_keeps_the_business_value` | default changed by an upgrade; the business's own value unchanged |
| `a_pack_cannot_define_a_business_setting` | a pack's `business.vat` refused at the plan, naming it |
| `a_pack_cannot_repeat_a_setup_answer` | a pack's `stock.currency`, and `timezone`, refused at the plan, naming the answer each repeats |
| `account_add_values_stock` | flag and cost account set; the flag on a quantity account refused in words |
| `sections_in_plan_order` | a pack with all five in any file order: installed in dependency order |

### 20.4 Breaks

The counter reset by an upgrade; a rate stored on the tax code; a template's unknown field let through; `template.none`
answered with the first template; `from_a_date` not checked; a setting's shape not checked; an upgrade overwriting a
business's value; the link-kind check skipped for a pack's types; the core's type definable by a pack; a document's
number worked out again from the current prefix; the `business.` prefix let through.

### 20.5 Size

Section 7.8 gives the five sections 1.5 days. With the generic layout and `document.render` (about 1 day), settings'
history and the plan's checks of their names (0.5), and the accounts flag (0.25): **about 3.25 days**.

### 20.6 Decided (the draft's questions, answered)

1. **A document type's moves are in its `numbering` entry**, the type's whole definition; no sixth section.
2. **A prefix may change on upgrade**; the counter goes on, and numbers are stored whole, so earlier documents keep
   theirs (a test and a break).
3. **The generic layout and `document.render` are T3's.**
4. **The set-up's answers are not copied**: `business.*` is reserved, and a pack's setting may not repeat an answer
   under another name (two tests, a break).
5. **The tax code's check on a document line is T5a's**, with its first writer (section 12, the follow-ups).
6. **Who may set a setting:** the group `settings`; one setting guarded more by a rule, as M4's rules do.

## 21. Task 5a in detail: a sale

Section 5 gave the documents, decision 0015 (a sale is one document and one event), tax per line, discounts and
payment methods. Task 2a gave the kernel's document steps, task 2b the valuation, task 2c the sales module's shell,
task 3 tax codes, numbering and settings, task 4 locations and back-orders. This task records a sale paid at once:
`sale.record`, and `kernel.record_sale` beneath it. Invoices and payments are 5b's, refunds and exchanges 5c's,
payouts 5d's.

### 21.1 What exists

- **Documents (0055):** `make_document` (totals, `source` and `outside_ref`, taken once per source),
  `write_document_lines` (once, in the document's event, adding up to its total and tax, rule
  `document.lines-add-up`), `link_documents`, numbers in type order. None is granted to the service.
- **Document lines** carry `tax_code`, `tax_rate`, `tax_minor`, `discount_minor` and `order_discount_minor`; nothing
  writes them yet but task 4's documents, which have no tax.
- **Valuation (0059):** `lock_valuations`; an "at cost" money line on a valued account, whose cost the kernel works
  out and writes to the account's cost account (Inventory's is Cost of goods sold).
- **Tax codes (0061):** `kernel.tax_code` (`applies_to` `sale`, `purchase` or `both`; a rate table, or none for no
  tax) and `kernel.tax_rate_on(code, date)`. Numbering's `first_status`, which no `record_*` function reads yet.
- **Locations (0063):** quantity accounts; back-orders are the location's `allow_negative`.
- **The sales module (T2c):** a crate with no command, and its domain pack `sales-1.0.toml`, a shell.

### 21.2 The changes

**Where the code lives** (decision 0018), as task 4:
- **The kernel:** `kernel.record_sale(s jsonb)` in the next free core migration, and `kernel.document.party_id`
  (19.6 item 2): nullable, a foreign key to the party; `make_document` takes `party` and stores its last survivor.
  The same migration lets a setting's code have three parts (`sales.method.cash`; 0061 allowed two).
- **The rules' facts** (`ledger-control::expressions`, and the gate's catalogue, which hands them over): a module
  command's own inputs are facts of its rules (21.2.4), so the sales pack's rule reads a sale's lines.
- **The module** `ledger-mod-sales`: the command `sale.record`, its domain pack filled in place (version stays 1.0:
  never released), the module's version `2` with its `registry_version` test. No table of its own in 5a.
- **The arithmetic is the kernel's.** The module passes what was asked (prices, discounts, codes, payments); the
  kernel works out every share, every tax and every total, so no caller can write a sale whose figures disagree.
  The answer key (`ledger-sim`) works them out on its own, and the world's test compares the two.

#### 21.2.1 The command

| Command | Inputs (gate) | `tql` | Answer |
|---|---|---|---|
| `sale.record` | `location`; `lines` [{`sku`, `quantity`, `unit_price`, `tax_code`, `discount` (optional)}]; `order_discount` (optional); `payments` [{`method`, `amount`}]; `party` (optional); `source` and `outside_ref` (optional, together) | `tql sale record --location LOC-BUGIS --line sku=SHOE-43,quantity=2,unit_price=60.00,tax_code=SR --payment method=cash,amount=120.00` (the long form, as task 4; a list of records takes its name less the `s`) | the document (`S-…`), its status, total and tax; per line its share of the order discount, its tax and its rate; the cost of goods (the event's result); the payments by account |

- **Amounts are decimals of the business's currency** (`60.00`), whole cents only: more places is invalid input,
  naming the field. Quantities are numbers above zero (a return is 5c's `refund.record`).
- **No date.** A sale is recorded now, as task 4's stock commands are. `kernel.record_sale` takes an
  `effective_at` from the orders import only (task 9a: an order's own date, within the open period; the cost is the
  average of the moment of recording).
- **No account is an input.** The accounts come from settings (task 3): the sales pack's `sales.sales_account`,
  `sales.customers_boundary` and one setting per payment method, `sales.method.<method>` (shape `account`); the
  country pack's `tax.output_account` and `tax.rounding` (`line` or `document`). A method with no setting is invalid,
  naming it and the methods the business has. `tax.rounding` has no default: while it is unset a sale with a taxed
  line is refused, `tax.rounding-unset`, naming the setting (as 19.6 item 4: Singapore's value comes in task 7a, from
  IRAS's own words, cited). The settings are read as of the day the sale is recorded; the tax rate as of the sale's
  own day (they differ only for an imported order's date).
- **The state token's reads:** the location's balances, by variant. (The customers boundary is a setting, read in
  the transaction, and takes any quantity: what it holds never changes a sale.)
- **Permissions:** `sale.record` is `group:sales`; staff at their own shop (scope by the location's unit).

#### 21.2.2 The arithmetic (exact)

All in minor units (cents). "Rounded" is half up (half away from zero: every amount here is above zero), as the
answer key's book rounds. Prices include tax (Singapore shows consumers prices with GST); tax-exclusive prices come
with invoices (5b, SGP-003).

1. **A line's value:** `gross = quantity × unit_price`, rounded to the cent; `net = gross − discount`. A discount above
   its line's gross is invalid input, naming the line.
2. **The order discount** is spread over the lines by their `net`. Each line but the last gets
   `order_discount × net ÷ Σ net`, rounded; the last gets what is left (SAL-010). If that leaves the last below zero or
   above its own `net` (only when the discount is nearly the whole order), the cents it can't take go to, or come from,
   the lines before it, from the first, each kept between zero and its own `net`. A line's `total = net − share`. An
   order discount above `Σ net` is invalid input.
3. **Tax, per line** (`tax.rounding` = `line`): `tax = total × r ÷ (100 + r)`, rounded, where `r` is
   `kernel.tax_rate_on(code, the sale's date)`. **Per document** (`document`): for each tax code, the tax of the sum of
   its lines' totals, rounded, then spread back over those lines by total as in step 2 (remainder on the last of them),
   so the lines still carry their tax and add up.
4. **A code with no rate table** (exempt, out of scope) gives tax 0 and `tax_rate` null; a zero-rated code gives tax 0
   and `tax_rate` 0. Neither writes a tax line.
5. **The document:** `total = Σ line totals`, `tax = Σ line tax`. The payments must equal the total, or the sale is
   refused, `sale.payments`, naming the total, the payments and the difference: an overpayment too (change is not
   recorded; what was paid is what was kept). A sale whose total is zero is refused, `sale.zero` (a give-away is a
   stock adjustment). A line at 0.00 inside a paid sale is taken: its stock leaves, its cost goes to cost of goods.

**The worked sale** (SAL-002): 2 × 60.00, `SR` at 9 %: total 12000, tax `12000 × 9 ÷ 109 = 990.8` → 991, sales 11009.
**SAL-010:** three lines of 10.00, an order discount of 10.00: shares 333, 333, 334; totals 667, 667, 666.

#### 21.2.3 The kernel: `kernel.record_sale(s jsonb)`

Not granted to the service: the sales module's function (`mod_sales.record`, the owner's, security definer) calls
it, as task 4's `record_stock`, so no sale is written past the gate. Its checks first, then, in the lock order (section 4.4):

```mermaid
sequenceDiagram
  participant G as Gate (rules, scope)
  participant M as Sales module
  participant K as kernel.record_sale
  participant V as Valuation
  participant D as Documents
  participant E as Entries
  G->>M: sale.record (held if over the limit)
  M->>K: what was asked (no account, no amount worked out)
  K->>K: checks; shares, tax and totals
  K->>V: 1. lock_valuations (variants sold)
  K->>D: 2. make_document S- (first status, party, totals)
  K->>D: 3. write_document_lines
  K->>E: 4. quantity entry (location to customers)
  K->>E: 5. money entry (payments, sales, tax, at cost)
  K->>K: 6. lines agree with the money entry
  K->>E: 7. append_event (cost in the result)
```


1. **Lock the valuations** of the variants sold, by id (`lock_valuations`).
2. **Take the number:** `make_document` for `sale` (the sales pack's `S-` numbering), its status the numbering's
   `first_status` (task 3's open item), its unit the location's, its `party` the survivor of the one named, its total,
   tax, currency, `source` and `outside_ref`.
3. **Write the lines** (`write_document_lines`): per line the SKU, quantity, unit price, total, tax code, rate, tax,
   discount and order discount share. They add up to the document (task 2a's rule).
4. **The quantity entry** under the document: per line, the location to `sales.customers_boundary`, the variant and
   quantity. The location's `allow_negative` decides a back-order (task 4); without it, `account.no-negative` names the
   location, the SKU, what it holds and what was asked.
5. **The money entry** under the document: one line per payment account (two payments of one method are summed
   into one line), `sales.sales_account` credited `total − tax`, `tax.output_account` credited the tax (when above
   zero), and per line an "at cost" line on the inventory account that values the variant; the kernel writes its cost
   to the cost account (T2b).
6. **The kernel's own check** (SAL-010): the lines' totals equal the money entry's payment lines, and their tax equals
   its tax line, or `sale.lines-agree`, naming both sums. (Step 5 is written from the lines, so the check guards the
   code itself; it has its own test, which calls the function with lines that don't agree.)
7. `append_event`: the result names the cost of goods per line.

**Its refusals** (beyond those of the functions it calls): `sale.tax-code` (a code the business doesn't have, naming
it and the business's codes: task 3's check, left to its first writer), `sale.tax-code-side` (a code that applies to
purchases only), `sale.payments`, `sale.zero`, `tax.rounding-unset`, `sale.lines-agree`; invalid input for an unknown
SKU or a closed variant, a quantity at or below zero, a price below zero, a discount above its line, an order discount
above the order, a party that doesn't exist, more places than cents.

#### 21.2.4 The discount limit (SAL-009)

A **rule in the sales pack**, as task 4's `stock-needs-approval`: code `sale-discount-limit`, applies to
`command:sale.record`, effect `approval`, roles `staff`. Its condition, in the M5 language over the command's lines.
A module command's facts are the core's (`command`, `date`, `unit`, `actor`) and its own inputs, typed from their
specs (decimals and whole numbers as numbers, codes and texts as text, a flag as true or false, records as records
of their fields); an optional input not given is 0, "" or false, and an input named as a core fact keeps the core's
meaning. A core command's facts are unchanged.

```
lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20)
  || order_discount * 100 > lines.sum(l, l.quantity * l.unit_price - l.discount) * 20
```

Over 20 % is held (exit 3), at 20 % is not. The owner and a manager are not held (the rule names staff). A business
changes the bound or the roles as for any rule.

#### 21.2.5 The sales pack (its domain pack)

- Document type `sale`, numbering `S-` from 000001, first status `posted`; moves `posted → reversed`.
- Settings `sales.sales_account`, `sales.customers_boundary`, `sales.method.cash`, `sales.method.card`,
  `sales.method.bank` (shape `account`, no defaults: the country pack or the business sets them; `sales.method.paynow`
  is the Singapore pack's, task 7a).
- The rule `sale-discount-limit`. Permissions: `group:sales` for staff (scope `unit`).
- Until task 7a, the tests install a reference country pack with the accounts, the GST rate table (8 % to 2023-12-31,
  9 % from 2024-01-01 for the world; rows around today for the rate test), the codes `SR` (sale, GST table), `ZR`
  (sale, a table at 0), `ES` (sale, no table), `TX` (purchase), and `tax.output_account` and `tax.rounding`.

### 21.3 What it must do (the task's tests)

The base is the tests draft written for this design (about sixty tests over the cases, tax and rounding, payments,
codes and lines, stock, the customer and the document, concurrency, and the service). Level 1 in process
(`crates/ledgerd/tests/sales.rs`, with the sales and stock modules), unless marked. The ones that fix this design's
choices:

| Test | Expected |
|---|---|
| `sal_001_a_sale_of_two_variants` | One `S-` document, two lines, two entries under it, one event; stock and money as worked out |
| `sal_002_the_worked_sale` | Cash +120.00; Sales −110.09; GST output −9.91; the line's code `SR`, rate 9, tax 991; cost of goods 2 × the average |
| `sal_009_a_discount_over_the_limit_is_held` | Staff, 25 % off a line: held, exit 3, nothing written; approved by a manager: posted |
| `sal_009_at_the_limit_is_not_held`, `…_the_owner_is_not_held`, `…_an_order_discount_over_the_limit` | 20 %: posted; the owner at 25 %: posted; an order discount of 25 %: held |
| `sal_010_an_order_discount_over_three_lines` | Shares 333, 333, 334; the lines' tax adds up to the document's |
| `sal_010_the_spread_is_by_value`, `sal_010_nearly_the_whole_order` | Shares 100, 200, 700; a discount of the whole order but a cent: every line between zero and its value, the sum exact |
| `sal_011_part_cash_part_card` | Two money lines, cash +40.00 and card +60.00, under one document |
| `tax_per_line_inclusive_by_line`, `tax_per_document_inclusive` | Three lines of 1.28 `SR`: 11, 11, 11 by line; by document 32 on the total, spread 11, 11, 10 |
| `zero_rated_and_exempt` | Tax 0 each; rate 0 for `ZR`, null for `ES`; no tax line |
| `the_rate_on_the_sale_s_date` | Rate rows 8 % to yesterday, 9 % from today, 10 % from tomorrow: the sale takes 9 % |
| `tax_rounding_unset_refuses` | A taxed line while `tax.rounding` has no value: `tax.rounding-unset`, naming it |
| `payments_short_or_over` | Refused `sale.payments` naming the total, the payments and the difference; nothing written |
| `an_unknown_method`, `an_unknown_tax_code`, `a_purchase_code_on_a_sale` | Invalid naming the method and the business's methods; `sale.tax-code`; `sale.tax-code-side` |
| `a_zero_sale_is_refused`, `a_free_line_in_a_paid_sale` | `sale.zero`; the free line's stock leaves, its cost to cost of goods, no sales line for it |
| `back_orders_off_refuses_beyond_on_hand`, `back_orders_on_sells_below_zero` | `account.no-negative` naming the location; below zero at the last cost (STK-014's sale half) |
| `sold_at_the_average_of_the_moment` | 10 at 20.00, 10 at 26.00, 4 sold: cost 92.00 (STK-001) |
| `a_merged_customer_is_the_survivor`, `a_walk_in_sale_has_no_party` | `party_id` the survivor; null |
| `the_first_status_from_the_numbering` | A numbering whose first status isn't `posted`: the document starts there |
| `the_same_order_twice`, `numbers_without_gaps`, `the_sale_is_one_event` | `document.outside-ref-taken`; a refused sale takes no number; a fault between the entries leaves nothing |
| `the_lines_must_agree` (level 1, the kernel) | `record_sale` called with lines whose tax doesn't match its tax line: `sale.lines-agree` |
| `two_sales_of_the_last_pair`, `a_sale_and_a_receipt_in_opposite_orders` | Two connections, 200 rounds: one passes, one refused; no deadlock |
| `tql_records_a_sale` (level 2) | `tql sale record …` exits 0 with `S-000001` |
| `the_world_s_first_day` (level 2) | `shop-small` day 1 with its sales: every sale posted; GST output and cost of goods equal the key; stock on hand by task 4's report equals the key's, every location and SKU (task 4 tested that report on its own receipts only) |

### 21.4 Breaks

The tests draft's breaks, among them: the order discount all on the first line, or its remainder there; the spread by
count, not value; tax worked out exclusive; per line where the setting says per document (and back); the document's
tax not spread back; the kernel's agreement check removed; the rate read today instead of on the sale's date; the
payments' total not checked; two methods on one account; an unknown method falling back to cash; the tax code not
checked against the business's; the discount rule left out, or reading the line discount only; `party_id` the
duplicate; the location's back-order flag ignored; the cost at the last cost, not the average; the two entries in two
transactions; the outside reference left out; the sale landing in the actor's unit, not the location's;
`first_status` ignored; the valuations locked after the counter.

### 21.5 Size

Five to six days: the kernel function and its arithmetic (two), the module's command and pack (one), the tests and
breaks (two), the world's sales and the report (one).

### 21.6 Decided (while writing)

1. **No date on `sale.record`;** the import's date only, through `kernel.record_sale` (task 9a).
2. **Half up**, for tax and spreads; the level (`line` or `document`) is the country pack's setting, with no default.
3. **An overpayment is refused;** change is not recorded.
4. **Discounts are amounts;** the rule works out the percent.
5. **Prices include tax;** exclusive prices come with invoices (5b, SGP-003).
6. **Cash rounding to five cents** (SGP-009) is task 7a's.
7. **A line at 0.00 is taken; a sale of 0.00 is refused.**
8. **The arithmetic is the kernel's;** the answer key checks it from outside.
9. **A module command's inputs are facts of its rules** (21.2.4), typed from its input specs; the core names no
   module's command.

## 22. Task 5b in detail: invoices, payments and quotes

Section 5.1 gave the documents and the invoice's moves; section 21 the sale, its arithmetic and its kernel function.
This task sells on credit: `invoice.issue`, `payment.record`, `payment.reverse`, `invoice.void`, `quote.create` and
`quote.accept`, and prices given before tax on invoices and quotes. Refunds and credit notes are 5c's.

### 22.1 What exists

- **The sale (section 21, 0064):** `kernel.record_sale`, its arithmetic (the spread, tax per line or per document, half
  up), the agreement check, `document.party_id`, the sales module's command and pack, a module command's inputs as
  facts of its rules.
- **Who owes (M2):** a receivable is a money account whose lines carry the party; the balance by party is what each
  owes.
- **Reversal (M2 task 6):** `event.reverse` writes the opposite of an event's entries and moves its document to
  `reversed`. It knows nothing of links.
- **Moves by the kernel (0055):** `move_document`, for a move a pack's workflow marks `by_kernel`.

### 22.2 The changes

**Where the code lives:**
- **The kernel**, in the next free core migration:
  - `kernel.sale_lines(lines, inclusive, rounding, day)`: section 21.2.2's arithmetic, taken out of `record_sale`
    so both functions use it, with prices before tax added (22.2.2). `record_sale` keeps its behaviour exactly; task
    5a's 39 breaks are run again as the proof.
  - `kernel.record_invoice(i jsonb)`, `kernel.record_payment(p jsonb)` and `kernel.record_quote(q jsonb)`, called only
    by the sales module, as `record_sale` is.
  - The reversal step of `reverse_event`, factored into a kernel function that `reverse_event`, `payment.reverse` and
    `invoice.void` all use, so an undo is always the exact opposite of what was written, never worked out again.
  - Two refusals in `reverse_event` (22.2.5).
- **The module:** its six commands; its tables `mod_sales.invoice` (document, `due_on`, `prices_include_tax`) and
  `mod_sales.quote` (document, `valid_until`, `prices_include_tax`) by its migration `0003`; its pack (document types,
  numbering, workflow, settings, rules). The module works out an invoice's due day before the kernel's call and keeps
  it after; the kernel knows nothing of due days. The kernel's agreement check `sale_lines_agree` serves the invoice
  too, given what is owed in place of the payments (its words name both).

#### 22.2.1 The commands

| Command | Inputs (gate) | Answer |
|---|---|---|
| `invoice.issue` | `party` (required); `location`; `lines` and `order_discount` as a sale's; `prices_include_tax` (default true); `due_on` (optional) | the invoice (`I-…`, `issued`), its total, tax, what is owed, `due_on`; per line as a sale's |
| `payment.record` | `invoice`, `method`, `amount` | the payment (`P-…`), what is still owed, the invoice's new status |
| `payment.reverse` | `payment` | the payment (`reversed`), what is owed again, the invoice's status |
| `invoice.void` | `invoice` | the invoice (`voided`), the stock returned |
| `quote.create` | `lines`, `order_discount`, `prices_include_tax`; `party` (optional); `valid_until` (required, today or later); `location` (optional: the shop that offers it, the quote's unit; none, the root's) | the quote (`Q-…`, `open`), its total and tax at today's rate |
| `quote.accept` | `quote`; `as` (`sale` or `invoice`); `location`; for a sale `payments`, for an invoice `party` (if the quote has none) and `due_on` | the sale or invoice made, linked `from_quote` |

- **An invoice needs a party** (who owes). A merged duplicate gives its last survivor. A redacted party is refused for
  a new invoice (`invoice.party-redacted`: nobody to send it to); a payment, a reversal or a void of an invoice issued
  before the erasure is taken.
- **A payment pays one invoice**, by one method (`sales.method.<method>`, as a sale's). What is owed is the invoice's
  total less its payments still `posted`. More than that is refused, `payment.over`, naming the invoice, what is
  owed, the amount and the difference. A payment of an invoice that is `paid` or `voided` is refused,
  `payment.invoice-not-open`, naming its status. Payments across several invoices are later.
- **`due_on`** is on or after the invoice's day. Without it, the setting `sales.invoice_terms_days` (no default) gives
  the day plus the terms; with neither, the invoice has no due day. No overdue status, aging or reminder in 5b.
- **A quote** touches no stock and writes no entry. It is accepted while `open` and on or before `valid_until`;
  after, `quote.expired`, naming the date; a second acceptance, `quote.not-open`, naming the document already made.
  **No job expires quotes:** the record stays `open`, and a read shows `expired` when `valid_until` is past.
  **The quote's prices hold; the tax is worked out on the day of acceptance** (the document made is dated then, and
  tax is due at the rate of that day).
- **A quote with prices before tax, accepted as a sale,** is taken: `kernel.record_sale` takes `prices_include_tax`
  from `quote.accept` only (`sale.record` has no such input, so a sale entered stays inclusive); the sale's total
  includes the tax worked out on the day, and its payments must equal it.
- **A quote's unit:** the gate checks where a command lands before the rules hold it, so a quote names the shop that
  offers it (`location`) for staff to reach it; without one it lands in the root unit.
- **An invoice of 0.00** is refused, `invoice.zero` (it would be issued owing nothing). A quote of 0.00 is taken.
- **The discount limit** (21.2.4) applies to `invoice.issue` and `quote.create` too, by two rules of the same
  condition, `invoice-discount-limit` and `quote-discount-limit` (a rule applies to one command). `quote.accept` is not checked
  again: the quote's discount was judged when it was made.

#### 22.2.2 Prices before tax

`prices_include_tax = false` (invoices and quotes only; a sale stays inclusive). Section 21.2.2's steps 1 and 2 are
unchanged (gross, net, the order discount's spread). Then, with `line_net = net − share`:
- **Per line:** `tax = line_net × r ÷ 100`, rounded half up; `total = line_net + tax`.
- **Per document:** for each code, the tax of the sum of its lines' `line_net`, rounded, spread back over those lines
  by `line_net` (remainder on the last), each line's `total = line_net + tax`.

**SGP-003** (three lines of 3.84 `SR`, before tax, 9 %): by line, tax 35 + 35 + 35 = 1.05, total 12.57; by
document, `1152 × 9 ÷ 100 = 103.68` → 1.04, spread 35, 35, 34, total 12.56. The document's total always includes
the tax, so a template's `total_with_tax` is the document's total either way.

#### 22.2.3 The entries

```mermaid
stateDiagram-v2
  [*] --> issued: invoice.issue
  issued --> part_paid: payment.record (less than owed)
  issued --> paid: payment.record (all of it)
  part_paid --> paid: payment.record (the rest)
  paid --> part_paid: payment.reverse
  paid --> issued: payment.reverse (the only payment)
  part_paid --> issued: payment.reverse
  issued --> voided: invoice.void (nothing posted paid)
  voided --> [*]
```

- **`invoice.issue`:** as a sale's (21.2.3), but the money entry's debit is one line on `sales.receivable_account`
  for the total, carrying the party, instead of the payment lines. The quantity entry and the cost are a sale's.
- **`payment.record`:** a `P-` document linked `payment_for` the invoice; the method's account debited, the receivable
  credited under the invoice's party. The invoice moves by the kernel: `issued → part_paid` or `→ paid`,
  `part_paid → paid`.
- **`payment.reverse`:** the payment's entries reversed exactly (the factored step), `P-` moved to `reversed`, the
  invoice moved back (`paid → part_paid`, `paid → issued`, `part_paid → issued`), one event.
- **`invoice.void`:** only while no payment of it is `posted` (a payment made and then reversed allows it). The
  invoice's entries are reversed exactly: the stock returns at the cost written, and sales, tax and receivable as
  written, never worked out again, so the void keeps the invoice's own rounding even if the setting has changed since.
  The invoice moves `issued → voided`. With a payment it is refused, exit 2, `invoice.void-paid`, naming what was
  paid: refund it instead (SAL-013).
- **`quote.accept`:** `record_sale` or `record_invoice` with the quote's lines, prices and discount; the link
  `from_quote`; the quote moved `open → accepted`; one event.

**SAL-007's figures** (1 × 500.00 `SR`, inclusive, 9 %, at an average cost of 20.00): issued, receivable +500.00 for
the party, sales −458.72, output tax −41.28, cost of goods +20.00, inventory −20.00; paid 200.00 (`part_paid`, owed
300.00), then 300.00 (`paid`, owed 0); two `P-` documents linked `payment_for` it.

#### 22.2.4 The lock order of a payment

The invoice's row is locked (`for update`) and what is owed read under it **before** the `P-` counter: a step 0 for an
existing document named by the command, as task 4's step 0 for a module's rows. Two payments of 300.00 on 500.00 owed
can't both pass, and a refused over-payment never waits on the counter. A void locks the same row.
Today the business's write lock already serialises two payments; the row lock keeps this true if that lock is ever
narrowed (per unit, per document type).

#### 22.2.5 Two refusals in `reverse_event`

- **`event.reverse-linked`:** an event whose document has a link, from or to, of any kind, is not reversed by
  `event.reverse`, naming the document and the link: undo it with its own command. The core names no kind, so this
  holds for 5c's refunds too. Task 4's linked documents (an arrival, a count's adjustment, a loss in transit) are undone
  by a new opposite document from now on; a receipt, which has no link, is still reversed as before.
- **`event.reverse-by-command`:** a document whose type's workflow has no move to `reversed` (an invoice) is refused
  before anything is written, naming the type, instead of failing halfway in `move_document`.

#### 22.2.6 The sales pack

- Document types `invoice` (`I-`, first `issued`), `payment` (`P-`, first `posted`), `quote` (`Q-`, first `open`);
  moves as 22.2.3 (by the kernel), `quote` `open → accepted`; payment `posted → reversed`.
- Link kinds `payment_for` (payment → invoice), `from_quote` (sale or invoice → quote).
- Settings `sales.receivable_account`, `sales.invoice_terms_days` (no defaults).
- The template fields task 3 left without a source, given by `document.render`: `customer` (the party's name on the
  document's day, shown to a session that holds the personal class, its read logged),
  `customer_uen` (the party field `uen` of that version: the Singapore pack defines it, task 7a), `business_gst_no`
  (the setting `tax.registration_no`, task 7a). `due_on` and `prices_include_tax` on a template are task 7b's: they
  are the module's table, which the core does not name, so they wait for a seam hook ("a module adds facts to a
  document's render"), a follow-up.
- The rules' lines carry a trailing comment naming their rule, so each line is one of its own (a break names one).

### 22.3 What it must do (the task's tests)

The base is the tests draft written for this design (invoices, payments, undoing a payment, quotes, the service).
Level 1 in process (`crates/ledgerd/tests/invoices.rs`), unless marked. The ones that fix this design's choices:

| Test | Expected |
|---|---|
| `sal_007_paid_in_two` | Issued, part paid, paid; two `P-` linked `payment_for`; the figures of 22.2.3 |
| `sal_013_a_paid_invoice_is_not_voided` | Exit 2, `invoice.void-paid`, naming 200.00; nothing written |
| `a_void_reverses_exactly` | Every line of the invoice negated, the stock back at the cost written; `voided`; owed 0 |
| `a_void_keeps_its_own_rounding` | The setting changed after issue: the void's tax is the invoice's, not worked out again |
| `a_payment_over_what_is_owed` | `payment.over`, naming owed 300.00, asked 300.01, over by 0.01 |
| `a_payment_of_a_paid_invoice` | `payment.invoice-not-open`, naming `paid` |
| `two_payments_at_once` | Two connections, 300.00 each on 500.00 owed, 200 rounds: one passes; no deadlock |
| `a_payment_reversed` | Owed again; the invoice back a step; the money lines the opposite of the payment's |
| `event_reverse_of_a_linked_document` | `event.reverse-linked`, naming the link; nothing written |
| `event_reverse_of_an_invoice` | `event.reverse-by-command`, naming `invoice`; nothing written |
| `sgp_003_before_tax_by_line_and_by_document` | 1.05 and 12.57; 1.04 and 12.56 |
| `an_invoice_needs_a_party`, `…_a_redacted_party`, `…_a_merged_party` | Invalid; `invoice.party-redacted`; the survivor |
| `due_on_from_the_terms`, `due_on_before_the_day` | Day + terms; invalid naming both dates |
| `a_quote_accepted_as_a_sale`, `…_as_an_invoice` | One event; `from_quote`; the quote `accepted` |
| `a_quote_s_prices_hold_its_tax_moves` | A rate row from today added after the quote: inclusive total unchanged, tax at the new rate; exclusive total recomputed |
| `a_quote_after_valid_until`, `a_quote_accepted_twice` | `quote.expired` naming the date (on the day: taken); `quote.not-open` naming the document |
| `the_discount_limit_on_an_invoice_and_a_quote` | Staff over 20 %: held on both; `quote.accept` not held |
| `record_sale_unchanged` | Task 5a's tests pass as they are; its 39 breaks, re-anchored to `sale_lines`, all caught |
| `tql_invoice_and_payment` (level 2) | `tql invoice issue …`, `tql payment record …` exit 0 |

### 22.4 Breaks

The tests draft's breaks, among them: the over-payment check removed; the invoice's row locked after the counter (two
payments both pass); the invoice not moved back when a payment is reversed; a void that recomputes tax instead of
negating it; a void allowed with a payment; the link check in `reverse_event` removed; prices before tax worked out as
inclusive; the per-document tax of an exclusive invoice not spread back; the quote's prices taken from today; the
quote's tax taken from its own day; an expired quote accepted; the discount rule not applied to invoices; a redacted
party taken for a new invoice.

### 22.5 Size

Five to six days: the factored arithmetic and reversal with task 5a's breaks run again (one and a half), invoices and
payments (two), quotes (one), tests and breaks (one and a half).

### 22.6 Decided (the questions of the draft, answered)

1. **An invoice needs a party;** a redacted one is refused for a new invoice only.
2. **One invoice per payment;** an over-payment refused; the invoice locked before the counter.
3. **A linked document is undone by its own command;** `event.reverse` refuses it, and refuses a type with no
   `reversed` move.
4. **A void is the exact opposite of the invoice**, through the same reversal step.
5. **No job expires quotes;** a read shows it, and acceptance refuses it.
6. **`due_on` now, aging later** (M9); terms from a setting.
7. **The template's missing fields have sources** (party, party field, setting, the module's table).
8. **Prices before tax on invoices and quotes only.**
9. **Lines with no stock** (a delivery fee, a service) are not in 5b; they come before task 9a, whose orders carry
   shipping (a follow-up).

## 23. Task 5c in detail: refunds and exchanges

Section 5.1 gave the refund document; section 21 the sale; section 22 the invoice and the factored reversal. This task
gives goods and money back: `refund.record`, `exchange.record` and `refund.reverse`, a credit note on an invoice, the
staff's refund limit, and the back-dated sale the world plants beside them (SIM-011).

### 23.1 What exists

- **The sale and the invoice** (0064, 0065): their lines' written figures (total, tax, discount, order-discount share),
  `sale_lines`, `reverse_entries`, `document.party_id`, the link kinds, the module's tables.
- **The restock way** (16, 0059): a valued money line with the sale's own cost, units above zero and
  `"restock": true`. It is not a receipt, so the last receipt's cost stays a supplier's price.
- **The world** already writes `refund.record` and `exchange.record`. It names the sale by its index, which the world
  turns into the key of the sale's command, as it does for holds and counts. It refunds at the sale line's own tax and
  cost, and plants a refund over the staff's limit (`refund-limit`, S$150.00), an exchange to a dearer size, and a
  back-dated sale (`sale-back-dated`).
- **`event.reverse` refuses a linked document** (22.2.5): a refunded sale is undone by refunding the rest.

### 23.2 The changes

**Where the code lives:** the kernel's next free migration (`record_refund`, `record_exchange`, `reverse_refund`, the
line cost column and its backfill); the sales module's commands, its migration `0004`, its pack (numberings `R-`,
link kinds `refund_of` and `exchange_of`, the status `credited`, the rules `refund-limit` and `sale-back-dated`);
the replay's records for the two commands' short lines.

#### 23.2.1 The commands

| Command | Inputs (gate) | Answer |
|---|---|---|
| `refund.record` | `of` (a sale or an invoice, by number or by its command's key); `lines` [{`sku`, `quantity`, `unit_price`?, `tax_code`?, `line`?}]; `restock` (required, true or false); `location` (optional); `payments` [{`method`, `amount`}] (left out for a credit note settling only what is owed); `effective_at` (optional) | the refund (`R-…`), per line what is given back, what is left of the document |
| `exchange.record` | `of` (a sale: an invoice is refused, invalid); `returns` [{`sku`, `quantity`, `line`?}]; `lines` as `sale.record`'s; `location` (optional); `payments`, a list of exactly one {`method`, `amount`} (signed); `effective_at` (optional) | the refund and the sale made, the difference |
| `refund.reverse` | `refund` | the refund (`reversed`), what is left again |
| `sale.record` (changed) | `effective_at` (optional): a back-dated sale | as before; held when back-dated by staff |

- **`payments` of an exchange is a list of one**, not a single record: the gate's record lists are what `tql` and the
  replay already write (a repeated `--pay`), and more than one is invalid. `effective_at` on a refund or an exchange
  dates it as `sale.record`'s (never in the future); the world gives each of the three its time.
- **A refund goes by lines** of the document it names. A line is found by its SKU, or by `line` when the document has
  that SKU twice (else invalid, naming the line numbers). A `unit_price` or `tax_code` given must equal the line's,
  else `refund.line-differs`, naming both: a wrong line is caught, and the world sends them. A refund with no lines
  is invalid: goodwill credits and price adjustments are later.
- **Each line is given back at its own written figures**, never worked out again (no rate or setting read): the tax of
  the sale's day stays the tax given back after a rate change. **Part of a line rounds cumulatively:** for a figure
  F of a line of Q units, with r units already refunded by posted refunds and q now,
  `round(F × (r + q) ÷ Q) − (what posted refunds gave back of F)`, half away from zero (`round`). All units refunded give back exactly F,
  whatever the steps, and a reversed refund in the middle leaves it exact.
- **What is left:** per line, its units less those of posted refunds and exchange returns; per document, its total
  less theirs. More is refused, `refund.over`, naming the document, the line, the units and the money left (SAL-006).
  The document's row is locked and what is left read under it before the valuations and the counter (a step 0, as
  22.2.4).
- **`restock`:** when true, the goods return to the line's own location (or `location`, within the actor's reach) at
  the cost the line took; when false (SIM-019, damaged or kept), no stock moves and the cost stays in cost of goods.
- **The payments** may use any of the business's methods: a cash refund of a card sale is recorded as it happened.
  They must equal what is paid back, else `refund.payments`, naming both and the difference.
- **The sale or invoice named must be open:** a reversed sale or a voided invoice is refused, `refund.of-not-open`;
  an `R-` is refused too (a refund is undone by `refund.reverse`).

#### 23.2.2 The line's cost

`kernel.document_line.cost_minor` (nullable) is written by `record_sale` and `record_invoice` from now on, from the
money entry's valued lines: the document's lines are written after the money entry, not before it. A refund's line
carries `of_line_no`, the line of the document it gives back, so what is left is read per line. The
migration backfills it from each older sale's at-cost valued lines, in line order, where the variant and the units
match. A line left without one is refused at refund (invalid, naming the sale: its line costs can't be read). No
positional reading at run time.

#### 23.2.3 The entries

- **A refund of a sale:** an `R-` linked `refund_of` the sale. Money: the methods credited, sales and output tax
  debited by the lines' figures. Restocked: the quantity entry `customers → location`, valuations locked first (4.4
  step 1), Inventory debited at the line's cost by the restock way, cost of goods credited.
- **A credit note (a refund of an invoice):** the same, but the total goes first to what is still owed (the
  receivable credited under the invoice's party, up to what is owed); only the rest is paid back by `payments`. What
  is owed becomes the total less posted payments and the receivable part of posted refunds. When every line is refunded
  in full the invoice moves by the kernel to **`credited`**, which takes no payment. While an invoice has a posted
  refund, `invoice.void` is refused (`invoice.void-refunded`) and so is `payment.reverse` of its payments
  (`payment.reverse-refunded`, naming the refund): money paid back can't become owed twice.
- **An exchange:** one event, numbers in type order, `R-` (`refund_of` the sale) then `S-` (`exchange_of` the sale);
  four entries. The returns are always restocked at their lines' figures and cost; the new lines are a sale's, at
  today's price and rate. The valuations of returned and new variants are locked in one call. The payment is the
  difference: above zero the customer pays, below zero the shop pays back, zero names a method with 0.00. Another
  amount is refused, `exchange.payments`, naming both totals and the difference. A fault between the two documents
  leaves nothing written and no number taken (SAL-004).
- **`refund.reverse`:** the refund's entries reversed exactly through `reverse_entries` (restocked goods taken out at
  the cost written), `R-` moved to `reversed`, what is left grows back, a credited invoice moves back by what is owed.
  An exchange's `R-` reverses the whole event. It is refused while the exchange's `S-` has a posted refund of its own.

```mermaid
sequenceDiagram
  participant G as gate
  participant M as sales module
  participant K as kernel
  G->>G: business write lock
  G->>M: exchange.record (of, returns, lines, payment)
  M->>K: record_exchange
  K->>K: 0. the sale's row, for update; what is left read
  K->>K: 1. valuations of returned and new variants, one call, by id
  K->>K: 2. counters in type order: R- then S-
  K->>K: R-: refund_of, money + restock entries at the lines' figures and cost
  K->>K: S-: exchange_of, quantity + money entries as a sale
  K->>K: the difference equals the payment, else exchange.payments
  K-->>M: one event: R-, S-
```

**SAL-003's figures** (S-000001: SHOE-43 1 × 60.00 and BAG-1 1 × 40.00, cash, 9 % included, SHOE-43 at an average of
23.00; SHOE-43 refunded, restocked): R-000001 linked `refund_of` S-000001; cash −60.00, sales +55.05, output tax
+4.95, Inventory +23.00 valuing SHOE-43 × 1, cost of goods −23.00; LOC-BUGIS +1. Left on S-000001: 40.00.
**STK-003:** sold 2 at 23.00, then 10 received at 30.00 (average 25.50); one refunded: Inventory +23.00, not 25.50.
**SIM-012:** SHOE-43 at 60.00 exchanged for SHOE-44 at 65.00, payment cash 5.00: the R- gives back 60.00 and 23.00 of
cost, the S- takes 65.00 (tax 5.37) and 26.00 of cost; cash +5.00 net; R- numbered before S-.

#### 23.2.4 The rules

- **`refund-limit`** (SIM-013): applies to `refund.record`, approval, roles staff, condition the money going out
  above S$150.00 (`payments.sum(p, p.amount) > 150.00`). The value is the world's; a business changes it as any rule.
  A credit note to the receivable alone pays nobody and is not held. Exchanges: no rule in v1.
- **`sale-back-dated`** (SIM-011): `sale.record` takes `effective_at`, a moment within the open period, not in the
  future. Every rule has a core fact `today`, the business's day, beside `date` (the command's own day: from
  `effective_at` when given, else today). The rule holds staff's sales with `date < today`. A held sale is posted, when approved, with its own date: the tax at the
  rate of that day, the cost the average of the moment of posting (as 21's import note).

**The world:** `shop-small` changes the GST rate in the country pack's table `gst` (key `band:standard`), not in a
table of its own, so its sales through the service take the rate it set. The replay writes `--effective-at` with the
world's time for `sale.record`, `refund.record` and `exchange.record`, unless the command gives its own (the
back-dated sale). In the level-2 test each `# expect: held by` step runs with a staff credential and the rest as the
owner.

### 23.3 What it must do (the task's tests)

The base is the tests draft written for this design (refunds, credit notes, exchanges, undoing, the rules, the world).
Level 1 in process (`crates/ledgerd/tests/refunds.rs`), unless marked. The ones that fix this design's choices:

| Test | Expected |
|---|---|
| `sal_003_one_line_refunded_restocked` | The figures of 23.2.3; `refund_of`; 40.00 left |
| `stk_003_the_sale_s_cost_comes_back` | Inventory +23.00, not 25.50; the last receipt's cost stays 30.00 |
| `sal_006_more_than_is_left` | 80.00 refunded, then 30.00: `refund.over` naming 20.00 left; nothing written |
| `part_of_a_line_rounds_cumulatively` | 1 + 1 + 1 of a 10.00 line: 3.33, 3.34, 3.33; 2 then 1: 6.67, 3.33 |
| `the_tax_given_back_is_the_sale_s` | A 10 % row added after a 9 % sale: the refund gives back 4.95 |
| `a_refund_without_restock` | Money only; stock and valuation unchanged (SIM-019) |
| `a_refund_line_that_differs` | `refund.line-differs` naming both prices; both codes |
| `a_credit_note_first_settles_what_is_owed` | Receivable credited up to what is owed; the rest paid back; `credited` when whole |
| `sgp_003_credit_notes_by_their_invoice_s_rounding` | 12.56 / 1.04 and 12.57 / 1.05, after the setting is switched |
| `a_refunded_invoice_is_not_voided`, `…_payment_not_reversed` | The two refusals, naming the refund |
| `sim_012_an_exchange_to_a_dearer_size` | One event; R- then S-; cash +5.00 net; both stocks right |
| `an_exchange_paying_back`, `…_at_the_same_price` | Payment −5.00; 0.00 |
| `sal_004_a_fault_between_the_two_documents` | Nothing written; the next refund is R-000001 |
| `sal_008_exchanges_and_a_sale_at_once` | Two connections, 200 rounds: no deadlock, numbers without gaps per type |
| `a_refund_reversed`, `an_exchange_reversed_whole` | What is left grows back; both documents `reversed` |
| `a_refund_named_by_its_sale_s_key` | `of` = the sale command's key: taken |
| `sim_013_a_refund_over_the_limit` | 150.00 not held; 150.01 held (exit 3); the owner not held |
| `sim_011_a_back_dated_sale` | Staff: held with its date; approved: posted on that day at that day's rate |
| `the_line_cost_backfilled` | An older sale's lines get their cost; a mismatched one is refused at refund |
| `the_world_s_first_nine_days` (level 2) | `shop-small` days 1-9 through the service: every planted case as the key says, figures equal |

### 23.4 Breaks

The tests draft's breaks, among them: what is left not checked; the last unit's remainder not taken (cumulative
rounding broken); the refund's tax worked out again at today's rate; the restock at today's average; no restock
moving stock anyway; the credit note paying back what is still owed; `credited` never reached; a refunded invoice
voided; the exchange's documents in the wrong number order (caught by the kernel's order of counters); the
exchange's difference not checked; a fault point that leaves the R- written; the refund limit not applied; a
back-dated sale not held; the backfill skipping its check. The valuation and row-lock order breaks stay out of the
script, as 22.2.4 says: the business's write lock makes them unobservable today.

### 23.5 Size

Five to six days: refunds and the line cost (two), credit notes and the changes to 5b's commands (one), exchanges and
`refund.reverse` (one and a half), the rules and the world's days 1-9 (one), tests and breaks (included).

### 23.6 Decided (the questions of the draft, answered)

1. **`of` by number or by key**, as stock's commands.
2. **The line's cost is a column**, backfilled with a check; no positional reading at run time.
3. **A refund gives back its line's written figures**, cumulatively rounded for part of a line.
4. **Refunds go by lines; `restock` is required**; money-only credits are later.
5. **A credit note settles what is owed first**; a fully refunded invoice is `credited`.
6. **`refund.reverse` is in 5c**, and reverses an exchange whole.
7. **The refund limit is on money going out**; a credit note to a receivable is not held.
8. **`exchange_of` links the new sale to the original.**
9. **The back-dated sale (SIM-011) is built here**, so the world runs through day 9 with no carve-outs.

## 24. Task 5d in detail: payouts

Section 5.5 gave the payout; section 7 the GST on the platform's fees. This task records what the platform pays the
shop: `payout.record`, a `PO-` document that clears the platform's clearing account by the payout's gross, puts the
net in the bank, and books the fee and its GST. The orders import's `payout_transactions` kind (task 9b) and the
online world (task 10a, SIM-021) both use this command; neither exists yet, so the task's tests are level 1.

### 24.1 What exists

- **The documents** (0055, 0064 to 0066): numberings in type order, `kernel.document.source` and `outside_ref` unique
  per business and source (`document_outside_ref`), document lines with a tax code, rate and tax.
- **Dated postings** (M7): `write_entry` takes any `effective_at`. The kernel refuses no future moment and there are
  no closed periods yet (phase 2, P2-03); the sales module refuses a future date itself (`mod_sales.not_future`, 5c).
- **`kernel.tax_rate_on(code, day)`** (0061) reads a code's rate from its table on a day; a code with no rate that
  day is invalid input, naming both. `kernel.tax_code.claimable` says whether a purchase code's tax is input tax
  (`TX`) or part of the cost (`BL`).
- **`event.reverse`** (0065) reverses an event whose documents have a move to `reversed` and no links.
- **The settings pattern** (21.2.1): the accounts come from settings of shape `account:money`, with no defaults; a
  setting that names no account is invalid input, naming it. A setting holds from its `valid_from` (today when none
  is given) and is unset on every day before it.
- **`write_entry` refuses a money line of 0.00** and an entry of fewer than two lines; `write_document_lines` refuses
  lines that don't add up to the document's total and tax (`document.lines-add-up`).
- **A money account has no unit** (0011): a command that touches only money accounts lands in no unit of its own.
- **Nothing of payouts:** no command, numbering, setting or table. No world sends a payout yet.

### 24.2 The changes

**Where the code lives:** the kernel's next free migration (`kernel.record_payout`); the sales module's migration
`0005` (its table `mod_sales.payout_transaction` and the function the command calls), its command, its pack (the
numbering `PO-`, four settings, the group `payouts` and its grant), its version (`5`; its generic handler gains a
`group` field, so one command can be in a group of its own); the reference country pack in the tests gains a `BL`
purchase code, the accounts `GST-INPUT`, `FEES` and `PLATFORM-CLEARING` (negative balances allowed) and the setting
`tax.input_account` (task 7a puts them in the Singapore pack).

#### 24.2.1 The command

| Command | Inputs (gate) | Answer |
|---|---|---|
| `payout.record` | `reference` (the platform's payout id); `paid_on` (date); `transactions` [{`kind`, `order`?, `amount`, `fee`, `net`?}]; `net`; `source` (optional); `currency` (optional) | the payout (`PO-…`), its gross, fee, fee tax and net, the clearing account's balance after it, the orders not found |

- **A transaction is one row of the platform's payout statement.** `kind` is the platform's type: `charge`, `refund`
  or `adjustment`. `amount` is signed (a refund is below zero); `fee` is what the platform kept of it; `net`, when
  given, must equal `amount − fee`, else it is refused, `payout.line-differs`, naming the row and both figures. When
  it is not given it is worked out. A payout with no transactions is invalid.
- **The payout's `net` is what reached the bank.** It must equal the sum of the rows' net, else it is refused,
  `payout.net-differs`, naming the difference (SAL-012). That is a refusal, exit 2, as 23's `refund.payments`: a rule
  with its figures. Nothing is written and no number is taken.
- **`reference` is kept as the PO-'s outside reference**, under the source `payouts`, or `<source>-payouts` when a
  `source` is given (the import gives its own; the source check allows no slash and 31 characters, so a `source`
  longer than 23 is invalid, naming it). A payout id then never meets an order id of the same number under the
  index. A second payout of the same reference is refused, `payout.duplicate`, naming the PO- and its status, checked
  under the business's write lock before the counter. A reversed payout's reference stays taken (as a reversed sale's
  order does).
- **`paid_on`** gives the entry's `effective_at`: the start of that day in the business's zone. A `paid_on` after
  the business's today is invalid, naming it, as 5c's back-dated sale is checked. (A closed period's refusal waits
  for closed periods, P2-03.)
- **A payout that moves nothing** (gross, fee and net all 0.00) is invalid.
- **Amounts are decimals of the business's currency**, whole cents only. A `currency` given must be the business's,
  else invalid, naming it: one currency in v1.
- **The orders are looked up, never required.** A row's `order` is matched to a sale or an invoice by its outside
  reference under `source` when one is given, else by its number. A row whose order is not found is taken (platform
  adjustments, orders from before the opening) and listed in the answer's `unmatched`. Matching is for the reader;
  it moves no money and makes no link.
- **Permissions:** `payout.record` is in the module's group `payouts`. The pack grants it to managers (scope `unit`);
  staff don't get it, because a payout moves the bank. The owner holds everything already. **It lands in the root
  unit**, and the PO- is made there: money accounts have no unit, and a command that lands nowhere would pass any
  grant, so a shop's manager could record the business's payouts. Only a manager granted at the root may.

#### 24.2.2 The settings and the fee's GST

The sales pack's settings, with no defaults:

| Setting | What it names |
|---|---|
| `sales.payout_clearing_account` (`account:money`, as the next two) | The account the platform's sales land in. A business points its card and wallet methods (`sales.method.*`) at the same account |
| `sales.payout_account` | The bank the payout reaches |
| `sales.fee_account` | Where the platform's fee goes, less its GST |
| `sales.fee_tax_code` (shape `text`, may stay unset) | The purchase tax code of the fee, e.g. `TX` |

And the country pack's `tax.input_account`, needed only when a fee's GST is claimable.

- **The accounts are read as of the day the payout is recorded**, as a sale's are (21.2.1).
- **The fee's tax code is read as of `paid_on`**, and so is its rate. Whether the fee's GST is claimable depends on
  the payout's day, because registration takes effect from a date (section 7.2). The setting is not `from_a_date`:
  a business sets it from its registration day, which may be in the past. **A code set from today leaves every
  earlier payout without GST**, so the answer names the code it used, or none and the day the setting starts when it
  starts later. A setting changed later never changes an older payout.
- **The fee's GST is worked out per payout:** `round(fee × r ÷ (100 + r))`, half away from zero, with `r` the rate of
  `tax_rate_on(code, paid_on)`. Fees include GST in Singapore (section 7).
  - The code unset on `paid_on`: no GST is worked out, and the whole fee goes to fees.
  - A code that is not claimable (`BL`): the GST is part of the fee's cost, so the whole fee goes to fees.
  - A code with no rate on `paid_on`: invalid input, as `tax_rate_on` says.
  - A code that does not apply to purchases: invalid input, naming it.
- **Per payout, not per transaction:** one rounding, one fee line. The platform invoices its fees by month, in UTC
  (7.3), so a month's input tax can differ from its invoice by the payouts near the month's ends and by a cent of
  rounding. Question 7.7 (2) may ask for the monthly invoice instead; that would be a setting later.

#### 24.2.3 The entries and what is kept

One event, one `PO-` document, one money entry under it:

- the clearing account credited by the gross (the sum of the amounts; refunds lower it);
- the bank debited by the net;
- fees debited by the fee less its GST;
- input tax debited by the fee's GST, when there is one.

Gross = net + fee, so the entry balances. A gross below zero, or a net below zero (the platform took money back),
flips the signs and is taken as it is. A line that comes to 0.00 is left out (the kernel takes no zero line): fees
when the fee less its GST is 0.00, input tax when there is no GST, the bank when the net is 0.00.

- **One document line, the fee:** description `platform fees`, quantity 1, total the fee, its tax code, rate and GST
  (a `BL` line keeps them too, with no input tax). The PO-'s own total and tax are the fee and its GST, so the lines
  add up; its gross and net are its rows'. A fee then reaches the GST return as any purchase line of its code does
  (boxes 5 and 7 for `TX`, none for `BL`, task 7a).
- **The transactions are the module's**, rows of `mod_sales.payout_transaction` under the PO-, written in the same
  SQL call after the kernel's part (`mod_sales.payout` calls `kernel.record_payout`, then inserts them), exactly as
  the kernel checked them. The kernel's line has no fee, and the
  transactions are the platform's statement, not goods or a tax supply.
- **The clearing account may go below zero:** a payout may include charges not yet recorded. The answer shows
  `clearing_after`; reconciling the clearing account by order is a report, later.
- **`event.reverse`** undoes a payout: the PO- has `posted → reversed` (the kernel's move) and no links. Its entry is
  reversed exactly; its rows stay, under a reversed document.

```mermaid
erDiagram
  document ||--|{ document_line : "the fee, one line"
  document ||--|{ payout_transaction : "the platform's rows"
  payout_transaction }o--o| document : "the sale or invoice found"
  payout_transaction {
    uuid business_id
    uuid document_id
    int line_no
    text kind
    text order_ref
    bigint amount_minor
    bigint fee_minor
    bigint net_minor
    uuid order_document_id
  }
```

```mermaid
sequenceDiagram
  participant G as gate
  participant M as sales module
  participant K as kernel
  G->>G: business write lock
  G->>M: payout.record (reference, paid_on, transactions, net)
  M->>K: record_payout
  K->>K: 1. rows' net = amount − fee, else payout.line-differs
  K->>K: 2. net = the sum of the rows' net, else payout.net-differs
  K->>K: 3. reference not taken, else payout.duplicate
  K->>K: 4. the fee's code and rate on paid_on; the fee's GST
  K->>K: 5. the counter: PO-; the fee line; the money entry dated paid_on
  K-->>M: document, gross, fee, fee tax, net, clearing after
  M->>M: the rows into payout_transaction; orders matched
  M-->>G: one event: PO-, unmatched orders
```

**The figures** (`sales.fee_tax_code` = `TX`, 9 % on `paid_on`): charges 120.00 (fee 3.60) and 65.00 (fee 1.95), a
refund −60.00 (fee 0.00). Gross 125.00, fee 5.55, the fee's GST `round(5.55 × 9 ÷ 109)` = 0.46, net 119.45. Clearing
−125.00, bank +119.45, fees +5.09, input tax +0.46. The fee line: 5.55, `TX`, 9 %, 0.46. **SAL-012:** the same
payout with a net of 118.45 is refused, `payout.net-differs`, naming 1.00. At 8 % (a `paid_on` in 2023) the fee's
GST is 0.41 and fees +5.14.

### 24.3 What it must do (the task's tests)

Level 1 in process (`crates/ledgerd/tests/payouts.rs`):

| Test | Expected |
|---|---|
| `the_payout_s_entries` | The figures of 24.2.3; one event; `PO-000001`; the fee line; three rows kept |
| `sal_012_a_net_that_differs` | refused, `payout.net-differs`, naming 1.00; exit 2; nothing written; the next payout is `PO-000001` |
| `a_row_whose_net_differs` | refused, `payout.line-differs`, naming row 2 and both figures; exit 2 |
| `a_row_without_its_net` | Worked out; the payout taken |
| `a_payout_twice` | `payout.duplicate` naming `PO-000001`; again after it is reversed, naming it reversed |
| `the_fee_s_gst_at_the_rate_of_paid_on` | 2023-12-31: 0.41; 2024-01-01: 0.46 |
| `no_fee_code_on_paid_on` | The code set from a later day: the whole fee to fees, no input tax, the fee line without a code |
| `a_blocked_fee_code` | `BL`: the whole fee to fees |
| `an_order_not_found` | Taken; `unmatched` names it; the found ones are matched to their sales |
| `the_clearing_account_below_zero` | Taken; `clearing_after` below zero |
| `a_payout_that_takes_money_back` | Net −20.00: bank credited; the entry balances |
| `paid_on_in_the_future` | Invalid, naming `paid_on`; today's `paid_on` taken |
| `a_payout_that_moves_nothing` | All 0.00: invalid |
| `a_fee_code_set_from_today` | An earlier payout: no GST; the answer names the setting and the day it starts |
| `another_currency`, `more_than_two_places` | Invalid, naming the field |
| `a_payout_reversed` | `event.reverse`: entry reversed exactly, PO- `reversed`, clearing back |
| `staff_may_not_record_a_payout` | Staff refused (no grant); a shop's manager refused (the root unit); a manager at the root taken |
| `a_fault_after_the_kernel_s_part` | A trigger on `payout_transaction` that fails the insert (set up by the test as the database's owner; no new fault point): nothing written, no number taken |

### 24.4 Breaks

The payout's net check removed (SAL-012); the rows' net check removed; the fee's GST at the rate of the day recorded,
not `paid_on`'s; the fee's GST rounded down; GST claimed on a blocked code; the fee's code read as of the day
recorded; the clearing account credited by the net; the duplicate check removed (the index then answers with
`document.outside-ref-taken`, so the test asserts the refusal's name and the status it names); an order not found
refused instead of listed; the rows not written; staff granted `payouts`; the payout landing nowhere. ("The rows
written in a transaction of their own" can't be written in plpgsql, which has no autonomous transactions: left out.)

### 24.5 Size

One day: the kernel's function and the module's table and command (half a day), the tests and breaks (half a day).

### 24.6 Decided (the questions of the draft, answered)

1. **The inputs mirror the platform's statement row by row,** so task 9b groups a payout's rows into one command, as
   orders group into one sale.
2. **One clearing account** for the platform, `sales.payout_clearing_account`; the bank, fees and the fee's tax code
   are settings with no defaults.
3. **The fee's GST is worked out per payout** at the rate of `paid_on`. The fee's code is read on `paid_on`: unset
   that day, the whole fee goes to fees, and the answer says so. The setting may be set from a past day. (The draft
   said "no rate that day"; a code with no rate stays invalid input, as `tax_rate_on` has it, and an unset code is
   how a business not yet registered says so.)
4. **No links.** The fee is the PO-'s one document line; the transactions are the module's rows. (The draft put the
   transactions on the kernel's lines, but a kernel line has no fee, and the return reads lines by tax code: one
   line for the fee keeps the fee's GST where task 7a looks for it.) Orders not found are listed, not refused.
5. **The clearing account may go below zero,** shown in the answer.
6. **No rules in v1:** the grant decides who records payouts: managers at the root unit, where a payout lands.
7. **One currency,** the business's.
8. **Both checks:** each row's net, and the payout's net against the rows'.
9. **Found while drafting the tests** (checked against the code): the root unit as the landing; `<source>-payouts`
   (no slash); no closed-period test until P2-03; zero lines left out and a payout of zeros invalid; the PO-'s total
   is its fee; the fault test by a trigger on the module's table, with no new fault point.

## 25. Task 8b-3 and 8b-4 in detail: the fashion pack

Section 8 gave the pack; tasks 8a, 8b-1 and 8b-2 built a measure's own filter and window, a pack's business measures
and variant fields. This section is the rest, in two tasks. **8b-3** lets a report group by a variant's field
(`variant.size`), as it groups by an item's or a party's, and by the item's code, so an exchange of sizes is −1 / +1
per size and 0 per item (RPT-020). **8b-4** gives exchanges their two checks, a window and the same item, as dated
settings read by the sales module, and writes the fashion pack as data: fields, the two settings, measures, business
measures and starter reports (FSH-001 to 004, 006 to 008).

### 25.1 What exists

- **Field groupings** (M7, 0043): a grouping `party.<field>` or `item.<field>` is found through the subject's
  `party_column` or `item_column` and read by joining `control.record_fields_on(kind, day)`: the record's fields as of
  the period's last day, only the classes the session holds. The function takes the kinds `party` and `item` only.
- **The journal's view** `reporting.journal_line` (latest in 0045) has `item` (the SKU), `item_id` and `party_id`, but
  neither the variant's id nor the item's code. `reporting.purchase` (6b) has the item's code and the SKU, not the
  variant's id.
- **Variant fields** (8b-2, 0058): `field.add` with `record_type` `variant`, text or choice, public or internal. Their
  values stay in `kernel.item_variant.attributes` by name, which is never updated. A pack's field holding values holds
  the pack back, in the words of `control.pack_object_use` (0068): "it holds values in N records" (a variant field's:
  "in N variants").
- **Settings** (T3, 20.2.5): `control.setting_def` holds a code, label, shape, one default and `from_a_date`; the
  shapes are `text`, `flag`, `date`, `amount`, `location`, `choice:<a|b>` and `account:<kind>`. `setting.set` checks a
  value against its shape (a choice outside the list is invalid, naming the list) and, for a `from_a_date` setting,
  refuses a `valid_from` before today. `control.setting_on(code, day)` reads the latest value from a day on or before
  `day`, else the default; a code no pack defines reads as nothing. A pack defines a setting and its default; it
  gives no value, and the prefix `business.` is the only one reserved. A setting the business has set holds its pack
  back (`setting.in-use`).
- **Exchanges** (5c, section 23): `exchange.record` (`of`, `returns`, `lines`, `location`, `payments`,
  `effective_at`) is one call of `mod_sales.exchange`, which calls `kernel.record_exchange`: an R- and an S- in one
  event. The sale named by `of` is found and its row locked by `kernel.refund_of_named` (0066). The R- gives back the
  sale line's written tax and the S- charges its own. The payments may use any of the business's methods (23.2.1).
  No window and no item check exist: 23.2.4 put "no rule in v1". `of` is required, so a return always names its sale.
- **Packs:** the domain packs `stock` (with `on_hand_start`, `on_hand_change` and the business measure
  `on_hand_end`), `sales` and `customers`; the reference packs `ref-stock` (a test `units_sold` and `sell_through`)
  and `ref-variants` (item `season`, variant `size` and `colour`). No `packs/trade/fashion-retail` yet.
- **Templates** have a closed list of columns: no variant field can be printed.

### 25.2 The changes

**Where the code lives:** 8b-3 is the core's next migration (`0069_variant_groupings.sql`), the report builder and the
gate's report model; 8b-4 is the sales module's migration `0006` (its version `6`) and the pack
`packs/trade/fashion-retail-1.0.toml`. Two branches, 8b-3 first.

#### 25.2.1 Task 8b-3: grouping by a variant's field

Migration 0069:
- **`reporting.journal_line` again**, every column and every condition as 0045's (its security exactly), with two
  columns appended: `variant_id` (the line's variant) and `item_code` (the code of the variant's item).
- **`control.report_subject.variant_column`** (a plain word, may be empty). The core's `journal_line` subject has
  `variant_id`, shipped and set for every business that exists. `subject.install` takes `variant_column`, checked
  against the view as the other columns are (registry `m8.7`, an input added). `purchase` gets none in M8.
- **The core grouping `item_code`** (kind `column`) on `journal_line`, shipped and added for every business.
- **`control.record_fields_on('variant', day)`**: each variant's attributes that are a live variant field's, of a class
  the session holds, as `{name: value}`. The day is taken and not read, because attributes are never updated.

The builder finds `variant.<field>` through `variant_column` as it finds `party.` and `item.`, joins
`record_fields_on('variant', …)` on it with a left join (a variant without the attribute groups under empty), and
binds the field's name. A subject without a variant column refuses the grouping: "the subject purchase has no variant
to read a field of". A field of a class the reader doesn't hold is an unknown grouping, as an item field's is. A
measure's own filter stays on a column or a unit (8a), not on a field.

**The pack's words count the record type** (FSH-006): 0069 replaces `control.pack_object_use` so that a field holding
values says "it holds values in 3 items" (or "2 parties", "4 variants"), not "records". The breaks of five earlier
tasks anchored on the function (M7 T4 and T5e, M8 T3, T8b-1, T8b-2) are re-pointed to 0069 and run again.

*As built, task 8b-3:* as above, in migration 0069, the builder (`ledger-control`) and the gate's report model, which
now reads the variant fields of the dictionary and each subject's `variant_column`; registry `m8.7`. A field of a class
the reader doesn't hold is refused before anything is read, naming it and its class (exit 5), as an item field's is;
`record_fields_on` gives that session no value of it either. The breaks re-pointed to 0069 are those of what uses an
object (M7 T4 and T5e, M8 T3, T6b, T8b-1, T8b-2), of the journal's view (M7 T5 and T5e), of `record_fields_on` and
the core's shipped subject (M7 T5c), and of `install_subject` (T6b).

#### 25.2.2 Task 8b-4: the exchange settings, read by the sales module

Two settings, with the sales module's names because the sales module reads them and owns their meaning; the fashion
pack defines them (25.2.3):

| Setting | Shape | Meaning |
|---|---|---|
| `sales.exchange_window_days` | `choice:7\|8\|…\|30`, from a date | An exchange more than this many days after its sale's day is refused |
| `sales.exchange_same_item` | `flag`, from a date | `true`: every new line of an exchange is the item of a line given back |

The sales module's migration 0006 replaces `mod_sales.exchange`. **Before it calls the kernel**, so a refusal writes
nothing and takes no number:
1. **The exchange's day**: its `effective_at` (already refused in the future) in the business's zone, else today.
2. **The sale**: `kernel.refund_of_named(of)`, which locks the sale's row first, as the kernel then does again (the
   same lock order as 5c). Its day is its `effective_at` in the business's zone.
3. **The window**: `control.setting_on('sales.exchange_window_days', the exchange's day)`. With a value, and more
   days than it from the sale's day to the exchange's, refused, `exchange.window`, exit 2, with `sale`, `sold_on`,
   `exchanged_on`, `days` and `window`: "S-000012 was sold on 2027-03-02, 15 days before this exchange: the window is
   14 days. Record a refund instead, if the shop agrees."
4. **The same item**: `control.setting_on('sales.exchange_same_item', the exchange's day)`. When it is `true` and a
   new line's item is not the item of any line given back (a return's item is its sale line's, named by `line` or
   SKU), refused, `exchange.another-item`, exit 2, with `given_back` and `taken` (item codes): "an exchange is for
   the same item: BAG-01 is not what was given back (SHOE-01). Record a refund and a sale."

**Unset is no check**: when no pack defines the settings, or the value is empty, an exchange is taken as 5c built it.
**Each setting is read on the exchange's own day**, so a value set from 1 March leaves an exchange dated before it to
the earlier value, however late it is recorded (FSH-008). The kernel and its counters are untouched.

*As built, task 8b-4:* as above, in the sales module's migration 0006; `exchange.record`'s summary names the two
settings (module version 6). A return's item is looked up on the sale's lines, by `line`, else by SKU; a return that
names no line of the sale, or a new line whose SKU does not exist, is left to the kernel to refuse in its own words.
No break of an earlier task was anchored on 0004's `mod_sales.exchange`.

#### 25.2.3 Task 8b-4: the fashion pack

`packs/trade/fashion-retail-1.0.toml`, kind `trade`. It requires the domain packs `stock`, `sales` and `customers`
(`1.x`) and no country pack: its measures name the boundary accounts by code (`BND-CUSTOMERS`, `BND-SUPPLIERS`), a
filter's value is not a reference, and with no such accounts they answer 0. The tests install the reference country
packs, which have them; task 7a's Singapore pack will.

| Section | Content |
|---|---|
| `fields` | Item `category` (choice: apparel, footwear, bag, accessory), `season` (choice: `SS27`, `AW27`, `core`), `collection` (text). Variant `size` and `colour` (text: shoes and clothes share `size`; a business may add its own choice field) |
| `settings` | `sales.exchange_window_days` ("Days after a sale an exchange is taken", `choice:7\|…\|30`, default `14`, from a date); `sales.exchange_same_item` ("An exchange is for the same item", `flag`, default `true`, from a date) |
| `measures` | `units_sold` (`journal_line`, the sum of quantity, `account = BND-CUSTOMERS`); `units_received_in` (the same, `account = BND-SUPPLIERS`, negative as stored); `sold_4w` (as `units_sold`, window `trailing:28d`) |
| `business_measures` | `units_received` = `0 - units_received_in`; `sell_through` = `units_sold / (on_hand_start - units_received_in)`, 4 places, empty note "No stock in the period"; `weekly_sales_4w` = `sold_4w / 4`; `weeks_of_cover` = `(on_hand_start + on_hand_change) / (sold_4w / 4)`, 1 place, empty note "No sales in 4 weeks" (over base measures only, 8b-1) |
| `reports` | `sell-through-by-season` (`sell_through`, `units_sold`, `units_received` by `item.season`); `sell-through-by-size` (by `item_code` and `variant.size`); `units-sold-by-size` (`units_sold` by `variant.size`) |

- **The bounds, 7 to 30 days, are the shape**, a closed list, so `setting.set` refuses 6 or 45 at once, naming the
  list, and no exchange ever reads a value outside it. No core change; the words list 24 values.
- **Without the fashion pack the settings don't exist**, which the sales module reads as no check. With it, a
  business changes the window by `setting.set` within 7 to 30, from a date, or turns the same-item check off.
- **FSH-008** is `setting.set sales.exchange_window_days 30` with `valid_from` 1 March. A pack upgrade can't do it
  exactly: it changes the one undated default, so a back-dated exchange recorded after the upgrade would read 30.
- **Removal** is refused while items hold a season ("field [item.season]: it holds values in 3 items") and while the
  business has set either setting ("setting [sales.exchange_window_days]: the business has set its own value").

*As built, task 8b-4:* the pack as the table says, with one addition: the two sell-through reports save the period
`2000-01-01..`, as the stock pack's `stock-on-hand` does. Sell-through reads `on_hand_start`, so a saved report needs a
period with a first day, and a saved period is a fixed one; run it for a season with `--period`. A business measure is
a pack object of the kind `measure`.

#### 25.2.4 The world (FSH-007)

No change to `shop-small`. Its exchange (SIM-012) is of a sale of an earlier day, the same style one size up: within
14 days and the same item, so the pack's settings take it. The test runs the world twice through the service, into
two businesses, one with the fashion pack, and compares their entries line by line.

### 25.3 What it must do (the task's tests)

Level 1 in process (`crates/ledgerd/tests/fashion.rs`, the three modules; the domain packs and the reference country
packs installed, and the fashion pack where it says), unless marked.

| Test | Expected |
|---|---|
| **8b-3** | |
| `grouped_by_a_variant_field` | SHOE-38 ×2 and SHOE-39 ×1 sold: `units_sold` by `variant.size`: 38: 2, 39: 1 |
| `rpt_020_an_exchange_by_size_and_item` | An exchange 38 → 39: by `variant.size` −1 / +1; by `item_code` 0 |
| `a_variant_field_grouping_respects_scope` | A manager of one shop: that shop's sizes only |
| `a_variant_without_the_attribute` | Grouped under empty, not dropped |
| `item_code_is_a_grouping` | Two sizes of one style in one row |
| `a_variant_field_of_a_class_not_held` | An internal field, asked without the class: refused, exit 5, naming it and its class, as an item field's is; `record_fields_on('variant')` gives that session no value of it |
| `a_retired_variant_field_is_not_read` | Retired: no longer among a variant's fields, and no grouping |
| `a_subject_s_variant_column_is_checked_and_groups` | `subject.install` with a column its view lacks: refused, naming it; with `variant_id`: kept, and its measure groups by `variant.size` |
| `no_variant_column_no_variant_grouping` | `purchase` by `variant.size`: "the subject purchase has no variant to read a field of" |
| `the_words_count_the_record_type` (gate) | "it holds values in 3 items"; a party field's "2 parties" |
| builder: `variant_field_binds_its_name` | The field's name a bind; the join on `variant_id` |
| **8b-4, the sales module** (settings defined by the test, no fashion pack) | |
| `no_window_unless_set` | Not defined: an exchange 60 days after its sale taken, as 5c |
| `the_window_read_on_the_exchange_s_day` | Window set from a day; an exchange back-dated before it: taken |
| `another_item_unless_set` | `false` or not defined: a shoe for a bag taken |
| `a_refusal_takes_no_number` | Refused for the window, though its payment is wrong too (the checks come first): no R-, no S-; the next exchange's numbers are the next ones |
| **8b-4, the cases** (the fashion pack installed) | |
| `fsh_001_an_exchange_after_the_window` | Sale 1 Mar; exchange dated 15 Mar (14 days): taken; 16 Mar (15 days): refused, `exchange.window`, exit 2, naming the sale, its day, 15 days and the window 14; nothing written |
| `fsh_002_an_exchange_for_another_item` | A shoe given back, a bag taken: refused, `exchange.another-item`, "record a refund and a sale"; then a refund and a sale taken |
| `fsh_003_an_exchange_to_a_dearer_size` | 60.00 → 65.00 at 9 %: cash +5.00; GST net −0.42 (R- +4.95, S- −5.37), the new line's less the returned line's |
| `fsh_004_an_exchange_to_a_cheaper_size` | 65.00 → 60.00, paid back by the sale's method (card): card clearing −5.00; GST net +0.42 |
| `fsh_006_the_pack_removed_while_items_hold_a_season` | Three items with a season: refused, "field [item.season]: it holds values in 3 items"; none: removed with its settings, measures and reports |
| `fsh_007_the_world_with_and_without_the_pack` (level 2, `sales_service.rs`) | `shop-small` seed 7, 9 days, into two businesses: every entry line equal (event order, account, variant, amount, quantity, day); the exchange taken in both |
| `fsh_008_the_window_30_from_1_march` | 30 set from 1 Mar (on 28 Feb): sale 20 Feb, exchange dated 7 Mar (15 days): taken; sale 1 Feb, exchange dated 27 Feb, recorded on 2 Mar: refused (14) |
| `the_window_s_bounds` | `setting.set` 6 and 45: invalid, naming the list; 30 taken |
| `the_pack_s_measures_answer` | `sell_through` and `weeks_of_cover` over a small key by `item.season`; the empty notes |
| `the_pack_installs_and_goes` | Every object the pack's; removal refused while the window is set; `requires` without `sales`: refused at the plan |

RPT-016 against `shop-small`'s key stays with the worlds (T10a): the world has no seasons.

### 25.4 Breaks

- **8b-3:** the variant field's name written into the SQL (no bind); `record_fields_on('variant')` without the class
  check; the journal's view without its scope condition; `item_code` from the SKU; a variant without the attribute
  dropped (an inner join); "records" again in the words.
- **8b-4:** the window read on today, not the exchange's day; the sale's day taken as the exchange's; the window
  `>=` (14 days refused); the days counted in UTC; the same-item check `any` for `all`; a return's item taken as its
  SKU; the checks after the kernel's call (a number taken by a refusal); unset read as 0 days; the pack's default not
  14; `units_received`'s sign dropped.
- **Earlier tasks:** 0069 replaces `record_fields_on` (0043), `pack_object_use` and `install_subject` (0068) and the
  journal's view (0045); the sales module's 0006 replaces `mod_sales.exchange`. Every break anchored on them is
  re-pointed and run again.

### 25.5 Size

8b-3: 1.5 days (the migration, builder, gate, words, tests and breaks, the re-pointed ones included). 8b-4: 3 days
(the module's checks 0.5, the pack and its cases 1.5, FSH-007 through the service 0.5, breaks and report 0.5).
**4.5 days**, 2.5 more than section 8.5 left after 8a, 8b-1 and 8b-2: the cases and the variant grouping were not in
its count.

### 25.6 Decided (the questions of the draft, answered)

1. **The window and the same item are dated settings read by the sales module**, not rules. A rule sees only its
   command's inputs, and `exchange.record` carries neither the sale's day nor its items. Settings are pack data too,
   dated values give FSH-008 exactly, the refusals carry their own words, and no core seam is needed.
2. **No advice field on rules.** The module's refusals say what to do instead.
3. **The 15th day after the sale is refused**; up to 14 days is taken.
4. **The business sets the window itself**, 7 to 30 days, checked at `setting.set` by the shape.
5. **Both documents' tax as written.** An exchange's net GST is the new line's less the returned line's, which can
   differ by a cent from the GST in the difference (0.42 against 0.41 for 5.00 at 9 %).
6. **No rule for the method of a refunded difference**: any method may be used (23.2.1); the test uses the sale's.
7. **`variant.<field>` through a `variant_column`** on the subject, one mechanism for the three record types; no
   grouping row per field. No variant column on `purchase` in M8.
8. **"3 items", not "3 records"**, in 0069.
9. **Later work** stays in 25.7.
10. **Two branches**, 8b-3 first.
11. **`size` and `colour` are text.**
12. **The pack requires the three domain packs only.**
13. **The fashion pack defines both settings** (defaults 14 and `true`) under the sales module's names. A pack can't
    give a value or change another pack's default; the module that reads a setting owns its meaning, whichever pack
    defines it. FSH-008 is a dated `setting.set`.

### 25.7 Open (later)

- **Looked-up facts for rules:** a module's command declares typed facts it looks up (`sale.date`, the items given
  back and taken) beside its inputs, and their values are read in its transaction before its rules are judged, with
  a rule's own advice text. Then a pack could write such checks as rules. About 1.5 days.
- **A whole-number range shape** for settings (`whole:7-30`), for shorter words than a closed list.
- **A relative saved period** (this season, this month, the last 30 days) for saved reports, so a sell-through
  report needs no period when run; a core change.
- **A dated default in a pack**, so an upgrade can change a setting from a date.
- **Templates with variant fields** (size and colour on the receipt; "Exchange" on the R-).
- **`stock_at_cost`** (the valuation is not a subject yet), **`size_curve`** (shares of a group's total),
  **`slow_stock`** (a condition on a value), **store credit**.
- **Purchases by size**: a variant column on `purchase` (a customers migration and a pack version).

## 26. Task 7a in detail: the Singapore pack

Section 7 is the intent; this section is what task 7a builds, against main as it stands after task 6b and the fashion
pack's design (section 25). Cases: SGP-001 to 003 and 005 to 010 (SGP-004, the invoice templates, is task 7b). SGP-008
(an imported order's `Taxes` off by 3 cents) moves to task 9a, which builds the grouped orders kind it needs.

### 26.1 What exists

- **Tax codes** (task 3, 0061): `kernel.tax_code` with `applies_to` (`sale`, `purchase`, `both`), a rate table and
  keys (none: no tax), and `claimable` (a purchase's tax is input tax; false, it is part of the cost).
- **Rates by date** (M5): `rate_tables` and `rate_rows` with `valid_from`; `kernel.tax_rate_on(code, day)`.
- **Settings by date** (task 3, 0061): `control.setting_value` is append-only, each value with its `valid_from`;
  `setting.set` takes any day, past included; `control.setting_on(code, day)` reads the value on a day.
- **Tax on a sale** (task 5a, 0064): every line names a tax code of the business for sales, else refused
  (`sale.tax-code`, `sale.tax-code-side`). Prices include the tax; `tax.rounding` (`line` or `document`) is read on
  the sale's day and refused while unset (`tax.rounding-unset`). Output tax goes to `tax.output_account`.
- **A sale's payments** must equal its lines' total, in the kernel's own check (`kernel.sale_lines_agree`), by method
  (`sales.method.<method>` names each method's account).
- **Refunds and credit notes** (task 5c) give back what each line took, by the line's own figures and cumulative
  rounding; **payout fees** (task 5d) take a purchase code on the day paid, with claimable GST as input tax
  (`tax.input_account`) and blocked GST in the fees.
- **Reporting** (M7, tasks 8a and 8b-1, 6b): subjects, measures with their own filter and window, a pack's measures
  and business measures, saved reports, and since task 6b a module's subject as a pack object (core 0068).
- **The reference packs** `ref-sales-country-1.0` and `ref-stock-country-1.0` are test packs, not Singapore's: they
  hold accounts, a `gst` table with rows from 2023 and 2024, and the codes the tests need.

**What doesn't exist:**
1. A Singapore pack.
2. Registration: nothing knows whether a business is registered for GST.
3. Purchases with tax, other than a payout's fee. Phase 1 has no purchase documents (section 4.2): a receipt credits
   received-not-billed at the unit cost given.
4. A way to ask a total by tax code. `reporting.journal_line` has no tax code, so the F5 boxes can't be measures
   over it.
5. Cash rounding: a sale's payments must equal its total to the cent.

### 26.2 The changes

**1. The pack, `packs/country/sg-1.0.toml`** (a country pack: no module of its own; its Stock and Sales content is
filed under those modules and loads only where they are installed, MOD-002):
- `rate_tables` `gst`, `rate_rows`: 7 % from 2007-07-01, 8 % from 2023-01-01, 9 % from 2024-01-01 (band `standard`).
- `tax_codes`: on sales `SR` (standard-rated, `gst`), `ZR` (zero-rated, no rate), `ES` (exempt, no rate), `OS` (out
  of scope, no rate), `NR` (not registered, no rate: the code of every sale while the business isn't registered); on
  purchases `TX` (standard-rated, claimable) and `BL` (blocked, not claimable), and `NR` for purchases too
  (`applies_to = 'both'`).
- `accounts`: GST output, GST input, card clearing, PayNow clearing, platform clearing, received-not-billed, cash
  rounding, platform fees (their kinds and units as the reference packs').
- `settings` with the pack's values: `tax.rounding` (`line`), `tax.output_account`, `tax.input_account`,
  `sales.fee_tax_code` (`TX`), `tax.registered` (below), `sales.cash_rounding` (below).
- `measures` and `reports`: the F5 boxes and the saved report "GST return (F5)" (change 4).
- `rules`: none new in 7a (the invoice choice is task 7b's).

**2. Registration, `tax.registered`:** a setting, `true` or `false`, dated like every setting. It is read on a
document's day:
- not registered: a sale's or a refund's line may name only a code with no rate (`NR`, `ZR`, `ES`, `OS`); a code with
  a rate is refused, `tax.not-registered`, naming the day registration starts if a later value says so. Charging GST
  while not registered is not allowed in Singapore, so this is a refusal, not a warning;
- registered: as today.
- **Never backwards** (SGP-007): `tax.registered` is a `from_a_date` setting, so `setting.set` already refuses a
  `valid_from` before today (section 20). 7a adds one check: not on a day that already has a posted sale, invoice or
  refund (`tax.registered-backwards`, naming that document). A business that
  registers from 1 Mar records it before its first sale of 1 Mar. *Why:* documents keep the figures they were
  written with (decision 0011); a setting that reaches back would leave posted documents disagreeing with it. A
  registration IRAS backdates is a case for the accountant (26.6, question 3).
- The pack sets it `false`; the set-up answers it (M7's set-up questions gain one).

**3. Tax on stock receipts (SGP-006):** `stock.receive` takes an optional `tax_code` per line (a purchase code). The
unit cost given is before GST; the GST is the line's cost × the rate on the receipt's day, rounded per line, half away
from zero:
- registered and the code claimable (`TX`): the GST is input tax (`tax.input_account`) and received-not-billed is
  credited with the cost plus the GST;
- not registered, or the code not claimable (`BL`): the GST is part of the line's cost (the average rises,
  decision 0016) and no input tax is written;
- no `tax_code`: as today.
Phase 2's purchase invoice still clears received-not-billed, now by the amount owed.

**4. The F5 return.** A core subject over document lines, `tax_line` (core migration 0089, view
`reporting.tax_line`): one row per line of a posted document with a tax code (sales, invoices, refunds signed below
zero, stock receipts once they take tax, payout fees), with its day by the business's zone, document type, code, side,
value before tax and tax. **It never looks at a document's status:** what is undone (a void, a reversal) gives its rows
again with the signs turned, on the day it is undone, as the books do. A return that was handed in would change
afterwards otherwise. A code that papers carry keeps its side and whether its tax is claimed (`taxcode.in-use`). The pack's measures are then filters on it (decision 0017):
- Box 1 = value of `SR` sales; Box 2 = `ZR`; Box 3 = `ES`; Box 4 = 1 + 2 + 3;
- Box 5 = value of taxable purchases: `TX` (claimable) purchases before GST. Blocked (`BL`) and `NR` purchases are
  left out: IRAS, "Completing GST returns (F5/F8)", last updated 9 December 2026, read 21 December, Box 5 excludes
  "Expenses where input tax is disallowed" and "Purchases from non-GST registered businesses". Pre-registration
  purchases count in the first return only;
- Box 6 = tax of `SR` sales; Box 7 = tax of claimable purchases; Box 8 = 6 − 7;
- Box 13 = revenue, from the revenue accounts over `reporting.journal_line`.
Built otherwise in several points: see 26.8.
The saved report "GST return (F5)" shows the boxes for a period. **Box 8 under S$5** (SGP-002): the report shows
"not payable" with IRAS's reason; nothing in the books changes. Boxes 9 to 12 and 14 to 21 are answered "No" with the
pack's note why.

**5. Cash rounding (SGP-009):** the setting `sales.cash_rounding`: `none` (the default) or `nearest_5`. With
`nearest_5`, a sale's cash payment may differ from its total by the rounding to the nearest 5 cents (a last cent of 1,
2, 6 or 7 goes down, of 3, 4, 8 or 9 up); the difference is posted to the cash rounding account.
`kernel.sale_lines_agree` takes the rounding: payments + rounding = total. Card, PayNow and invoices are never rounded.
The tax is unchanged.

### 26.3 What it must do (the task's tests)

| Test | Expected |
|---|---|
| `sgp_001_the_worlds_quarter` | Boxes 1 to 8 and 13 for `shop-small`'s first quarter equal the key's |
| `sgp_002_net_gst_under_five_dollars` | Box 8 S$4.99: "not payable", with the reason; no entry written |
| `sgp_003_three_lines_of_3_84` | three lines at S$4.19 including GST (S$3.84 before): `line` S$1.05 tax (0.35 each), `document` S$1.04 (12.57 × 9 ÷ 109); each refund gives back its own document's |
| `sgp_005_the_rate_at_new_year` | a sale on 31 Dec 2023 at 8 %, one on 1 Jan 2024 at 9 % |
| `sgp_006_not_registered_buys_with_gst` | the GST in the receipt's cost; the average rises by it; no input tax |
| `a_registered_receipt_claims_its_gst` | `TX`: input tax written; received-not-billed is cost plus GST |
| `a_blocked_receipt_costs_its_gst` | `BL`, registered: as SGP-006 |
| `sgp_007_registered_from_1_march` | 28 Feb `SR` refused (`tax.not-registered`, naming 1 Mar); 1 Mar taxed |
| `registration_never_backwards` | `valid_from` on or before the last sale's day refused, naming it |
| `sgp_009_a_cash_sale_of_12_32` | S$12.30 paid in cash; 2 cents to cash rounding; tax unchanged |
| `card_is_never_rounded` | a card payment of S$12.30 for S$12.32 refused as today |
| `sgp_010_an_upgrade_with_a_new_rate` | the new row applies from its day; earlier sales keep their tax |
| `mod_002_without_stock` | the pack in a business without Stock: Sales sections load, Stock's skipped |
| `the_f5_by_line_and_by_document` | the boxes agree with the documents in both rounding modes |
| `the_pack_says_it_is_not_reviewed` (decision 0021) | `pack.describe` and the F5 report carry "Not reviewed by a qualified accountant. Check it before you file."; the words go only when the pack's own manifest names a review (who, which day), never by a setting |

### 26.4 Breaks (to be listed in full with the tests)

The registration check removed; registration read on today instead of the document's day; the backwards check
removed; a blocked receipt's GST written as input tax; the cash rounding applied to card; the rounding's sign turned;
Box 6 counting `ZR`; refunds not signed in `tax_line`; what is undone left out, or on the day of its paper; Box 8's S$5 line moved to S$0.

### 26.5 Size

About 3 days: the pack and its tests 1, registration and receipts 1, the F5 subject, measures and report 1.

### 26.6 Decided (the draft's questions, answered)

1. **`NR` is a code** for every sale and purchase while not registered: every line already names a code, imports can
   map to it, and the F5 leaves it out.
2. **Cash rounding to the nearest 5 cents only.** IRAS allows rounding up or down if applied consistently; nobody has
   asked for the other, so it is later.
3. **A registration IRAS backdates** (approved after its effective date) is out of scope for 7a: the accountant decides
   how to book the GST owed on sales already made, and the refusal names this case and points to a manual adjustment.
4. **Box 5 leaves out `BL` and `NR`:** IRAS's own list (26.2, change 4).
5. **Country packs live in `packs/country/`**, beside `domain`, `trade` and `reference`; this one is `sg-1.0.toml`.
6. **SGP-008 is task 9a's**, with the grouped orders kind it needs.
7. **The settings are `tax.registered` and `sales.cash_rounding`**, beside the `tax.rounding` (`line` or `document`)
   that task 5a built; section 7's `gst_registered`, `gst_rounding` and `cash_rounding` are renamed in place.
   `tourist_refund` is not a setting: the tourist refund boxes are answered No.

### 26.7 As built, the pack and the registration (27 December 2026)

Two versions of the pack: 1.0 has the rates, codes, accounts and the rounding, 1.1 the registration. Cash rounding and the return come with
later ones. Where this differs from 26.2:

- **`tax.rounding` is `document` until somebody changes it:** IRAS's subtotal method, word for word. `line` rounds each line's sum, which is neither
  of IRAS's two examples: three pens at 1.28 on one line give 0.35, item by item they would be 0.36. A real item-by-item method isn't built.
- **`tax.registered` has no value until the business gives one.** While nobody has said it, each line names its code and none is judged: an
  upgrade takes GST from no shop that charges it. A line without a code is then refused, and the refusal names the setting.
- **Not registered, a line needs no code:** it stands under `NR` (`tax.unregistered_code`). Every other code is refused, `tax.not-registered`:
  a line under `ZR` would stand in box 2 of a later return.
  **Registered, `NR` is refused** on what is sold (`tax.registered`), an old quote's line too.
- **Registered needs a number** in force on that day (`tax.registration-no`). What it looks like isn't judged. It can't be taken away for a day on which the
  business is registered.
- **A setting marked `until_used` may begin on a past day** while no paper with a tax code stands on it or after it: a shop that was registered in 2022 and starts
  today says so. Afterwards it is refused as `setting.used`, with the first paper and the first free day. It takes the place of
  `tax.registered-backwards`, and holds for `tax.rounding` too.
- **A fee's GST is claimed by who is registered on that day;** otherwise it stays in the fee. IRAS lets a first return claim GST from before the
  registration, under conditions; the ledger says `claimable = no` and doesn't work it out.
- **The set-up's next steps** name `--valid-from <day>` for a setting that has a day, and both values of a yes or no.
- **A pack for tests says that it is one,** and a country's own pack is refused beside it: what the first made can't be handed over.
- **A country's pack is "not reviewed"** until its own file has a table `[review]` (decision 0021).

### 26.8 As built, the return (27 December 2026)

Three changes, by what a shop needs first: the return; then a tax code on goods received; then keeping what was filed. The first is version 1.2 of the
pack. IRAS, "Completing GST returns (F5/F8)", last updated 9 December 2026, was read again on 27 December. Where this differs from 26.2:

- **A section of its own, `[[tax_returns]]`, and the read `taxreturn.get`,** not a saved report: a report can't add box 4 from whole dollars or
  name what it leaves out. The pack has the boxes, the codes and the authority's words; the core knows no box and no country.
- **Each box twice:** exact, and as it is entered. Boxes 6 to 8 with cents, the others with the cents dropped, not rounded. Box 4 adds what is entered.
- **Box 5 holds `TX` and `ZP`:** "zero-rated purchases" belong to it.
- **Box 8 under S$5.00** is neither paid nor refunded, on either side of nought. Box 13 below nought is shown and not offered to enter.
- **Boxes 9 to 12 and 14 to 21 are named as not covered,** each with the reason. Never "No" or 0 in the owner's name.
- **What stands in no box is said:** codes left out on purpose, any other code, tax charged before the registration or after its end, another
  currency, entries by hand on the tax accounts or on those of box 13, papers without a code, and the goods received.
- **Any whole months, twelve at most,** cut to the days of the registration. With a gap in them they are two returns: `taxreturn.two-registrations`.
- **The whole business or nothing:** `taxreturn.whole-business`.
- **Nothing is kept of a filing yet.** A paper recorded later changes an old quarter, and the return says so at its head. `reporting.tax_line` has the
  row's `event_seq` ready for it, and whether the business was registered on the paper's day.

### 26.9 As built, the tax of goods received (27 December 2026)

Point 3 of 26.2, in core migration 0109 and `stock.receive`'s `tax_code` on each line. Where it differs or says more:

- **Rounded once for each code of a delivery,** and spread over its lines by their worth, not line by line: a supplier's invoice adds up first, and the
  input tax claimed is the invoice's. The business's own `tax.rounding` is of its own papers and isn't asked.
- **By the day the goods came:** the rate, and whether the business was registered. While nobody has said it is or isn't, the tax is claimed, as with a
  payout's fee.
- **Registered, `NR` is refused** (`tax.registered`): a supplier without GST needs no code. A code for sales, or an unknown one: `stock.tax-code`.
- **A receipt with a code has its lines and total on its paper,** the tax in it, and is found by `reporting.tax_line`, which knew its side. Its lines without
  a code stand there too, and the return counts them. One without any code is as before: no lines, no total.
- **The guard on a cost far from the last** compares what was typed, before tax. **The tax and what is owed are of the class `cost`:** they tell the cost.
- **`taxreturn.get --box 5` names the supplier of a receipt** (`kernel.bought_from`), whose invoice it is compared with: an organisation's name to everybody
  who may read the return, though a party's name is of the class `personal` elsewhere; a person's only to who holds it, and logged.
- **What was paid for a unit has the tax in it where nobody claimed it** (`kernel.paid_for`): an undoing measures what is left against that. An entry that
  settles what was sold before its delivery was entered has no paper, so the return counts the delivery's tax once.
- Not here: imports, returns to a supplier, the supplier's own figure of the tax where it differs. A tax invoice's day and number: 26.10.

### 26.10 As built, the tax invoice of a receipt (28 December 2026)

IRAS, "Claim Input Tax in the Correct Accounting Period", last updated 24 June 2026, read on 28 December: input tax is claimed "in the accounting period
corresponding to the date shown on the tax invoice". 26.9 claimed it on the day the goods came. Core migration 0111 and the stock module's 0015:

- **`stock.receive` takes `invoice` and `invoiced_on`,** both or neither; **`stock.invoice`** says them later or puts them right. No money moves, so no approval
  is asked. `kernel.purchase_invoice` keeps each, and the last one holds.
- **The table is under the audit chain:** `kernel.wrote` has a part for it, only where the event wrote a row, so that older events keep their digest;
  `kernel.verify_rows` looks for rows of no event.
- **`reporting.tax_line` stands a receipt on its invoice's day,** at its first moment where the business is. What undoes it stands on its own day, or on the
  invoice's where that is later: a claim never goes back before it came. `document_day` stays the goods' day, as rate and registration do.
- **Without an invoice's day the day the goods came counts,** as before, and the return names the receipts (`no-invoice`), by number and with their tax.
- **Warned of, never refused:** the same number of the same supplier on another receipt; a tax that moves to another month; an invoice of a day without a
  registration, whose tax no return has.
- **The return names a tax that moved** (`moved`): it counted on a day outside the return until its invoice was said, and that day's month was over by then. The
  person who files hears it, who seldom is the one who typed. Each with its number and that day; nothing is known of what was filed.
- Not here: several invoices for one receipt, import permits, a platform's fees (the day of the payout counts), and what was filed.

## 27. Task 9a in detail: the grouped orders import

Section 5.6 gave the import of a platform's orders; this section is what task 9a builds, on main after sections 25 and
26. Cases: IMP-015 to IMP-020, SIM-022 (an order that does not add up) and SGP-008 (moved here by section 26). The
refunds and payout transactions kinds are task 9b.

### 27.1 What exists

- **The import** (M7, tasks 6a to 6e): upload, mapping, preview, apply and cancel. `ImportKind { kind, command, record,
  key_target, update, synonyms }` (`ledger-control` imports.rs); `Planner::row(cells, situation)` makes each row one
  `RowPlan`: `Done`, `Held`, `DuplicateOfRow`, `DuplicateOfRecord`, `Fault` or `Command`. The gate reads a batch in
  pages of row keys (`row_key(file, mapping, row)`) and looks existing records up by the kind's `key_target`. One row
  is one command and one event.
- **A module's kinds** (task 6a): the seam `ImportColumns` (`targets`, `column_only`, `row`) lets a module shape the
  fields of its kind; `customers` is the first.
- **A document's outside reference** (task 2a, 0055): unique per business and source (`document_outside_ref`); a second
  record with the same pair is refused in `kernel.make_document`, `document.outside-ref-taken`, naming the first
  document, and its transaction is rolled back, so no number is lost.
- **A sale** (task 5a): `sale.record` takes lines (SKU, quantity, price, discount, tax code), an order discount spread
  over the lines, payments by method, a party, `source` and `outside_ref`, and `effective_at`. Its tax is worked out
  by the codes' rates and `tax.rounding`. **No shipping**, and no way to state the tax.
- **Refunds** (task 5c): `refund.record` of what is left of a sale, restocked or not.
- **Stock** (task 4): receipts from a supplier (credited to received-not-billed), moves, adjustments and counts.
  **No opening:** a count carries no cost, and a receipt books the wrong account for stock a business already owns.
- **Tasks:** the core kind `flag` (0060) for anything a person must look at.

### 27.2 The changes

**1. Grouped kinds** (the core's import):
- `ImportKind.group_by: Option<&str>`: the field whose value makes one group (an order's `Name`). None: one row is one
  command, as today.
- **A group's rows are together.** An export lists an order's rows one after another; a group key seen again after
  another group is a fault of both groups, naming the rows (`import.group-split`). This keeps a page's reading local.
- **A page holds whole groups:** `limit` rows, extended to the end of the last group it starts.
- **One plan per group:** the planner checks each row as today, then the module assembles the group's inputs
  (`ImportColumns::assemble(rows)`), giving one `RowPlan` that names its rows. A fault on any row faults the group,
  naming that row (IMP-018). The preview shows a group as one line with its row numbers.
- **Apply** runs a group's command once: one event (IMP-015).

**2. The orders kind** (the sales module): command `sale.record`, record `sale`, `group_by` = the order's name,
`key_target` = the order's `Id` (the sale's `outside_ref`, under the batch's `source`), `update` none.
- **Columns** (the platform's documented export, section 3): name, id, created at, line SKU, quantity, price and
  discount, total, taxes, shipping, payment method, financial and fulfilment status, cancelled at. The customer's
  e-mail is personal and maps to a party only when the business maps it (task 6a's rules).
- **What is booked** (5.6): Total, Taxes and Shipping as stated. **A correction to 5.6:** its goods amount
  (Total − Taxes − Shipping) is right only when the export's prices exclude tax. Ledger's prices include GST (section
  5, "GST-inclusive prices"), and a Singapore shop shows the public GST-inclusive prices, so in its export the Taxes are
  inside the Total, not added to it. With Taxes subtracted, every order would show its tax as an extra discount.
  - The mapping states `prices_include_tax` (default true). Goods, GST included = Total − Shipping; the order discount
    = the lines' value (price × quantity − line discount) − the goods.
  - An export whose prices exclude tax (`prices_include_tax: false`) is refused at mapping for now: "this business
    records GST-inclusive prices" (an exclusive-price import is later work).
  - The order doesn't add up when the order discount is negative or the Taxes exceed the goods plus shipping: the group
    is a fault with the figures, and a `flag` task for a person (SIM-022). Nothing is booked for it.
  - `shop-online`'s export states its Total the same way (GST included), so the simulator and the import agree.
  - **What the sources say** (read 22 December 2026):
    - IRAS, "Displaying and quoting prices": "If you are GST-registered, you must display and quote prices inclusive of GST to the
      public."
    - The platform's help page on exporting orders: "orders with multiple line items display their additional line items on
      separate lines"; Subtotal is "The order's subtotal before shipping and taxes"; Total is "The total cost of the order". It
      doesn't say what Subtotal and Total hold when prices include tax. Its page on tax-inclusive prices gives the tax inside a
      price as "Tax = (Tax Rate X Price) / (1 + Tax Rate)".
  - **So the file proves it, not the setting.** For each order with Taxes above 0, to the cent:
    - Subtotal + Shipping = Total: the tax is inside. This is what the import books.
    - Subtotal + Shipping + Taxes = Total: the tax was added on top. The whole file is refused at the preview, whatever the mapping says,
      naming the first such order: "order #1042 adds its taxes to the total: this export's prices don't include GST".
    - Neither: the order's group is a fault with its figures (SIM-022), and the rest of the file goes on.
    With Taxes above 0 the first two can't both be true. An order without tax passes either way.
  - Not proven yet: the first rule on a real shop's export. The simulator writes it, so our own tests can't disprove it. A founding
    shop's first file is checked by a person before it is applied, and the preview shows the three figures.
- **A duplicate** (IMP-016): an order whose `Id` the business already holds under that source is shown as "duplicate
  of S-000981" and skipped. Apply treats `document.outside-ref-taken` from a race as skipped too. An overlapping
  export (Monday's, then Monday to Tuesday's) is caught the same way.
- **`on_duplicate: update` is refused** for orders at mapping (IMP-019): a sale is corrected by a refund or a reversal.

**3. Changes to a known order:**
- **Newly cancelled** (the row has `cancelled at`, the sale has something left): the plan is `refund.record` of what
  is left, restocked if the order was not shipped (IMP-017). Shown in the preview as "cancelled: refund of …".
- **Newly shipped:** the sales module keeps `mod_sales.fulfilment` (document, shipped on, event): a row is written, no
  entry. Shown as "shipped".
- **Anything else changed** (a total, a line): shown, "changed in the export: not booked", never booked.

**4. Shipping on a sale:** `sale.record` takes `shipping` (an amount, tax included, and a tax code). It is written as a
document line without a variant, kind `charge`, description "shipping", and posted to the setting
`sales.shipping_account`; its tax as any line's. A counter sale may use it too.

**5. A stated tax (SGP-008):** `sale.record` takes `tax_stated`, only with a `source`.
- The tax is worked out as today, then the stated amount is BOOKED, spread over the taxed lines by
  `kernel.sale_spread` (the `document` method's spread), so the lines and the GST line add up to the platform's
  figure (section 7.4).
- Within 1 cent: nothing else. Over 1 cent: a `flag` task for a person, naming the order, the document and both
  figures, and the answer's `tax_differs_minor`. Never corrected.
- Refused when no line is taxed but the stated tax is above 0 (a mapping error), and when the business is not
  registered (section 26).

**6. The stock opening (IMP-020):** Stock's `stock.open` (variant, location, quantity, unit cost, day): a receipt from
the core's opening boundary, Inventory debited and the opening balance account credited, once per variant and
location, refused when that pair already has movements (`stock.open-after-movements`). The kind `stock_levels` maps
an inventory export onto it: quantity = On hand − Committed (5.6); the cost from the export's cost column, or a
fixed value, else the row is a fault ("a unit cost is required").

### 27.3 What it must do (the task's tests)

| Test | Expected |
|---|---|
| `imp_015_an_order_of_three_rows` | One S- with three lines, one event; preview: one line naming rows 2 to 4 |
| `imp_016_the_same_file_twice_then_an_overlap` | Second apply: all duplicates, skipped; the overlap books only the new orders |
| `imp_017_cancelled_before_shipping` | A later export with `cancelled at`: a refund of what is left, restocked |
| `cancelled_after_shipping_not_restocked` | The same, shipped: refunded, not restocked |
| `imp_018_a_fault_on_row_2` | The group faulted, naming row 2; nothing booked for the order |
| `imp_019_update_refused` | `on_duplicate: update` on orders refused at mapping |
| `imp_020_the_opening` | On hand 10, committed 3: 7 opened at the given cost; a second opening refused |
| `a_group_split_across_the_file` | Rows 2-3 and 7 with one name: both groups faulted, naming the rows |
| `a_page_never_splits_a_group` | `limit` 2 on a three-row order: the page holds all three |
| `sim_022_an_order_that_does_not_add_up` | A fault with the figures and one `flag` task; nothing booked |
| `taxes_inside_the_total_are_no_discount` | Lines S$109, Taxes S$9, Total S$109, no shipping: order discount 0, GST 9 |
| `prices_excluding_tax_refused` | `prices_include_tax: false` refused at mapping |
| `the_file_shows_tax_added_on_top` | Subtotal S$100, Taxes S$9, Total S$109, mapped as inclusive: the file refused at the preview, naming the order; nothing booked |
| `an_order_without_tax_passes` | Taxes 0: Subtotal + Shipping = Total; booked |
| `sgp_008_taxes_off_by_3_cents` | Booked as stated; one `flag` task naming both figures; `tax_differs_minor` 3 |
| `a_one_cent_difference` | Booked as stated; no task |
| `tax_stated_needs_a_source` | Refused on a counter sale |
| `shipping_on_a_sale` | A charge line, no variant, to the shipping account, taxed |
| `newly_shipped` | A fulfilment row; no entry |
| `a_changed_total_is_shown_not_booked` | Preview: "changed in the export"; apply books nothing for it |
| `a_race_on_the_same_order` | Two imports at once: one sale; the other skipped as a duplicate |

### 27.4 Breaks

Taxes subtracted from an inclusive Total (the tax booked as a discount); the tax-on-top check left out (S$9 booked as a discount on every order); the check stopping at the first order only; the group key ignored (one sale per row); a page that splits a group; a fault on one row that books the rest; the
duplicate check skipped (two sales for one order); `outside-ref-taken` counted as a failure; a cancel restocked after
shipping; the stated tax ignored; the flag at 1 cent, not over it; the spread not summing to the stated tax;
`tax_stated` taken without a source; the opening on committed units included; a second opening taken.

### 27.5 Size

About 4 days: grouped kinds 1, the orders kind and shipping 1, known-order changes 0.5, the stated tax 0.5, the stock
opening 0.5, breaks and report 0.5. Section 5.8 counted 2.5 for tasks 9a and 9b together; shipping, the stock opening
and the stated tax were not in that count.

### 27.6 Decided (the draft's questions, answered)

1. **A group's rows stand together** in the file, as the exports list them; a group found again further on is a fault. Reading stays by page.
2. **Shipping is a charge line on the sale,** not a document of its own: it is part of the order.
3. **`mod_sales.fulfilment` is built now:** whether an order was shipped decides whether a cancel puts its goods back.
4. **The opening's counter account** is the core's opening balance account (M7's opening journals), so an accountant sees one opening.

### 27.7 Corrections (23 December 2026)

Found when the platform's own help pages on its files were read again, and the code. Where they differ from the text above, these hold.

1. **An order has two names, and the books keep the wrong one for everything that follows.** The orders file has `Id` (a long number) and `Name` (`#1042`). 27 keeps
   `Id` as `outside_ref`. The payout file names an order by its **number**, and `mod_sales.payout` looks for `outside_ref` (sales 0005:61): no row of
   a real payout would ever find its order, and people say "#1042" too.
   - `sale.record` takes `order_name` (text, only with a `source`), kept in `mod_sales.platform_order` (document, source, name, shipped on, event), which takes the place
     of `mod_sales.fulfilment`. Found, in this order: by name, by `outside_ref`, by our number. `#1042` and `1042` are the same.
   - `mod_sales.payout` is restated with that look-up. Test: the payout's row finds the order by its name. Break: the look-up by id only.
2. **A group's rows may stand anywhere in the file** (27.2 point 1 and 27.6 point 1 said together, else a fault). Payout rows of two payouts can be mixed, and a person who
   sorted the sheet did nothing wrong. A page is the groups whose FIRST row is in it, their rows fetched by the key, as `first_row` is found today.
   `import.group-split` goes. New fault instead: two `Id`s under one `Name`. `a_group_split_across_the_file`: rows 2, 3 and 7 are one order, all named.
3. **A document that was reversed keeps its reference for ever** (0055's unique index; 0067's `payout.duplicate`): 35 orders brought in with a wrong tax code
   and reversed can never come in right. On a shop's first day that is the likely case.
   - The index holds only for documents that stand (not `reversed`, not `voided`).
   - **Never by itself:** an order reversed on purpose would come back with the next overlapping export. So a reference whose last holder is reversed is refused as today, with
     words that name the way: `again`, naming that document (`--again S-000981`), on `sale.record`, `invoice.issue`, `payout.record`, `refund.record`.
   - By file: shown as "S-000981 was reversed: not booked again", skipped; the mapping's `reversed: again` (off by default) books them.
   - Tests: the reversed order in an overlapping export stays out; with `again` one stands; two at once: one. Breaks: the index without its condition; `again` taken for one that stands.
4. **Unpaid orders are not sales** (27 lists the financial status and never says what it does). `paid`, `partially_refunded`, `refunded`: booked. `pending`, `authorized`,
   `partially_paid`: "not paid yet", skipped, and the export after the payment brings them. `voided`, `expired`: skipped, saying so. Another word: a fault naming it.
5. **An order paid two ways:** the file writes the methods joined by " + " and never how much each paid. A fault: "paid by card + gift_card, the file doesn't say how much each:
   record it by hand". Never all on the first.
6. **An order that was partly refunded before its first import** is booked whole; the question of 30.2 point 2 opens with it.
7. **`stock.open` is built already** (stock-open, 0076), so 27.2 point 6 leaves T9a; the kind `stock_levels` and `imp_020` go to T9b.

8. **A refund line may name a charge line** (27.2 points 3 and 4). `kernel.record_refund` finds its lines through the variant, so shipping could never be given back, and a cancelled order of
   109.00 with 5.00 shipping gave back 104.00.
   - `lines: [{line: 3}]` names the charge line by its number. It is given back whole or not at all: no quantity but 1, `refund.charge-whole`. It moves no goods and has no cost.
   - What is left of a sale, an invoice's `credited` and a cancelled order's refund all count it. The last `record_refund` of the chain is restated.
9. **A group and its page.** Two columns: `Name` makes the group, `Id` finds the record. Empty `Id` cells are ignored (only an order's first row carries it); an empty `Name` is a fault of its row.
   The group's key is its first row's. The outcome is written to each of its rows. The answer counts both: `counts` rows, `groups` groups.
10. **A seventh outcome, `skipped`, with its reason** ("not paid yet", "voided", "S-000981 was reversed: not booked again"). It counts as settled: a batch of done, duplicates and skipped is
    `applied`. The step that records an apply plans with the mapping's fields for these kinds, else it could not see a status.
11. **Four look-ups prefer the document that stands,** as a reference can now have two: `kernel.make_document`, `kernel.record_payout`, and `mod_sales.payout` by name and by `outside_ref`.
    - A name taken by another standing sale of the same source: `sale.order-name-taken`, checked under the business's write lock. No index can say it: the name and the status are in two tables.
    - `stock.receive` takes `again` too: a supplier's delivery note is kept under the same index.
    - The same file after a reversal: a row that is done, and whose document is reversed, says so.
12. **The kind is part of the row's key, for every kind that is new from here on.** One file mapped the same way under two kinds would else read "done" with nothing done. The kinds of today
    (`parties`, `items`, `opening_balances`, `customers`) keep their keys: another key would let an old file in twice.
13. **An order of 0.00** is a fault in `sale.record`'s own words, "a sale of 0.00 is not a sale: goods given away are a stock adjustment", and one `flag` task an order.
14. **A question is asked once.** SIM-022's task and point 13's keep the figures they asked about. After a person closed one, only other figures open a new one: tomorrow's overlapping file asks
    nobody twice. `import.apply` opens them, in the transaction that records the page, through a hook of the module; the preview says it would ask.
15. **What a mapping must say, beside the columns** (its fixed values):
    - `source`, `location`, `tax_code`, `shipping_tax_code`, `untaxed_tax_code`. A line the file marks as not taxable (`Lineitem taxable` false) takes the third; without it such a line
      is a fault, never taxed in silence.
    - `method.<word>`: which way to pay of the business the platform's word is, the word compared as headers are. A word without one is a fault naming it.
    - `reversed`: `skip` (as it is) or `again`.
16. **Currency:** an order in another currency than the business's is a fault. `sale.record` takes none, and USD 100.00 would be booked as S$100.00.
17. **Time:** an order's `Created at` is read as the platform writes it, `2026-12-22 14:03:11 +0800`. Without its offset it is a fault: which day it was would be a guess.
18. **Who applies a daily file: a manager.** Each order is of another day than today. An agent prepares and previews; its page is refused (`agent-other-day`). For `staff`, `sale-back-dated` holds
    each order by itself. One request for a whole file is a task of its own after T9b (T9c).

19. **Cancelled is not given back.** A shop may cancel an order and keep the money, or a part of it. `refunded` ("Refunded Amount") is required, as a part can be given back without a
    cancellation: whatever the platform gave back and the books don't have is a question, asked once.
    - Refunded = Total: the refund of what is left (IMP-017). Anything less, 0.00 too: nothing is booked, and one question with both figures. What the books gave back already is no question.
    - Cancelled, given back in full and never shipped before it first came in: `skipped`, "cancelled before it came in: nothing to book". Shipped, or not all given back: booked, and the question opens with it.
20. **Subtotal + Shipping = Total is asked of every order,** not only where Taxes are above 0. A business that isn't registered would have no check at all, and a gap would become a discount.
21. **The day of a sale is the day it was paid** (`paid_at`), else the day it was made: an unpaid order is no sale (4).
22. **The source is typed for each file and is half of the key.** An order whose id, name and total all stand under another source is a fault: "S-000981 is this order already, from shop: use that source". All three,
    so that two platforms with short ids don't meet.
23. **A known order that changed is asked about, once:** another total, or other goods at the same total (a size swapped before it was shipped). The task has both lists and both totals; the books stay as they are.
24. **An order without tax, with taxable lines,** is most often sent abroad: the fixed value `export_tax_code` is the code of its lines and its shipping. Without it the tax is a question, as in point 5 of 27.2.
25. **The platform's file has columns of its own called `Source` (web, POS) and `Location`.** A header is never proposed for a field that is one value for the whole file.
26. **Each look has its index:** an order by its name, by its id under its source, by our number, in turn, stopping at the first that finds. The plan of each on 100,000 documents is in the report.
27. **One file a shop.** The mapping has one location, and the platform's column `Location` is the till that sold. Two places in it refuse the whole file, as a tax on top does: "this file has till sales of Bugis and
    Tampines: one file a shop" (`import.two-shops`). Empty cells, online orders, don't count. A map from their places to ours is later work. Test: `till_sales_of_two_shops_are_two_files`; a break lets them through.
26. **Each look has its index:** an order by its name, by its id under its source, by our number, in turn, stopping at the first that finds. The plan of each on 100,000 documents is in the report.
28. **After a second reader (26 December 2026).** A row's warnings are the command's own, beside its line, and `warned` counts the lines by what they warn of, in the preview and the apply: who may do a thing
    without asking is told of it, and in a file somebody else prepared there is no other place to tell them. The answer names who brought the file in and who mapped it.
    - **Personal is a word of the kind** (`personal: true`), no longer "it makes parties": the platform's file makes sales and has every buyer in it.
    - **An id is one order's:** a file with ids a spreadsheet rounded (`5.12E+12`) is refused whole (`import.rounded-ids`); one id under two names is a fault, within a page and against the books.
    - **`tax_short`,** a fact of `sale.record`: how much less tax is stated than the codes give, beyond a cent. In Sales 1.5 it waits for staff and agents.
    - **Shipping given back alone counts as given for goods that stayed away,** as in 1.4: who types the shipping types what the bound sees.

**Tests:** `cancelled_is_not_given_back`; `cancelled_before_it_came_in`; `an_order_without_tax_adds_up_too`; `the_day_it_was_paid`; `the_source_typed_differently`; `a_changed_order_is_asked_about_once`; `an_order_sent_abroad`.
Every file of the tests has the platform's header line, all columns in its order.
**Breaks:** what was given back not read; nothing given back asks nobody; the cancelled one booked; the sum asked only with tax; the last look first; the day it was made; the other source not looked at; another platform's order taken for this
one; the change only shown; other goods no change; the order sent abroad taxed as at home; the platform's `Source` taken for the mapping's; a failed command that leaves its question.

**More tests:** `shipping_goes_back_with_a_cancelled_order`; `a_charge_line_goes_back_whole`; `a_batch_of_done_and_skipped_is_applied`; `the_name_finds_the_sale_that_stands`; `a_name_taken_by_another_sale`;
`a_delivery_note_again`; `one_file_under_two_kinds`; `an_order_of_nothing`; `a_question_is_asked_once`; `an_order_in_another_currency`; `a_word_for_a_payment_nobody_mapped`; `a_line_not_taxable`; `a_time_without_its_offset`;
`an_agents_daily_file_waits_for_a_person`.
**More breaks:** the charge line left out of what is left; a charge line given back in part; `skipped` counted as failed; the record planned without the fields; a look-up that takes the reversed one; the name's
check without its source; the key without the kind; the key of an old kind changed; the figures not remembered; the currency unread; an unknown word booked as the first method; the untaxed line taxed; the offset dropped.

**27 December 2026: `tax_code` may be left out of the mapping** by a business that isn't registered for tax (26.7). Its lines and its shipping then name
none. One that is registered is told at each order, and so is one that isn't when the platform charged tax all the same: neither is booked. With a `tax_code` but no `untaxed_tax_code`, a line the file marks as not taxable is still
a fault. A file over the day of the registration takes two passes: without the code, then with it.

## 28. Task 7b in detail: the Singapore invoices, receipts and credit notes

Section 7.5 is the intent; this section is what task 7b builds, on main after task 7a. Case: SGP-004. IRAS, "Invoicing customers", last updated 2 November 2026, read
22 December 2026, is the source of every field below. Not reviewed by an accountant (decision 0021): the pack's notice covers its templates.

### 28.1 What exists

- **Templates** (task 3, 20.2.4): `control.template`, chosen by a condition over a document's facts (`total_with_tax`, `tax`, `before_tax`, `date`, `doc_type`, `line_count`), drawn as text and as a page.
  A document with no template that holds is refused (`template.none`).
- **The names a template may use:** header `number`, `date`, `business_gst_no`, `customer`, `customer_uen`; columns `description`, `sku`, `quantity`, `unit_price`, `tax_code`, `tax`, `line_total`; totals `before_tax`, `discount`, `tax_by_rate`, `total`, `cash_rounding`.
- **The customer's name** is shown to a session with the personal class, and its read is logged.
- From task 7a: `tax.registered`, `tax.registration_no`, `tax.business_address`, the party fields `uen` and `address`, cash rounding.

**What is missing:**
1. The supplier's name and address, the customer's address, and the number and date of the invoice a credit note corrects.
2. **A missing field is left out in silence:** a header field without a value isn't printed. A tax invoice without the customer's address would look finished and not be one: "Missing or incomplete information may result in your customer being unable to claim input tax."
3. A condition can't ask whether the business was registered that day, or whether the document names a customer.
4. **What was sold, in words.** `description` is in the list, but nothing fills it: the lines of a sale, an invoice, a refund and an exchange carry the SKU and no words (`0064`, `0066`; only a payment's and a payout's lines have any). A template that names it prints an empty column. IRAS asks for the description on every form but the receipt.
5. **A shop with no country pack has nothing to give its customer.** A sale prints as the internal journal voucher, its text form is refused, and an invoice needs a reference pack that is made for the tests.
6. **When an invoice is due** isn't on it, though `invoice.issue` takes and keeps `due_on` (22.2.6 left it to this task).
7. **The page is the text form set on A4:** the columns stand apart by bars, the amounts aren't under each other.

### 28.2 Which document is printed

| Document | Business registered that day | Template | Title |
|---|---|---|---|
| Invoice, over S$1,000 with GST | yes | `sg-tax-invoice` | Tax Invoice |
| Invoice, up to S$1,000 with GST | yes | `sg-simplified` | Tax Invoice |
| Sale to a customer with an address or a UEN, over S$1,000 | yes | `sg-tax-invoice` | Tax Invoice |
| Sale, any other | yes | `sg-receipt` | Receipt |
| Refund of an invoice over S$1,000, or of a sale over it to a customer with an address or a UEN | yes | `sg-credit-note` | Credit Note |
| Refund, any other | yes | `sg-credit-note-small`: the same, but it waits for no customer's address | Credit Note |
| Invoice, sale, refund | no, or no country pack | the Sales pack's own: `invoice`, `receipt`, `refund` | Invoice, Receipt, Refund |

- "You may issue a simplified tax invoice instead of a regular tax invoice if the total amount payable for your supply (including GST) does not exceed $1,000." So S$1,000.00 is simplified, S$1,000.01 is not, and S$950 plus GST (S$1,035.50) is not.
- "If your customer is not GST-registered, you may issue a receipt instead of a tax invoice." The ledger doesn't know whether a customer is registered. A sale to someone unnamed gets a receipt; a sale to a named customer up to S$1,000 gets one too, and it carries what a simplified tax invoice asks for (28.3), so it serves either way.
- A name alone, from a loyalty list, over S$1,000 at the till: a receipt, so nobody who has paid waits for an address. An invoice stays strict.
- **An erased customer's papers print,** with `[redacted]` for name and address, and nobody is asked for either: the shop has to keep them for years.
- A credit note given after the registration ended is the plain refund, by its own day: not in this version, a question for an accountant.
- A credit note must carry its title only "for credit notes issued in relation to rate change"; we print it always.
- **The plain three belong to the Sales pack** (`sales` 1.2), not to the country's: every shop has them from its first sale, in any country, and the Singapore pack holds only the four that need a registration, each with `registered` in its condition. They come last (`order = 900`), so a country's template that holds is taken first.
- **A paper with no GST on it is a plain one,** also in a registered shop: "A tax invoice does not need to be issued: … For zero-rated supplies, exempt supplies and deemed supplies", and "Price payable includes GST" would be untrue on it. The same for one not in Singapore dollars.
- **A receipt waits for no address.** The authority asks for none on it, so no till stands still for one. With the address it also serves as a simplified tax invoice; without it, the answer to who prints it says so, with the command. The two invoices and the credit note are refused without it.
- **A registered business whose paper has tax on it and no registration number is told so, each time and whatever the reason:** the pack forgotten, a template of its own, not in Singapore dollars. The set-up's next steps name the pack too.
- An exchange prints two documents: the credit note of what came back and the receipt or invoice of what went out.

### 28.3 What each shows

Every field of IRAS's list, by our name. **Bold** is new.

| IRAS asks for | Our name | Full | Simplified and receipt | Credit note |
|---|---|---|---|---|
| Title | `title` | "Tax Invoice" | "Tax Invoice"; "Receipt" | "Credit Note" |
| Supplier's name | **`business_name`** | yes | yes | yes |
| Supplier's address | **`business_address`** | yes | simplified: yes; receipt: where it is set | yes |
| Supplier's GST registration number | `business_gst_no` | yes | yes | yes |
| Date of issue, identifying number | `date`, `number` | yes | yes | yes |
| Customer's name | `customer` | yes | where there is one | yes |
| Customer's address | **`customer_address`** | yes | no | yes |
| Description, and its quantity | **`description`** (filled now), `quantity` | yes | yes | yes |
| GST rate | `tax_by_rate` | yes | no | yes |
| Total excluding GST; GST | `before_tax`, `tax_by_rate` | yes | no | GST credited |
| Total including GST | `total` | yes | yes | yes |
| "Price payable includes GST" | `text` | - | yes | - |
| The original invoice's number and date | **`credit_of`** | - | - | yes |
| Amount credited for each description | `line_total`, headed "Total incl. GST" (or "excl.") as on the tax invoice | - | - | yes |
| When it is due (not asked by IRAS) | **`sales.due_on`** | where there is one | where there is one | - |
| Cash rounding, where there is any | `cash_rounding` | yes | yes | yes |
| What each line is: "9%", "Exempt supply" | **`tax_rate`** | yes | no | yes |
| Each type of exempt, zero-rated or other supply, its gross amount | **`other_supplies`** | where there is any | no | where there is any |

A receipt has "serially printed" numbers: ours have no gap and none twice. The customer's UEN is printed where given; IRAS doesn't ask for it.

### 28.4 The changes

1. **`description` is the line's own words, else the item's name on the document's day** (`kernel.item_version`), followed by what tells its variant apart where the business has such fields (`size`, `colour`: "Linen shirt, M, navy"). Read when the document is printed; nothing is stored twice, and documents recorded before today print it as well.
2. **Four header names** in the core's list: `business_name` (the business), `business_address` (setting `tax.business_address` on the document's day), `customer_address` (the party field `address` of the version of that day; personal class, its read logged with the name's),
   `credit_of` ("I-000012 of 2027-01-14", from the link `refund_of`). They come from the core's tables, so no module seam is needed. `credit_of` of an invoice the reader may not see: 28.7, question 4.
3. **`requires`, a list in a template:** the header fields without which the document isn't what its title says. One without a value refuses the print, `template.field-missing`, naming the field and what sets it: "a tax invoice over S$1,000.00 needs the customer's address: set it on P-AMY". The sale stays as it is; only its paper is refused.
   Never "Tax Invoice" with a gap in it.
4. **A field hidden by a class is not a missing one:** a reader without the personal class gets `template.field-hidden`, "the customer's address is not yours to see: ask someone who may print it", without saying whether there is one.
5. **Facts for conditions:** `registered` (the setting on the document's day), `has_customer`, and `customer_known`: an address or a UEN is there. Of the paper a refund corrects: `corrects_type` and `corrects_total`. For a reader without the personal class it is always true, so they are told `template.field-hidden` and not which it is.
6. **The templates of 28.2:** three in the Sales pack's 1.2, four in a pack of their own, `packs/country/sg-papers-1.0.toml`, which requires `sg` and `sales`. *Why not in `sg`:* a template names document types, those are the Sales pack's, and a shop installs `sg` first,
   as it brings the accounts: with the four in it, it would be refused there. The pack also brings the setting `tax.business_address` and the party's fields `address` (personal) and `uen`. A field of the same name, type and class that the business has already is taken as it is, with its values; another is refused, naming what differs. This holds for every pack.
7. **A module's own printed fields:** `Module::printed`, the names it offers (`sales.due_on`, "Due") and one SQL function of the document giving their values. A template names them with the module's word in front; a pack naming one of a module that isn't there is refused as any unknown name is. Two names today: `sales.due_on` in a header, and `sales.paid` in the totals, one line for each payment ("Paid, cash").
8. **The page:** the seller at the top left, the title, number and dates at the right, the customer under the seller; the lines in ruled columns, numbers to the right; the totals under the amounts, the one to pay in the large size; the template's text last. The text form stays as it is: it is read by programs and by agents.
9. **A document voided or reversed** says so across its page and in its text, "VOID" or "REVERSED", with the date. It keeps its number.
10. **Whoever holds the paper can add it up** (decided on seeing the pages, 24 December): quantity x unit price, less what is said under the line, is the line's total; the lines make the subtotal; less the order's discount, and with the tax where prices are before tax, that is the total. Above the total stands only what makes it; tax that is in the prices, and how it was paid, stand under it. A refund's line is what was given back: its share of the order's discount stands at the line.
   What is booked doesn't change. Discount stands there only where the order had one, Subtotal where a discount or a tax follows it; a template that doesn't print `discount` keeps the lines as they are booked, and they make its total.
11. **The answer that books says what its paper waits for** (`paper.waits`): the invoice, the sale, the refund and the exchange ask the template as the print does, in the reader's own session, and warn in the print's words. They never refuse, and a try is told nothing.
   A template's `issue_within` says the days its authority gives, from the paper's day: 30 for a tax invoice in Singapore (`sg-papers` 1.1). The core knows no country's days.

**Not registered:** never the words "tax invoice", "GST", a registration number, a rate or a tax amount, on any of the three plain templates. IRAS, "Goods and Services Tax (GST): What it is and how it works" (30 October 2026): "You cannot charge GST to customers."

### 28.5 What it must do (the task's tests)

| Test | Expected |
|---|---|
| `sgp_004_simplified_then_full` | invoices of S$999.99, 1,000.00 and 1,000.01 with GST: simplified, simplified, full |
| `nine_hundred_and_fifty_plus_gst` | S$1,035.50: full |
| `the_sample_of_iras` | its example: $100.00, 9 %, $9.00, $109.00, every label and figure in its place |
| `every_field_iras_asks_for` | for each template, the rows of 28.3 are there, one assertion each; each `requires` field taken away: refused, naming it |
| `a_full_invoice_needs_the_address` | `template.field-missing`, naming the customer and the command; the invoice unchanged; the address set today is printed, though the invoice is older |
| `a_reader_without_the_class` | `template.field-hidden`; the same words whether the address is there or not |
| `a_walk_in_sale_over_a_thousand` | no customer, or a name without address and UEN: a receipt |
| `a_credit_note_waits_only_where_its_invoice_did` | S$40.00 sold to a name alone and given back: printed at once; a part of a full invoice: waits |
| `an_erased_customer_s_papers_still_print` | the tax invoice and its credit note: `[redacted]`, the number, the sums, the GST |
| `a_slip_in_an_address_is_put_right` | by the refusal's own command, on a paper older than its customer too |
| `an_address_field_of_its_own` | the same type and class: kept, its values printed; another: refused, naming what differs |
| `a_credit_note_names_its_invoice` | number and date; a refund of a sale names the sale; two refunds of one invoice both do |
| `an_exchange_prints_two` | the credit note and the receipt, each its own amounts |
| `every_line_says_what_it_is` | sale, invoice, refund, exchange: the item's name and its size and colour; renamed later, the name of that day; a line with words of its own keeps them |
| `a_shop_without_a_country_pack` | sale, invoice and refund each print as text and as a page, with the seller's name; no "tax invoice" |
| `the_country_comes_first` | both packs installed and registered: the country's; the country's pack removed: the plain one again |
| `due_on_is_printed` | from the input, from the terms, and no line of it where there is neither |
| `the_page_reads_as_an_invoice` | read back from the page: the amounts end at one right edge; the page as a picture in the report, looked at |
| `not_registered_says_nothing_of_gst` | the three plain templates: none of the forbidden words, in text and in the page's text read back |
| `registered_from_1_march` | an invoice of 28 February printed in April: plain; one of 1 March: tax invoice |
| `the_number_of_that_day` | a registration number changed later: an old invoice shows the one of its day |
| `both_rounding_methods` | the pens: 0.36 and 4.20; 0.35 and 4.19: the document's own figures, never worked out again |
| `a_registered_shop_is_told_of_a_paper_without_its_number` | without the pack: told; with it, without tax on the paper, or not registered: not |
| `a_voided_invoice_says_so` | in the text and on the page |
| `the_read_is_logged_once` | one access-log line for name and address together |
| `long_names_and_forty_lines` | the page breaks; the totals never stand alone; Chinese and Tamil names print or are refused, never boxes |

### 28.6 Breaks (to be listed in full with the tests)

The bound at "below" in place of "at most"; the bound before GST; `requires` not looked at; a hidden field told as a missing one; the address of today's version for the name of that day's; registration read today; "GST" in a plain template's text; the credit note's invoice taken from another refund; a void's mark left out;
the address read without a log line; the tax by rate worked out from the total; today's name of an item for that day's; the plain template before the country's; the seller's name left out.

### 28.7 Decided

1. **Which address:** that day's version; if it has none, the first later one that has.
2. **A small sale gets a receipt that carries the whole simplified list,** titled "Receipt". Whether a registered customer can claim with it is IRAS's to say, not ours: the pack's notice names it.
3. **"Tax Invoice" on the simplified one too.** Its list doesn't ask for the title; it is a tax invoice.
4. **`credit_of` is printed for whoever may see the refund,** also where the sale was another shop's: the paper is the customer's. It is the one place where another shop's number shows.
5. **Not done, and said in the pack's notice:** a foreign currency, self-billing, customer accounting, deposits on drinks (BCRS), sending by InvoiceNow (phase 2; a shop whose phase has begun needs another way).
6. **Fonts:** none are in the repository but the tests'; an install takes them from the computer it runs on (M7, 8c). A name the fonts can't show refuses the print, never boxes, and says which letters. Which fonts to recommend for Chinese and Tamil names goes into OPERATING.md after trying them.

### 28.8 Size and order

About 3 days, two pull requests: **first** the Sales pack's part, which every shop needs (`description`, `business_name`, `credit_of`, `sales.due_on`, the currency, the plain three, the void's mark, the page): 2; **then** the Singapore pack's (addresses, `requires`, the hidden field, the four): 1.
The first part needs nothing of task 7a and may be built before it.

## 29. Task 14a in detail: the small door for agents

Decision 0019, point 3. Measured in a practice shop in December: `/mcp` told every agent some 170 tools, 198,000 characters, whatever it might do. An agent
carries that through every talk, and most of it is refused to it.

### 29.1 The changes

- **`POST /mcp/compact`,** beside `/mcp`: the same sign-in, limits, JSON-RPC and envelope; one route function serves both. Three tools, whose texts are the
  same for everybody and under 2,500 characters together:

  | Tool | Takes | Answers |
  |---|---|---|
  | `ledger_commands` | `area`, `find` | with neither, the areas (selling, goods, customers, money, reports, people, business) with how many, and what a shop's day asks for most; else each command's name, what it does, whether it changes anything, and `only` or `propose` where the key's permission narrows it. Sixty at most, and how many more |
  | `ledger_describe` | `name` | what `tql describe` says |
  | `ledger_run` | `name`, `inputs`, and the settings of `/mcp` (`dry_run`, `key`, `change_reason`, `state_token`) | what the command or the read answers, unchanged |

- **Both forms tell only what the key may use now** (`Gate::shown_to`): by the reading of grants that judges a call, an agent's and its person's together. With it
  what somebody may do with a request of their own without a permission: read it, find it, take it back. What only a person does (`Handler::persons_only`: an approval,
  a key made or taken back) no agent is shown. Where an agent's permission and its person's are narrowed differently, it is shown with what both allow.
- **It is a courtesy and no guard.** What isn't told and is called all the same is refused by the gate as ever, and counts as a guess. `ledger_describe` of it
  says `"yours": false` in front: a whole recipe reads like a yes.
- **It knows no places:** what is told may be refused at a shop out of reach. An agent whose shops are not its person's reaches nothing with them, and
  looks like one that works: `ledger_commands` says so (`nowhere`).
- `GET /v1/commands` stays whole: `tql` and programs are built on it, and the names of commands are no secret.

### 29.2 What it must do (the task's tests)

`crates/ledgerd/tests/small_door.rs`, and the unit tests in `small_door.rs`.

| Promise | Test |
|---|---|
| three tools, short, the same for all; how to begin is said at the start | `the_small_door_has_three_tools`, `the_tools_are_short_and_fixed` |
| a clerk's agent is told a clerk's commands, alike in both forms | `an_agent_sees_what_it_may_use` |
| the list and the gate agree: every command and read, for every shipped role and both agents of each | `the_list_and_the_gate_agree` |
| a sale by one door sent again by the other is one sale; the event names the agent and its person | `run_is_the_same_command` |
| what waits for a person waits here too | `what_waits_waits_here_too` |
| found by its words, described, an unknown area named; nothing found says where else to look | `a_command_is_found_and_described` |
| what isn't its to use is described with that said | `a_recipe_is_no_yes` |
| an agent that reaches no shop with its person is told | `an_agent_whose_shop_is_not_its_persons_is_told` |
| narrowed differently for both: what both allow | `an_agent_may_run_only_what_it_and_its_person_both_may` (`ledger-control`) |
| a wrong call says how to put it right, and nothing runs | `a_wrong_call_says_what_is_wrong` |
| a key that guesses rests, whichever door | `a_key_that_guesses_here_rests_too` |
| a new command without an area fails the build's tests | `every_command_has_an_area_and_no_word_two` |

### 29.3 Decided

- Areas go by a command's first word, in one table; the packs don't carry them. What is used most is a fixed list: what people do in a shop is not told to an
  agent by the way.
- Both ways of writing a name are taken, `sale.record` and `sale_record`: an agent that knows the other door shouldn't stumble here.
- `/mcp` stays: a client that can't fill free `inputs` needs a schema for each command.

## 30. Task 9b in detail: refunds, payouts and the first day's stock, from the platform's files

Section 5.6 named three more kinds; this section is what task 9b builds, after task 9a (section 27 with its corrections, 27.7). Cases: SAL-012 by file, IMP-020, SIM-019, SIM-021.

### 30.1 What the files say, and what they don't

Read on the platform's help pages on 23 December 2026. No real shop's file has been seen yet (30.7).

| File | It has | It doesn't have |
|---|---|---|
| Orders | `Refunded Amount` of an order, a running sum | The refund's day, its goods, whether they came back |
| Transaction history | Order, kind (`sale`, `refund`), amount, time, status | The goods |
| Payout transactions | One row a transaction: type, order **number**, payout status, date and id, amount, fee, net, currency; for some regions a GST column | The payout's total. The help page lists it in the payouts file, which has no payout id among its columns |
| Inventory ("all states") | Handle, title, location, on hand, committed, unavailable; SKU is optional | **Any cost** |
| Products | SKU, `Cost per item` | Quantities by location |

**So three things can't be read from a file, and Ledger must not pretend:**
1. **Which goods a refund gave back.** Only a person knows. The file raises the question; a person or their agent answers it.
2. **Whether a payout's rows are all there.** The file can be filtered before it is exported, and no total stands beside the rows.
3. **What the opening stock cost,** unless the product file is read too.

### 30.2 The changes

**1. The kind `payout_transactions`** (Sales): command `payout.record`, record `payout`, `group_by` = the payout id, `key_target` =
the same id under `<source>-payouts`.
- **Inputs of a group:** `reference` = the id, `paid_on` = the payout date, one transaction a row, `net` = the bank's figure when it is
  given, else the sum of the rows' net.
- **The status words** of the help page: `Deposited`, and `Withdrawn` for a payout below zero, are money that moved; `Pending` and `Scheduled` are not yet; `Failed` never was.
- **Rows not paid out yet** (no payout id, or the status pending, scheduled or in transit): shown as "not paid out yet", skipped, no
  fault. The next export brings them.
- **A payout that failed, or a status nobody knows:** a fault of that payout, naming the word. The money isn't in the bank.
- **Two dates or two currencies in one payout, or a currency not the business's:** a fault, naming the rows.
- **A file without a payout id column** (exports before 2026): `reference` may be a fixed value, only when every row has the same payout date.
- **The types,** and what each becomes:

| Type in the file | `kind` | A task for a person |
|---|---|---|
| `charge`, `shop_cash_credit` | charge | - |
| `refund`, `refund_failure` | refund | When the books hold no such refund: point 2 |
| `reserved_funds` | adjustment | - (still the shop's money: it stays in the clearing account until released) |
| `chargeback`, `chargeback won`, `adjustment`, and any other word | adjustment | One `flag` task a payout, with its rows |

  An adjustment moves the bank and the clearing account, and nothing else says what it was: a chargeback, a subscription, a loan's
  repayment. Without the task the clearing account stays wrong in silence. The platform's own word is kept on the row
  (`payout_transaction.platform_type`), as three kinds can't tell a chargeback from a subscription.
- **Is the payout whole?** `net` may be given as a fixed value when the file holds one payout: what the bank received. Another sum is
  refused, `payout.net-differs` (SAL-012). Without it, the preview says of each payout its date, rows, gross, fee and net, and
  "compare 119.45 with your bank: this file can't show whether rows are missing".
- **A row whose order the books don't have** is said in the preview, by its order and amount, and booked. The payout's one task names it beside the adjustments. When the order comes in later, the row takes it, the sale's
  question is looked at, and the task closes once every row is placed. So the order of the files doesn't matter. A sale recorded once more (`again`) takes the rows of the one it stands for.
- **The same payout under another source,** equal in rows, gross, fee and net: a fault, "PO-000003 is this payout already, from shop: use that source".
- **The same payout again:** equal in rows, gross, fee and net: "duplicate of PO-000003", skipped. Different: a fault, "PO-000003 was
  recorded with 12 rows and 119.45; this file has 15 and 160.20". Never skipped: one of the two files was cut. The way out is
  27.7's point 3: reverse it, then record it again.

**2. A refund the books don't have.** After an orders file or a payout, for each known order:
- given back by the platform (`Refunded Amount`, or the sum of the payouts' refund rows) more than the posted refunds of its sale: one open `flag`
  task a sale, "order #1042: S$60.00 was given back, the books have 0.00. Which goods, and did they come back?", with the command
  ready to fill in. The larger of the two figures counts, never their sum: they are one refund seen twice.
- **A cancelled order's question** (27.7, point 19) is this one: one open task a sale, whoever asked first. It is asked at 0.00 too, as its goods never left.
- The refund that makes them equal closes the task, in its own transaction. A later file with a higher figure opens it again.
- **Only money paid back counts in the books' figure:** a refund's payments, and an exchange's difference when the shop paid it. An exchange that paid nothing back must not hide a real refund.
- `refund.reverse` opens the question again, as the books then give back less.
- **The figure is remembered.** After a person closed the task, only a higher figure opens a new one.
- **Money back without goods** (a late delivery, a price change) can't be recorded as a refund yet. The task says what to do then: the money journal to post, from the clearing account to the
  shop's refunds account, its GST not lowered. Closed with a note alone, the clearing account would stay wrong. An amount-only refund line is later work.
- `import.apply` opens these tasks for a known order (it runs no command of its own), in the transaction that records the page; the preview says it would ask.
- Nothing is booked from the figure alone, not even for a full refund: whether shoes came back is not in the file.

**3. The kind `refunds`** (Sales), our own documented shape, for a shop that keeps such a list and for the simulator: command
`refund.record`, `group_by` = `refund`.

| Column | Required | |
|---|---|---|
| `refund` | yes | The refund's own id; the group |
| `order` | yes | Found as in 27.7's point 1: its name, its id, or our number |
| `refunded_at` | yes | The refund's `effective_at` |
| `sku`, `quantity` | yes | One row a line |
| `restock` | yes | Yes or no; one answer a refund, else a fault: "two refunds" |
| `method`, `amount` | yes | What was paid back; the rows' amounts must add up to what the lines give back (`refund.payments`) |

- `refund.record` takes `source` and `outside_ref`, as `sale.record` does, kept as `<source>-refunds`: the same refund twice is a duplicate.
- A sale with nothing left (a cancelled order's refund of 27.2, point 3) is shown as "given back already by R-000004", no fault.
- The rule `refund-limit` holds a row as it holds a command.

**4. The kind `stock_levels`** (Stock; moved here from section 27): `group_by` = the SKU, one command for all its locations.
- **Quantity** = on hand − committed (5.6). 0, or "not stocked": nothing to open, skipped. Below 0: a fault with both figures (sold more
  than there is); the other rows go on.
- **The location** is found by its code or its name, case ignored; else a fault naming it. It may be a fixed value.
- **With a cost** (a column or a fixed value): `stock.open`. **Without one:** `stock.open` with `cost_later: true`, said in the command and its event. The units
  come in worth nothing, once per variant and location, and the preview says "no cost yet: bring in the product file as `stock_costs`". The list of goods without a cost names them at once.
  A journal can't bring them in: units that cross into valued stock need the valuation lock, which only the record functions take, and next week's file would bring them in again.

**5. The kind `stock_costs`** (Stock): the product file (its rows for further pictures have no SKU and no cost: skipped), `sku` and `unit_cost` ("cost per item"). For each SKU on hand without a cost: one
`stock.open` of what is there, at every location. A SKU that has a cost, or isn't on hand: skipped, saying which. An empty cost: a fault.
Who applies it must see every shop, as a cost is one for the whole business; the preview says so to who doesn't.
**So a shop brings its two files as they are exported;** nobody joins them by hand in a spreadsheet.

**Rows not booked and not wrong** (not paid out yet, not stocked, has a cost already) have the outcome `skipped`, with its reason (27.7, point 10). The kinds' row keys hold the kind (12): `stock_costs` reads the
same product file as `items`.

**Who applies them:** a manager; an agent prepares and previews (27.7, point 18).

**The order of the files:** products, stock levels, stock costs (once); then each day orders, refunds, payouts.

```mermaid
sequenceDiagram
  participant P as A person or their agent
  participant I as Import
  participant S as Sales
  P->>I: orders file (order #1042, refunded 60.00)
  I->>S: known order: the books gave back 0.00
  S-->>P: task: which goods, did they come back?
  P->>S: refund.record (of the order, SHOE-43, restock no)
  S->>S: 60.00 = 60.00: the task closes
  P->>I: payout file, net 119.45 from the bank
  I->>S: payout.record: the rows' net = 119.45, else refused
```

### 30.3 What it must do (the task's tests)

| Test | Expected |
|---|---|
| `sal_012_by_file` | Net 118.45 given, the rows 119.45: refused, naming 1.00; nothing booked |
| `a_file_of_two_payouts` | Their rows mixed: two PO-, each with its own rows, date and fee |
| `sim_021_a_payout_with_a_refunded_order` | Gross 125.00, net 119.45; the refund row finds its order by its name |
| `a_payout_the_file_can_t_vouch_for` | Two dates, another currency, a day written another way, a deposited row without its payout: faults |
| `rows_not_paid_out_yet` | No payout id: skipped; the next file books them once |
| `a_failed_payout_and_an_unknown_word` | Both faults, naming the word |
| `a_payout_cut_short_then_whole` | 12 rows, then 15 of the same id: a fault with both figures; reversed and recorded again: one stands |
| `orders_the_books_don_t_have` | Named in the preview and in one task; each takes its order when it comes; the last closes the task |
| `an_order_recorded_again_keeps_its_payouts` | Its rows and its question go with it |
| `a_payout_under_another_source` | A fault naming PO- and source; another platform's payout of that number is booked |
| `a_chargeback_asks_a_person` | Booked as an adjustment, its word kept; one task a payout; `reserved_funds` asks nobody |
| `a_refund_the_books_don_t_have` | `Refunded Amount` 60.00: one task; the same file again: still one; the payout's refund row: still one |
| `the_refund_closes_the_question` | 30.00 recorded: open, 30.00 left; the rest: closed |
| `the_question_is_not_asked_twice` | Closed by a person: the same file asks nobody; a higher figure does |
| `a_reversed_refund_asks_again` | 60.00 recorded and closed, then `refund.reverse`: open, 60.00 |
| `an_exchange_hides_no_refund` | An even exchange of the order: the platform's 60.00 still asks |
| `money_back_without_goods` | The task names the journal to post and its two accounts |
| `refunds_by_file` | Two rows, one refund: one R- of two lines; the same file under another mapping: a duplicate |
| `sim_019_not_restocked` | `restock` no: money back, stock unchanged |
| `mixed_restock_in_one_refund` | A fault naming the rows |
| `imp_020_the_opening` | On hand 10, committed 3: 7 opened at the given cost; a second opening refused |
| `two_files_as_exported` | Inventory without a cost, then products: the same books as one file with a cost |
| `units_without_a_cost_once` | `cost_later`: in, and listed; the next inventory file: refused, not doubled |
| `costs_need_every_shop` | A shop's manager: the preview says who can apply it |
| `one_sku_at_two_locations` | One command, both opened; the average is one |
| `sold_more_than_there_is` | On hand 1, committed 3: a fault; the rest opened |
| `a_location_by_its_name` | "Bugis Junction" finds LOC-BUGIS; an unknown one is a fault |

Each kind also through `tql` on an install, with a file as the platform writes it: its header words, its time zone, its empty cells.

### 30.4 Breaks

The bank's net ignored; rows of two payouts in one; a pending row booked; a failed payout booked; a payout cut short taken as a duplicate; an adjustment
without its task; the platform's word dropped; the two refund figures added up; the task left open after the refund, or closed by half of
it; a refund booked from the figure alone; mixed restock taken as yes; committed units opened; a negative opened as 0 in silence; goods without a cost
opened at 0 without a word; the cost given to one location of two; units without a cost taken twice; `cost_later` taken for a cost of 0 in silence; an even exchange counted as money
back; a row without its order left out; an order that comes later takes no row; the other source not looked at; the figure not remembered; the question not opened again after a reversal.

### 30.5 Size

About 4 to 4.5 days: payouts 1, refunds and their question 1 to 1.5, stock levels, `cost_later` and costs 1.5, breaks and report 0.5. Task 9a loses the stock opening
(built before it) and gains its corrections: about 5. Together 9 to 9.5, against 2.5 counted in section 5.8 before anyone had read the files.

### 30.6 Decided

1. **A figure without its goods is a question, never an entry.**
2. **An adjustment is booked and asked about:** the bank moved, so the books must; what it was is a person's answer.
3. **A payout seen twice with other figures is a fault,** not a duplicate.
4. **Two files for the opening,** because the platform exports two.

5. **After a second reader (26 December 2026):**
   - The question about money given back is the books' for a new order too, asked once the sale is in; who doesn't see the order's shop hears that there is one, without its number and figures.
   - Nothing is opened on its way between two shops, by a file or by hand (`stock.open-on-the-way`): no transfer stands behind it.
   - An inventory file brought in once more is skipped, place by place, and says what it is now: a count. By hand "it is there already" is said before "it has a cost".
   - `committed` is not required, and the preview says that nothing was taken off. An SKU nobody has is a fault that names the file to bring in first.
   - A module's fault names the owner's own column.

### 30.7 Not proven until a real shop's files are read

- How `Payout Status` is written in the file for a payout that reached the bank: the help page lists the words (`Deposited`), and its example of the file shows only `pending`.
- How `Payout Date` is written: the page shows no example. `2026-01-10` is read; another order of day and month is a fault, never guessed.
- Whether `Fee` includes GST where a GST column stands beside it. Until then the fee's GST is worked out as in 24.2.2, the column is not read, and the preview says so.
- Whether the inventory file carries the SKU for every shop. Without it the mapping is refused, saying so.
- A founding shop's first files are read by a person before they are applied.

## 31. Which article a line of an order is

Many small shops give their articles no SKU, or one SKU to all sizes. As built in sections 27 and 30 a line without a SKU of ours was a fault of its order: 37
orders of one shirt were 37 faults, and none of them said what to do.

### 31.1 The changes

- **Three columns may say what was sold,** at least one of them mapped: `sku`, `item_id` (the platform's id of the article) and `item_words` (its name and size as the
  platform writes them; proposed from the header `Lineitem name`).
- **What a person said goes before what the ledger finds by itself.** Looked for in turn:
  1. the platform's id, as an outside id of the file's source;
  2. their SKU, answered as one article whatever its words are (`<source>.sku`);
  3. the line's words, with its SKU before them where it has one: `BAG-1 | Sized bag - M` (`<source>.words`);
  4. our own article of that SKU, unless the SKU stands for several things;
  5. the words alone of a line with a SKU, unless the words stand for several things.
- **A word that stands for several things is remembered** (`mod_sales.word_of_many`, a digest), written with the first order booked by it. A row that is done has no cells
  any more, and the next file may hold one size alone: without the memory the product's code would then sell as the article of that name.
- **What nobody knows is asked once.** The preview has `unknown_items` over the whole file: each article once, the one in most orders first, with the orders and units that
  wait, the prices it was sold at, and `item`, eight letters by which `tql import answer` takes it. Fifty are listed, all are counted. The orders that wait stay in the file, the
  others are booked; answered, the file is applied again. `import.describe` has the same list between two applies.
- **What the file was read by is said:** `answers_used`. A wrong answer is seen before it sells.
- **A wrong answer can be put right:** `externalid.map` takes `replace` (core migration 0092), for the same kind of record. An agent's waits for a person (Sales 1.5). What was booked
  stays; the same export again asks nobody about it, as nothing in it changed.

### 31.2 What it must do (the tests)

`crates/ledgerd/tests/orders.rs`.

| Promise | Test |
|---|---|
| found by the id, the SKU, the words, their SKU | `a_line_finds_its_article_by_id_by_sku_and_by_words` |
| one SKU for three sizes finds none, by words and by ids; one bag in two orders is one | `one_sku_for_three_sizes_is_no_article_s` |
| also when one of them is booked, or comes alone the next day | `one_sku_for_all_sizes_stays_so` |
| two products of one name are two, by SKU and by id; without either the prices are said | `two_products_of_one_name_are_two` |
| a SKU can be said to be one article whatever its words | `one_sku_is_one_article_whatever_its_words` |
| thirty orders, one question; the others are booked; answered, all are | `an_unknown_article_is_asked_once_and_answered_once` |
| a wrong answer is put right for the orders to come | `a_wrong_answer_is_put_right` |
| and asks nobody about the orders booked before | `an_answer_put_right_asks_nobody_again` |
| an agent's change of an answer waits; no answer becomes another kind of record | `an_agent_replaces_no_answer_alone` |
| who may not see the file's cells reads how many are asked, and no word; the list stands between two applies | `how_many_are_asked_is_no_secret` |
| no word of the platform's is typed again | `an_answer_by_its_letters` |
| a mapping without any of the three is refused; a source is one word | `a_mapping_says_what_was_sold`, `a_source_is_one_word` |

### 31.3 Not in it

- **A line that is no article** (gift wrapping, a tip, a donation): it asks like any other. Answering with a charge is later.
- **A product renamed in the middle of a file** has two words under one SKU: it asks twice. Asking once too often sells no wrong size.
- **Which sales went by a wrong answer** is not counted.

## 32. A platform's products, and a shop that never gave its goods a number

"You don't need a SKU" held for orders only: the articles themselves had to be typed into a file of our shape, and the first day's stock was found by SKU alone. A small online shop could not begin.

### 32.1 The changes

- **The kind `products`** (Sales) reads the platform's own product file. The rows of one handle are one product: one `item.add`, each row with an option's value or a SKU a variant; the title and the
  options' names are the first row's. A product that is here already, known by any of its sizes or by its handle, gets its new ones by one `variant.add`, which takes several `variants` now.
- **A code is the file's SKU when it is one article's and a code;** else Ledger makes it from handle and values: `LINEN-SHIRT-S-BLUE`. A name that loses something in it (`42½`), or whose code is taken, gets eight
  signs of its digest. It is never a fault: the owner can't help it.
- **An article keeps up to three names of the platform's,** written with it, in its own event (`known_as` of `item.add` and `variant.add`): `<source>.variant`, handle and values, by which every later file finds it;
  `<source>.words`, what an order's line says (31's `line_key`); `<source>.made`, when the code is ours. An order's SKU never finds a code we made.
- **The core's contract is widened, not changed:** `variant.add` takes `sku` as before or `variants`, and one of the two must be there; each variant of `item.add` may have `known_as`. Core registry m8.19.
- **What two articles share is neither's:** the words of two products of one title, one SKU or one barcode on all sizes. It is remembered in `word_of_many`. A name the file gave is no answer from
  the day a second product has it; a person's answer is, also when it says the same (`kernel.answer_external_id`).
- **What looks renamed is asked, not made twice:** a handle gone whose words are here again; sizes of a handle gone while others are new, unless each has a SKU of the platform's own. Else the shelf's file would open their stock a
  second time. A person maps one size and a changed handle holds for all; `renamed:no` says of the whole file that these are other goods. Names are compared without regard to capitals.
- **A line with a SKU nobody knows isn't found by a file's name for its words,** only by a person's answer, or when the SKU is the article's own code. A new product may have an old one's title.
- **A person's answer** is one a person gave, or approved for an agent (`kernel.person_answered`).
- **An option is the business's own field** of that name, whatever its case, and `Color` is `colour` where there is one; else it is kept under its name as a code.
- **`stock_levels` and `stock_costs` take `source`** and then name a row by handle and values, as the platform itself does: the SKU isn't asked for. Without a `source` they go by SKU as before, and one SKU on several sizes is a fault.
- **One place, one file:** the product file has the quantity and the cost too, so it is brought in twice, as `products` and as `stock_levels`.

### 32.2 What it must do (the tests)

`crates/ledgerd/tests/products.rs`.

| Promise | Test |
|---|---|
| a product is one item and one event; the same file adds nothing | `a_product_with_sizes_is_one_item`, `a_product_without_options` |
| whose SKU is taken, and what codes are made | `whose_sku_it_is`, `names_that_are_no_codes`, `a_code_we_made_is_no_sku_of_theirs` |
| two products of one title sell nothing for each other, now or later | `two_products_of_one_title_are_neither`, `a_second_product_of_a_title_later` |
| new sizes, a new title, a new handle | `a_new_size_later`, `a_handle_changed`, `a_changed_handle_is_answered_once` |
| sizes renamed double no stock | `sizes_renamed_are_no_new_goods` |
| a new SKU of an old title is asked about; a source typed differently is said | `a_new_sku_of_an_old_title_is_asked_about`, `another_source` |
| a shop that had its articles before gets no doubles | `articles_that_were_here_before` |
| vouchers, drafts, barcodes, one size twice | `a_voucher_is_skipped_and_the_file_counted`, `barcodes_of_a_list`, `one_size_twice_is_a_fault` |
| the first day's stock and costs without a SKU | `a_shelf_without_skus`, `a_shelf_of_unknown_products` |
| a shop without a SKU, from its products to its first payout, to the cent | `the_page_s_shop_to_the_cent` |
| several variants at once, all or none | `several_variants_in_one_command` |

### 32.3 Not in it

- **Prices, pictures, descriptions, collections, bundles;** the marketplaces' product lists, which have forms of their own.
- **What isn't shipped** (a course, a file to download) comes in and is counted in the preview; how it is sold is later work.
- **A handle used again for new goods** (this season's under last season's address) is taken for the old ones; only the note on the title says so.
- **A shop that typed its goods before, without the platform's SKUs,** answers for each size.
- **A voucher called like a product** makes that product's words nobody's. An option named in another script is kept as `option-1`.
- **A product gone from the file** is not closed; a changed title is said and not taken.
- **Whether the product file's quantity has sold and unsent goods taken off** isn't said on the help page. A first real file must show it; the preview says that nothing is taken off.
- **Not proven until a real shop's product file is read.**

## 33. (kept free: `run-world` stands in section 3.4)

## 34. Task 11 in detail: a business of one person

A rule that asks for approval asks for **another** person: neither who asked, nor the person an agent asked for (decision 0007). In a
business of one person nobody is left. What the owner's agent asked (a refund over the shop's limit, a large discount) waited seven
days and expired; and the owner's own journal over the seller pack's S$2,000.00 did too.

### 34.1 The rule

- **What an agent asks is decided by its person where nobody else could:** nobody who may approve where it lands, and may run what is
  held within their own limits. In every other business nothing changes.
- **It is asked when it is decided,** not when it was asked. When a second person joins who could, the request is theirs from that moment, and the first is told who.
- **A person's own command goes through where nobody else may approve,** and the answer warns with the rule's own words. They have just decided it themselves.
  Its event keeps `nobody_to_ask`, so the history shows which rules had nobody to answer.
- **An own command that waits, for a manager whose limit turns out to be too low,** is theirs to decide as well, by the same question.
- **Decided alone, it is decided on the approval page,** where there is one and the person is enrolled: with two people between an agent and the books a shared key is one of two, here it is the only one, and it may lie
  beside the agent's. `tql` and `/mcp` answer with the link (`approval.on-the-page`). Without a page a key decides, and the answer says so (`approval.by-a-key`). **It keeps out an agent that errs, not a thief:** whoever holds the
  owner's key can enrol the owner anew and decide there.
- **Who may approve nothing is asked nothing:** a request that lands in no shop, a new customer, named every active person until core migration 0101.
- **What stays as it is:** a rule that refuses; an effect this program doesn't know; what somebody may only propose; an agent, which never approves; the approver's own permission, reach and limits.
- **The history says it without a new column:** the event's `approved_by` is the person the agent acted for, and `nobody_else` says why.

### 34.2 Why not an effect of its own

The first plan had two new effects, `confirm` and `approval-or-confirm`, a command `approval.confirm`, a column in the chain's hash, and new versions of the packs. Since then the gate decides who may approve when it is asked, and an
agent's person already decides what it only proposed. So one question is enough: *could anybody else?* The packs that are installed work as they are, and an owner has no switch to find.

**It loosens nothing below the owner.** Every business has its built-in `owner`: never disabled (`actor.built-in`), their grant never revoked (`grant.built-in`), everywhere and without a limit. So for every
other person there is always one who could: staff, managers, their agents, somebody whose grant has ended. The two ways that open here open for the owner and their agents alone. That hangs on those two refusals,
and a test names both.

**Can it be bent?** An owner can take a manager's role away, decide, and give it back. The three events stand in the history, and an owner can change every role anyway. Nobody else can.

### 34.3 What it must do

`crates/ledger-gate/tests/alone.rs`.

| Case | Promise | Test |
|---|---|---|
| GAT-031 | the owner decides what their agent asks, and the agent is told so | `the_owner_decides_what_their_own_agent_asks` |
| GAT-031 | a manager's agent waits for the owner, as before | `an_agent_of_a_manager_waits_for_the_owner` |
| GAT-032 | as soon as there is somebody, it is theirs | `as_soon_as_there_is_somebody_it_is_theirs` |
| GAT-032 | who may approve but not run it is nobody | `who_may_approve_but_not_run_it_is_nobody` |
| GAT-033 | a person's own word counts where there is nobody else, and is told | `a_person_s_own_word_counts_where_there_is_nobody_else` |
| GAT-033 | a rule that refuses goes on refusing | `a_rule_that_refuses_refuses_the_owner_too` |
| GAT-031 | nobody below the owner is ever alone | `nobody_below_the_owner_is_ever_alone` |
| GAT-032 | an own command waits only for who could | `the_owner_s_own_waits_only_for_who_could` |
| GAT-032 | who may approve nothing isn't asked | `who_may_approve_nothing_is_not_asked` |
| GAT-032 | never more than the agent holds; a second agent decides nothing | `an_agent_whose_role_has_gone_records_nothing` |
| GAT-032 | a proposal that a rule holds too is another's | `a_proposal_that_a_rule_holds_too_is_another_s` |
| GAT-033 | a row of a file | `import_apply.rs`, `a_row_of_an_owner_alone_waits_for_nobody` |
| GAT-034 | decided on the page, not by a key | `approval_page.rs`, `who_is_alone_decides_on_the_page` |
| GAT-034 | the list and the description say it | `the_list_and_the_description_say_it` |

### 34.4 Not in it

- **The answer to a held command** names who may approve by their role; whether their limit is enough is asked when it is decided, and the list and the page name only who could.
- **A second look at a request that was asked twice** (an agent under two keys): section 37.
- **A page that shows what would happen now,** the result of a dry run beside the inputs.
- **A question in the guided set-up:** "From what amount do you want to be asked before your agent moves money?" The manual gives the rule.

## 35. What was sold before its delivery was entered

Section 4.1's receipt covers the units below zero first and writes the difference to the cost of goods. Since a delivery has a day of its own, that stood on the delivery's day also where the goods were sold after it.

- **The later of the two days:** `kernel.settle_days` gives the part of each day after the delivery's, at the last moment of that day at which some went out. The rest stays in the delivery's entry.
- **Which units:** those still without their cost are the last that went out; a delivery covers the first of them. So nothing has to be remembered between two deliveries, and two lines of one size go on from each other.
- **`write_entry` writes the parts** as entries of the same event: the balances are locked once, in their order. The goods' line names the variant with no units, so the night's check adds up and the units don't move twice.
- **No paper,** as `reporting.tax_line` has a row for each money entry of one. The entry takes its unit from the one before it in its event, and what undoes it from what it undoes.
- **A closed month:** a day here is never before the delivery's. Where that is open, so is this.

## 36. What is left when something undone had been sold from

An undoing takes back what a line moved. Where goods were sold in between at an average that line had a part in, the rest can be a value with no goods, goods worth less than nothing, or units short at a cost they weren't sold at. So `kernel.reverse_entries` ends with `kernel.put_right`.

- **By any undoing, not a delivery's alone:** a sale undone after the delivery it was costed by leaves the same.
- **After a refund to the shelf too:** it brings back the cost its sale took, which may be that of a delivery undone since. **And after a delivery that leaves some short:** until then no delivery stood to say what they cost.
- **The bound:** the costs of the deliveries that stand (`kernel.paid_for`), a unit each, with half a cent a unit for rounding. Within it nothing is touched, so undoing the last thing done gives the books back to the cent.
- **An entry of its own,** without a paper (section 35), as a line that undoes is the exact opposite of its line, and only after the last one is what is left known. On the undoing's day, or at the last moment the variant was valued, if that is later.
- **Locks:** the money balances it may write are taken before the first entry, in the order every entry takes them.

## 37. The same asked twice

A second command under another key is a second command, and right so. But who says yes to the second should hear of the first: somebody who decides alone confirmed one sale twice.

- **The sum alone says "like" to nearly everything:** in a made-up shop with 500 sales a day, 98 of 100 sales have another of the same sum that day. With the same goods it is 3 of 100, and from S$150.00 on 2 of 1,000. A sentence that stands everywhere is read by nobody.
- **Like it** (`ledger-gate`, `alike.rs`): the same command, place and sum, the same day by the shop's clock, and the same goods by SKU and quantity. A command without goods goes by its inputs. Free words, the day and the way it is paid don't count. What names something must not contradict: named on one side only is like.
- **What still waits counts from any day,** as both can be booked today. Not what ran out, was undone, or was taken back by its asker itself. The no of a person to their own agent is told: in a business of one there is no other.
- **The look comes after the request is kept,** in a session of its own: one that fails costs the sentence and not the request.
- **A sum that is a cost is left out for every reader** (a delivery, a loss): if the owner's answer differed from the clerk's, the difference would tell the cost.
- **Named is what the reader finds anyway,** a request by `approval.get` and a paper by `document.get`, and nothing hints at the rest.
- **Told, never refused:** on the page under the sum, in `approval.get` and `approval.list`, and in the answer to who asks, with the command that takes it back.
- **The press is judged where it is booked.** The page's form carries the numbers of what it named as booked. Under the business's write lock, in the transaction that books, the look is taken again, as the person sees; what the page didn't name ends the press (`approval.like-one-since`), the request stays open and the page is shown again.
- **Sent back once.** A counter with ten products sells the same every minute, so a press sent back each time would never get through. The page shown again carries a mark in its form, and its press decides.
- **From ten booked on, one line stands for all of them,** with their number; what waits still is named beside it.
- **A file's own rows don't look:** the import tells of a held row by its number alone, so nobody would read it.
- **The person's own agent:** what an agent may only propose is decided on the page as well, where there is one and the person is enrolled (section 34 had it for who is alone).

**Not in it.**
- An approval by `tql approval approve` is not sent back for one booked since: no page showed anything.
- An agent that books the same twice within its limits: nobody is asked, so nobody reads.
- The same thing by two commands, a sale and an invoice, isn't compared; nor is a paper that one side names by its number and the other by its key.
- Who holds the person's key need not ask at all. No page mends that; the manual says to keep it away from the agent.

| Case | What | Test |
|---|---|---|
| GAT-035 | one sale under two keys, told to who asks and who decides | `asked_twice.rs`, `one_sale_under_two_keys_is_told_to_both` |
| GAT-035 | booked without a question; undone; the sum alone; a day; what waits; a rejected order; a delivery's cost | `asked_twice.rs` |
| GAT-035 | named to who may see it | `alone.rs`, `an_owner_s_own_no_is_told`, `a_look_that_fails_keeps_the_request`; `approval_list.rs`, `another_s_request_is_named_to_who_finds_it`, `a_paper_is_named_to_who_may_read_it` |
| GAT-036 | a page that doesn't say it; two presses at once | `approval_page.rs`, `a_page_that_does_not_say_what_was_booked_since_approves_nothing`, `a_page_shown_again_decides_whatever_came_since`, `of_two_presses_at_once_the_second_is_shown_the_first`, `a_paper_the_asker_may_not_see_ends_the_press_too` |
| GAT-037 | their own agent's proposal, on the page | `approval_page.rs`, `what_their_own_agent_proposed_is_decided_on_the_page` |

## 38. The Ledger set up in the Agent in one step (T14c)

`scripts/agent-plugin`: one Python file, for one machine and one Docker. Read in the Agent's 18.6.4.

- **The connector is a block in the Agent's `gateway.toml`.** Its API takes a connector by https with a publicly trusted certificate only; plain http and an authority of
  one's own are for the file. Each person's own key is required and there is no shared one: whoever has no key is told so and acts for nobody.
- **A door, and not the Ledger itself, stands on the Agent's network.** The Ledger's port also answers health, `/v1`, `/mcp`, the approval page and `/connect`. The door is
  a container of the proxy's own image that passes `/mcp/compact` alone; everything else is 404 there, without asking the Ledger. Without a key `/mcp/compact` answers
  401, as on 127.0.0.1. The Ledger looks at no `Host` there, only refuses an `Origin`, so an address in numbers needs no exception.
- **The network** is Docker's, internal, with a range that no route of the machine and no network of Docker's uses (or `--subnet`). The people's keys travel in clear on it
  and on the install's own network behind the door, both inside this machine (decision 0019, point 6).
- **The gateway comes back, or everything is as it was.** The Agent's own `check` reads the new file before the restart. Then the script waits until the Agent lists the
  connector as it should be. If it doesn't, the file, the network and the door are put back, the gateway is restarted, and its log's errors are shown without anything that could be a key.
- **The skill is the profile's instructions,** cut from `agent/ledger/SKILL.md`, the one source. The Agent takes no upload of skills. Whatever else an administrator chooses in the
  profile stays through an upgrade.
- **What it made stands in `agent-plugin.json`** in the Ledger's folder, without a secret. By that it tells what is out of date from what somebody changed.
- **The door made anew stands beside the old one until it answers.** If it doesn't, the old one is started again: the Agent never loses a way that worked.
- **The install isn't removed before the Agent's part is,** as `agent-plugin.json` goes with the record and nobody would know any more what to take out. `--leave-the-agent` goes on all the same.
- **`--check` tells three things apart:** no way (1), can't be told (2), a way that isn't as it was made (3). It takes no lock.
- **Taken away, the connector is deleted first and its block after,** with one restart: the Agent remembers a deleted entry until it starts with a file that lacks it.

**Not in it.** Two machines, `tql` in the sandbox, the allow-list. They wait for the TLS answer. With a yes the connector on one machine stays as it is: a key is
bound to its address, so a move to https would make everybody collect a new one.

| Case | Test |
|---|---|
| PLG-001 to PLG-012 | `scripts/tests/agent_plugin_test.py`, against a small server that takes what the Agent's published interface takes |
| PLG-013 | `scripts/tests/agent_door_test.sh`, on a real install, by `install_test.sh` |
| the real Agent | T14f |
