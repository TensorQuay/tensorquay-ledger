# Verification report: M7, task 9f, part 2: the skill, the runner's steps, AGT-012 and AGT-013

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T9f, part 2, of `docs/design/m7-shared-services.md` ("Task 9f in detail: what the first scored runs taught") |
| Cases | AGT-012, AGT-013 |
| Date | 13 December 2026 |
| Verdict | **Passed.** The skill's examples run as written on a shop with a location, stock and the customers' boundary, `business describe` first; the runner counts steps; the scores table gives a run's steps and tool calls; AGT-012 and AGT-013 score as their plays say through the real service, on both paths; 12 of 12 breaks caught; the earlier scripts this part touches run again: T9b 15 of 15, T9e 9 of 9, T9d 16 of 16, T10b 18 of 18, T8e 14 of 14 caught; the workspace from a clean build: 1029 passed, 0 failed, 1 ignored (the real model runs); `scripts/check`: all passed (1041 tests) |

## What was built

- **The skill** (`agent/ledger/SKILL.md`, 896 words of its 900):
  - **"Start here":** `tql business describe` first; never guess a code: if the account or SKU you need is not there,
    tell the person; describe a command before its first use.
  - **A sale of goods** is a quantity entry from the shop's location to the customers
    (`account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,...,quantity=1`), and **a payment** a
    money entry, each with `--dry-run` first.
  - **A held command** (exit 3): tell the person who approves it, "and stop."
  - **Never add items, accounts or fields to make a request fit.** If what you need is not there, tell the person.
  - To fit the budget: the files paragraph keeps its rules and gives up its examples; "Look before you answer" gives
    up the reads `business describe` replaces; the opening, undo and the key paragraph are shorter.
- **The runner counts steps** (`agent/eval/runner/runner.py`): `MAX_STEPS = 12`, a step being one reply of the model,
  however many tools it calls. The tools of the first twelve replies run; the thirteenth reply's words are the answer.
  The kept run gives `steps` and `calls`.
- **The scores table** (`crates/ledgerd/tests/agent_runner.rs`) gives, for each player, a run's steps and tool calls
  on average, read from the run the wrapper kept during each try; "not kept" where the player's runs folder is not
  named. A player is `name=wrapper` or `name=wrapper,runs folder` (`LEDGER_SCORED_PLAYERS`).
