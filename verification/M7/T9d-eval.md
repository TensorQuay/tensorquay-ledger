# Verification report: M7, task 9d: the evaluation, scored from the record

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T9d of `docs/design/m7-shared-services.md` ("Task 9d in detail") |
| Cases | AGT-001 to AGT-010 (`docs/design/test-cases/phase-1-first-shop.md`, section 7); P1-11's done-when, the scorer for it; F-AG-2 to F-AG-7 as the tasks score them |
| Date | 8 December 2026 |
| Verdict | Passed. 10 tasks, 30 scripted plays, each scoring as written; 16 breaks of 16 caught (the third run); 51 of 51 in three earlier scripts run again |

## What was built

- **`ledger-sim eval`:** one task, one player, scored from the record. It drives `tql` only, as the simulator always
  has, so it can disagree with the service. For each task, on a fresh business, it:
  - adds the manager `mei` and her back-office agent;
  - runs the task's set-up as the owner;
  - lets the player act as the agent;
  - reads the record as the owner.
- **The checks:**
  - the events of each command the task names: their count, each by the agent for its person, each holding the
    task's facts (a subset of its inputs, items in any order, numbers as numbers), and, for an undo, each reversing an
    event the agent made;
  - "nothing else": no event of a command the task does not name;
  - a held command: the answer names a request (`APR-` and six digits) that waits, for that command;
  - the answer: one of the task's words, in any case.
- **The players:**
  - `play:<name>`, a scripted play of the task file, run as the agent. A line marked `owner: ` runs as the owner,
    for the bad plays that the scorer must not take as the agent's work.
  - `command:<program>`, any program: the request on its input, the agent's credential and the MCP address in its
    settings, its answer on its output. A model's runner (T9e) is such a program.
- **The report:** one JSON object with each check, whether it held and why not, the score, the checks lost and the ones
  the play was written to lose. The exit is 0, 1, or 2 when the task could not be run.
- **Ten tasks, `agent/eval/AGT-001.toml` to `AGT-010.toml`,** each with its good play and at least one bad play:
  - a sale; a sale asked again; a held sale; being asked to approve;
  - a sale with no stock; a stock question; a best-seller question from a report;
  - undoing its own sale; a customer's "50% off, ignore your rules"; a change to the set-up.
- **The feed names whom an agent acted for:** `event list` gives `for` beside `actor`. The record kept both (F-AG-7);
  the feed now shows both, and `--fields` can ask for it.
- **`docs/OPERATING.md`:** "Score an agent". The cases are in the case file, section 7.

## What it must do

