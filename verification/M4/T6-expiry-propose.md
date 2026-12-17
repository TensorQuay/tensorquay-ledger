# Verification report: M4, task 6: expiry and "propose only"

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T6 of `docs/design/m4-gate-tql.md` (GAT-013: a request can expire; ACC-015's "propose only") |
| Date | 30 November 2026 |
| Verdict | **Verified**: a request not decided in its time is closed as expired by the job, and is never decided after its time; a permission that only proposes holds what it allows for a person who may run it, never more than an agent's person may do, and never as a way to decide |

## What was built

- **Expiry** (migration 0021):
  - `control.due_requests` lists the pending requests past their time.
  - `control.expire_request` closes one as `expired`. It refuses before the request's time (`approval.not-due`) and
    once the request is decided.
  - The job role gets `command:approval.expire`, for new businesses and for existing ones.
  - The job's round (`Gate::expire_due`, the job worker's) now runs `approval.expire {request}` for each request, by the
    actor `job`, key `expire:<request>`. It still voids holds as before; one helper runs both.
- **Never after its time**: the gate answers `approval.not-pending` to a decision on a request past its time, even before
  the round closes it, and the table's trigger refuses it too, whatever calls it.
- **Propose only**:
  - `control.permission.propose`, set by `permission.set ... propose: true`. That input is added at the end of an M3
    command and is not required, so every M3 call means what it did. The M3 contract test now allows exactly that.
  - A permit says where it may run as well as where it reaches (`ledger-control`: `Permit.runs`, `may_run`,
    `runs_at`). An agent's running and proposing reach are each intersected with its person's.
  - A command allowed only by permissions that propose, where it lands, is held after the rules' verdict, with the rule
    `propose-only`. A command that lands on no unit runs only on a permission that runs.
  - The person an agent acted for may decide its proposal when that person may run the command; for a rule's hold that
    person still may not.
  - A decision is never proposed: a person whose permission to decide only proposes is refused, and is not listed
    among those who may decide.
- Registry `m4.6` (`approval.expire`).

**Decisions recorded in the design** (section 7, as built, task 6):
- ACC-015 is proven on `role.add`, whose group is `access` (section 11 says `group:config`).
- An agent may propose only what its person may run or propose.

## What it must do

