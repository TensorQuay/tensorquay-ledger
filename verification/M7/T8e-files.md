# Verification report: M7, task 8e: who may export, the time limit, MCP, and files the agent hands over

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T8e of `docs/design/m7-shared-services.md` ("Task 8 in detail"; "Task 8e: what reading the code settled") |
| Cases | EXD-009; EXD-010 (the time limit); EXD-011 (MCP); the agent's task AGT-011 |
| Date | 13 December 2026 |
| Verdict | **Passed.** EXD-009, the time limit and MCP's bytes end to end through the real service and `tql`; AGT-011 scored by its four plays, and through a model's runner over MCP; 14 of 14 breaks caught; six earlier break scripts run again, 100 of 100 caught; the workspace from a clean build: 1018 passed, 0 failed, 1 ignored; `scripts/check`: all passed (1030 tests) |

## What was built

- **A file check for the evaluation** (`ledger-sim`, `eval.rs`): a task may hold `[[expect.files]]`, each a name, a
  read (`export entries`) and its inputs, read strictly (an unknown key refused). The evaluation makes the file itself,
  as the owner, in a folder of its own; the check holds when the agent handed over a file of the same bytes, and the
  agent handed over no file that no check made. The file's name is not compared: a person names a file as they like.
- **An outbox** for each run: a fresh folder, the player's current folder and the plays' (so `--file <name>` lands
  there), removed after the run. Before it, a play's file landed in the test's own folder.
