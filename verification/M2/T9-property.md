# Verification report: M2, task 9: random sequences, exact numbers, two times

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T9 of `docs/design/m2-kernel.md` |
| Date | 29 and 30 November 2026 |
| Verdict | **Verified**: thousands of random commands agree with the answer key after each, and the test is proved to catch faults |

## What was built

- **The answer key learns reversals** (`crates/ledger-sim/src/answer.rs`): `apply_named`, `reverse` (every line
  negated, checked like any movement; once; not a hold, not a reversal), and `post_hold_named`, because the kernel can
  reverse the post of a hold. Names are shared by postings and holds. The shop's month gives the same answer key, byte
  for byte.
- **The random driver** (`crates/ledger-sim/src/property.rs`, `ledger-sim property`): over the shop's setup it plans
  commands of every kind: moves of shoes (some that do not balance), sales for money, credit and payments kept under a
  party, holds out of the shop and the warehouse, holds posted whole or in part, voids, reversals; and it aims some of
  them at the wrong kind of thing or at names nobody used. The answer key predicts each outcome (recorded, refused by
  which rule, or invalid) and the whole record after it: what is posted and what holds reserve. `run` gives the plan to
  `tql` and compares, after every command, the exit code, the rule and the whole record.
- **The end-to-end case** (`crates/ledgerd/tests/property.rs`): 2,000 commands through `tql` and the real service, and
  then the chain verifies, events and documents are numbered without a gap, and every balance is the sum of its posted
  lines while what it reserves is the sum of its open holds' lines.

## What it must do

| Case | Test | Result |
|---|---|---|
| KER-017 | `crates/ledgerd/tests/property.rs`, `ker_017_two_thousand_random_commands_agree_with_the_answer_key_after_each` (about 22 seconds) | Passed |
| KER-029 | The same test, after the 2,000 commands: posted and reserved, balance by balance | Passed |
| KER-023 | `crates/ledger-gate/tests/numbers.rs`, `ker_023_numbers_are_exact` (0.1 + 0.2 = 0.3000; 0.10 + 0.20 = 30 minor units; a fifth decimal place refused, not rounded) | Passed |
| KER-024 | `ker_024_an_entry_has_the_time_it_takes_effect_and_the_time_it_was_recorded` | Passed |
| The plan | `crates/ledger-sim/tests/property.rs` (the same seed the same plan; every kind and every outcome in 2,000; every command as `tql` arguments; the expected record moves only when a command is recorded) | 4 passed |
| Reversals in the answer key | `crates/ledger-sim/tests/reversals.rs` (EVT-011, 013, 014; what is reversible; a name used once) | 5 passed |

Beyond the test: by hand, ten seeds of 2,000 commands each (20,000 commands) against fresh services all agreed.

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p tql -p ledger-sim
scripts/capped cargo test -p ledgerd --test property -- --nocapture
scripts/capped cargo test -p ledger-sim --test property --test reversals -p ledger-gate --test numbers
timeout 2400 verification/M2/T9-property-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9-answer-reversals.red.log` (29 Nov, 14:15 UTC) | The answer key's reversal tests before the code: it has no reversals |
| `evidence/T9-property-plan.red.log` (29 Nov, 14:35 UTC) | The plan's tests before the code: there is no driver |
| `evidence/T9-property.green.log` (29 Nov, 15:37 UTC) | All pass, with the property run's report |
| `evidence/T9-check.green.log` | The whole check: 264 Rust tests (KER-017's 2,000 commands among them), the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

KER-017's end-to-end test, KER-023 and KER-024 have no red run: they were written after the code they check (the
kernel's behaviour since tasks 1 to 8 of M2 and task 4 of M1). They are proved by the breaks below.

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T9-property-mutation.red.log` (29 Nov, 15:38 UTC) | Eight breaks in the kernel's latest definitions, and only the 2,000-command run as the detector; eight caught: a posted entry taking what a hold reserved; a hold reserving beyond what is available; an entry not balancing for each item; resolving a hold releasing nothing; a part post posting the whole hold; a hold resolved twice; a reversal repeating the lines instead of negating them; a journal reversed twice |

## What self-verification found

- **One divergence between the two models, found before any run.** The kernel reverses the post of a hold like any
  posted journal; the answer key did not remember what a hold's post posted. It does now (`post_hold_named`).
- **An error in an earlier report.** Task 6's report said a reversal of a reversal is allowed. The kernel reverses only
  an entry that reverses nothing; the report was corrected, with a note that it once said the opposite.
- **The property test does not pass by comparing nothing.** It found every one of the eight faults put into the kernel.

## Not covered

- The random driver covers the shop's world: parties' versions, documents' moves and merges are not in its plan (their
  own tests cover them).
- Many writers at once inside the random run: the driver is one caller; concurrency is covered by KER-011, KER-015,
  KER-026 and EVT-012.
- Larger worlds and timings: M6.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T9-answer-reversals.red.png`, `evidence/T9-property-plan.red.png`, `evidence/T9-property.green.png` | The tests failing, then passing |
| `evidence/T9-property-mutation.red.png` | The eight kernel breaks, each caught by the random run |
| `evidence/T9-check.green.png` | The whole check, all passed |
