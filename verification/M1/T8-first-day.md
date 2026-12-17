# Verification report: M1, task 8: the first day through `tql`

| | |
|---|---|
| Milestone | M1 Walking skeleton |
| Task | T8 of `docs/design/m1-walking-skeleton.md` |
| Date | 28 November 2026 |
| Verdict | **Verified**: case W1-001 passes, with the limits listed under "Not covered" |

## What was built

- **`ledgerd init --business <name> --time-zone <zone>`** (`crates/ledgerd/src/init.rs`). Nothing in M1 created the
  business: every test wrote it with SQL, so nobody could start by hand. It now creates the business and its built-in
  actor, the owner, once, signed in as the owner of the schema. The time zone must be one the database knows. A second
  business is refused and the first one named; two runs at once cannot both create one (a table lock). `ledgerd serve`
  on a database without a business says to run it. The design records it (section 2 and the table of section 6).
- **The replay** (`crates/ledger-sim/src/replay.rs`, and `ledger-sim replay --program <tql> --profile <name> [--seed]
  [--days]`). It writes a world as `tql` commands: each account (with `--allow-negative` always given, so the
  simulator's view decides, not a default), each item with `--variant sku=`, the opening movements dated the day before
  the first day, then every command of the world, each with its own key. It runs each with standard input closed and
  checks the exit code against the answer key's outcome: 0 when it records the command, 2 by the same rule when it
  refuses it; 4 means the simulator wrote a command the service does not accept (SIM-006). It then reads
  `tql balance list` and compares every balance with the answer key at the end of the last day, naming each difference
  with both amounts. What M1's commands cannot give (units, the unit of an account, parties) is said in the report; a
  line kept under a party, or a movement mixing quantities and money, cannot be written and is an error. The simulator
  still depends on nothing in the workspace.

## What it must do

| Case | Test | Result |
|---|---|---|
| **W1-001** | `crates/ledgerd/tests/first_day.rs`, `w1_001_the_first_day_through_tql_leaves_the_record_equal_to_the_answer_key`: a fresh database, `ledgerd init`, `ledgerd serve`, and the simulator's own program driving the real `tql`. 16 steps, 8 balances: the record equals the answer key. The same day again: 16 replays, no event written. One more sale by hand: the replay fails and names both balances that moved | Passed |
| Two days, a planted refusal | `the_second_day_and_its_planted_oversell_agree_with_the_answer_key_too`: 20 steps, 9 balances; the real kernel refuses the planted oversell by `account.no-negative`, the rule the answer key names, and leaves no event | Passed |
| SIM-006 for the three commands | No generated command of either run was found invalid (a step left with 4 would fail the replay, as `sim_006_a_command_the_program_finds_invalid_fails_the_replay` shows) | Passed |
| `ledgerd init` | `crates/ledgerd/tests/init.rs`: once, and the second refused; an unknown time zone; missing, blank or unknown words; the owner's settings only; `serve` points to `init` | 5 passed |
| The replay | `crates/ledger-sim/tests/replay.rs` against `fixtures/fake-tql.sh`, which records its calls: decimals; the design's own example as the first command; the setup first; party lines and mixed movements refused; a differing balance, an extra balance, an invalid step, a refusal where the key records, a planted refusal by the wrong rule, a missing program | 12 passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p tql -p ledger-sim
scripts/capped cargo test -p ledgerd --test first_day -- --nocapture
scripts/capped cargo test -p ledgerd --test init
scripts/capped cargo test -p ledger-sim --test replay
verification/M1/T8-first-day-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8-init.red.log` (28 Nov, 07:35 UTC) | The tests of `init` before the code: all five fail, there is no `init` |
| `evidence/T8-replay.red.log` (28 Nov, 07:56 UTC) | The tests of the replay before the code: they do not compile, there is no replay |
| `evidence/T8-init.green.log`, `evidence/T8-replay.green.log` (28 Nov, 08:56 UTC) | 5 and 12 pass |
| `evidence/T8-first-day.green.log` (28 Nov, 08:56 UTC) | W1-001 and the two-day run pass; the replay's reports are printed in the log: PASSED, and FAILED after the sale by hand |
| `evidence/T8-check.green.log` | The whole check: 178 Rust tests (W1-001 among them), the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

W1-001 has no red run of its own: it was written after the replay and `init` existed, and passed at its first run. That
it can fail is shown inside the test (the sale by hand) and by the breaks below.

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T8-first-day-mutation.red.log` (28 Nov, 08:57 UTC) | Twelve breaks, twelve caught, each built into `tql` and `ledger-sim` before the tests and W1-001 run: `init` taking an unknown time zone, creating a second business, creating no owner, taking a blank name; the replay passing an invalid step, a refusal where the key records, a refusal by any rule, a differing balance, a balance only in the record, a zero counted as a balance, a party line written without its party, a mixed movement posted as quantities |

## What self-verification found

- **A gap in the design.** No way to create the business without SQL. `ledgerd init` closes it, and the design says so.
- **A red run for the wrong reason.** The first capture of the `init` tests failed because the test itself did not
  compile (`sqlx` 0.9 wants a query string that lives for the whole program). That is not the red the rules ask for:
  it was deleted with its manifest lines, the test fixed, and the red captured again, failing for the right reason.
- **Two cases no test sent.** The first run of the breaks caught 10 of 12: no test expected a refusal, so a refusal by
  any rule passed; and no test gave a movement of quantities and money together. Two tests were added first, the first
  of them on day 2's planted oversell. Second run: 12 of 12.
- **The simulator and the service agree on a refusal.** Day 2 was then run through the real service as well: the
  kernel refuses the planted oversell with the same rule id the answer key gives, written independently in each.

## Not covered

- Days with a line kept under a party (from day 3 of `shop-tiny`): parties come in M2. The replay says so and stops,
  never skips.
- The full 28 days, and `office-tiny`: they need parties and the commands of later milestones.
- Units of organisation: M2.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T8-init.red.png`, `evidence/T8-init.green.png` | `init`'s tests failing, then passing |
| `evidence/T8-replay.red.png`, `evidence/T8-replay.green.png` | The replay's tests failing to compile, then passing |
| `evidence/T8-first-day.green.png` | W1-001 and the two-day run, with the replay's reports |
| `evidence/T8-first-day-mutation.red.png` | The twelve breaks, each caught by name |
| `evidence/T8-check.green.png` | The whole check, all passed |
