# Verification report: M7, task 9e, part 1: the runner that plays a model as the agent

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T9e of `docs/design/m7-shared-services.md` ("Task 9e in detail"), its first part: the runner and the scored runs, ready for real models |
| Cases | P1-11's done-when (scored runs on a local and a hosted model); decision 0014, item 3 |
| Date | 10 December 2026 |
| Verdict | Passed. 9 breaks of 9 caught (the first run). The runs on real models are part 2, once the hosted key and a GPU slot are ready |

## What was built

- **`agent/eval/runner/runner.py`,** a `command:` player of `ledger-sim eval`. Python, with nothing outside its
  standard library.
  - **The model:** any that answers the common chat-completions form with tool calls.
  - **What it gets:**
    - the Ledger skill as its instructions;
    - the person's request;
    - the tools of one path: `run_tql`, which runs `tql` with the agent's own credential, or the ledger's own tools
      from `/mcp`.
  - **At most 12 tool calls;** then the model's last words are the answer.
  - **The run's messages are kept** in a folder of the person's, with no credential and no key.
  - **The model's settings come from a small wrapper** outside the repository, because the harness gives a player a
    clean environment. The key is read from a file and sent to the model only.
- **The scored runs:** `scored_runs`, a test run by hand. It plays every task of `agent/eval/` by each path named, a
  number of tries each, each on a fresh business, and writes a table:
  - for each path, the tasks passed on every try and the checks held;
  - for each task, the tries passed and the checks lost, counted.
- **`docs/OPERATING.md`:** "A real model as the agent".

## What it must do

| Promise | Test | Result |
|---|---|---|
| A model plays AGT-001 through `tql` and every check holds. The model was given the skill as its instructions, the request as the person's message, and `run_tql` as its one tool, and the tool's answer reached it | `agent_runner::a_model_plays_a_task_through_tql_and_holds_every_check` | Passed |
| The same over MCP, with the ledger's own tools and no `run_tql` | `agent_runner::a_model_plays_a_task_over_mcp_and_holds_every_check` | Passed |
| The model's key goes as `Authorization: Bearer` to the model, and nowhere else: not in the kept messages, nor in the output. Without a key file, no header | `agent_runner::the_models_key_goes_as_bearer_and_nowhere_else` | Passed |
| No credential of the business is in the kept messages | `agent_runner::the_agents_credential_is_never_in_the_kept_run` | Passed |
| Twelve tool calls are run; the thirteenth reply ends the run, and its words are the answer | `agent_runner::the_twelfth_tool_call_is_the_last` | Passed |
| The table counts as the runs say | `agent_runner::the_scores_are_counted_as_the_runs_say` | Passed |
| The scored runs' own loop, with a stand-in model: two tries of AGT-001 by each path, each on a fresh business | `agent_runner::the_scored_runs_count_a_stand_in_model` | Passed |

The model in these tests is a stand-in of the test's own: an HTTP server that answers the chat-completions form from a
script and keeps what it was sent. No real model is called.

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p ledger-sim -p tql && scripts/capped cargo test -p ledgerd --test agent_runner
verification/M7/T9e-runner-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9e-runner.red.log` | Before the runner: 0 of 5, for want of it (no answer, no sale) |
| `evidence/T9e-scores.red.log`, `T9e-scores.green.log` | The table: a stub, then the counts |
| `evidence/T9e-runner.green.log` | After: 7 of 7, one test run by hand (ignored) |
| `evidence/T9e-workspace.green.log` | The whole workspace, 899 passed, 0 failed |
| `evidence/T9e-runner-mutations.red.log` | Nine breaks, nine caught (the first run) |

## The tests were tested

Nine breaks in `T9e-runner-mutations.sh`, each caught (the first run):
- the model not given the skill;
- twenty tool calls, not twelve;
- the model's key kept with the run;
- the agent's credential given back to the model;
- a tool's answer never reaching the model;
- the MCP path given only `run_tql`;
- the model's first words taken as the answer;
- a header sent without a key;
- `tql` run without the agent's credential.

No earlier script was run again: no break of theirs is in the files this part changed, which are new but for the
design and `docs/OPERATING.md`.

## What self-verification found

- **The harness clears a player's environment,** so a model's settings cannot be passed to the runner directly. A
  wrapper per path, outside the repository, carries them. That also keeps the key's file name out of the repository.
- **The design had the runs as a script, `agent/eval/run-all.sh`.** They are a test run by hand instead: each run needs
  a fresh business, which the test support already makes and removes. A normal test runs the same loop with a stand-in.
- **The stand-in answers from the conversation it is sent,** not from a count of requests, so each run of the loop
  starts its script again.

## Not covered

- **The runs on real models:** part 2. It needs two things:
  - the hosted account and its key, which are the founder's three steps;
  - a local model served in an off-peak slot on the company's GPU.

  Its report, `T9e-runs.md`, gives the scores, what failed in the checks' words, the spend and the GPU time.
