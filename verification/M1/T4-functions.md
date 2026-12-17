# Verification report: M1, task 4: the kernel functions

| | |
|---|---|
| Milestone | M1 Walking skeleton |
| Task | T4 of `docs/design/m1-walking-skeleton.md` |
| Date | 28 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

`migrations/0003_kernel_functions.sql`: the three kernel functions and a check at commit. Each runs with the owner's
rights and a fixed search path, takes and returns JSON, and is the only way the service role can write.

- `kernel.add_record(kind, record)`: an account, or an item with its variants. Refuses a code or SKU already used
  (rule `record.code-unique`); a money account with no currency, an item with no variant, and a record the table's own
  rules refuse come back as invalid input that names the record.
- `kernel.post_entry(entry)`: reads and checks every line before it writes anything; the entry must balance for each
  item and in each currency (`entry.balances`, naming the item or the currency); writes the entry and its lines; moves
  the balances under row locks taken in a fixed order (account, then variant or currency); refuses a balance below zero
  on an account that may not go there (`account.no-negative`, with the facts: available and asked).
- `kernel.append_event(event)`: the one event of the transaction, written last. The records and the entry written
  before it already point to its id (chosen once per transaction). A key already used is refused (`event.key-unique`),
  and so is a second event (`event.one-per-transaction`). The number has no gaps (one writer per business at a time)
  and the hash covers the one before.
- A constraint trigger, deferred to the commit: the event of every entry exists and every entry balances.

A refusal raises SQLSTATE `LG002` with `{"rule", "facts"}` as JSON in the detail, so the gate (task 5) can return it as
it is. Input that is not well formed raises `LG004`.

## What it must do

| Case | Test (in `crates/ledger-kernel/tests/functions.rs`) | Result |
|---|---|---|
| KER-001 | `ker_001_a_balanced_quantity_entry_moves_exactly_its_lines` | Passed |
| KER-002 | `ker_002_a_balanced_money_entry_moves_both_accounts_exactly` | Passed |
| KER-003 | `ker_003_an_unbalanced_entry_is_refused_and_changes_nothing` | Passed |
| KER-005 | `ker_005_selling_what_is_not_there_names_what_is_available_and_what_was_asked` | Passed |
| KER-006 | `ker_006_an_entry_must_balance_in_each_currency_and_the_refusal_names_it` | Passed |
| KER-007 | `ker_007_an_entry_must_balance_for_each_item` | Passed |
| KER-008 | `ker_008_a_boundary_may_go_below_zero` | Passed |
| KER-029 | the reconciliation of balances and entry lines, after KER-001, 002 and 008 | Passed |
| EVT-001 | `evt_001_one_event_written_last_numbered_and_linked` | Passed |
| Refusals of `add_record` | `add_record_refuses_a_used_code_a_money_account_without_currency_and_an_item_without_variant` | Passed |
| Unknown account | `an_account_or_a_sku_that_does_not_exist_is_invalid_input_and_named` | Passed |
| No event, no commit | `a_transaction_that_writes_an_entry_but_no_event_cannot_commit` | Passed |
| A used key | `a_used_idempotency_key_is_refused` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-kernel -p ledgerd
verification/M1/T4-functions-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T4-functions.red.log` (28 Nov, 00:36 UTC) | The 12 tests before the code: all fail, the functions do not exist |
| `evidence/T4-functions.green.log` (28 Nov, 01:35 UTC) | All pass: functions 12, schema 9, settings 4, `ledgerd` 3 |
| `evidence/T4-check.green.log` | The whole check: 125 Rust tests, the crate graph (4 crates, 1 edge, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T4-functions-mutation.red.log` (28 Nov, 01:35 UTC) | Twelve breaks, twelve caught: no balance per item; no balance per currency; no floor at zero; balances moved the wrong way; refusals without facts; two events in one transaction; a key used twice; an event without the previous hash; a code used twice; a refused record returned as a raw database error; an unknown account not named; the service role unable to call the functions |

## What self-verification found

- **A break the tests did not catch, and why.** The first run of the breaks caught 11 of 12. Removing the function's
  own check that a money account has a currency changed nothing, because the table's rule refuses the row and the
  function reports that as invalid input: defence in depth, not a gap. It did show a gap next to it: no test sent a
  record that only the table's rules refuse. A test was added first (a code with a space must come back as invalid
  input naming the record), and the break was replaced by one aimed at that path. Second run: 12 of 12.
- **My own test was wrong once.** The reconciliation (KER-029) first joined the balances to the lines with `=` on keys
  that have empty parts (no variant on money, no currency on quantities). Empty parts never match with `=`, so correct
  balances looked wrong. It now compares them with `is not distinct from`.
- **Names that meant two things.** In PL/pgSQL, variables named like columns (`code`, `currency`, `key`) were taken as
  ambiguous. Each function now says variables win, and every column is written with its table.
- **Migrations are built into the program.** A new migration is only seen after the kernel crate is rebuilt; the
  deliberate-break script touches the crate before each run so that every break is really tested.
- The two tests of task 3 that counted the migrations now count three.

## Not covered

- Calling the functions through the gate, the service and the command line: tasks 5 to 8.
- Many writers at once (KER-011, numbers without gaps under load): the lock is in place; the concurrent test comes with
  the gate in task 5.
- Pending entries, holds, voids and versions of records: later milestones.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T4-functions.red.png`, `evidence/T4-functions.green.png` | The tests failing before the code, then passing |
| `evidence/T4-functions-mutation.red.png` | The twelve breaks, each caught by name |
| `evidence/T4-check.green.png` | The whole check, all passed |
