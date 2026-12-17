# Milestone summary: M6, Foundation exit

| | |
|---|---|
| Milestone | M6 Foundation exit (`docs/design/DEV-PLAN.md`; `docs/design/m6-foundation-exit.md`; decisions 0010, 0011) |
| Built | The design merged 5 December 2026; built the same day |
| Result of the exit test | **Passed**, through `tql` and the real service. The highlights: <br>• the nightly reconciliation and verification find what was changed behind Ledger's back and raise tasks; <br>• every attempt to get round the gate is refused; <br>• a backup restores into a new server whole; <br>• a service killed mid-run loses and doubles nothing; <br>• every budget is met on a capped machine; <br>• the shop's four weeks and the office's year equal their answer keys at every day end; <br>• the foreign keys keep the schema order. <br>The release gate passes on everything but two values its own tests put into the history (below) |
| Checkpoint for the founder | `HAND-CHECK.md`: four things to try by hand, rehearsed exactly as written (`HAND-CHECK-rehearsal.sh`; `evidence/HAND-CHECK-rehearsal.green.log`). Then **the go for the repository to become public** |

## What the milestone had to show

| Task | Cases | State | Report | Pull request |
|---|---|---|---|---|
| T0 Design | The design, decision 0010 | Merged before any test | `docs/design/m6-foundation-exit.md` | #71 |
| T1 Jobs | JOB-002, JOB-004, JOB-006 | Verified | `T1-jobs.md` | #72 |
| T2 Nightly checks | JOB-001, JOB-003, JOB-005 | Verified | `T2-nightly.md` | #73 |
| T3 Getting round the gate | BYP-002 to BYP-007 | Verified | `T3-bypass.md` | #74 |
| T4 Operations at start and at rest | OPS-003, OPS-004, OPS-005, OPS-007 | Verified | `T4-operations.md` | #75 |
| T5 Backup, restore, the hard stop | OPS-001, OPS-006 | Verified | `T5-restore.md` | #76 |
| T6 Every day end; a refusal kept | W1-010, W1-011, W1-012 | Verified | `T6-day-ends.md` | #77 |
| T7a A change before a scheduled version | Decision 0011; found by W2-011 | Verified | `T7a-versions.md` | #78 |
| T7 The office over weeks and a year | W2-010, W2-011 | Verified | `T7-office.md` | #79 |
| T8 The budgets, measured | OPS-002 | Verified; every budget met | `T8-budgets.md` | #80 |
| T8a What grew with the shop | Found by T8's first run | Verified | `T8a-hot-path.md` | #80 |
| T9 Schema order, release gate, operator notes | DEP-002, BLD-014, BLD-015 | Verified | `T9-gate.md` | #81 |
| T10 Exit | JOB-001 to 006 through `tql`; this summary; the hand check | Verified | `T10-exit.md`; this file | this pull request |

## The exit test

| Part (section 1) | Where it is shown |
|---|---|
| A tampered balance found and raised; clean data writes nothing (JOB-001, JOB-005) | T10, `crates/ledgerd/tests/m6_exit.rs`, through `tql`; T2 at the gate and `T2-nightly-proof.sh` |
| Holds and requests past their time expire as events of the job (JOB-002, JOB-006) | T10, `m6_exit.rs`; T1 |
| The nightly verification records the latest hash (JOB-003) | T10, `m6_exit.rs` (the status shows it); T2 |
| A killed worker's job is run by another, once (JOB-004) | T1, `crates/ledgerd/tests/jobs.rs` (a fault point kills the worker mid-job) |
| The attempts to get round the gate are refused (BYP-001 to 007) | T3, `crates/ledgerd/tests/bypass.rs` over HTTP, and the gate's |
| A backup restores whole (OPS-001) | T5, `T5-restore-drill.sh`; the hand check, check 2 |
| The budgets measured against their targets (OPS-002) | T8: every one met |
| The operations cases (OPS-003 to 007) | T4, `operations.rs`; T5, `hard_stop.rs` (killed at 20, 50 and 80 events) |
| The shop's four weeks at every day end; the same seed, the same tables; a file twice changes nothing (W1-010 to 012) | T6, `crates/ledgerd/tests/worlds.rs` |
| The office's four weeks and year (W2-010, W2-011) | T7, `office_world.rs`: 28 and 365 day ends |
| Every foreign key points to its own schema or a lower one (DEP-002) | T9, `crates/ledger-kernel/tests/dependencies.rs` |
| Every earlier case still passes | The whole check: 642 Rust tests, 60 guard tests, 50 tool tests, 656 break anchors found once. In M6, 77 deliberate breaks of its own, all caught; the earlier breaks of every replaced function re-pointed and run again, all caught |

