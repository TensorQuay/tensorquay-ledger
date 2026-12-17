# Verification report: M8, H3: an approval the gate refused, sent again, answers its first refusal

| | |
|---|---|
| Milestone | M8 |
| Task | H3: a second press after an approval the gate refused said "rejected"; the same approval sent again by `tql` was answered as done |
| Cases | APR-011 (`docs/design/test-cases/phase-1-first-shop.md`, section 8), GAT-018 (`docs/design/test-cases/phase-0-foundation.md`); migration 0033 (refusals kept under their keys) |
| Date | 18 December 2026 |
| Verdict | Passed. Red: the 3 new tests fail on the fault; green 385 of 385 (`ledger-gate` and the page); 10 breaks of 10 caught; the whole `scripts/check` passed (1086 cargo tests, 68 tool tests) |

## The fault

A command sent again under its key must answer exactly what it answered the first time, on every route. An approval
the gate refuses (the held command no longer valid, or its proposer no longer allowed to run it) closes the request
as refused and records the approver's `approval.approve` event under the approver's key, with the status `refused`.
Its refusal was not kept, and the event matched the gate's general replay (same command, same inputs, same actor),
so the approval sent again with the same key was answered **as done**:
- through `tql` (and MCP): `ok: true`, exit 0, a result with the status `refused`, which a script or an agent reads as
  success;
- on the approval page, the same form again: 200 "APR-… is rejected: nothing of it is recorded" (the page answered
  it from the request, and took every decided status other than `committed` as a rejection), where the first press
  said 409 "Not decided: <why>".

The first fix considered (letting the page send a refused request to the gate again) was tried once, before any of
this was written: the page then said "is approved, and its command is recorded", by the replay above. It was dropped.

## What was changed (`crates/ledger-gate/src/lib.rs`)

- **Kept:** in `decided()`'s refused branch, the refusal is written to `control.refused_key` (the table of migration
  0033, as the ordinary path keeps its refusals) under the approver's key, **in the same transaction** that closes
  the request and records the approver's event: both or neither. Kept: the whole error that closed the request (its
  code, words, rule and facts), the command `approval.approve`, the approver, and the digest of the inputs as sent,
  which `run_as` computed before the decision and now passes down (not computed again). On a dry run nothing is kept.
  No migration; the event and the chain are unchanged.
- **Replayed:** `replay_of` has a branch for an approver's `approval.approve` event with the status `refused`: it
  answers the refusal kept under the key, marked as a replay. The code is the one given the first time (409 for a
  rule or an invariant, 403 for a proposer that lost its right), not mapped from the rule. For a refusal recorded
  before this change (none kept), it answers a refusal built from the event, with the rule the event names; its code
  is Refused, because the first code was not kept (so the code says).
- **The page:** `decide_on_page` answers from the request only a `committed` or a `rejected` one; a `refused` one goes
  to the gate again under `page-<session id>`, whose replay gives the first answer.

## What it must do

| Promise | Test | Result |
|---|---|---|
| The page: a second press after a refused approval gives the first answer (409 "Not decided", the same words and page), records nothing, the request stays refused | `approval_page::a_second_press_after_a_refused_approval_gives_the_first_answer` | Passed |
| `tql`: `approval approve` sent again with its key after a refused approval: the same exit (2), the same error word for word, nothing written | `approval_page::an_approval_refused_and_sent_again_with_its_key_gives_the_first_refusal` | Passed |
| The gate: refused for a proposer that lost its right: exit 5 again (the code kept, not mapped), the same words and rule, a replay, nothing written; with no refusal kept (a refusal from before): still a refusal (exit 2) with the event's rule, never done | `approvals::gat_018_a_refused_approval_sent_again_gives_its_first_refusal` | Passed |
| A second Approve and a second Reject on the page (H2) answer as before | `approval_page::an_approval_from_the_page_is_the_gates_own`, `approval_page::a_second_reject_press_says_rejected_again` | Passed |
| Refusals kept by the ordinary path, keys and approvals (GAT-012 to GAT-021, GAT-029) | every test of `ledger-gate` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-gate
scripts/capped cargo test -p ledgerd --test approval_page
verification/M8/H3-refused-press-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/H3-refused-press.red.log` | Before the code: the three new tests fail, each on the fault: the gate's replay is done (exit 0, where 5); `tql` answers `ok: true`, exit 0; the page says 200 "Rejected" where the first press said 409 "Not decided". The rest pass (12 of 13 in `approvals`, 20 of 22 on the page) |
| `evidence/H3-refused-press.green.log` | After: every test of `ledger-gate` and of the page, 385 passed, 0 failed |
| `evidence/H3-refused-press-mutations.red.log` | Ten breaks, ten caught (the first run) |
| `evidence/H3-workspace.green.log` | The whole `scripts/check`: all passed, 1086 cargo tests and 68 tool tests, the break anchors, the secret scan and the evidence audit |

After the breaks, the first whole check stopped on clippy (`decided` takes eight arguments): it carries
`#[allow(clippy::too_many_arguments)]` now, as `replay_of` does. A lint attribute only: nothing the runs above tested
changed, and they were not run again.

The gate test's last step (a refusal from before, with none kept) was added after the red run, with the fallback it
tests; in the red run the test fails before it reaches that step.

## The tests were tested

Ten breaks in `H3-refused-press-mutations.sh`, each caught (the first run):
- **Kept:** no refusal kept; kept in another actor's name; kept with another digest of the inputs; its code not
  kept (every one kept as refused: caught by the gate's exit-5 case).
- **Replayed:** a refused approval replayed as done again; the kept refusal passed over for the fallback; the
  fallback not a refusal; the fallback naming no rule.
- **The page:** a refused request answered by the page itself, as rejected; a committed one sent to the gate again
  (H2's test catches it: the gate's replay of a committed approval is a conflict, see "Open").

`scripts/check-break-anchors`: 1642 anchors, each found on exactly one line.

## Open

- H4 (next): a decision sent as a dry run reaches `decide()`; to be checked with a red test first.
- H5: a committed approval sent again with the approver's key gets a conflict, not its first answer (the page hides
  it by answering from the request).
