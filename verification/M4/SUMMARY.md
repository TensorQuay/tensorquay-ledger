# Milestone summary: M4, Gate and `tql`

| | |
|---|---|
| Milestone | M4 Gate and `tql` (`docs/design/DEV-PLAN.md`, section 4; `docs/design/m4-gate-tql.md`) |
| Built | 30 November 2026, about 13:30 (+08), to 1 December 2026, about 05:00, alongside the films' posting runs of the evening |
| Result of the exit test | **Passed**: through `tql` and the real service, a stale preview's token is refused; a held journal is approved and commits on the state at that moment, or is refused when that state no longer allows it; every command is reachable and described; a file of commands gives one report; the approval cells of the can-and-cannot table hold. Every earlier case still passes |
| Checkpoint for the founder | `HAND-CHECK.md`: five things to try by hand, rehearsed exactly as written (`HAND-CHECK-rehearsal.sh` runs the sheet's own lines; `evidence/HAND-CHECK-rehearsal.green.log`). The first rehearsal found three faults in `tql`'s tables, now fixed (below) |

## What the milestone had to show

| Task | Cases | State | Report | Pull request |
|---|---|---|---|---|
| T0 Design | The design, decision 0007 | Merged before any test | `docs/design/m4-gate-tql.md` | #38 |
| T1 The gate in modules | The whole suite, unchanged; every registry entry has a handler | Verified | `T1-handlers.md` | #39 |
| Every break can still be run | BLD-012 | Verified | `fix-break-anchors.md` | #40 |
| T2 The cache of principals | A revoke, a disabled actor, a changed grant or a moved unit, each seen on the next request | Verified | `T2-principals.md` | #41 |
| T3 The state token | GAT-011, 015, 016; GAT-002 with the token | Verified | `T3-token.md` | #42 |
| T4 Rules | GAT-023; refuse, warn and hold at their bounds | Verified | `T4-rules.md` | #43 |
| T5 Approvals | GAT-012, 013 (the proposer), 017, 018, 019; ACC-007, 018 | Verified | `T5-approvals.md` | #44 |
| T6 Expiry and propose only | GAT-013 (expiry); ACC-015's "propose only" | Verified | `T6-expiry-propose.md` | #45 |
| T7 Failures | GAT-014, 022, 024, 025; CLI-022 | Verified | `T7-failures.md` | #46 |
| T8 `tql` for people and for agents | CLI-003, 004, 010, 011, 013, 014, 016, 017, 019, 021 | Verified | `T8-tql.md` | #47 |
| T9 Files of commands | CLI-012, 018; SIM-006 | Verified | `T9-apply.md` | #48 |
| Tables against the real service, found by the hand check | (task 8's tables) | Verified | `fix-tql-tables.md` | #49 |
| T10 Exit | The approval cells of ACC-010, 011, 014, 015; GAT-012, 017, 018 through `tql`; this summary; the hand check | Verified | `T10-exit.md`; this file | this pull request |

## The exit test

| Part (`m4-gate-tql.md`, section 1) | Where it is shown |
|---|---|
| A preview's token is refused after another actor changes what it read (GAT-011, 016) | T3, `crates/ledgerd/tests/access_table.rs`, `gat_011_through_tql_a_preview_a_sale_by_another_and_the_stale_commit`: the owner's preview, the manager's sale of the same shoes, the owner's stale commit is exit 6 with nothing written |
| A manager's journal over the business's limit is held, approved by the owner and committed on the state at that moment (GAT-012, 017), or refused if no longer valid (GAT-018) | T10, `gat_012_017_018_through_tql_a_held_sale_approved_on_the_state_then_and_one_refused`: two sales of three pairs, each held while five are there; the first approved commits (two left, its event names the manager and the owner); the second approved is refused on the two pairs left (exit 2, `account.no-negative`), nothing moves, and the request is closed as refused |
| Every registry command is reachable and described (CLI-010, 011) | T8, `crates/ledgerd/tests/tql_service.rs`: every command and read of the real registry through `tql` by its words; `tql describe` through the real service |
| A file of commands is applied with one report (CLI-012) | T9, `crates/ledgerd/tests/apply_file.rs`: two days of the shop, written by the simulator, applied twice through the real service (SIM-006) |
| The approval cells of the can-and-cannot table hold (ACC-010, 011, 014, 015) | T10, `acc_010_to_015_the_approval_column_through_tql`: staff, the accountant and both agents are refused both approving and rejecting (exit 5, nothing written); the owner decides the manager's request; the manager decides the owner's within its limit and is refused over it; the back-office agent may only propose a change of access, its person may not decide it, the owner does |
| Every earlier case still passes | The whole check: 415 Rust tests, 44 guardrail tests, 39 tool tests, every break anchor found once |

## The state at the close

| | |
|---|---|
| Code | Seven crates. The gate is now a pipeline of handlers behind one interface, with a cache of principals, the state token, rules of the threshold kind, held commands with approvals, expiry and propose-only permissions, a statement time limit, and fault points in test builds only. `tql` gives tables to a person and the envelope to a program, lists, describes and pages, and applies files of commands. Twenty-two migrations; registry `m4.7` |
| Tests | 415 Rust tests, 44 guardrail tests and 39 tool tests, all passing in `scripts/check` |
| Tests of the tests | 133 breaks over the ten task scripts and 11 for the fix of the tables, all caught in the end, besides the re-runs of moved breaks. Five first runs missed some breaks: T1 two, T2 one, T6 two, T9 one and T10 one. Each time, a test was added first, and the next run caught every break |
| Evidence | Every run log and image is listed with its hash in `MANIFEST.sha256`, and the check recomputes them |
| On GitHub | `TensorQuay/tensorquay-ledger`, private until M6 (decided 30 November); pull requests #38 (the design) to this one, each rebase-merged with the check passing |
| Run it again | `. .dev/local.env && scripts/dev-db up && scripts/check` |

## What changed from the plan

- **The cache of principals came first** (T2), as the M3 summary asked: built behind one test, a revoke seen on the
  very next request with the cache on.
- **Every break can still be run** (#40): a check reads every break of every script and names any whose text is gone
  or doubled (BLD-012). It found nine stale breaks when it was written, and it has caught a moved line in almost every
  task since. Moved breaks are re-anchored in their own script, with a dated note, and run again in the task that
  moved them.
- **An approval is the held command's own event**, with `approved_by`, not a separate `approval.approve` event: a
  transaction writes one event (M1). Who made the journal stays its proposer, as reports expect (T5).
- **ACC-015 is proven on `role.add`**, whose group is `access` (the design said `group:config`) (T6).
- **A held command must be valid when it is held.** The gate checks the plan on the state as it is before holding,
  so a sale of more than is there is refused at once, not held. GAT-018 is the case where the state changes between
  the hold and the approval (T10).
- **SIM-006 runs on two days of the shop, not one**: the first day holds no refusal, the second the planted one, so
  a refused line is checked against the answer key too (T9).

## What the work itself taught

- **A break that no test notices is a finding, almost every time.** T1's missed breaks showed a moved unit with
  nothing under it was never tried. T2's showed that no test asked whether the cache actually served. T6's showed
  that the list of who may decide a proposal was never read. T9's showed that no world held a word that needs quoting.
  Each became a test.
- **A hand check finds what the tests were not written to ask, again.** Task 8's tables were tested against a fake
  service whose answers were simpler than the real one's. The first rehearsal of the sheet ran `tql` against the real
  service and found three wrong tables (#49): an approval showed the balances it moved, a request with a list of
  approvers showed blank lines, and `describe` showed only its error codes. The tests now fake the real answers'
  shapes.
- **Self-verification finds faults of my own, before anyone else.** A propose-only permission could approve (T6); a
  file refused the read `status get` (T9); the service role could not read the schema version (T8, migration 0022).
- **A step that fails must stop the chain, including a check piped into another command.** A failed publish check
  did not stop a push (#49): the pipe's status was `tail`'s. The check was run again on its own and passed before the
  merge, and the lesson is kept.
- **A killed test run leaves its services behind.** Break runs that were stopped left 52 `ledgerd serve` processes,
  holding random ports, and the commit hook's dev-database test then met a port in use (T9). They were stopped; making
  test services end with their test is in the next steps below.
- **The tests' own settings must not leak.** `git -c user.name=...` reached the guardrail tests' throwaway
  repositories through the environment (T6). Commits are now made plainly with the repository's identity.

## What M4 does not show

- Rules of the expression kind, custom fields, "fields only" (ACC-011) and the hidden cost field (ACC-005): M5.
- No TLS, no throttling of failed sign-ins, no measured performance: the installer (phase 1) and M6.
- `last_backup` in `tql status` is always "none yet" until backups exist (M7).
- One business in one database (M11 for isolation, ACC-008).

## The pace

M1's re-estimate gave M4 two of the lead's days. It took about fifteen hours of clock time over an afternoon and a
night, which also held the evening's posting runs and the White Fang reviews. As with M3, that is under the estimate,
for the same reasons: M4 stood on the gate, the kernel, the simulator and the break scripts that M1 to M3 built, and
its pieces were well specified before any code.

The committed date stays as written (`../M1/RE-ESTIMATE.md`): **the foundation exit (M6) around the end of December
2026**. M5 holds the largest single piece of phase 0, our own expression evaluator, and is new ground. Its design
says whether M6 can come earlier. The next full re-estimate is at M6.

## Next

- Two small fixes to the tools, each its own pull request: test services that end with their test, and a dev-database
  test that picks a free port.
- M5, the dictionary, rules and calculations: its design and task plan first, as for M2 to M4.
