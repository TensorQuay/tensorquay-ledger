# Verification report: M5, task 7: follow-ups

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T7 of `docs/design/m5-dictionary-rules-calculations.md` ("Task 7 in detail"; sections 5.2, 6.5, 7.4, 8.4) |
| Cases | RUL-014 |
| Date | 5 December 2026 |
| Verdict | **Verified.** A rule's effect may be a follow-up: a command the job runs after the one the rule matched, once, as its own command whose event names the first as its cause. The command it follows is never blocked and says a follow-up will run. A follow-up the gate refuses opens a task for a person and is not run again by itself. The service stopped between a command and its follow-up runs the follow-up once when it starts again |

## What was built

- **Migration `0027_follow_ups.sql`:**
  - **`control.rule`** gains `follow_up` and the effect `follow-up`. `set_expression_rule` takes `follow_command` and
    `follow_inputs`.
  - **The tables:** `control.follow_up` (waiting, done, refused, with its key and events) and `control.task`.
  - **The functions:**
    - `control.add_follow_up` fills the templates `{name}` from the cause's inputs;
    - `control.due_follow_ups`;
    - `control.follow_up_done`, by the follow-up's own event;
    - `control.close_follow_up` (`followup.close`), refused plus a task.
  - **Rights:** the role `job` may run `followup.close`, for every business now and at its birth.
- **The gate:**
  - **In the command's transaction:** a follow-up rule that holds writes its follow-up there and adds a warning. The
    job's run of a follow-up marks it done in its own transaction.
  - **`Gate::follow_up_due`, the job's round:** it runs each waiting follow-up as `job`, with its key and the source
    naming its cause. A refusal leads to `followup.close`; a retryable failure waits for the next round.
  - **The job's permit:** the actor `job`, with the source of a follow-up, may run exactly the command of a follow-up
    still waiting under that key. The rule that asked for it is its permission, and the built-in role `job` is
    unchanged.
  - **`task.list`** lists the open tasks.
  - **`rule.set`** takes `follow_command` (a command of the catalogue) and `follow_inputs`.
  - **The registry version** is `m5.7`.
- **`ledgerd`:** the job worker runs `follow_up_due` in every round.

## What it must do

| Case | Test | Result |
|---|---|---|
| RUL-014: the command done with "a follow-up will run"; the inputs filled in; one round runs it as `job`, key `follow:<cause>:<rule>`, source naming the cause, marked done by its own event; the record changed; a second round writes nothing | `rul_014_a_follow_up_runs_once_as_its_own_command_naming_its_cause` (gate) | Passed |
| A refused follow-up opens one task, by an event of `job`, and is not run again | `a_refused_follow_up_opens_a_task_and_is_not_run_again` | Passed |
| A follow-up rule needs a command of the catalogue | `a_follow_up_rule_needs_a_command_of_the_catalogue` | Passed |
| Only the job's run marks a follow-up done, even with its key | `only_the_job_marks_a_follow_up_done` | Passed |
| The job may run only the command its follow-up names | `the_job_may_run_only_the_command_its_follow_up_names` | Passed |
| RUL-014 through the real service: stopped between the command and its follow-up; started again, it runs once; a third start runs it no more | `rul_014_a_follow_up_runs_once_after_the_service_comes_back` (`crates/ledgerd/tests/follow_ups.rs`) | Passed |

## Run it again

```
scripts/capped cargo test -p ledger-gate --test follow_ups
scripts/capped cargo test -p ledgerd --test follow_ups
timeout 3500 verification/M5/T7-follow-ups-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7-follow-ups.red.log` | Before the code: 4 of 4 fail |
| `evidence/T7-follow-ups.green.log` | After: the gate's 5 (one added after the code, see below) and the service's 1 |
| `evidence/T7-follow-ups-mutations.log` | Eight breaks, eight caught |

## The tests were tested

Eight breaks in `T7-follow-ups-mutations.sh`, each caught by the gate's tests or the proof through the real
service (`evidence/T7-follow-ups-mutations.log`):
- **Running once:**
  - a follow-up run not marked done;
  - a follow-up blocking its command;
  - its event not naming its cause.
- **A refused follow-up:**
  - it opens no task;
  - it waits to be run again.
- **The inputs:** the templates not filled in.
- **Who may run and mark:**
  - any actor marking a follow-up done;
  - the job's permit covering any command.

The first run stopped before any break: the anchor check found one of M4 task 4's breaks matching two lines, because
a new line repeated its text at a deeper indent. That line now names its binding otherwise, and the check finds every
break once.

## What self-verification found

- **The role `job` is built in, and its permissions do not change** (M3's guard refused the test's `permission.set`).
  The design had a business giving `job` the follow-up's command. It now gives the job a permit for exactly the
  command of a follow-up waiting under that key, the rule being its permission. The design was corrected the same
  day, and a test holds the job to that one command.
- **Two tests could not have caught their break as first written:**
  - "Only the job marks a follow-up done" sent the owner's command with another key, so it would pass even if any
    actor could mark it. It now uses the follow-up's own key.
  - Nothing held the job's permit to one command. A test now has the job try another command with a waiting key: exit
    5. It was written after the code.
- **A void function through `kernel_call`.** `follow_up_done` returns nothing, and `kernel_call` reads JSON, so the
  first run panicked on a null. The call now selects an empty object.
- **An input named `reason`** collided with `tql`'s own `--reason` (CLI-010 found it). The input of `followup.close`
  is now `why`.
- **tql's pairs are `name:value;name:value`.** The proof first wrote them with commas, and the follow-up was then
  refused for a bad code. That incidentally showed the refused path working through the real service.

## Not covered

- **A held follow-up** (a rule asking approval of the follow-up's command) is treated as refused: a task opens.
- **`task.close`** is task 9's.
- **The job's round** runs every 15 seconds and at start; its interval is not a setting yet.
