# Verification report: M4, task 1: the gate in modules, behind one handler interface

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T1 of `docs/design/m4-gate-tql.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: every command and read now has its own handler in a catalogue; the pipeline knows only the interface; the contract and every behaviour are as before |

## What was built

- **The handlers** (`crates/ledger-gate/src/handlers/`): the trait `Handler` for commands (`info`, `group`, `check`,
  `execute`, `landing`, `recorded`) and `ReadHandler` for reads (`info`, `group`, `run`); a module for each group a
  permission may name (master data, journals, privacy, configuration, access, reads); `Call`, the handler of a command
  that is one call of a kernel or control function with its inputs as given (28 of the 32 commands), with its
  options (what the event keeps, a check of the request, where it lands); four handlers of their own (`journal.post`,
  `hold.post` and `hold.void`, `credential.issue`).
- **The catalogue**: every handler, in the contract's order (the order the commands came in). The registry the
  service shows and the group of each name (`group_of`) are made from it.
- **The pipeline** (`crates/ledger-gate/src/lib.rs`, down from 1,754 lines to 952): the two `match` statements over
  command and read names are gone. `party.redact`'s reason, the landing of the tree's commands and what an event keeps
  of a party are now said by their handlers, not by name tests in the pipeline.
- The design's `reads` and `facts` methods join the trait in tasks 3 and 4, where they are used.

## What it must do

| Case | Test (`crates/ledger-gate/tests/handlers.rs`) | Result |
|---|---|---|
| The contract is unchanged | `the_contract_is_the_same_as_before_the_move`: every command and read, their order, every input of each, and the group of every name, against `tests/data/contract-before-m4-t1.json`, written from the code of M3 before any change | Passed |
| One handler for each name | `every_name_in_the_registry_has_one_handler_and_every_handler_is_in_the_registry` (no name twice; a command is not a read) | Passed |
| Groups declared by handlers | `a_name_has_the_group_its_handler_declares` (none left unlisted) | Passed |
| No behaviour changed | The whole workspace: 324 tests (the 321 of M3 and these 3), every one passing; W1-001 and KER-017 among them | Passed |
| A command on the tree lands in the units it names (added after the first run of the breaks; `crates/ledger-gate/tests/scope.rs`) | `a_command_on_the_tree_lands_in_the_units_it_names`: an actor whose configuration permission reaches RETAIL adds a unit under RETAIL; under WHOLESALE, with no parent (the root), or moving a shop out: exit 5, `access.not-permitted`, nothing written | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test handlers
timeout 3600 verification/M4/T1-handlers-mutations.sh
timeout 3600 verification/M4/T1-moved-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T1-handlers.red.log` | Before the code: the tests do not build (no `ledger_gate::handlers`) |
| `evidence/T1-handlers.green.log` | After it: all pass |
| `evidence/T1-landing.green.log` | The test added after the first run of the breaks, passing on the code as it is (the behaviour was built in M3, task 5) |
| `evidence/T1-check.green.log` | The whole check: 325 Rust tests (W1-001 and KER-017 among them), 44 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T1-handlers-mutation.red.log` | Nine breaks, nine caught (the second run; see below): the catalogue answering any name with its first handler; a command listed twice; a definition changed in the move; `hold.post` voiding; the event keeping a party's personal inputs; a command's own check skipped; the tree's commands landing only where the kernel wrote; a credential's secret never shown; asking who you are needing the audit group |
| `evidence/T1-moved-mutation.red.log` | The eight breaks of earlier tasks whose code moved, run again where it moved to: eight caught |

## What self-verification found

- **The first run of the breaks caught 8 of 10. Each miss was a finding:**
  - *"The inputs are not shaped before the call" changed nothing*: the gate's shapes for `account.add` and `item.add`
    were dead code since M1. One removed a key only when it was already absent; the other set an item's kind to
    `good`, which the kernel already does. Both are removed, with the option they used; the break went with them.
  - *"The tree's commands land only where the kernel wrote" changed nothing*: a command on the tree writes no entry,
    so its landing is the units it names, and no test had an actor whose configuration permission reaches only part
    of the tree (no starter role does). A test was added first; the second run caught every break.

- **Eight anchors of earlier break scripts moved with the code** (found by a script that checks every anchor of every
  break script against its file, run on `main` and on this branch). Each now points at the same fault in its new
  place, in its own task's script (M1 T5, M2 T1, T4, T5, T8, M3 T4, T8), with a note of the move; the eight are run
  again together in `T1-moved-mutations.sh`.
- **Other anchors of earlier scripts were already stale before this task**: later tasks changed the code they point
  at, so those breaks would print "NOT RUN". Not caused by this task and not fixed in it. *Corrected by the next fix
  (`fix-break-anchors.md`):* this report first counted eight in five scripts, with a rough script of the moment; the
  check that fix adds reads the scripts as bash does and counts lines as the scripts do, and found nine, in four
  scripts (M1 T5 four, M2 T1 one, M3 T3 one, M3 T4 three). Four of the first eight were that rough script misreading
  an escaped `$`. The fix re-anchors all nine.
- **Two names would have clashed**: a builder named like a trait method (`landing`, `recorded`). The builders are
  `lands_on` and `keeping`.
- **The command and the read lookups shared one line of text**, which a one-line break cannot single out; each has its
  own now.

## Not covered

- The handlers' `reads` (the state token) and `facts` (rules): tasks 3 and 4.
- The cache of principals: task 2.