## What M6 found and fixed

The exit's tests found ten faults or gaps that earlier milestones had not, each fixed with a test that failed first:

| Found by | What | Fixed in |
|---|---|---|
| T2 | A service started during the day ran the nightly jobs at once | A four-hour window after each job's hour |
| T3 | Two commands at once could deadlock on their balances | One writer at a time for a business |
| T3 | Two requests racing on one key: the second got an error, not the answer | The second replays the first |
| T4 | A stale registry version could ship | A test pairs the version with the registry's digest |
| T5 | A held command sent again was answered as a conflict | It answers as held |
| T6 | A refused command sent again could be recorded later, out of place | The refusal is kept under its key and answered again |
| T7 (W2-011) | A party or item with a scheduled change could not be changed at all before it | T7a: the change is carried into the scheduled version (decision 0011) |
| T8 | A sale's work grew with the shop: 12 commands a second, the year's chain unverifiable | T8a: indexes and lookups; the answer lists only the balances touched; the chain verified in parts. Now 193 a second, 0.9 s for a year |
| T8a's re-runs | Since the gate writes one command at a time, the kernel's lock on document numbers went untested | A kernel test of two overlapping transactions |
| T9, T10 | DEP-002 was planned and never built; the status did not show the hash it verified | The catalog check; the hash in the status |

## The plan from M7 on, re-estimated in calendar time

**What phase 0 took:**
- **Planned:** 71 working days (M0 to M6) of one experienced developer.
- **Took:** 12 calendar days, 24 November to 5 December 2026, with films and posting alongside.

The plan's days are focused days of one developer. The build here runs much faster than that. What does not speed up
is anything that needs a person or a business outside: a decision, a pilot shop, an accountant.

| Milestone | Planned (working days) | Re-estimate (calendar) | What could hold it |
|---|---|---|---|
| M7 Shared services: packs, reports, set-up, import, export, pages, agent tools, approval in chat | 44 | About 10 days: **mid-December** | The decision on pages (D12 says version 1 has none, M7 lists them); the agent's side of tools and approval in chat (the agent's maintainers) |
| M8 Shop track: version 1, with a pilot in shadow mode | 40 | The build about 10 days: **end of December**. The pilot: **at least four weeks of a real shop**, from the day one is found | A pilot shop and an accountant to read its books. Finding them is the founder's decision: no cold e-mail and no personal network are the standing rules |
| M9 People track | 8 | About 3 days: **early January** | Nothing outside |

**Version 1's code is built by early January 2027. Version 1 is proven when the pilot shop has run four weeks in
shadow mode.** That date depends on when a shop is found.

## Waiting for the founder

- **How the repository becomes public.** The release gate is red on one point, a fault of task 9:
  - its tests planted a made-up e-mail address at a real mail provider and a real-looking phone number as plain text;
  - they entered the history when task 9 merged, and the publish check now finds them (4 lines and 2);
  - the tests now build such values when they run, so no more can land.

  The two in the history cannot be removed here without a force-push, which the rules forbid. GitHub keeps every pull
  request's original commits anyway, so a force-push would not remove them from public view.

  **Recommended:** publish a fresh public repository from a copy of the history with those two values replaced
  (`git filter-repo --replace-text`). This private repository stays as the archive. The other way is to allow the two
  values by name in the check; the address may belong to a real person, so it is not recommended.
- **The name.** A first screen found no "TensorQuay" (`T9-gate.md`). A free check of the official US and Singapore
  registers is recommended before going public.
- **The address in the code of conduct,** `dev@tensorquay.com`: is it read?
- **When the repository is public:** the protection of `main`, and GitHub's private vulnerability reporting, switched
  on.
- **The hand checks of M3 to M6.** The founder will run them once the product is fully functional (5 December).
- **For M7:** pages in version 1 or not (D12); and how the pilot shop for M8 is to be found.
