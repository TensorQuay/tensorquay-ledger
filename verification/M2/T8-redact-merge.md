# Verification report: M2, task 8: erasing a person; merging parties

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T8 of `docs/design/m2-kernel.md` |
| Date | 29 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

`migrations/0010_redact_merge.sql` and the gate:

- **`party.redact` (KER-018).** `kernel.redact_party` blanks the name (to `[redacted]`), the phone and the email in every
  version of the party, and marks the party redacted. No event ever held those values (task 1, EVT-005), so the chain
  still verifies. The gate refuses a redaction without a reason; the event keeps the reason and who asked.
- **A guard on versions.** A version of a party is never removed, and changes only as the kernel changes it:
  superseded once by the next version, or its personal values blanked while `redact_party` says so for its
  transaction. The owner of the tables is refused like anyone else.
- **`party.merge` (KER-027).** `kernel.merge_party` locks both parties in a fixed order, then moves what the duplicate
  holds to the survivor by entries (one for quantities, one for money), so nothing written before changes and every
  floor still holds party by party. From then on the duplicate's code leads to the survivor: a new line naming it is
  kept under the survivor, and its record says `merged_into`. A party is merged once, never into itself or into a
  merged party, and not while it has holds. This replaces the design's first idea (reads following a pointer); the
  design now says so.
- `record.get` shows `redacted` and `merged_into`.

## What it must do

| Case | Test (in `crates/ledger-gate/tests/redact_merge.rs`) | Result |
|---|---|---|
| KER-018 | `ker_018_erasing_a_person_blanks_every_version_and_the_chain_still_verifies` (now and as of an earlier version; no personal value in any version; the event's actor and reason; the chain verifies) | Passed |
| A reason | `erasing_a_person_needs_a_reason` | Passed |
| The guard | `a_version_is_changed_only_by_the_kernel` (the owner's change, blanking and removal all refused) | Passed |
| KER-027 | `ker_027_a_merge_keeps_history_and_both_codes_lead_to_the_survivor` (one debtor of 170.00; a new line under the survivor; the old line still names the duplicate; one event; the chain verifies) | Passed |
| Merge rules | `a_party_is_merged_once_and_never_into_itself` (`party.merged-once`; not into itself; not into a merged party) | Passed |
| Holds | `a_party_with_a_hold_is_not_merged_until_it_is_resolved` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test redact_merge
timeout 1800 verification/M2/T8-redact-merge-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8-redact-merge.red.log` (29 Nov, 13:15 UTC) | The five tests before the code: all fail; no command, no guard |
| `evidence/T8-redact-merge.green.log` (29 Nov, 14:03 UTC) | Six pass |
| `evidence/T8-check.green.log` | The whole check: 252 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T8-redact-merge-mutation.red.log` (29 Nov, 14:06 UTC) | Nine breaks, nine caught: only the current version blanked; anyone allowed to blank a version; a merge moving no money; a merged code not leading to the survivor; merged twice; into a merged party; into itself; with holds; a person erased without a reason |

## What self-verification found

- **Two gaps, found by the breaks.** The first run caught 7 of 9: no test blanked a version by hand (only a change of
  name was tried), and none merged a party that held a hold. A case was added first for each; second run 9 of 9.
- The tests that count migrations (ten), commands (sixteen) and the kernel's doors (thirteen) were updated with the
  change.

## Not covered

- Reading a person's values is not logged yet: the access log comes with access (M3).
- A redacted person can be given new personal values by `party.update` (a new version); whether that should need its
  own reason is a rule for M5.
- A merge cannot be undone; two parties merged by mistake are separated by hand, with entries, until a command exists.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T8-redact-merge.red.png`, `evidence/T8-redact-merge.green.png` | The tests failing, then passing |
| `evidence/T8-redact-merge-mutation.red.png` | The nine breaks, each caught by name |
| `evidence/T8-check.green.png` | The whole check, all passed |
