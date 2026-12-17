# Milestone summary: M5, Dictionary, rules, calculations

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations (`docs/design/DEV-PLAN.md`; `docs/design/m5-dictionary-rules-calculations.md`; decisions 0008, 0009) |
| Built | The design merged 1 December 2026; built 3 to 5 December 2026, alongside other work |
| Result of the exit test | **Passed**, through `tql` and the real service. Custom fields are added, checked, renamed and retired by commands. Expressions evaluate exactly and always end. Rules change on a date, a lower layer cannot loosen a higher one, and a refusal explains itself. In the goods-free world, leave is credited by a calculation, a promotion adjusts only the difference, and `tql explain` shows the chain. The field cells of the can-and-cannot table hold. Every earlier case still passes |
| Checkpoint for the founder | `HAND-CHECK.md`: four things to try by hand, rehearsed exactly as written (`HAND-CHECK-rehearsal.sh` runs the sheet's own lines; `evidence/HAND-CHECK-rehearsal.green.log`) |

## What the milestone had to show

| Task | Cases | State | Report | Pull request |
|---|---|---|---|---|
| T0 Design | The design, decision 0008 | Merged before any test | `docs/design/m5-dictionary-rules-calculations.md` | #52 |
| Crypto agility, decided | Decision 0009, task T1b added | Merged | `docs/decisions/0009-*` | #53 |
| T1 Test services stop with their test | No service left running by a killed run | Verified | `T1-test-services.md` | #54 |
| T1b Crypto agility | `hash_alg` on every digest; new digests SHA-512; old rows verify | Verified | `T1b-crypto-agility.md` | #55, #56 |
| T1c Breaks on replaced functions | BLD-013: a break on a function a later migration replaces is named | Verified | `T1c-live-breaks.md` | #57, #58 |
| T2 The expression language | EXP-002, 004, 005, 007 to 010 | Verified | `T2-language.md` | #59 |
| T3 Types, exact numbers, evaluation | EXP-001, 003, 006, 011, 012 | Verified | `T3-values.md` | #60 |
| T4 The dictionary | DIC-001 to 011 | Verified | `T4-dictionary.md` | #61 |
| T5 Field classes | ACC-005, ACC-011 "fields only", RUL-012 | Verified | `T5-classes.md` | #62 |
| T6 Rules of the expression kind | RUL-001 to 011 | Verified | `T6-rules.md` | #63, #64 |
| T7 Follow-ups | RUL-014 | Verified | `T7-follow-ups.md` | #65 |
| T8 Rate tables and calculations | CAL-001, 003, 009, 010, 013 | Verified | `T8-calculations.md` | #66 |
| T9 Values over a period, recheck, explain | CAL-004 to 008, 011, 012, 014, 015 | Verified | `T9-recheck.md` | #67 |
| A recheck locks each value | Two rechecks at once adjust once | Verified | `fix-recheck-lock.md` | #68 |
| T10 The worlds | SIM-* of both worlds; CAL-003, 004 against the answer key's own formula | Verified | `T10-worlds.md` | #69 |
| T11 Exit | DIC-005 to 010, RUL-002, 004, 006, 009 through `tql`; this summary; the hand check | Verified | `T11-exit.md`; this file | this pull request |

## The exit test

| Part (section 1) | Where it is shown |
|---|---|
| A custom field is added, checked, renamed and retired by commands (DIC-001, 002, 005 to 010) | T4's proof through `tql` (`T4-proof.sh`) for DIC-001 and 002; T11, `crates/ledgerd/tests/m5_exit.rs`, for 005 to 010 |
| Expressions evaluate as stated, exactly, and always end (EXP-001, 003, 006) | T3, `crates/ledger-expr/tests/values.rs` (the reference set of 69), `steps.rs` (thousands of random expressions, each ending) |
| A rule changes on a date; a lower layer cannot loosen; a refusal explains itself (RUL-002, 004, 006, 009) | T11, `m5_exit.rs`, through `tql`; T6 at the gate |
| Leave by a calculation, a promotion adjusting the difference, the chain explained (CAL-003, 004, 014) | T9, `crates/ledgerd/tests/recheck.rs` (the job's recheck through the real service); T10, the office's 28 days through `tql` |
| The field cells of the can-and-cannot table (ACC-005, ACC-011) | T5, `crates/ledgerd/tests/access_table.rs` |
| Every earlier case still passes | The whole check: 575 Rust tests, 44 guardrail tests, 50 tool tests, every break anchor (579) found once |

## The state at the close

| | |
|---|---|
| Code | **Eight crates.** `ledger-expr`, new in M5, is a CEL subset with exact decimals, dates and a step limit. The dictionary of the business's own fields has field classes and who may set each field. Rules may be expressions, judged by layer (module, country, trade, business), each refusal naming every rule and what would satisfy it. Follow-ups are run once by the job. Rate tables hold rows by date. Calculations come in versions; a value is computed over its period in parts, kept with its derivation, rechecked when an input changes (adjust, keep or flag, locked against a second recheck at once), and explained. **The simulator's worlds** set all of this up and agree with an answer key that works each value out itself. Thirty migrations; registry `m5.9` |
| Tests | 575 Rust tests, 44 guardrail tests and 50 tool tests, all passing in `scripts/check` |
| Tests of the tests | **129 breaks** over the task scripts and the fix, all caught in the end, besides the re-runs (T1c re-ran 173 earlier breaks across 16 scripts, after the check learned to name breaks on replaced functions). First runs that missed: T2 two (tests added); T1's re-run of M1's service breaks one, uncaught since M2 (a redundant line, left for a clean-up); T1b's re-run of M2's seven, vacuous on a replaced function (the reason for T1c); T11 two (a choice checked twice, and the `tql` fix below) |
| Evidence | Every run log and image is listed with its hash in `MANIFEST.sha256`, and the check recomputes them |
| On GitHub | `TensorQuay/tensorquay-ledger`, private until M6 (decided 30 November); pull requests #52 to this one, each rebase-merged with the check passing |
| Run it again | `. .dev/local.env && scripts/dev-db up && scripts/check` |

## What changed from the plan

- **Crypto agility (T1b) and live breaks (T1c) were added** after the design: decision 0009 (every digest names its
  algorithm, new digests SHA-512), and a check that names a break on a function a later migration replaces (BLD-013).
  The second came from T1b, whose re-run of M2's breaks found seven going vacuous.
- **A value over a period is computed in parts by days** (T9), from what the design called "a calculation over a
  period". So `calculation.post` of a year with a promotion already known gives the year's value, not the value of its
  first day. Task 8's test changed with it, as written in the design before the tests.
- **A derivation keeps what it posted and the values it read** (T8), added before T8 merged, when drafting T9 showed
  an adjustment and `explain` need them.
- **Two faults found after merging, both fixed with their own test and break:**
  - **The recheck.** Two at once could adjust twice: the gate runs at read committed and the recheck locked nothing
    (#68).
  - **`tql`, in two places:**
    - `tql apply` read the registry once, so a file's own new fields were refused (T10);
    - `tql` hid the pointer from a renamed field's old name to its new one (T11).
- **The worlds do not approve held journals:** they run as one credential, and approving one's own command is a
  person's step. The shop's own sums count the held payments as waiting.
- **Disk:** the break runs of a day grew the build folder to 20 GB once and took the shared machine's disk below its agreed floor.
  Since then the build folder is cleaned after each task's breaks, the break runs use `CARGO_INCREMENTAL=0`, and
  builds wait when other work on the machine needs the disk.

## The pace, and what it says for M6

- **M5 took about two and a half days of building** after its design (3 to 5 December), its eleven tasks and two
  added ones in 18 pull requests. M4 took about a day and a half; M5 was larger, a new crate and three new parts of
  the kernel.
- **The estimate holds:** M6, when the repository opens, is still about the end of December.
- **The work kept to the plan's order,** with one fault found after a merge and fixed the same morning.
- **What would slow M6:** the shared machine's disk, not the work itself.

## Waiting for the founder

- **The hand checks of M3, M4 and now M5** (`verification/M3/HAND-CHECK.md`, `M4/HAND-CHECK.md`, `M5/HAND-CHECK.md`),
  each about fifteen minutes on this machine.