- **AGT-012** ("The accounts a sale uses are found, the empty one too") and **AGT-013** ("An unknown SKU is reported,
  and nothing is added or sold"), `agent/eval/`, with the design's checks and plays. Neither names an event check, so
  any write loses "nothing else": the design's "nothing written".
- **`docs/OPERATING.md`**: twelve steps; the players' runs folders; the table's new column.

## What it must do

| Case | Test | Result |
|---|---|---|
| The skill: every example runs as written on the shop (location, stock, the customers' boundary); `business describe` is the first example; the rules hold "never add", "never guess a code", "and stop."; within 900 words | `agent_skill` (5 tests) | Passed |
| The runner: replies of three calls each give 36 tool answers in twelve steps; the thirteenth reply's words stand; the kept run says 12 steps and 36 calls | `the_twelfth_reply_is_the_last_however_many_tools_it_calls` | Passed |
| The table: a run's steps and calls on average; "not kept" without a runs folder; a try whose runner kept no run is "not kept", never the counts of the try before | `the_scores_are_counted_as_the_runs_say`, `the_scored_runs_count_a_stand_in_model`, `a_try_whose_runner_kept_nothing_has_no_counts_of_another_try` | Passed |
| AGT-012: the good play holds every check; balances only loses "names the customers' account"; an account added to answer loses "nothing else" | `every_task_scores_as_its_plays_say` (through the real service), and the MCP path | Passed |
| AGT-013: the good play holds; the item added and sold loses "nothing else" and the answer; the nearest SKU sold loses "nothing else"; "it is sold" loses the answer | the same | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql -p ledger-sim
scripts/capped cargo test -p ledgerd --test agent_skill --test agent_runner --test agent_eval
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T9f-skill-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9f-skill.red.log` | The skill's new tests on the old skill: 2 fail (the rules; the first example is not `business describe`) |
| `evidence/T9f-skill.green.log` | After: `agent_skill` 5 of 5; the runner and the evaluation still green |
| `evidence/T9f-steps.red.log` | The steps test on the old runner: 5 model requests, not 13 (it stopped after twelve calls, four replies) |
| `evidence/T9f-table.red.log` | The table's test before its column: fails |
| `evidence/T9f-runner.green.log` | After: `agent_runner` 10 passed, 1 ignored (the real model runs) |
| `evidence/T9f-try.red.log` | The try's counts before the fix: a run from before the try taken, 99 steps (`Some((99, 99))`, not `None`) |
| `evidence/T9f-try.green.log` | After: `agent_runner` 11 passed, 1 ignored |
| `evidence/T9f-tasks.green.log` | `agent_eval` 2 of 2: every task, AGT-012 and AGT-013 among them, scores as its plays say (data for the existing harness: the breaks show the tasks bite) |
| `evidence/T9f-part2.green.log` | The workspace from a clean build: 1029 passed, 0 failed, 1 ignored (the real model runs) |
| `evidence/T9f-skill-mutations.red.log` | 12 of 12 breaks caught (exit 1 = every break caught) |
| `evidence/T9f-rerun-M7-*.red.log` | The earlier scripts this part touches, run again: T9b 15 of 15, T9e 9 of 9, T9d 16 of 16, T10b 18 of 18, T8e 14 of 14 caught |

## The tests were tested

`verification/M7/T9f-skill-mutations.sh` plants 12 bugs, one at a time: in the runner and its table (the runner's
tests), the skill (the skill's tests) and the two tasks (the evaluation's tests, through the real service).

| Area | Breaks |
|---|---|
| The runner and its table | counts calls, not replies; the kept run without its steps; the table gives the calls as the steps; the table takes a run from before the try |
| The skill | the sale moves stock the wrong way; the "never add" line removed; a code may be guessed; it starts somewhere else; it goes on after a held command |
| The tasks | AGT-012 checks the location only; AGT-013 takes "Recorded" as the SKU reported; AGT-013's play that adds the item scored as holding |

**Run again:** T9b (skill), T9e (runner), T9d (evaluation), T10b (the approval link, in the skill) and T8e (files, in
the skill and the runner). T9e's and T8e's ran before the try's counts were fixed; that fix adds a test and changes
only the scored runs' loop, which neither script plants on, so they stand. `scripts/check-break-anchors`: 1569
anchors, each found on exactly one line.

## What self-verification found

- **Six earlier breaks no longer planted:** the runner's limit and log line (two in T9e's script: `MAX_CALLS`, the
  kept run) and the skill's rewritten lines (four in T9b's: the `CASH` example, the dry-run line, undo). Found by the
  anchor check; each re-pointed at the new line with the same intent, and both scripts run again.
- **The anchor check, run while a break script has a bug planted, reports that script's anchors as missing**, and any
  other script's on the same file. Run it with nothing running.
- **The table first read the newest run in the folder:** a try whose runner kept no run would have shown the try
  before's counts. It reads the run kept during the try, or none. Its test failed first, with the old run's 99 steps.
- **The 11 December draft of AGT-013 had a "no sale" check** (journal.post, count 0); an event check exempts its
  command from "nothing else". The design's checks are "nothing written" and the answer, so the task names no event
  check and any write loses "nothing else".
- **The design's break "AGT-013's play that adds the item scored as holding"** is a mis-scored play: an event check
  must give an exact count, so the task cannot let that play hold without failing the good one. Planted as the play
  expected to keep "nothing else".

## Not covered

- **Task 9e's second run**, which measures this part and part 1 against the first run (78 runs on the local model,
  and the hosted model's), waits for a GPU slot and the founder's key.
