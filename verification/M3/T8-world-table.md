# Verification report: M3, task 8: the shop's structure through tql, and the can-and-cannot table

| | |
|---|---|
| Milestone | M3 Access and structure |
| Task | T8 of `docs/design/m3-access-structure.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: the shop's month lands in its units; the can-and-cannot table of the six starter roles holds through `tql`, each actor signed in with its own credential |

## What was built

- **The simulator gives the shop's structure** (`crates/ledger-sim/src/replay.rs`): the setup begins with the units,
  each under its parent, and each location carries its unit. The answer key does not change: who did a thing, and
  where it is booked, never changes what the books hold. The report no longer says "not given" for units.
- **The table as one end-to-end case** (`crates/ledgerd/tests/access_table.rs`): the owner sets up the shop, its
  people and their grants through `tql`; each person and agent is issued a credential through `tql`; then each tries
  every cell of the table through `tql`.

## What it must do

| Case | Test | Result |
|---|---|---|
| ACC-001, and the cells of ACC-010 to ACC-015 that M3 proves | `access_table.rs`, `acc_001_the_can_and_cannot_table_of_the_starter_roles_through_tql`: for owner, manager, staff, accountant, assistant agent and back-office agent, each of: change master data, read master data, add a customer, post a journal, read journals, change configuration, read the audit trail, see a personal field. Every "no" is exit 5; every allowed cell exit 0; one event for each allowed write and none for a refusal | Passed |
| The month in its units | `first_day.rs`, `the_whole_month_of_the_shop_agrees_with_the_answer_key`: still equal to the answer key, and its documents now in SHOP-BUGIS and WHOLESALE | Passed |
| The setup | `replay.rs`, `the_setup_builds_the_tree_and_gives_each_location_its_unit`; `the_setup_comes_first_through_the_same_commands` (the units first) | Passed |
| Moved on | W1-001 counts three more steps and events (the units); the replay test expects nothing "not given" | Passed |

The table as M3 proves it, through `tql`:

| Role | Change master data | Read master data | Add a customer | Post a journal | Read journals | Change configuration | Read the audit trail | Personal fields |
|---|---|---|---|---|---|---|---|---|
| Owner | yes | yes | yes | yes | yes | yes | yes | see |
| Manager (at RETAIL, with limits) | yes | yes | yes | yes, within its units and limits | yes | no | no | see |
| Staff (at SHOP-BUGIS) | no | yes | yes | no | no | no | no | see |
| Accountant | no | yes | no | no | yes | no | yes | no |
| Assistant agent (for staff) | no | yes | yes | no | no | no | no | as its person |
| Back-office agent (for the manager) | as its person | yes | yes | as its person | yes | no | no | as its person |

Approvals, "fields only" and "propose only" are proven in M4 and M5.

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p tql -p ledger-sim
scripts/capped cargo test -p ledger-sim --test replay -p ledgerd --test first_day --test access_table
timeout 2700 verification/M3/T8-world-table-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8-world.red.log` | Before the code: the setup gives no unit; the month's documents all at the root |
| `evidence/T8-world.green.log`, `evidence/T8-table.green.log` | All pass |
| `evidence/T8-check.green.log` | The whole check: 320 Rust tests, 44 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

The table's case has no red run: it was written before this task's code, but what it tests was built in tasks 3 to
7, so it passed at its first run (that capture was deleted with its manifest lines, as the audit requires). Its
breaks prove it, below.

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T8-world-table-mutation.red.log` | Six breaks, six caught, with only the end-to-end tests running: the setup giving no unit; a location given no unit; the audit trail anyone's; staff posting journals; the accountant losing the audit trail; the accountant seeing personal fields |

## What self-verification found

- **The simulator already knew the structure**; it had only kept it back, and said so in its report ("not given in
  M1"). Giving it changed nothing in the answer key, and the whole month still agrees.
- **Three older assertions counted the setup by position**; they now find the steps they mean.

## Not covered

- The simulator's world has no actors and no dimensions yet: the books are replayed by the owner. Its days by other
  actors, and lines with dimensions, come with the worlds of M6.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T8-world.red.png`, `evidence/T8-world.green.png`, `evidence/T8-table.green.png` | Failing, then passing |
| `evidence/T8-world-table-mutation.red.png` | The six breaks, each caught |
| `evidence/T8-check.green.png` | The whole check, all passed |
