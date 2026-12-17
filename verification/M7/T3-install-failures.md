# Verification report: M7, task 3: an install that does not go straight through

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T3 of `docs/design/m7-shared-services.md` ("Task 3 in detail") |
| Cases | PCK-015 to PCK-018 (`docs/design/test-cases/phase-1-first-shop.md`, section 3) |
| Date | 6 December 2026 |
| Verdict | **Verified.** An install stopped part-way leaves the pack Installing, and the same install run again finishes it, making nothing twice. Two installs of one file at once make each object once. An install refused part-way stops and says where. The business's own rules do not judge the installer; the pack layers' do. The task found and closed two gaps of earlier milestones, and one of the check itself |

## What was built

- **The installer's stop, for tests:** `LEDGER_FAULT_POINT=pack.after-step:<n>` aborts `ledgerd pack` right after the
  nth step is recorded, in a build with the feature `fault-points` only.
- **The key, looked for again under the write lock** (`ledger-gate`): a request of the same key that committed while
  this one waited is answered as recorded, before the handler can object to what it made.
- **The business's own rules do not judge the installer.** The rules of the module, country and trade layers do.
- **Migration 0038:** a missing key or value of a rate row is a misfit.
- **`scripts/check` runs every test that needs the fault points.**

## What it must do

| Case | Test | Result |
|---|---|---|
| PCK-015: stopped after its third object: 3 objects, the pack Installing in `pack list` and in `status get`. Another file of the same code and version is refused, naming the digest that is installing. The same install again: 8 made, 3 already there, Installed; 13 events in all; the chain verifies | `pck_015_an_install_interrupted_is_finished_by_running_it_again` (with `fault-points`) | Passed |
| PCK-016: two installs of one file at the same moment: both end well; each object made once, by one or the other; 11 objects, 13 events, one pack Installed | `pck_016_two_installs_of_one_file_at_once_make_each_object_once` (six runs in a row) | Passed |
| PCK-017: a row that does not fit its own table: exit 4 at that row, named; "left installing"; 2 objects. The same install again stops at the same step and writes nothing more | `pck_017_an_install_refused_part_way_stops_and_says_where` | Passed |
| PCK-018: a business rule holds the owner's `account.add` (exit 3); the pack installs all the same. A country rule that refuses new accounts stops a pack's preview, named; nothing written | `pck_018_the_business_s_own_rules_do_not_judge_the_installer` | Passed |
| Two requests of one key at once, for a command whose handler would object to the second: one done, one its replay, 40 pairs | `two_of_one_key_at_once_are_one_done_and_its_replay_whatever_the_command` | Passed |
| A rate row with another name for a key, or for a value: refused, naming what is missing; nothing stored | `a_rate_row_gives_the_keys_and_values_its_table_names` | Passed |
| The killed job worker of M6 (JOB-004), now in the check | `job_004_a_killed_worker_s_job_is_run_by_another_once` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test packs
scripts/capped cargo test -p ledgerd --features fault-points --test packs_interrupted --test jobs
scripts/capped cargo test -p ledger-gate --test keys_at_once --test calculations
CARGO_INCREMENTAL=0 timeout 5400 verification/M7/T3-install-failures-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T3-install-failures.red.log` | Before the code: the installer has no stop; the second of two installs at once is refused ("is installing"); a business rule holds the installer; the misfitting row is installed |
| `evidence/T3-gate-gaps.red.log` | The two gaps at the gate: the second of a pair gets "the code is already used"; the misfitting row is stored |
| `evidence/T3-install-failures.green.log` | After: the packs, the interrupted install, the killed job worker, the gate's two tests |
| `evidence/T3-install-failures-mutations.red.log` | Seven breaks, seven caught |

## The tests were tested

Seven breaks in `T3-install-failures-mutations.sh`, each caught:
- the key is not looked for again under the write lock;
- the business's own rules judge the installer;
- a rule of a pack's layer does not judge the installer;
- a missing key or value fits;
- a refusal part-way does not say where;
- the installer's stop comes a step early;
- another file is taken for the install under way.

## What self-verification found

- **Two requests of one key at once could end in an error** (a gap since M1, narrowed in M6). The key was looked for
  before the business's write lock was held. M6's task 3 answered the second with the replay when the kernel's last
  check refused its event. A command whose own handler objects first ("the code is already used", "the pack is
  installing") never reached that check. A double-sent `account.add` could be refused. The key is now looked for again
  once the lock is held. Found by two installs at once.
- **A rate row with another name for one of its keys was stored, its key empty** (a gap of M5). `control.misfit`
  compared a missing value with SQL's null, which is neither true nor false, and answered "it fits". Found by the
  test pack meant to be refused part-way, which installed.
- **The check did not run one of its own tests** (a gap of M6). The killed job worker's test needs the fault points;
  the check ran two test files with that feature and not this third. It had run by hand and in its break script
  only. The check now runs every such test.
- **Two new lines repeated the text of earlier breaks** (`if !may {`, an indented `ErrorCode::Refused`). The anchor
  check named both; the new code is written otherwise.

## Not covered

- **Taking an install back** (`pack remove`) is task 4; PCK-017's second half moved there.
- **Two requests of one key at once where the first is refused by a rule:** the kept refusal answers a later repeat
  (M6, task 6); a twin at the same moment may be judged afresh. Both are refused either way.
