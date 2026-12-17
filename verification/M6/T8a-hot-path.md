# Verification report: M6, task 8a: what grew with the shop

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T8a of `docs/design/m6-foundation-exit.md` ("Task 8a in detail") |
| Cases | OPS-002 (the budgets); found by task 8's first capped run |
| Date | 5 December 2026 |
| Verdict | **Verified.** A sale's work no longer grows with the size of the shop. A journal answers with the balances it touched, not every balance of its accounts. Every lookup of a sale has an index it can use. The nightly verification goes part by part, each part its own statement, and gives the answer one statement would |

## What task 8's first run found

On the capped machine (PostgreSQL 2 CPUs and 2 GB; `ledgerd` 2 CPUs and 1 GB), the busy shop of 20,000 variants:

| Budget | Measured | |
|---|---|---|
| A command under 300 ms, p95 | 193 ms (p50 53 ms) | met |
| At least 50 commands a second | 12 | missed |
| A read as of a date under 200 ms, p95 | 11 ms | met |
| The service under 300 MB | 192 MB | met |
| A year's chain verified under 2 minutes | refused by the 10 s statement limit at 8,161 events | missed |

`scripts/bench --profile` (per-statement and per-function costs) and the plans of a few sales (`auto_explain`) named
the causes. Each made a command's work grow with the shop, not with the command:

| Cause | Where | Effect |
|---|---|---|
| A journal answered with every balance of every account it touched | the gate's `touched_balances` | A sale from the floor answered with 20,000 balances: up to 4.9 MB, stored in its event, hashed, read again by every verification |
| Balances were found by `is not distinct from`, which no index serves | `write_entry`, `lock_versions`, `resolve_hold` | Every balance a sale touched was found by reading all of its account's balances, three times |
| The state token's reads looked a variant up by `x.sku = ...`; the index is on `upper(sku)` | `lock_versions` | Every variant read for each sale |
| `units_written` compared with `kernel.current_event_id()`, a volatile function | `units_written` | Every entry and document status the business ever made, read on every command |
| The verification was one statement | the nightly job | Refused by the statement limit long before a year's chain |

## What was built (migration 0035, the gate)

- **An index of each balance's whole key,** with its empty parts written as a value:
  `(business, account, coalesce(variant, nil), coalesce(currency, ''), coalesce(party, nil))`. The kernel's lookups are
  written the same way. The unique key stays as it was.
- **`write_entry` answers with the balances its lines touched,** found by that index under the locks it holds. The gate
  takes them from there.
  - A query of its own could not use the index. Under row-level security only "leakproof" conditions reach an index,
    and PostgreSQL counts `coalesce` as possibly leaky.
- **`lock_versions` looks each name up on its own, by its index.** A join over the list let the planner choose to read
  every variant.
- **`units_written` evaluates the current event once.** `document_status` gains an index by event.
- **The verification goes in parts:**
  - `kernel.verify_chain_part(business, after_seq, prev_hash, switched, max_events)`;
  - the job calls it part by part, each part its own statement, up to the last event at the job's start (20,000 events
    a part, `Gate::with_verify_part`);
  - the checkpoint records what one statement would; the job's outcome adds the number of parts;
  - `kernel.verify_chain` stays, for the hand check.

## What it must do

| Case | Test | Result |
|---|---|---|
| A sale from the floor answers with its two balances, not the floor's thirty; a money journal with P-ALICE's receivable, not P-BOB's | `a_journal_answers_with_the_balances_it_touched_only` | Passed |
| With sequential scans priced out, on a new connection, a sale in a shop of 1,000 variants reads at most 20 rows of the balances, variants, entries, document statuses and events | `a_sale_reads_a_few_rows_however_big_the_shop` | Passed |
| Thirty events verified in parts of 7: five parts, the same count and hash as one statement; the kernel's first part stops at event 7 | `a_chain_verified_in_parts_gives_the_answer_of_one` | Passed |
| An event changed in the fourth part is found and named | `a_changed_event_in_a_later_part_is_found_and_named` | Passed |
| The event that begins the third part is gone: named as missing | `the_part_after_a_missing_event_is_not_taken_as_whole` | Passed |
| Two kernel transactions asking for a document number at once: the second waits and takes the next | `ker_011_two_kernel_callers_at_once_take_the_next_number_not_the_same_one` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8a-hot-path.red.log` | Before the code: the parts' tests do not build (no `with_verify_part`) |
| `evidence/T8a-hot-path-rows.red.log` | Before the code: the sale answers with all thirty balances; it read 21,813 rows of the balances and 15,113 of the variants |
| `evidence/T8a-hot-path.green.log` | After: the hot path's and the parts' tests |
| `evidence/T8a-hot-path-mutations.red.log` | Ten breaks, ten caught |
| `evidence/T8a-rerun-*.red.log` | The nine earlier break scripts whose breaks pointed at the replaced functions (BLD-013 named 34 breaks), re-pointed to 0035 and run again: M1 task 4, 12 of 12; M2 task 3, 7 of 7; M2 task 4, 18 of 18; M2 task 5, see below; M2 task 8, 9 of 9; M2 task 9, 8 of 8; M3 task 2, 12 of 12; M4 task 3, 10 of 10; M6 task 2, 12 of 12 |

## The tests were tested

Ten breaks in `T8a-hot-path-mutations.sh`, each caught:
- a journal answers with no balances;
- a journal answers with every balance of its accounts;
- a sale's balance is found by reading its account's balances;
- the balances have no index of their whole key;
- the state token reads a variant by its SKU, which no index serves;
- the entries written are found by calling for the event on every row;
- the document statuses have no index by event;
- a part does not continue from the hash before it;
- the job stops after the first part;
- a part does not see an event missing.

## What self-verification found

- **A break no test caught any more.** The re-run of M2's task 5 found "the counter is read without its lock" missed.
  - It was caught on 29 November and 4 December, by the gate's race of two callers for document numbers (KER-011).
  - Since M6's task 3, the gate writes one command at a time for a business, so that race cannot happen through the
    gate. The kernel's own lock on the counter was left untested.
  - A test now holds it at the kernel, under the gate:
    `ker_011_two_kernel_callers_at_once_take_the_next_number_not_the_same_one`. Two transactions overlap: the first
    holds its number uncommitted while the second asks for one.
    - Without the lock, the second takes the same number and is refused: `23505`, `document_business_id_number_key`.
    - With it, the second waits and takes the next.
  - M2 task 5's break script now runs the kernel's tests too, and was run again.
- **One of my clean-ups stopped a test service of a running break script.** It killed every `ledgerd` by name, during
  M2 task 4's run, so that result could not be trusted. The script was run again on its own. Services are now stopped
  only by the process ids they were started with.
- **The first plan for the gate's balances-after query could not use the new index.** It was replaced by the kernel
  answering with the balances it touched.
- **The first measure of a sale's reads counted earlier transactions** whose statistics the connection had not yet
  reported. It now subtracts a count taken at its start, and runs on a new connection with sequential scans priced out.

## Not covered

- **The figures after the fix** are task 8's: `verification/M6/T8-budgets.md`.
- **Balances keep two indexes of the same key,** the unique one and the lookup. Each balance update writes both. The
  unique key could be rebuilt on the expressions and the lookup index dropped. That is left for a measured need.
