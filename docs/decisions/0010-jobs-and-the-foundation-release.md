# 0010. The jobs, the start-up check and the foundation's release

| | |
|---|---|
| Date | 5 December 2026 |
| Status | Decided, before the code of milestone M6 |
| Concerns | Milestone M6 (`../design/m6-foundation-exit.md`); the job worker (M2 task 4, M4 task 6, M5 tasks 7 and 9); operations (`../design/phase-0-foundation.md`, section 15) |

## Context

By the end of M5 the service already did work nobody asked for by a command:
- it voided holds past their time;
- it expired requests;
- it ran follow-ups and rechecks.

That was one loop in `ledgerd serve`, every 15 seconds. M6 adds the nightly reconciliation of balances and the
nightly verification of the chain, and must prove that a job whose worker dies is run again by another, with its
effect once (JOB-004). It must also settle how the service starts against a database whose schema it does not carry
(OPS-003), and what "a small machine" and "a clean machine" mean for the budgets and the restore drill.

## Decision

1. **A run of a job is recorded in `control.job_run`, outside the chain.** It is the service's bookkeeping. Everything
   a job changes in the business goes through the gate as a command of the actor `job`, with a key, in the chain.
2. **One worker at a time per kind, by a session advisory lock** on (business, kind), held on the connection that
   does the run. A dead worker's session ends and its lock with it. There is no lease to expire. The keys make a
   second run of the same work a replay.
3. **The nightly verification is recorded as an event,** `audit.checkpoint`, by `job`, naming the last sequence number
   and hash verified. A row could be edited; an event cannot without the chain showing it.
4. **A difference found by reconciliation is a task for a person,** never corrected by the job.
5. **`ledgerd serve` refuses to start on a schema version it does not carry, newer or older.** `ledgerd migrate`, run
   as the schema's owner, moves an older database forward, once, and refuses a newer one. `phase-0-foundation.md` said
   the migrations run "at start-up". They stay a separate step, because `serve` signs in as `ledger_app`, which must
   not own the schema. The phase document is updated with this decision.
6. **A request body is limited to 1 MiB,** refused as `invalid` in the service's own answer shape (exit 4 in `tql`).
7. **The budgets are measured on the shared machine, capped:** PostgreSQL in a container with 2 CPUs and 2 GB,
   `ledgerd` in a scope with 2 CPUs and 1 GB. The figures are stated as indicative.
8. **The restore drill's "clean machine" is a new container with an empty data folder** on the same machine. The
   drill covers the nightly dump; continuous archiving of the write-ahead log is described in the operator notes, not
   drilled.
9. **The repository becomes public only on the founder's go, given when the release gate is green.** The gate:
   - a scan of the whole history;
   - the files a public project needs;
   - the PRD made true;
   - a trademark search on the name.

## Consequences

- No new crate. The jobs move into a module of `ledger-gate`; the worker stays in `ledgerd`.
- One table and one migration for the runs; two kinds added to `control.task`.
- An event a night for the checkpoint.
- A start-up that fails fast and clearly instead of serving a schema it does not know.
