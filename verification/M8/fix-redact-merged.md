# Verification report: merged duplicates are one person (redaction and merge chains)

| | |
|---|---|
| Milestone | M8 Shop track (the faults are M2 task 8's: `kernel.redact_party` and `kernel.merge_party`, cases KER-018 and KER-027) |
| Found | 20 December 2026, by a question on task 6a's issue: what does the redaction of a survivor do to a duplicate's own records? |
| Date | 20 December 2026 |
| Design | `docs/design/m8-shop-track.md`, section 19.6, item 9 (and the test `redaction_reaches_merged_duplicates` of 19.3) |
| Verdict | **Passed.** The three new tests and the six of erasing and merging pass (9 of 9); 6 breaks of 6 caught; the break of M2 task 8 that sat on the replaced function was re-pointed and its script run again, 9 of 9 caught; the whole check passes |

## What was wrong

- **A redaction erased only the party named.** When A had been merged into B, `party.redact B` blanked B's name,
  phone and email in every version, and left A's: the same person, still on record under A's code. Named by A's code,
  it erased A and left B.
- **A merge left a chain.** A merged into B, then B into C, left A pointing at B. Every lookup of a party's code
  follows one step (`coalesce(merged_into_id, id)`, in the hot path, documents, dimensions and valuation), so a new
  line naming A landed on B, a party already merged, and a read of A named B as its survivor. Found while writing the
  test of the first fault (its chain had to reach the last survivor).
- **The tests did not see it:** KER-018 erased a party that was never merged, and KER-027 merged once.

## What was changed

Migration `0062_redact_merged.sql`:

- **A party merged in its turn takes its duplicates along**: a trigger on `kernel.party`
  (`party_merge_takes_duplicates_along`), when a party's `merged_into_id` is first set, points every party merged into
  it at the new survivor. So no chain is ever left, and the one step of every lookup reaches the last survivor.
  `kernel.merge_party` itself is unchanged.
- **Chains already written are flattened**, once, by the migration.
- **`kernel.redact_party` erases the person**: the last survivor of the party named and every party merged into it,
  locked in a fixed order. Every version of each is blanked, and each is marked redacted, so each one's own erasure
  triggers run (personal custom values, migration 0025; a module's, by its own trigger). The answer gains `merged`: the
  codes of the others, in order.

No command, input or read changed. The event of `party.redact` is as before: one event names who asked and why.

## What it must do

| Case | Test (`crates/ledger-gate/tests/redact_merge.rs`) | Result |
|---|---|---|
| A merged into A2, A2 into A3; A3 erased: A, A2 and A3 redacted, nothing personal in any version of any; another person untouched; the answer names A and A2; the chain still verifies | `erasing_a_survivor_erases_every_party_merged_into_it` | Passed |
| A2 merged into A, then A into A3: both codes lead to A3; a new line naming A2 lands on A3 (one debtor, 180.00) | `a_code_merged_twice_leads_to_the_last_survivor` | Passed |
| A2 merged into A; erased by A2's code: A redacted too; the answer names A | `erasing_a_duplicate_erases_the_party_it_was_merged_into` | Passed |
| KER-018, KER-027 and the four other tests of erasing and merging, unchanged | the same file | Passed (9 of 9) |

**Red first, for one of the three.** The first test was run before the code
(`evidence/FIX-redact-merged.red.log`: the answer named no duplicates). The other two were written after it, before the
code, and were first run with it: green. The breaks show what each catches.

## Breaks

`verification/M8/FIX-redact-merged-mutations.sh` (`evidence/FIX-redact-merged-mutations.red.log`): **6 caught of 6**,
and the tests pass again on the code as it is.

| The line broken | Caught by |
|---|---|
| A party merged in its turn leaves its duplicates behind | `a_code_merged_twice_leads_to_the_last_survivor`, `erasing_a_survivor_…` |
| A redaction erases only the party named | `erasing_a_survivor_…`, `erasing_a_duplicate_…` |
| A duplicate's code erases only the duplicate | `erasing_a_duplicate_…` |
| The merged parties keep their names | `erasing_a_survivor_…`, `erasing_a_duplicate_…` |
| The merged parties are not marked redacted | `erasing_a_survivor_…`, `erasing_a_duplicate_…` |
| The answer leaves the others out | `erasing_a_survivor_…`, `erasing_a_duplicate_…` |

**One break of M2 task 8 re-pointed:** "only the current version is blanked" (`verification/M2/T8-redact-merge-mutations.sh`)
changed a line of `kernel.redact_party` in 0010, which 0062 replaces (found by the check's BLD-013). It now changes the
same line in 0062. The script was run again on the fix (`evidence/FIX-rerun-M2-T8-redact-merge.red.log`): **9 of 9
caught**, and the tests pass again on the code as it is.

**Three tests count the migrations** and said 61: `crates/ledger-kernel/tests/schema.rs` (the list of versions and
`version`), `crates/ledgerd/tests/migrate.rs` ("applied 62 migrations", "version 62" twice) and
`crates/ledgerd/tests/modules.rs` ("applied 62 migrations"). The two of `ledgerd` were found by the first run of that
script, whose tests failed on the code as it was; the kernel's by the commit's own check. Each was changed, and the
script and the check were run again.

## Not tested

- **The one-off flattening of chains written before 0062** has no test of its own: a test database is made with every
  migration, so it never holds a chain. Its update is the trigger's, applied until no party points at a merged one.

## The whole check

`scripts/check`, run by the commit's own hook: all passed (its log is the commit's).
