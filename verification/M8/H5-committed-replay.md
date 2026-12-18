# Verification report: M8, H5: a committed approval sent again under its key gives back its first answer

| | |
|---|---|
| Milestone | M8 |
| Task | H5: an approval that committed, sent again with the approver's key, was answered as a conflict (exit 6) |
| Cases | GAT-017 (`docs/design/test-cases/phase-0-foundation.md`, section 6.1), extended |
| Date | 18 December 2026 |
| Verdict | Passed. Red: the 2 new tests fail on the fault; green 368 of 368 (`ledger-gate`) and 28 of 28 (the page and `tql`); 7 breaks of 7 caught; H3's breaks 10 of 10 after the change below; the whole `scripts/check` passed (1097 cargo tests, 68 tool tests) |

## The fault

A command sent again under its key must answer what it answered the first time. An approval that commits records one
event: the held command's own (`journal.post`, say), written under the approver's key, but naming the proposer as its
actor and the approver in `approved_by`, with the held command's inputs and digest, and the held command's result
with `request` added. The gate's replay found that event under the key and matched none of its branches (another
command, another actor, another digest), so the approval sent again (after a lost answer, a retry by a script or an
agent) was told "the key approve-1 was used for another request", exit 6, through the gate, `tql` and MCP. The page
was not affected: it answers a committed request itself.

## What was changed (`crates/ledger-gate/src/lib.rs`)

- **Replayed:** `replay_of` has a branch, after H3's (a refused approval) and before the general one: when the command
  sent is `approval.approve`, the event under the key names the sender in `approved_by`, and the inputs as sent are
  exactly `{request: <the event's request>}`, it answers the event's result **without `request`** (so the first
  answer, field for field), marked as a replay, with the key. Anything else falls through as before: the proposer
  (whose name the event bears), another approver, or the approver for another request get a conflict.
- **The inputs:** `approval.approve` takes `{request}` only (its registry entry), and the gate refuses any other input
  (exit 4, "not an input of this command") before it looks for a replay. The branch compares the inputs as sent with
  `{request}` exactly, so an input added later is a conflict until the branch is taught it.
- **Stored:** `stored()` also reads the approver (a left join on `approved_by`) and returns a named struct `Stored`
  in place of a six-tuple.
- As on the ordinary path, a replay carries no warnings and no value shown once. No migration; the event, the chain
  and every first answer are unchanged. The page is unchanged (only the comment on `PageDecision::Already`).

## What it must do

| Promise | Test | Result |
|---|---|---|
| The approval sent again with its key: exit 0, a replay, the same result and key as the first answer, nothing written, the money moved once, still committed | `approvals::gat_017_a_committed_approval_sent_again_gives_its_first_answer` | Passed |
| Through `tql`: the same line again: exit 0, `replayed: true`, the same result, nothing written | `approval_page::a_committed_approval_sent_again_with_its_key_gives_its_first_answer` | Passed |
| Under the approver's key: the proposer, another manager, and the approver for another request each get a conflict, not a replay; an input approval.approve does not take is refused (exit 4); nothing written; the other request still pending | `approvals::gat_017_a_committed_approvals_key_answers_no_one_else` | Passed |
| Approvals, refusals kept, replays, dry runs, the page (GAT-012 to GAT-021, GAT-029, GAT-030, APR-005 to APR-012) | every test of `ledger-gate` and of the page | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-gate
scripts/capped cargo test -p ledgerd --test approval_page
verification/M8/H5-committed-replay-mutations.sh
verification/M8/H3-refused-press-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/H5-committed-replay.red.log` | Before the code (tests only, on `63c404a`): the gate test fails, the second approval answering `Conflict` "the key approve-1 was used for another request", exit 6 where 0. The other 16 of `approvals` pass |
| `evidence/H5-committed-replay-tql.red.log` | Before the code, through `tql`: exit 6, `code: conflict`. The other 27 page tests pass |
| `evidence/H5-committed-replay.green.log` | After: every test of `ledger-gate`, 368 passed, 0 failed |
| `evidence/H5-committed-replay-tql.green.log` | After: every test of the page, 28 passed, 0 failed |
| `evidence/H5-committed-replay-mutations.red.log` | Seven breaks, seven caught (the first run) |
| `evidence/H5-h3-breaks.red.log` | H3's break script as changed in H5 (below): ten breaks, ten caught |
| `evidence/H5-dropped-break.green.log` | H3's dropped break put in: every page test (28) and every `approvals` test (18) passes, so it changes nothing a test, or a user, can see |
| `evidence/H5-workspace.green.log` | The whole `scripts/check`: all passed, 1097 cargo tests, 68 tool tests, 1678 break anchors, the secret scan and the evidence audit |

The guard test (`gat_017_a_committed_approvals_key_answers_no_one_else`) was written with the code, after the red run,
as the reviewed design said: it passes before and after, and its breaks show it guards.

## The tests were tested

Seven breaks in `H5-committed-replay-mutations.sh`, each caught (the first run): the branch off (a conflict again);
any approver's key answering whoever sends it; the event's actor (the proposer) taken for the approver; the request
sent not compared; `request` left in the answer; not marked as a replay; the key not given back.

## Other scripts changed in H5

- **H3's break script** (`verification/M8/H3-refused-press-mutations.sh`). Rerun on the H5 code it caught 9 of 10: the
  break "the page sends a committed request to the gate again" was missed. It was caught before only because the gate
  answered that request with a conflict. Since H5 the gate's replay is the first answer, so the page shows the same
  either way: it is no longer a fault (`evidence/H5-dropped-break.green.log`). It was dropped, with a comment saying
  why, and replaced by a fault the page can still make on that path: the page telling a committed request as
  rejected (`approved: false`), caught by `approval_page::an_approval_from_the_page_is_the_gates_own`. Now 10 of 10
  (`evidence/H5-h3-breaks.red.log`). H3's own evidence is left as it was: it shows the script as it stood then.
- **M1's gate break script** (`verification/M1/T5-gate-mutations.sh`): the break "a repeated key is not looked up"
  pointed at `self.stored(key).await?` on a line that `Stored` changed, so the first whole check failed BLD-012 (every
  break finds its text once; all 1097 cargo tests had passed). It now breaks `}) = self.stored(key).await?` into
  `}) = None::<Stored>`, the same break on the new line; the broken code was checked to build.

`scripts/check-break-anchors`: every break of every script found on exactly one line.

## Open

Nothing of H5. The page still answers a committed or rejected request itself; it could now leave that to the gate's
replay, but that is not needed and was not changed.
