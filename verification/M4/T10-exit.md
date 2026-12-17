# Verification report: M4, task 10: the exit

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T10 of `docs/design/m4-gate-tql.md` (the approval cells of ACC-010, 011, 014, 015; GAT-012, 017, 018 through `tql`; the exit test; the summary; the hand check) |
| Date | 1 December 2026 |
| Verdict | **Verified**: the approval column of the can-and-cannot table holds through `tql`, each actor signed in with its own credential; a held journal is approved on the state at that moment, or refused when that state no longer allows it; every line of the exit test is shown (`SUMMARY.md`); the hand-check sheet was rehearsed exactly as written |

## What was built

- **The approval column, through `tql`** (`crates/ledgerd/tests/access_table.rs`,
  `acc_010_to_015_the_approval_column_through_tql`). The shop and its people are set up as for ACC-001, by one shared
  setup (`shop_with_people`). The rule `journal.big` holds any journal over SGD 500.00.

| Role | Approvals (the table) | Through `tql` |
|---|---|---|
| Owner | Decide | Approves the manager's held SGD 600.00: exit 0; the event names the manager and `approved_by` the owner |
| Manager (limit SGD 2,000.00) | Decide, limit | Approves the owner's held SGD 600.00: exit 0. Approves, then rejects, the owner's SGD 3,000.00: exit 5 both times |
| Staff | No | Approve and reject: exit 5 each, nothing written |
| Accountant | No | Approve and reject: exit 5 each, nothing written |
| Assistant agent | Never | Approve and reject: exit 5 each, nothing written |
| Back-office agent | Never; configuration: propose only | Given the permission to decide, still exit 5 (ACC-007). Its `role add`: held, exit 3, rule `propose-only`; its person, the manager, may not decide it (exit 5); the owner approves (exit 0) and the role is there |

- **The held journal, end to end** (`gat_012_017_018_through_tql_a_held_sale_approved_on_the_state_then_and_one_refused`).
  Five pairs at Bugis, and the rule `sale.big`: a manager's journal of more than two pairs needs approval. The
  manager's two sales of three pairs are each held while five are there, and nothing moves (GAT-012). The first,
  approved, commits: two left, and its event names both (GAT-017). The second, approved, is refused on the two pairs
  as they are now: exit 2, `account.no-negative`, nothing moves, and the request is closed as refused (GAT-018).
- **`verification/M4/SUMMARY.md`**: the milestone, every task, the exit test line by line, what changed from the plan,
  what the work taught, and the pace.
- **`verification/M4/HAND-CHECK.md`** and its rehearsal (`HAND-CHECK-rehearsal.sh`), built as M3's. The script first
  checks that each of the sheet's 37 command lines in section 2 appears in it word for word.

## What it must do

| Case | Test | Result |
|---|---|---|
| ACC-010, 011, 014, 015 (approval cells); ACC-015 "propose only"; ACC-007 again | `acc_010_to_015_the_approval_column_through_tql` | Passed |
| GAT-012, 017, 018 through `tql` | `gat_012_017_018_through_tql_a_held_sale_approved_on_the_state_then_and_one_refused` | Passed |
| ACC-001, ACC-003, GAT-011 (unchanged, on the shared setup) | the other three tests of `access_table.rs` | Passed |
| The founder's hand check | `HAND-CHECK-rehearsal.sh`: every answer as the sheet shows it | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledgerd --test access_table
timeout 3600 verification/M4/T10-exit-mutations.sh
verification/M4/HAND-CHECK-rehearsal.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T10-exit.green.log` | The five tests of `access_table.rs` pass |
| `evidence/HAND-CHECK-rehearsal.green.log` | The sheet, rehearsed: every command line found in the script, every answer as the sheet shows |
| `evidence/T10-check.green.log` | The whole check: 415 Rust tests, 44 guardrail tests, 39 tool tests, 448 break anchors found once each, the secret scan, the evidence audit |

The two new tests have no red run. They were written before this task, but what they test was built in tasks 3 to 6,
so they passed at their first run, as M3's table did in its own task 8. Their breaks prove them, below.

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T10-exit-mutation.red.log` | Nine breaks of approvals, rules and "propose only", nine caught by the end-to-end tests on their own (only `access_table.rs` runs): a held command done; an agent deciding; one who may only propose deciding; an approver's own limits ignored; the event forgetting who approved; the request left pending after its approval; a request refused at its approval not closed as refused; the rule that held a command judging its approval too; a command its asker may only propose run at once. The same lines are broken in tasks 4 to 6 against the gate's own tests |

## What self-verification found

- **The first break run missed "an agent may decide".** Neither agent held a permission to decide, so the permission
  refused them before the rule that agents never decide was reached. The test now gives the back-office agent's role
  that permission, and the agent is still refused. The second run caught all nine.
- **A held command must be valid when it is held.** My first draft held a sale of three with two pairs left; the gate
  refused it at once (exit 2). That is right: the gate checks the plan before holding. GAT-018 is the case where the
  state changes between the hold and the approval, so the test holds both sales while five pairs are there.
- **The rehearsal of the sheet found three faults in `tql`'s tables** (task 8): an approval showed balances instead of
  `done`, a request with a list of approvers showed blank lines, and `describe` showed only its error codes. The
  answers and exit codes were right. Fixed and tested on its own, before this task closed (`fix-tql-tables.md`, #49);
  the rehearsal kept here is the second one, on the fix.
- **A failed publish check did not stop a push** (#49): the check was piped into `tail`, whose status the chain read.
  The failure was the dev-database tool test's random port, which overlaps the system's range of ports for outgoing
  connections. The check was run again on its own and passed before the merge. The port is the next fix (summary,
  "Next").
