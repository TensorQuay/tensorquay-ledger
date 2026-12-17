# Milestone summary: M1, Walking skeleton

| | |
|---|---|
| Milestone | M1 Walking skeleton (`docs/design/DEV-PLAN.md`, section 4; `docs/design/m1-walking-skeleton.md`) |
| Built | 24 to 28 November 2026 |
| Result of the exit test | **Passed**: case W1-001, the hand-worked first day of the tiny shop given through `tql` only, leaves the record equal to the answer key; the four proofs of the plan hold (below) |
| Checkpoint for the founder | One command tried by hand; whether to make the repository public now or at M6. See `CHECKPOINT.md` |

## What the milestone had to show

"`tql journal post` with dry run, a key and an event, proven by the first case." The design made it three commands,
because a journal needs accounts and items and the rule "one door from the first day" forbids loading them behind the
gate's back.

| Task | Cases | State | Report |
|---|---|---|---|
| T1 Ground | DEP-001 | Verified | `T1-ground.md` |
| T2 Contract types | GAT-026 and CLI-014, as types | Verified | `T2-contract.md` |
| T3 Schema | KER-004, BYP-001 | Verified | `T3-schema.md` |
| T4 Kernel functions | KER-001, 002, 003, 005, 006, 007, 008, 029; EVT-001 | Verified | `T4-functions.md` |
| T5 Gate | GAT-001 to 005; EVT-002, EVT-003; KER-009 | Verified | `T5-gate.md` |
| T6 Service | GAT-026; KER-011 (taken over from T5) | Verified | `T6-service.md` |
| T7 `tql` | CLI-001, 002, 004, 015, 022; GAT-004 through `tql` | Verified | `T7-tql.md` |
| T8 First day | W1-001; SIM-006 for the three commands | Verified | `T8-first-day.md` |

## The four proofs of the plan

| Proof (`DEV-PLAN.md`, M1) | Where it is shown |
|---|---|
| A direct write as the service role fails | T3, BYP-001: the database refuses it, and grants the service role nothing it could use to get round that |
| An unbalanced entry fails | T4, KER-003 (and KER-006, KER-007: per currency, per item), at the database; T5 through the gate |
| A repeated key returns the first result and writes nothing | T5, EVT-002 and EVT-003; T8, W1-001 run a second time: 16 replays, no event written |
| A dry run writes nothing and agrees with the commit | T5, GAT-001, GAT-002 and GAT-005 (a refusal is the same in both) |

## The state at the close

| | |
|---|---|
| Code | Six crates: `ledger-api` (the contract), `ledger-kernel` (schema, roles, migrations), `ledger-gate`, `ledgerd` (`migrate`, `init`, `serve`), `tql`, `ledger-sim`. Three PL/pgSQL kernel functions in `migrations/0003` |
| Tests | 178 Rust tests, 43 guardrail tests and 32 tool tests, all passing in `scripts/check`; W1-001 among them |
| Tests of the tests | The tests of tasks 3 to 8 were broken on purpose: 9, 12, 11, 12, 14 and 12 breaks, all caught in the end. In four tasks (4, 5, 7, 8) the first run missed breaks, seven in all; each time a test was added before anything else |
| Evidence | Every run log and image is listed with its hash in `MANIFEST.sha256`, and the check recomputes them |
| Decisions | `docs/decisions/0005`: the technology of M1 |
| On GitHub | `TensorQuay/tensorquay-ledger`, private; pull requests #3 to #10, each rebase-merged with the check passing |
| Run it again | `. .dev/local.env && scripts/dev-db up && scripts/check` |

## What changed from the plan

- **Three commands, not one**, and an eighth kernel function, `kernel.add_record`: no function first wrote an account
  or an item. Recorded in the design before the code.
- **`ledgerd init`**: nothing created the business itself; every test wrote it with SQL, so nobody could start by
  hand. Found in task 8 and recorded in the design.
- **KER-011** (many writers at once) moved from task 5 to task 6, where the service could be called by many callers;
  checked by hand against the fault it is for (the writer lock removed: three runs of three fail).
- **`cases/`** was named as a place for task 8; W1-001 is a test of `ledgerd` instead, because it needs a fresh
  database and three programs. The case files of the runner come back when the suite runs against the service (M4).
- The design's `tql` example said `variant=`; the registry's field is `sku`. The example was corrected.

## What the work itself taught

Kept here because each cost a correction, and each is now guarded:

- **A plain error message can hide its cause.** The gate's first run failed with "the record could not be read or
  written": the service role could not call a function. Unexpected database errors are now written to the service's
  log.
- **A red run must fail for the right reason.** One red capture failed because the test did not compile; it was
  thrown away and captured again.
- **Defence in depth hides untested checks.** Twice a check of an outer layer (the gate, the function) could be
  switched off and an inner layer still refused the bad input, so no test noticed. Each outer check now has a test of
  its own.
- **The break script reads one line at a time.** Breaks written over two lines never ran; they are now one line, and
  the script says so.
- **The simulator and the service agree on rule names** written independently in each: the real kernel refuses the
  planted oversell of day 2 by `account.no-negative`, the rule the answer key gives.

## What M1 does not show

- One business, one built-in actor, no authentication: the service listens on this machine only (M3).
- No parties, versions, documents or holds; the shop's world can only be replayed for two days, because day 3 has a
  line kept under a party (M2).
- No rules beyond the kernel's own invariants (M5); no state token (M4); no `describe`, `apply -f` or tables for people
  in `tql` (M4).
- No measured performance: 24 callers at once is a correctness test, not a load test (M6).

## Next

The re-estimate of the plan from the real pace (`RE-ESTIMATE.md`), the founder's checkpoint (`CHECKPOINT.md`), then
M2, the kernel.
