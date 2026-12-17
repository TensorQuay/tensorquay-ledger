# Verification report: M5, task 11: exit

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T11 of `docs/design/m5-dictionary-rules-calculations.md` (section 1, the exit test and the checkpoint) |
| Cases | DIC-005 to DIC-010 and RUL-002, 004, 006, 009 through `tql`; the exit test as a whole; the founder's hand check |
| Date | 5 December 2026 |
| Verdict | **Verified.** Every part of M5's exit test holds through `tql` and the real service, and the hand-check sheet was rehearsed exactly as written. The exit test found that `tql` refused a renamed field's old name with a list of inputs instead of pointing to the new name. It now points to it |

## What was built

- **`crates/ledgerd/tests/m5_exit.rs`:** the dictionary's DIC-005 to DIC-010 and the rules' RUL-002, 004, 006 and 009
  through `tql` and the real service, with an expression checked and said in words by `tql rule check`.
- **`tql`, an old name points to the new.**
  - **Before:** a flag that is not an input was refused by `tql` itself ("`--season` is not an input of `item.add`;
    its inputs are …"), so the service's own answer ("season is now called collection") was never seen.
  - **Now:** on that refusal for a command on items or parties, `tql` asks the service's `field.list` for old names.
    If the flag is one, it says "`--season` is now called `--collection`: use the new name". The service is asked
    only when a flag is unknown.
- **`HAND-CHECK.md` and `HAND-CHECK-rehearsal.sh`:** the founder's checkpoint, and its rehearsal.

## What it must do

| Part of the exit test (section 1) | Where it is shown | Result |
|---|---|---|
| A custom field is added, checked, renamed and retired by commands (DIC-001, 002, 005 to 010) | DIC-001, 002: task 4's proof (`T4-proof.sh`). DIC-005 required, 006 choices and default, 007 types, 008 who may set it (a clerk who may change items: exit 5), 009 the old name pointing to the new, 010 a bad line named: `m5_exit_the_dictionary_and_the_rules_through_tql` | Passed |
| The reference set of expressions evaluates as stated, exactly, and every random valid expression ends (EXP-001, 003, 006) | Task 3, `crates/ledger-expr/tests/values.rs` and `steps.rs`. The evaluator is a library with no service of its own; through `tql`, `rule check` checks and words an expression | Passed |
| A rule changes on a date, a lower layer cannot loosen a higher one, and a refusal explains itself (RUL-002, 004, 006, 009) | `m5_exit_...`: 400.00 recorded on 30 November and held on 1 December; a journal of 120 lines refused by the module's rule despite the business's warning, both refusing rules named with the module first, each with its words and what would satisfy it | Passed |
| In the goods-free world, leave is credited by a calculation, a later promotion adjusts only the difference, and `tql explain` shows the chain (CAL-003, 004, 014) | Task 9, `crates/ledgerd/tests/recheck.rs`; task 10, the office's 28 days through `tql` (`office_world.rs`) | Passed |
| The field cells of the can-and-cannot table hold (ACC-005, ACC-011) | Task 5, `crates/ledgerd/tests/access_table.rs` | Passed |
| Every earlier case still passes | The whole check (`scripts/check`) | Passed |
| The founder's checkpoint | `HAND-CHECK.md`, rehearsed exactly as written (`evidence/HAND-CHECK-rehearsal.green.log`) | Passed |

## Run it again

```
scripts/capped cargo test -p ledgerd --test m5_exit
timeout 1800 verification/M5/T11-exit-mutations.sh
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/verify M5 HAND-CHECK-rehearsal green -- verification/M5/HAND-CHECK-rehearsal.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T11-exit.red.log` | The exit test with `tql` as it was: the old name `--season` refused with a list of inputs, not pointed to `--collection` |
| `evidence/T11-exit.green.log` | With the fix: `tql`'s own tests and the exit test |
| `evidence/T11-exit-mutations.log` | Three breaks, three caught |
| `evidence/HAND-CHECK-rehearsal.green.log` | The sheet's lines, run in one go against the real service |

## The tests were tested

Three breaks in `T11-exit-mutations.sh`:
- the module layer not ranked first;
- a field's editable-by not checked;
- an old name not pointed to the new one in `tql`.

## What self-verification found

- **`tql` hid the pointer to a renamed field.** The first exit test asserted only that the answer mentioned
  `collection`, and `tql`'s list of inputs mentioned it, so it passed. A break of the service's pointer went
  unnoticed. The test now asks for "now called `--collection`". It failed on `tql` as it was (the red log), and `tql`
  now gives the pointer.
- **A choice is checked twice.** The gate checks an input against its choices, and the kernel checks a field's value
  again. A first break of the kernel's check alone went unnoticed, because the gate refused first. That is defence in
  depth, not a gap: each check has its own tests (task 4). The exit's third break is the pointer above instead.
- **The answers' wording:**
  - `tql` names a missing required field by its flag (`--tax-ref is required`);
  - the gate names a bad line as `lines[2]`.

  The exit test takes either form of the name.
- **The sheet's first draft** listed `--season` with `grep` on `tql describe`, whose answer is JSON naming the input
  `season`. The rehearsal showed nothing on that line. It now lists the input names.

## Not covered

- **The hand check's recheck may meet the job's.** The job also rechecks within 15 seconds of the promotion. If it gets
  there first, the person's recheck says `unchanged`, and `explain` shows the job's adjustment. The sheet says so.
