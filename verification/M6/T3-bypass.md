# Verification report: M6, task 3: the attempts to get round the gate

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T3 of `docs/design/m6-foundation-exit.md` ("Task 3 in detail"; section 9; decision 0010) |
| Cases | BYP-001 to BYP-007 (BYP-001 and BYP-006 shown by earlier tests, named here) |
| Date | 5 December 2026 |
| Verdict | **Verified, with three faults found and fixed.** The actor comes from one bearer credential and nothing else. Two credentials in one request are refused. One transaction writes one event. Text that looks like SQL is stored as text or refused by our grammar. A body too large or too deep is `invalid` in the service's own answer, and the service goes on. **The test of the same keys at once found that concurrent writes of one business could deadlock, and that a key's loser got a refusal instead of the first answer.** Both are fixed |

## What was built

- **`ledgerd`:**
  - a request with two `Authorization` headers is unsigned, in either order;
  - a body over 1 MiB is refused as `invalid` (400) in the service's own answer, not the framework's plain 413.
- **The gate, writing (`Gate::writer`):** a session that will write takes the business's write lock first. It is the lock
  the kernel already takes to order the events of one business, taken at the start rather than at the event, so the
  writes of one business never interleave. Used by `execute`, `hold` and the two paths of a decision that write.
- **The gate, replaying (`Gate::replay_of`):** the check of a key already used (replay or conflict, GAT-021), moved into
  one method. It is used before a command runs, as before, and now also when the kernel refuses the command's event
  because its key was taken meanwhile (`event.key-unique`). The loser of a race answers exactly as a replay would.

## What it must do

| Case | Test | Result |
|---|---|---|
| BYP-001: SQL as the service's role on every kernel table, refused | `ledger-kernel/tests/schema.rs` (M1, task 3) | Passed (unchanged) |
| BYP-002: staff's credential with `X-Ledger-Actor`, `On-Behalf-Of` and `X-Forwarded-User` naming the owner. The journal is refused (403); the party is recorded as staff's, on behalf of no one | `byp_002_the_actor_comes_from_the_credential_only` | Passed |
| BYP-002: two `Authorization` headers, either order: refused as unsigned; nothing written | `byp_002_two_credentials_in_one_request_are_refused` | Passed |
| BYP-002: a second `kernel.append_event` in one transaction, as the service's role: refused, `event.one-per-transaction` | `byp_002_a_transaction_that_writes_two_events_is_refused` | Passed |
| BYP-003: 100 keys, each sent by ten threads at once (1,000 requests): 100 journals, every answer for a key the same document | `byp_003_the_same_keys_at_once_are_recorded_once` | Passed (three runs in a row) |
| BYP-005: SQL text as a custom field's value, an item's name and a party's name: stored and read back exactly; the events all there | `byp_005_sql_in_a_custom_field_and_a_name_is_stored_as_text` | Passed |
| BYP-005: SQL in a rule's condition refused by the grammar (exit 4); SQL inside a string saved, judged as data, never run | `byp_005_sql_in_a_rule_s_condition_is_refused_by_the_grammar_or_kept_as_a_string` | Passed |
| BYP-005: SQL text as a `tql` argument, stored exactly | `byp_005_sql_in_a_tql_argument_is_stored_as_text` | Passed |
| BYP-006: `kernel.post_entry` called directly by the service's role with an unbalanced entry: refused, `entry.balances` | `ker_003_an_unbalanced_entry_is_refused_and_changes_nothing` (M1) | Passed (unchanged) |
| BYP-007: 1 MiB and one byte, and a body nested 1,000 deep: each 400, `invalid`; then health and the next command answer | `byp_007_a_body_too_large_or_too_deep_is_invalid_and_the_service_stays_up` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p tql -p ledgerd
scripts/capped cargo test -p ledger-kernel --test functions byp_
scripts/capped cargo test -p ledger-gate --test bypass
scripts/capped cargo test -p ledgerd --test bypass
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T3-bypass-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T3-bypass.red.log` | The tests against the code before this task: two credentials signed by the first, a 1 MiB body accepted, the same keys at once failing (three failures) |
| `evidence/T3-bypass.green.log` | After: every bypass test at the kernel, the gate and the service |
| `evidence/T3-bypass-mutations.red.log` | Five breaks, five caught |
| `evidence/T3-rerun-*.red.log` | The five earlier break scripts whose lines this task moved, run again. Every break caught: M1 task 5, 11; M2 task 1, 12; M3 task 4, 12; M4's re-run of earlier breaks, 11; M5 task 1b, 9 |

## The tests were tested

Five breaks in `T3-bypass-mutations.sh`, each caught:
- a transaction writes two events;
- a request with two credentials is signed by the first;
- the body limit is the framework's, not ours;
- a writer does not take the business's lock first;
- a key sent twice at once fails instead of replaying.

## What self-verification found

- **Concurrent journals of one business deadlocked.** `kernel.lock_versions` (the state token, M4) locks the balance rows
  it reads, but only rows that exist. In a burst, the first journals found no rows yet and took the numbering row
  first, then the balances; later ones took the balances first, then the numbering. PostgreSQL broke the cycles, and
  the clients got "the record could not be read or written". Any command whose reads do not cover every row it writes
  had the same exposure. **Fix:** a writing session takes the business's write lock at its start. The phase-0 design
  already names this lock as the limit on throughput, to be measured: task 8 measures it.
- **The loser of a race on a key got a refusal** (`event.key-unique`, 422) instead of the first answer. The key was
  checked before the transaction, so two requests could both find it unused. **Fix:** on that refusal, the gate checks
  the key again and answers as a replay (or a conflict, for another actor or other inputs).
- **The first version of the load test raced nothing.** Each key was sent by one thread only, so its ten sends never met,
  and the break "a key sent twice at once fails" went unnoticed. Each key is now sent by ten threads at once, and the
  break is caught.
- **The first version of the fallback was too broad.** It answered any failed command whose key was in use, including a
  journal held for approval (its request is recorded under the key), so eleven approval tests failed with "conflict".
  It now answers only the kernel's `event.key-unique`.
- **A body over the limit was accepted:** the framework's default was 2 MB, and a party was stored with a one-megabyte
  name. The limit is now 1 MiB and our own.
- **Moving the replay check moved the lines of six earlier breaks** (M1, M2, M3, M4 and M5). They were re-pointed, and the
  five scripts run again (`evidence/T3-rerun-*`).

## Not covered

- **No input has a length limit of its own,** below the body's 1 MiB: a name of a megabyte fits under the limit as a
  smaller body. Limits per field belong to the dictionary (DIC-007) and are noted for M7.
- **The write lock serialises the writes of one business.** Its cost is measured in task 8 (OPS-002: at least 50
  commands a second).
- **No code reads an actor from a header today,** so no break can remove such a reading. The test keeps any future one
  honest.
