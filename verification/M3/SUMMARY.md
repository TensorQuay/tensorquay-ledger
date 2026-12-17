# Milestone summary: M3, Access and structure

| | |
|---|---|
| Milestone | M3 Access and structure (`docs/design/DEV-PLAN.md`, section 4; `docs/design/m3-access-structure.md`) |
| Built | 30 November 2026, about 09:00 to 14:00 (+08), between the films' work of the same day |
| Result of the exit test | **Passed**: the can-and-cannot table of the starter roles through `tql` (ACC-001), every structure case (ORG-001 to ORG-013), and every earlier case, run as a signed-in owner |
| Checkpoint for the founder | `HAND-CHECK.md`: five things to try by hand, rehearsed exactly as written (`HAND-CHECK-rehearsal.sh` runs the sheet's own lines; `evidence/HAND-CHECK-rehearsal.green.log`, every answer as the sheet says). The first rehearsal found a fault, now fixed (below) |

## What the milestone had to show

"Who and where": named actors with credentials, roles made of permissions, the business's own tree of units and its
dimensions; every write checked against who asks and where it lands, every read giving only what the asker may see.

| Task | Cases | State | Report | Pull request |
|---|---|---|---|---|
| T0 Design | The design, decision 0006, the case moves | Merged before any test | `docs/design/m3-access-structure.md` | #25 |
| T1 The tree | ORG-002, 004, 005, 006, 012, 013 | Verified | `T1-tree.md` | #26 |
| T2 Dimensions | ORG-003, 008, 009, 010 | Verified | `T2-dimensions.md` | #27 |
| T3 Actors and credentials | ACC-003, 009, 022, 023, 024 | Verified | `T3-actors.md` | #28 |
| T4 Roles, permissions, grants, agents | ACC-006, 016, 017, 020; GAT-021 | Verified | `T4-roles.md` | #29 |
| A fault of the test databases | (the tools) | Verified | `fix-testdb-drop.md` | #30 |
| T5 Scope | ACC-004, 019; ORG-001, 007 | Verified | `T5-scope.md` | #31 |
| T6 Limits | ACC-002 | Verified | `T6-limits.md` | #32 |
| T7 Field classes and the access log | ACC-021; the personal-field cells of ACC-010 to 015 | Verified | `T7-classes.md` | #33 |
| T8 The world and the table | ACC-001; the cells of ACC-010 to 015 that M3 proves | Verified | `T8-world-table.md` | #34 |
| A fault of `tql`, found by the hand check | ACC-003 through `tql` | Verified | `fix-tql-sign-in.md` | #36 (#35 was closed unmerged: its commit message had no blank line after the subject; the same change, with the message corrected, is #36) |
| T9 Exit | This summary; `HAND-CHECK.md` and its rehearsal | Verified | this file; `evidence/HAND-CHECK-rehearsal.green.log` | #37 |

The catalogue has no ORG-011; the structure cases are the twelve others, and each has its test.

## The exit test

| Part (`m3-access-structure.md`, section 1) | Where it is shown |
|---|---|
| The can-and-cannot table of the starter roles passes through `tql` | T8, `crates/ledgerd/tests/access_table.rs`: six actors (owner, manager, staff, accountant, two agents), each signed in with its own credential, try seven things each and read a customer's phone; 42 cells and six phone reads, each the answer the table gives. Every "no" is exit 5 with nothing written, and the count of events grows by exactly the number of allowed writes |
| The structure cases pass | T1, T2 and T5: ORG-001 to ORG-013, through the gate and the database; T8 runs the shop's month with its units through `tql` |
| Every earlier case still passes, as an authenticated owner | Since T3 every test signs in. W1-001 (the shop's 28 days through `tql`) and KER-017 (2,000 random commands through `tql`) run as the owner with its credential in every whole check |

The breaks the design required the tests to catch, each caught: the gate skipping authentication (T3); an agent's
intersection made a union (T4); a revoked grant still honoured (T4); a policy that lets every unit through (T5); a
limit that ignores reversed commands (T6); a personal column readable by the service role (T7); a unit moved under
its own child (T1); a line's unit differing from its document's (T1); a closed dimension value accepted (T2).

## The state at the close

| | |
|---|---|
| Code | Seven crates: `ledger-control` is new (ring 1C), with the schema `control`. Seventeen migrations. The service role reads the database only through row-level security set from the session, and cannot read a personal column at all |
| Tests | 321 Rust tests, 44 guardrail tests and 33 tool tests, all passing in `scripts/check` |
| Tests of the tests | 86 breaks over ten scripts, all caught in the end. Only two first runs missed a break, one each (T1: a move test moved a unit with nothing under it; T2: the reason for the one-value check). Each time a test was added first, and the second run caught every break. In T7 a gap was seen before the breaks ran (an agent whose person lacks the class), and a test was added then |
| Evidence | Every run log and image is listed with its hash in `MANIFEST.sha256`, and the check recomputes them |
| On GitHub | `TensorQuay/tensorquay-ledger`, private; pull requests #25 (the design) to #37, each rebase-merged except #35 (above) with the check passing |
| Run it again | `. .dev/local.env && scripts/dev-db up && scripts/check` |

## What changed from the plan

- **The cache of principals and of the tree was not built.** The design (section 6.2) put an in-process cache keyed
  on the access epoch into task 4. It was not built: each request still asks the database, with one query to sign in
  and one to authorize, and row-level security resolves the units in the same transaction. What is right does not
  depend on a cache, and nothing has measured a need for one yet. The epoch is in place and tested (every change to
  access or the tree raises it), so a cache can be added later without changing any answer. It goes into M4's task
  list, built behind one test: a revoke takes effect on the very next request with the cache on. This summary found
  the difference, and the design now says so.
- **Two unplanned fixes.** The test databases (#30): every test's database now goes when its test does, after a
  morning of break runs filled 24 GB of a shared disk. And `tql`: a refused sign-in came out as exit 1, "the
  service did not give its registry (403)", where the design says exit 5, "not permitted". The service was right and
  nothing was written; `tql` misread the refusal (#36). Found by the first command of the hand-check sheet, on its
  rehearsal.
- **Limits live on the permission, not on the grant** (T6), and **a class is held by a permission `class:<name>`**
  (T7); the **command groups live in one function of the gate**, so the contract did not change (T4). Each is marked
  "as built" in the design.
- **The simulator's world** already held the shop's units; T8 gave them through `tql`. Its actors and dimensions come
  with the worlds of M6.

## What the work itself taught

- **A hand check finds what the tests were not written to ask.** Every refusal was tested at the gate and over HTTP,
  and `tql` was tested to send a credential. No test ran `tql` with a bad credential against the real service.
  Rehearsing the sheet did that on its first command.
- **A test that runs a built program needs that program built.** The first green run of the `tql` fix tested the old
  `tql`. The break script now builds before each run.
- **Triggers on one table fire in the order of their names** (T4), and **row-level security runs the policy's
  functions as the asker** (T5): two faults of the migrations, each found by the first run of its tests.
- **A chain of steps must stop at the first failure** (T3): a refused commit let a publishing step run on. Every
  chain now stops when a step fails, and the lesson from M2 is applied without exception.
- **A credential must never reach a log.** A test printed a fake one into its evidence; the secret scan found it
  before the push. Tests now compare credentials without printing them, and the scan knows the credential's form.

## What M3 does not show

- No approvals, held commands or state tokens; "propose only" and "fields only" (M4, M5). ACC-007 and ACC-018 moved
  to M4, ACC-005 (a hidden cost field) to M5, with the reasons in the design, section 3.
- No TLS: `ledgerd` listens on this machine only, until the installer (phase 1). Failed sign-ins are logged but not
  yet throttled (M6, with the bypass tests).
- One business in one database. Isolation between businesses is M11 (ACC-008); every new key already starts with the
  business.
- No measured performance, and no cache of principals (above). Both are measured at M6.

## The pace

M1's re-estimate gave M3 two of the lead's days. It took about five hours of clock time on one day, which also held
the films' work. That is far under the estimate, for reasons that will not all repeat. M3 stood on M1 and M2's
gate, kernel, simulator and break scripts, and its pieces are narrow and much alike: one table, its doors, its
checks. M4 is the same kind of work; M5's evaluator is the largest single piece of phase 0, and is new ground.

So the committed date stays as written (`../M1/RE-ESTIMATE.md`): **the foundation exit (M6) around the end of
December 2026**. If M4 also comes in well under, M6 could land in mid-December; the re-estimate after M5's design
says whether it will. The next full re-estimate is at M6.

## Next

M4, the gate and `tql`: its design and task plan first, as for M2 and M3. Its first task is the principal cache
above.