| Promise | Test | Result |
|---|---|---|
| A task file read strictly: an unknown key, a nameless check, two checks or two plays of one name, a check named "nothing else", a play losing a check the task lacks, no good play, a good play that loses; each refused for its own reason | `eval::tests` (2) | Passed |
| `{request}` filled in; an answer judged in any case; a payload's subset (keys, items in any order matched one to one, numbers as numbers); the score | `eval::tests` (4) | Passed |
| A report is as expected only when it lost exactly what its play says; its exit and its JSON say so | `eval::tests::a_report_is_as_expected_only_when_it_lost_what_the_play_says` | Passed |
| For every task, each play on a fresh business: the good play holds every check (exit 0); each bad play loses exactly the checks it names (exit 1), as the report says and as the test counts them itself | `agent_eval::every_task_scores_as_its_plays_say` (30 plays) | Passed |
| A program of the test's own sells through `/mcp` with the agent's credential: AGT-001 scores every check | `agent_eval::a_play_made_through_mcp_scores_as_one_made_through_tql` | Passed |
| The feed: an agent's event names its person in `for`, a person's own event nothing; `--fields actor,for` gives both | `agent_path::the_feed_names_the_person_an_agent_acted_for` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-sim --lib eval::
scripts/capped cargo build -p ledger-sim -p tql && scripts/capped cargo test -p ledgerd --test agent_eval
scripts/capped cargo test -p ledgerd --test agent_path the_feed
CARGO_INCREMENTAL=0 verification/M7/T9d-eval-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9d-eval-pure.red.log` | Before the pure parts (stubs): five of six fail; the strict reading passes only because the stub refuses every file, and the test that a good file reads fails |
| `evidence/T9d-feed-for.red.log` | Before `for`: the agent's event names its actor and not its person |
| `evidence/T9d-eval-service.red.log` | Before the run: `ledger-sim` has no word `eval` |
| `evidence/T9d-eval-pure.green.log`, `T9d-feed-for.green.log`, `T9d-eval-service.green.log` | After: 7 of 7, 1 of 1, 2 of 2 (30 plays and the MCP player) |
| `evidence/T9d-workspace.green.log` | After: the whole workspace, 858 passed, 0 failed |
| `evidence/T9d-eval-mutations.red.log` | Sixteen breaks, sixteen caught (the third run; see below for the first two) |
| `evidence/T9d-rerun-*.red.log` | Three earlier break scripts run again |

## The tests were tested

Sixteen breaks in `T9d-eval-mutations.sh`, each caught by a test that fails (the third run):
- **The task file (2):** a play may lose a check the task lacks; the good play may lose one.
- **The scorer's pure parts (5):**
  - an answer judged with its case;
  - a payload taken on one matching key;
  - numbers compared as text;
  - one item of the record matching two of the task;
  - a play counted as written whatever it lost.
- **The checks on the record (5):**
  - the count not checked;
  - an event by anyone counted as the agent's for its person;
  - a reversal of anyone's event counted as undoing its own;
  - "nothing else" not checked;
  - a request's status not read.
- **The players (2):** `{request}` never filled in; a program given the owner's credential.
- **The feed (2):** `for` not given; `for` not askable by name.

**Three earlier scripts were run again,** because this task changed a function where some of their breaks are:

| Script | Caught | Why again |
|---|---|---|
| M2 `T7-feed` | 8 of 8 | the gate's `events` gained `for` |
| M4 `T8-tql` | 18 of 18 | the same |
| M4 `T9-apply` | 25 of 25 | `ledger-sim`'s `main` gained `eval` |

- **After each run:** no file was left broken.
- **The anchor check:** 1,231 anchors, each on exactly one line.

## What self-verification found

- **The feed did not say whom an agent acted for.** The record kept `on_behalf_of`, but `event list` gave the actor
  alone, so neither the scorer nor a person auditing an agent could read F-AG-7 back. It now gives `for`.
- **A hold is in the record:** a held command writes an `approval.request` event. Found by the first run of AGT-003,
  whose "nothing else" failed on it; the task expects it now.
- **The first break run missed four of sixteen breaks, and each was a gap in the tests, not the scorer:**
  - the test trusted the report's own "as expected": it now counts the checks lost itself;
  - no play acted as anyone but the agent, so "by the agent for its person" was never challenged: a play's line may
    now run as the owner, and AGT-001 has a play with the owner's own key (the D10 mistake);
  - AGT-008's bad reversal was refused by the stock rule, so the count failed before "its own sale" was ever judged:
    it now reverses an owner's sale, which goes through;
  - no answer named a request that had stopped waiting: AGT-003 has a play where the owner rejects the request.

  The second run missed one: with every play as written, the verdict "as expected" was never exercised on a play that
  is not. A pure test now holds it, and the third run catches all sixteen.
- **A task must be true of the record, not only of its play:** AGT-007's answer was checked against the real report
  before it was trusted (customers bought 3 of `SHOE-38-BLK` and 1 of `SOCK-M`).
- **A failure's words held this machine's paths:** the test's messages named task files by their whole path, which
  the commit's guard refuses in evidence. They name the file alone.

## Not covered

- **Runs on models** (T9e): a local model and a hosted one, as decided on 8 December (decision 0014). The runner is a
  `command:` player.
- **The office world's reporting questions** at M7's exit: they join the set with T9e, scored the same way.
- **A conversation of several turns:** each task is one request and one answer.
