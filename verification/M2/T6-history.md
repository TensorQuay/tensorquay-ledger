# Verification report: M2, task 6: history cannot change; verification; reversal

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T6 of `docs/design/m2-kernel.md` |
| Date | 29 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

`migrations/0009_history.sql` and the gate:

- **History cannot change (KER-016).** Statement triggers refuse `UPDATE`, `DELETE` and `TRUNCATE` on `event`, `entry`,
  `entry_line` and `document_line` for every role, the owner of the tables included. History is added to, never
  changed.
- **`audit.verify` (EVT-010, EVT-017, EVT-018).** `kernel.verify_chain` walks the events of the business in order:
  numbers from 1 without a gap, each event pointing to the hash of the one before, and each hash recomputed exactly as
  `append_event` computes it. The answer is `{ok, events, latest_hash}`, or `{ok: false, at, problem}` naming the first
  fault. It only reads.
- **`event.reverse` (EVT-011, EVT-013, EVT-014).** `kernel.reverse_event` reverses the journal recorded under a key: a
  new posted entry with every line negated, under the same document, which moves to `reversed` (a move only the kernel
  makes, task 5); the new event points to the first (`reverses_event_id`), and both remain. An entry is reversed once
  (a unique index, and the rule `event.reversed-once` naming the reversing key). The reversal is checked like any posted
  entry, so it cannot leave less than nothing where that is forbidden. Only a posted journal is reversed: a hold is
  voided, and records have their own commands.
- **Only the kernel writes a reversing entry.** `post_entry`, the service role's door, drops any claim to reverse an
  entry; `reverse_event` writes it through `write_entry`.

## What it must do

| Case | Test (in `crates/ledger-gate/tests/history.rs`) | Result |
|---|---|---|
| KER-016 | `ker_016_no_role_may_change_or_remove_history` (update, delete and truncate on the four tables, by the owner and by the service role; all refused, nothing removed) | Passed |
| EVT-018 | `evt_018_the_chain_verifies_and_gives_the_latest_hash` (twice the same; equal to the last event's) | Passed |
| EVT-010 | `evt_010_a_changed_event_breaks_the_chain_at_that_event`; `evt_010_an_event_that_points_elsewhere_breaks_the_chain_there` | Passed |
| EVT-017 | `evt_017_a_removed_or_moved_event_is_found_and_named` (a deleted event: at 2; two swapped: at 3) | Passed |
| EVT-011 | `evt_011_a_reversal_restores_the_balances_and_both_events_remain` (4 again on the floor; the reversal points to the first; the document reversed; the chain verifies) | Passed |
| EVT-013 | `evt_013_an_event_is_reversed_once` | Passed |
| EVT-014 | `evt_014_a_reversal_that_would_break_an_invariant_is_refused` (a receipt of 4 after 3 sold: available 1, asked 4) | Passed |
| What is reversed | `only_a_posted_journal_can_be_reversed_and_an_unknown_event_is_named` | Passed |
| The door | `the_service_role_cannot_write_an_entry_that_reverses_another` | Passed |

The tamperer of EVT-010 and EVT-017 is the database's administrator with every trigger and check switched off
(`session_replication_role = replica`): someone with every key. Verification must still find what they did.

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test history
verification/M2/T6-history-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6-history.red.log` (29 Nov, 10:16 UTC) | The eight tests before the code: all fail; no command, no read, no guard |
| `evidence/T6-history.green.log` (29 Nov, 11:15 UTC) | Ten pass |
| `evidence/T6-check.green.log` | The whole check: 239 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T6-history-mutation.red.log` (29 Nov, 11:18 UTC) | Eleven breaks, eleven caught: the guards off on events, and on entry lines; verification not recomputing the hash, not seeing a gap, not checking what an event points to; a second reversal not refused by its rule; a reversal repeating the lines; the service role writing a reversing entry; the document not reversed; the reversal not pointing to the first event; a hold reversed |

## What self-verification found

- **A fault in the migration, found by its test.** The guards were first row triggers: an update of the empty
  `document_line` matched no row, so no trigger fired and the owner's update "succeeded". They are statement triggers
  now, which fire whatever the table holds.
- **Two faults in my tests.** One counted six events where the shop records five (three accounts, the item, the
  receipt). The other swapped two events' numbers in one statement, which the unique key refuses even to the
  administrator; the swap now goes through a spare number.
- **A red run thrown away.** The first tamperer was the owner switching triggers off; deleting an event left deferred
  foreign-key checks pending, and the owner could not. That red run failed for the wrong reason and was deleted. The
  tamperer is now the administrator, as above.
- **Two gaps, found by the breaks.** The first run caught 9 of 11. A changed pointer alone (an event's `prev_hash`)
  leaves its own hash valid, so only the pointer check sees it, and no test changed only that. And no test tried a
  reversing entry through `post_entry`. A test was added first for each; second run 11 of 11.

## Not covered

- The pointer of a reversal is carried from `reverse_event` to `append_event` by a setting of the transaction. The
  service role could set it too, but it would point only to an event, without a reversing entry; the entry's own
  pointer, which balances depend on, is the kernel's alone.
- A reversal is not reversed: `reverse_event` takes only an entry that reverses nothing. (This line first said the
  opposite; it was corrected in task 9, when the answer key learned reversals and the kernel's rule was read again.)
  The post of a hold can be reversed; its test comes with the property test (task 9).
- Reading history as of a time beyond records (the feed and its wait): task 7.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T6-history.red.png`, `evidence/T6-history.green.png` | The tests failing, then passing |
| `evidence/T6-history-mutation.red.png` | The eleven breaks, each caught by name |
| `evidence/T6-check.green.png` | The whole check, all passed |
