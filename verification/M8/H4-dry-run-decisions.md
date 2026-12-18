# Verification report: M8, H4: a dry run of a decision decides nothing

| | |
|---|---|
| Milestone | M8 |
| Task | H4: `approval.approve` and `approval.reject` sent as a dry run decided for real |
| Cases | GAT-030 (new, `docs/design/test-cases/phase-0-foundation.md`, section 6.1; traced to F-CM-2) |
| Date | 18 December 2026 |
| Verdict | Passed. Red: the 5 new tests fail on the fault; green 366 of 366 (`ledger-gate`) and 27 of 27 (the page and `tql`); 7 breaks of 7 caught; the whole `scripts/check` passed (1094 cargo tests, 68 tool tests) |

## The fault

A dry run writes nothing (F-CM-2, GAT-001). A decision did not keep that promise: `run_as` sends `approval.approve`
and `approval.reject` to `decide()` and on to `decided()`, which did not look at the dry run at all. So a dry run:
- of an approval committed the held command, recorded its event and closed the request as `committed`;
- of a rejection recorded `approval.reject` and closed the request as `rejected`;
- of an approval the gate would refuse closed the request as `refused` and recorded the approver's event.

Each answered `ok: true` with the type `result`, as a decision. Through `tql approval approve --dry-run` (which sends
no key on a dry run) the service filed the decision under the key `dry-run`.

## What was changed (`crates/ledger-gate/src/lib.rs`)

A dry run has no digest of the inputs as sent (`run_as` computes it only for a commit, and `execute()` already takes
its absence as a dry run). `decided()` reads the dry run from it, checks everything as before, and stops before
each place it would write:
- **Reject:** after the checks of the approver and of the request, before its writer transaction: it shows
  `{request, status: "rejected"}`.
- **Approve:** the held command is run as its proposer through `execute()` with no digest, so it is previewed and
  rolled back; nothing is committed and the request is not closed.
- **An approval that would be refused:** the refusal is answered as it is, with the code the decision would give
  (409 for a rule or an invariant, 403 for a proposer that lost its right); the request is not closed, no event is
  recorded and no refusal is kept.
- **The answer:** `decide()` gives a dry run a preview (type `preview`), with no key; a refusal or a decision
  not allowed is the same error as the decision's.

Nothing is written under the dry run's key, so the decision sent after it with the same key decides. No migration.

## What it must do

| Promise | Test | Result |
|---|---|---|
| A dry-run approval: no event, the request still pending, no refusal kept, no money moved; a preview; then the approval under the same key commits | `approvals::gat_030_a_dry_run_approval_decides_nothing` | Passed |
| A dry-run rejection: no event, the request still pending; a preview; then the rejection under the same key rejects | `approvals::gat_030_a_dry_run_rejection_decides_nothing` | Passed |
| A dry run of an approval the gate would refuse (the proposer's right revoked): exit 5, no event, still pending, nothing kept; then the approval under the same key meets the same code and closes the request as refused | `approvals::gat_030_a_dry_run_of_an_approval_the_gate_would_refuse_closes_nothing` | Passed |
| `tql approval approve --dry-run`: no event, still pending, type `preview`; the same line without `--dry-run`, same key: exit 0, committed, the held sale recorded once | `approval_page::a_dry_run_approval_through_tql_leaves_the_request_pending` | Passed |
| `tql approval reject --dry-run`: no event, still pending, a preview of `{request, status: rejected}`; then the rejection: rejected | `approval_page::a_dry_run_rejection_through_tql_leaves_the_request_pending` | Passed |
| Approvals, refusals kept under keys, replays, the page (GAT-012 to GAT-021, GAT-029, APR-005 to APR-012) | every test of `ledger-gate` and of the page | Passed |

## Docs

`docs/` and the agent skill (`agent/ledger/SKILL.md`) were searched for any word that a decision can be previewed or
sent as a dry run: none was found. The skill tells an agent never to approve, and its dry-run loop is about changes.
Added: the case GAT-030 (traced to F-CM-2), and a paragraph "A dry run of a decision" in
`docs/design/m4-gate-tql.md`, section 6.2, saying what it does.

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-gate
scripts/capped cargo test -p ledgerd --test approval_page
verification/M8/H4-dry-run-decisions-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/H4-dry-run-decisions.red.log` | Before the code: the three gate tests fail, each because the dry run decided: (events, status, kept) were (9, committed, 0), (9, rejected, 0) and (10, refused, 0) where (8, pending, 0), (8, pending, 0) and (9, pending, 0). The other 13 of `approvals` pass |
| `evidence/H4-dry-run-decisions-tql.red.log` | Before the code, through `tql`: both tests fail, the dry run answering `type: result`, key `dry-run`, the request committed or rejected (21 events where 20). The other 25 page tests pass |
| `evidence/H4-dry-run-decisions.green.log` | After: every test of `ledger-gate`, 366 passed, 0 failed |
| `evidence/H4-dry-run-decisions-tql.green.log` | After: every test of the page, 27 passed, 0 failed |
| `evidence/H4-dry-run-decisions-mutations.red.log` | Seven breaks, seven caught (the first run) |
| `evidence/H4-workspace.green.log` | The whole `scripts/check`: all passed, 1094 cargo tests and 68 tool tests, 1671 break anchors, the secret scan and the evidence audit |

The red runs are on `e23f296` with the tests only. The fix had been written once before the design was reviewed and
was set aside unchanged; it was not run on this commit before the red runs.

The first whole check stopped on rustfmt (the layout of the new gate tests): `cargo fmt` changed only their layout,
after the green runs above, which were not run again; the whole check that passed ran every test as committed.

## The tests were tested

Seven breaks in `H4-dry-run-decisions-mutations.sh`, each caught (the first run):
- a dry run taken for a decision (all five tests fail);
- a dry-run rejection closing the request; showing another status;
- a dry-run approval committing the held command (its digest passed);
- a dry run that would be refused closing the request as refused; answering another code (always 409);
- a dry-run decision answering as done, not as a preview.

`scripts/check-break-anchors`: each of the seven found on exactly one line.

## Open

- H5 (next): a committed approval sent again with the approver's key gets a conflict, not its first answer.
- A dry run without a key is filed by the gate under the key `dry-run` (`run_as`); with this change a decision's
  dry run writes nothing under it, as other dry runs.