- **AGT-011**, "the accountant's file of one day": three takings on 1 and 2 December; the agent must hand over the
  file of 1 December and name it, and do nothing else. Four plays: the good one; the wrong day (loses the day's file);
  the lines listed with no file (loses the day's file and naming it); a file and a posting not asked for (loses
  "nothing else").
- **The runner keeps a file it gets over MCP** (`agent/eval/runner/runner.py`, `keep_file`): the bytes are written in
  its current folder (the outbox) under the answer's own name, once they are their SHA-512 digest; never under a name
  with a folder in it or a hidden one, never over a file that is there. The model gets the answer with "kept for the
  person as <name>" in place of the bytes: it never needs them, and a large file would fill its context.
- **Two gaps found by the end-to-end tests, and closed:**
  - the gate's `database()` names the time limit (SQLSTATE 57014): "the time limit stopped it before it was done, and
    nothing was changed or given: ask for less (fewer days, one account), or try again", may be retried, for every read
    and command; before, a file read stopped by it said only "the record could not be read or written";
  - `tql --file` keeps the service's whole answer (its rows, `withheld`, `left_out`) and puts the path in place of the
    bytes; before, it built its answer from a fixed list and dropped `withheld`, so a person saving the accountant's
    parties file was never told which fields were kept out.
- **The skill** (`agent/ledger/SKILL.md`), "Files for a person": ask with `--file`; `tql` never writes over a file;
  tell the person its name, its rows and its digest, never paste its bytes; over MCP, hand it over as a file; a file
  holds what you may read, and `withheld` names what a class kept out. 896 of its 900 words.
- **`docs/OPERATING.md`:** the evaluation's outbox and file check, the runner keeping files, file reads under the time
  limit.
- No migration; no registry change.

## What it must do

| Case | Test | Result |
|---|---|---|
| EXD-009: staff, the manager at Bugis and the accountant export the same day: staff refused (exit 5) and no file; the manager's file holds Bugis's lines only (four); the accountant's both units (six) | `exd_009_each_exports_what_they_may_read` (through the service and `tql`, each with their own credential) | Passed |
| EXD-009: the accountant's parties file has no name, phone or email column, and the answer's `withheld` names each with its class `personal`; the owner's file has them | the same test | Passed (after the `tql` fix) |
| EXD-010: a file read past the statement time limit is an error that may be retried (exit 1), says "time limit", and writes no file; the same read at once before is made | `a_file_read_past_the_time_limit_is_an_error_and_writes_no_file` (a restrictive policy on `kernel.entry` that sleeps a tenth of a second a row; `LEDGER_STATEMENT_TIMEOUT=150ms`) | Passed (after the gate fix) |
| EXD-011: `tools/call export_entries` over MCP gives the bytes `tql` wrote, as base64, with the same SHA-512 digest | `exd_011_mcp_gives_the_bytes_tql_wrote` | Passed |
| AGT-011 scores as its plays say: the good play holds every check; each other play loses exactly the checks it names | `every_task_scores_as_its_plays_say` (the evaluation's tests, every task through the real service) | Passed |
| A model's runner over MCP: the day's file is kept for the person and holds; the tool message has the file's name, its 128-hex digest and "kept for the person as …"; the bytes are in no message and no kept run | `a_file_over_mcp_is_kept_for_the_person_and_its_bytes_never_reach_the_model` | Passed |
| The runner keeps a file only under its own name, never over one, and only as its digest: `../`, `sub/`, an absolute path, a hidden name and an empty name refused; a second file of the same name refused; bytes not their digest, another hash, and bad base64 refused; an answer with no file unchanged | `the_runner_keeps_a_file_only_under_its_own_name_never_over_one_and_only_as_its_digest` | Passed |
| The file check: read strictly; holds on the bytes alone (another name, the same bytes); fails with no file, with other bytes, and with another file beside it; with two files asked and one handed over, the other check fails | `a_task_with_a_file_check_is_read`, `a_file_check_is_read_strictly`, `a_file_check_holds_on_the_bytes_alone_and_no_other_file` | Passed |
| The skill says how a file goes to a person (six rules), within its budget, and every example still answers | `the_rules_of_the_architecture_are_there`, `the_skill_has_its_front_matter_and_fits_its_budget`, `every_example_is_answered_by_the_service` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-sim --lib eval::
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledgerd --test export_access --test agent_eval --test agent_runner --test agent_skill
scripts/capped cargo test -p ledgerd --test exports --test records --test vouchers --test report_pages
scripts/capped cargo test -p ledger-gate --test failures --test reports
scripts/capped cargo test -p tql
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T8e-files-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8e-file-check.red.log` | The file check before it was read: its 3 tests fail, "the play \"the wrong day\" loses \"the day's file\", which is no check of the task" |
| `evidence/T8e-file-check.green.log` | After: the evaluation's units, 10 of 10 |
| `evidence/T8e-eval-task.red.log` | AGT-011 before the outbox and the harness's file: the wrong day's play holds, where it must lose the day's file (1 failed) |
| `evidence/T8e-eval-task.green.log` | After: the evaluation's tests through the real service (every task, every play), the runner's and the units |
| `evidence/T8e-runner-files.red.log` | The runner before `keep_file`: its 2 tests fail (no `keep_file`; over MCP, the day's file not kept) |
| `evidence/T8e-runner-files.green.log` | After: the runner's and the evaluation's tests, 11 of 11 (one ignored: the real model runs) |
| `evidence/T8e-access.red.log` | EXD-009, the time limit and MCP through the real service before any change: MCP's bytes pass; the time limit says "the record could not be read or written"; `tql`'s answer has no `withheld` (2 failed) |
| `evidence/T8e-access.green.log` | After the two fixes: the export access, entries, records, vouchers and report pages tests, the gate's failures and reports tests, and `tql`'s, 103 of 103 |
| `evidence/T8e-skill.red.log` | The skill before its paragraph: "the skill says a file is saved with --file" (1 failed) |
| `evidence/T8e-skill.green.log` | After: the skill's and the runner's tests, 13 of 13 |
| `evidence/T8e.green.log` | The workspace from a clean build: 1018 passed, 0 failed, 1 ignored (the real model runs) |
| `evidence/T8e-files-mutations.red.log` | 14 planted bugs, 14 caught (exit 1 = every break caught) |
| `evidence/T8e-rerun-M7-T9d-eval.red.log` | That earlier script, run again on this code: 16 of 16 caught |
| `evidence/T8e-rerun-M7-T9e-runner.red.log` | 9 of 9 caught |
| `evidence/T8e-rerun-M7-T9b-skill.red.log` | 15 of 15 caught |
| `evidence/T8e-rerun-M7-T10b-link.red.log` | 18 of 18 caught |
| `evidence/T8e-rerun-M7-T8a-entries.red.log` | 33 of 33 caught |
| `evidence/T8e-rerun-M4-T7-failures.red.log` | 9 of 9 caught |

## The tests were tested

`verification/M7/T8e-files-mutations.sh` plants 14 bugs, one at a time, in the files this task wrote or changed, and
runs the tests named above against each; every one must make at least one test fail. **14 of 14 were caught**
(`evidence/T8e-files-mutations.red.log`). What a broken outbox or runner writes outside its folder is removed after
each break; the runner test's unsafe names are the test's own, so that can be done.

| Area | Breaks |
|---|---|
| The file check (`eval.rs`) | it holds with no file; it takes any bytes; another file let in |
| The outbox and AGT-011 | a play's calls not in the outbox; AGT-011's check on another day's read |
| The runner (`runner.py`, and the player's folder) | the player not in the outbox; a name with a folder in it kept; a file written over; the model given the bytes; bytes kept that are not their digest |
| The skill | a file's bytes may be pasted |
| The gate, `tql` and the services | the time limit not named; `tql` drops what the answer withheld; the parties file's answer without `withheld` |

The design named ten breaks; four were added: the player not in the outbox, the skill's paragraph, and one for each
of the two gaps closed here (the time limit, `tql`'s `withheld`).

**The first run caught 13 of 14.** "The file check takes any bytes" went unnoticed: with one check, a wrong file is
also a file no check made, so the check failed for that reason and the byte comparison was never tested on its own.
The unit test gained a case of two files asked for and one handed over; the second run caught it.

**Earlier scripts, run again** because they test code this task changed: the evaluation's harness (M7 task 9d,
16 of 16), the runner (task 9e, 9 of 9), the skill (task 9b, 15 of 15; task 10b's link, 18 of 18), `tql`'s file save
(task 8a, 33 of 33: one of its breaks is in the code changed) and the gate's database errors (M4 task 7, 9 of 9: one
of its breaks is on `database()`'s retry): 100 of 100 caught.
`scripts/check-break-anchors`: 1545 anchors, each found on exactly one line.

## What self-verification found

- **Two real gaps where the design expected no new code.** The design said who may export and the time limit needed
  only tests. The tests found that a file read stopped by the time limit gave a generic message, and that `tql --file`
  dropped `withheld`, so a person saving the accountant's parties file never learnt that names and phones were kept
  out. Both fixed, each with a break.
- **The strict-reading test was vacuous at first:** its base task was refused for another reason, so every bad key
  "failed" whatever the code did. It now requires the base task to read first.
- **Before the outbox, a play's `--file` wrote into the test's folder** (`crates/ledgerd/entries-*.csv`); found by the
  first green, removed, and the outbox made the plays' folder.
- **`effective_at` needs seconds** (`2026-12-01T10:15:00+08:00`): AGT-011's first set-up was refused.
- **The ledgerd tests have no base64 crate:** the runner's tests build their file answers with `FileAnswer::of`, as the
  service does, and swap the digest to test a bad one.
- **One break went unnoticed on the first run** (above), and the test was made to catch it.

## Not covered

- **The real model runs** (T9e part 2) wait for the hosted key and a GPU slot; AGT-011 is in their task list.
- **A file over MCP to a person by any other client** than the runner: the runner is the reference; another client
  keeps the file as it chooses.
- **Who may render a report or a voucher** is tested by the gate in tasks 8c and 8d, not again here.
- **A business measure over money reads in minor units** (found in task 8d): still to raise at M7's close.
