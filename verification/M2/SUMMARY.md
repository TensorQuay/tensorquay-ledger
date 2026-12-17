# Milestone summary: M2, Kernel

| | |
|---|---|
| Milestone | M2 Kernel (`docs/design/DEV-PLAN.md`, section 4; `docs/design/m2-kernel.md`) |
| Built | 28 November 2026, evening, to 30 November, 00:18 (+08) |
| Result of the exit test | **Passed**: the four proofs of the design hold (below), and all 28 days of the tiny shop through `tql` equal the answer key |
| Checkpoint for the founder | None in the plan for M2; a short note. M1's checkpoint (`../M1/CHECKPOINT.md`) is still open |

## What the milestone had to show

"Everything the kernel keeps, kept so that it cannot be lost, bent or quietly rewritten."

| Task | Cases | State | Report | Pull request |
|---|---|---|---|---|
| T1 Parties | KER-010, KER-031, EVT-005, EVT-016 | Verified | `T1-parties.md` | #13 |
| T2 Items and variants | KER-032, KER-028 | Verified | `T2-items.md` | #14 |
| T3 Who owes | KER-022, KER-030; W1-001 for all 28 days | Verified | `T3-owes.md`, `T3-sim-parties.md` | #15, #16 |
| T4 Holds | KER-013, 014, 015, 019, 020, 021, 026 | Verified | `T4-holds.md` | #17 |
| T5 Documents | KER-011 (numbers), KER-012, KER-025 | Verified | `T5-documents.md` | #18 |
| T6 History cannot change | KER-016; EVT-010, 011, 013, 014, 017, 018 | Verified | `T6-history.md` | #19 |
| A fault of the test databases | (the tools) | Verified | `fix-testdb.md` | #20 |
| T7 The feed | EVT-012, EVT-015 | Verified | `T7-feed.md` | #21 |
| T8 Erasing a person; merging | KER-018, KER-027 | Verified | `T8-redact-merge.md` | #22 |
| T9 Random sequences | KER-017, KER-029, KER-023, KER-024 | Verified | `T9-property.md` | #23 |
| T10 Exit | This summary | | | |

## The four proofs of the design

| Proof (`m2-kernel.md`, section 1) | Where it is shown |
|---|---|
| Random sequences, valid and invalid, cannot unbalance an entry or oversell through a hold | T9, KER-017: 2,000 random commands through `tql` and the real service, the outcome and the whole record (posted and reserved) compared with the answer key after each; by hand, 20,000 more over ten seeds. Eight faults put into the kernel, each found by this run alone |
| A changed, deleted or moved event breaks verification, and says where | T6, EVT-010 and EVT-017: each tampering found and named by its number; after T9's 2,000 commands the chain still verifies |
| A reversal restores the prior balances exactly, as a new event that points to the first | T6, EVT-011; and in T9, hundreds of random reversals against the answer key, which negates every line on its own |
| All 28 days of `shop-tiny` through `tql` equal the answer key | T3, W1-001 extended (PR #16) |

History cannot change for any role (T6, KER-016): the database refuses `UPDATE`, `DELETE` and `TRUNCATE` on the event,
the entries, their lines and the document lines, whatever the table holds.

## The state at the close

| | |
|---|---|
| Code | The same six crates. Ten migrations; the service role may run thirteen kernel functions and nothing else, and a test lists them |
| Tests | 264 Rust tests, 43 guardrail tests and 33 tool tests, all passing in `scripts/check`; W1-001 (28 days) and KER-017 (2,000 commands) among them |
| Tests of the tests | 98 breaks over ten scripts, all caught in the end. In six tasks (1, 2, 4, 5, 6, 8) the first run missed breaks, ten in all; each time a test was added before anything else, and the second run caught every break |
| Evidence | Every run log and image is listed with its hash in `MANIFEST.sha256`, and the check recomputes them |
| On GitHub | `TensorQuay/tensorquay-ledger`, private; pull requests #12 (the design) to #23, each rebase-merged with the check passing |
| Run it again | `. .dev/local.env && scripts/dev-db up && scripts/check` |

## What changed from the plan

- **Task 3 took two pull requests.** The month could not run until the simulator gave parties, so the simulator was
  extended in a pull request of its own (#16).
- **An unplanned fix** (#20). Every new test database dropped the shared template, because `_` in a `like` pattern
  matches any character; tests failed at random while other tests ran. Fixed with a test for each half of the fault.
- **Merging moves balances by entries** (task 8), not reads that follow a pointer. Recorded in the design before the
  code.
- **The expiry job has no table.** The design said M2 would create a `control` schema with a `job` table. Task 4 built
  the actor `job` and a worker that asks every 15 seconds for the holds past their time; no table was needed for one
  kind of job. This summary found the difference; the design now says so.
- **Reads over HTTP** gave numbers as text; the service now types each query value by the registry's kind (task 7).

## What the work itself taught

Kept here because each cost a correction, and each is now guarded:

- **A break that fails dozens of tests is a broken break.** One made the migration invalid SQL and "caught" itself with
  41 failures (task 2). A break must keep the code valid and fail the test it is for.
- **A trigger on rows does not fire on an empty table.** The history guards were row triggers; an update that matched
  no row "succeeded". They are statement triggers now (task 6).
- **A transaction must not take a second connection.** With 24 callers, the gate waited on its own pool; an M1 test
  found it (task 1).
- **A test that can wait can hang a run.** A break made a test wait an hour; each such call now has its own time limit,
  and the break scripts run under one (task 7).
- **The tools can fail like the code.** A full shared memory in the development database and the template fault both
  looked like faults of the kernel. Each now has a tool test.
- **Two models written apart find each other's gaps.** The answer key did not know that the post of a hold can be
  reversed; the kernel did (task 9). And a report was found to say the opposite of the code (task 6's report,
  corrected).
- **A chain of steps must stop at the first failure.** A refused commit let the publishing steps run on; nothing was
  lost, and every chain now stops when a step fails.

## What M2 does not show

- One business, two built-in actors (the owner and `job`), no authentication: the service listens on this machine only
  (M3).
- No organisation units, no row-level security, no access log (M3).
- No state token, no approvals, no `describe` or `apply -f` in `tql` (M4).
- No custom fields and no rules beyond the kernel's own invariants (M5).
- The random driver is one caller over the shop's world; many writers at once are covered by their own cases (KER-011,
  KER-015, KER-026, EVT-012). No measured performance (M6).

## The pace

M1's re-estimate gave M2 two of the lead's days. It took about 19 hours of clock time, over two evenings and a Sunday
that also held the films' posts, less a planned power-off from 01:55 to 12:00 on 29 November: two of the lead's days.
The estimate held, so the re-estimate stands as written (`../M1/RE-ESTIMATE.md`): the foundation exit (M6) around the
end of December 2026. The next re-estimate is at M6.

## Next

M3, access and structure: its design and task plan first, as for M2.