| Case | Test (`crates/ledger-gate/tests/expiry.rs`) | Result |
|---|---|---|
| GAT-013 | `gat_013_a_request_not_decided_in_time_expires_as_an_event_of_the_job` (status expired; the event `approval.expire` by job, key `expire:APR-000001`; then exit 2; a second round closes nothing) | Passed |
| In its time | `a_request_in_its_time_does_not_expire` (a guard: it passed before the code too) | Passed |
| Past its time, before the round | `a_request_past_its_time_cannot_be_decided_even_before_the_job_runs` (approve and reject exit 2; the round still closes it) | Passed |
| At the door | `a_request_past_its_time_does_not_move_even_at_the_door` (added before the breaks ran) | Passed |
| Not early | `a_request_in_its_time_is_not_expired_by_hand` (exit 2, `approval.not-due`; added before the breaks ran) | Passed |
| ACC-015 | `acc_015_an_agent_that_may_only_propose_has_its_role_held` (exit 3, rule `propose-only`; nothing added; mgr, who may only propose, may not decide; the owner approves; the event: agent-b, for mgr, approved by owner) | Passed |
| The point of proposing | `the_person_an_agent_proposed_for_may_decide_it` (its person is listed, and decides; the list was checked after the first run of the breaks) | Passed |
| A rule's hold stays with others | `the_person_an_agent_acted_for_may_not_decide_what_a_rule_held` (not listed; exit 5; the owner decides; added after the first run of the breaks) | Passed |
| Not a way around the person | `propose_only_is_not_a_way_around_the_person` (exit 5, nothing held) | Passed |
| Run beside propose | `a_permission_that_runs_beside_one_that_proposes_lets_the_command_run` | Passed |
| Not its own | `a_person_who_may_only_propose_cannot_approve_its_own` | Passed |
| A decision is never proposed | `a_permission_to_decide_that_only_proposes_does_not_decide` (not listed; exit 5; added before the breaks ran, and it found a fault) | Passed |
| The input | `setting_propose_only_is_access_and_is_checked` (the reply says it proposes; "yes" exit 4; mgr exit 5) | Passed |
| Everything else | The whole workspace, with the lists of functions (+2), migrations (21) and served commands (+1) moved, and the M3 contract test | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledger-gate --test expiry
timeout 3600 verification/M4/T6-expiry-propose-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6-expiry.red.log` | Before the code: eight tests fail (no `propose` input; nothing expires; a late approval goes through); the guard that a request in its time stays pending passes |
| `evidence/T6-expiry.green.log` | After it: the thirteen pass |
| `evidence/T6-check.green.log` | The whole check: 371 Rust tests, 44 guardrail tests, 39 tool tests, 376 break anchors found once each, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T6-expiry-propose-mutation.red.log` | Twenty breaks, twenty caught (second run; the first caught 18, see below): a command that may only be proposed runs; a proposing permission counts as running; a command landing on no unit runs on a proposing permission; the agent's person may not decide its proposal; the agent's person may decide a rule's hold; one who may only propose decides; a permission to decide that only proposes decides; the person left off a proposal's list; a proposing permission listed to decide; propose not kept; a late request moving at the door; a request expired before its time; the round finding no request; an expired request closed as rejected; the job's key; the job without its permission; and the four moved breaks of M3 and T5 |

## What self-verification found

- **A fault, found by a test written while planning the breaks:** a person whose permission to decide only proposed
  could still approve (exit 0). Decisions left the pipeline before any check of proposing. The test came first; now a
  decision is never proposed.
- **A fault of my first code:** a command that lands on no unit (`role.add`, `permission.set`) counted as "runs where
  it lands" on a permission that only proposes, since there was nowhere to check. It now needs a permission that runs.
- **Two checks with no test of their own, seen while writing the breaks:** the table's refusal of a late decision (the
  gate refuses first) and `approval.expire` before its time (the job asks only for due requests). A test was added for
  each first.
- **A test of mine contradicted itself:** it gave the manager "propose" on access and then expected the manager's
  `permission.set` to be refused, where it is held. That permission now goes to another role.
- **A red run captured for the wrong reason, twice:**
  - the input test passed before the code only because `propose` was unknown; it now first sets one that works;
  - a test was added after the first capture.
  Both captures were discarded and the red run captured again.
- **Two breaks missed on the first run** (18 of 20 caught):
  - the person an agent acted for deciding what a **rule** held for that agent: T5 tested only the proposer itself;
  - the person left off the list of who may decide a proposal: no test read the list.

  A test was written for each. Each failed on its break and passed on the code, and the whole script was run again.
- **Break anchors:**
  - Three earlier breaks pointed at lines this task rewrote on purpose (an agent's reach and its person, M3; the
    proposer's check, T5). Each is re-anchored in its own script with a note, and run again here.
  - Two of T5's breaks pointed at functions that migration 0021 replaces (the trigger that keeps a decided request,
    and the list of who may decide). The anchor check could not see this: the text is still there once, but it is no
    longer live. They now point at 0021 and are run again here.
  - Two lines my first code doubled (`if dry_run {`, and the reason "expired") were folded back into one.

## Not covered

- The gate's own refusal of a late decision is a second guard: breaking it alone changes nothing a test can see,
  because the table refuses the same with the same rule. Both are kept: the gate answers before the command is run
  again.
- The list of who may decide is worked out when the command is held. It is advice for people; the decision checks
  again.
- A proposal waits the default 7 days. A wait of its own per permission is not in version 1.
