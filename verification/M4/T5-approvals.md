# Verification report: M4, task 5: approvals

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T5 of `docs/design/m4-gate-tql.md` (GAT-012, GAT-013 (the proposer), GAT-017, GAT-018, GAT-019, ACC-007, ACC-018) |
| Date | 30 November 2026 |
| Verdict | **Verified**: a command a rule holds is kept as a request and moves nothing; a person who may run it, other than its proposer, decides it once; an approval runs it again as its proposer on the state as it is now, and its event names both; the chain covers who approved |

## What was built

- **Requests** (migration 0020): `control.pending_command`, numbered `APR-000001` and on, with the command, its inputs,
  the proposer and the person an agent acted for, the rule, the units it lands in, who may decide, and its status
  (pending, committed, refused, rejected, expired). A trigger lets a request move out of pending once, and never be
  deleted. The doors: `hold_command`, `open_request` (locked to the transaction's end), `close_request`, `approvers`.
- **Who approved, on the event**: `kernel.event.approved_by`; the hash covers it only where it is set, so every earlier
  event keeps its hash (as `on_behalf_of` in M3).
- **The manager decides** where its grants reach (`group:approval`, scope unit), for new businesses and existing ones;
  the owner through `group:*`; agents never.
- **The gate**:
  - a hold is kept in a transaction of its own (the command's own work is undone), by the event `approval.request`; the
    reply is `needs_approval`, exit 3, with the request's number and who may decide it;
  - `approval.approve` and `approval.reject` go to `Gate::decide`: the decider must be a person, not the proposer nor
    the proposer's person, and allowed to run the held command itself, where it lands and within its own limits;
  - an approval runs the held command again through the same pipeline, as its proposer, with the request locked and
    the rule that held it set aside (`control.judge` leaves it out): done, with the event naming the proposer and
    `approved_by`; or, no longer valid, the request closes as refused by an event of the approver;
  - `approval.get` reads a request. Registry `m4.5`.

**A change of the design, found while building** (and recorded in the design): a transaction writes one event (M1),
so an approval cannot write both an `approval.approve` event and the command's own. The event of an approval is the
held command's own, with the proposer as its actor and the approver in `approved_by`; a hold writes
`approval.request`, a rejection `approval.reject`, and an approval that is refused `approval.approve` (status refused).
Who made the journal stays the proposer, as reports expect.

## What it must do

| Case | Test (`crates/ledger-gate/tests/approvals.rs`) | Result |
|---|---|---|
| GAT-012 | `gat_012_a_journal_over_the_limit_is_held_and_its_request_is_an_event` (APR-000001; the event names the command, rule and owner; nothing moves) | Passed |
| GAT-017 | `gat_017_the_owner_approves_and_it_commits_naming_both` (the journal's event: actor mgr, approved_by owner; the chain holds) | Passed |
| GAT-013 (the proposer), ACC-007 | `gat_013_the_proposer_cannot_approve_and_acc_007_an_agent_cannot` | Passed |
| ACC-007 by itself | `an_agent_cannot_decide_even_with_a_role_that_could` (added before the breaks ran) | Passed |
| ACC-018 | `acc_018_an_approver_within_their_own_limits` (mgr, limit 2,000.00, may not approve 3,000.00; the owner may) | Passed |
| Where it lands | `an_approver_must_reach_where_the_command_lands` (added before the breaks ran) | Passed |
| GAT-018 | `gat_018_approved_but_no_longer_valid` (exit 2, account.no-negative; the request refused) | Passed |
| GAT-019 | `gat_019_rejected_then_approved` (then exit 2, approval.not-pending) | Passed |
| Once | `two_approvals_at_once_commit_once` | Passed |
| The door too | `a_decided_request_does_not_move_again_even_at_the_door` (added before the breaks ran) | Passed |
| The chain | `the_chain_covers_who_approved` (a changed approved_by is found) | Passed |
| Everything else | The whole workspace, with the lists of functions, migrations (20) and served commands moved | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledger-gate --test approvals
timeout 3600 verification/M4/T5-approvals-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5-approvals.red.log` | Before the code: every test fails where a held command's reply has no request |
| `evidence/T5-approvals.green.log` | After it: the eleven pass |
| `evidence/T5-check.green.log` | The whole check: 358 Rust tests, 44 guardrail tests, 39 tool tests, 356 break anchors found once each, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T5-approvals-mutation.red.log` | Ten breaks, ten caught on the first run: an agent deciding; the proposer deciding its own; an approver not reaching where the command lands; an approver's own limits ignored; the event forgetting who approved; the request staying pending after its approval; the holding rule also judging the approval; the chain leaving out who approved; a decided request moving again; nobody listed to decide |

## What self-verification found

- **One event per transaction**: the design's `approval.approve` event beside the command's could not be written; the
  design is corrected (above).
- **Three checks with no test of their own, seen while writing the breaks**: an agent refused only because its role
  lacked the permission (not because it is an agent); an approver's reach; the database's own refusal to move a
  decided request. A test was added for each first.
- **A fault of my migration**: a door's parameter named like its column (`number`), which PostgreSQL could not tell
  apart; both doors now say that a plain name is the variable, as the other doors do.
- **Faults of my tests**: a reason sent as an input the command does not take; a key used twice; two closures that
  could not hold their borrow.
- **Three break anchors** of M3 and M4 became two lines or moved; two lines of mine were reworded so that each break
  has one place again, and the third points at the verdict.

## Not covered

- Expiry (the job) and "propose only": task 6. Until then a request past its time can still be decided.
- A retried decision with the same key answers `conflict`, not the stored reply: the event of an approval is the held
  command's. `approval.get` shows how it ended.
- In an approval, a second rule that would also hold the command is not decided there: the approval refuses. Several
  approvals in a row are not in version 1.
- Row-level security on requests: `approval.get` is for those who may decide (group approval).
