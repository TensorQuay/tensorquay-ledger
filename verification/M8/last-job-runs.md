# Verification report: M8: the status keeps last night's result

| | |
|---|---|
| Milestone | M8 |
| Task | what `tql status` says of the jobs, and what becomes of their old runs |
| Cases | OPS-012 (`crates/ledgerd/tests/operations.rs`), OPS-013 (`crates/ledgerd/tests/old_runs.rs`) |
| Date | 26 December 2026 |
| Base | `1aad648` (main) |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

`tql status` shows the last run of each job, and took it out of the newest hundred runs of all jobs. In a shop with the stock pack four jobs run every
fifteen seconds and each run was kept: eight new rows in half a minute, tried on a practice shop. After about six minutes the night's `reconcile` was gone from the
status, **also when it had failed.** The last look at the audit chain was right, as it is read from its event; so were the tasks the night opens. The test there was
asked straight after the run. And nothing deleted a run: about 23,000 rows a day.

Two more things could be misread: a job cut off by a power cut stood there as `running` until it began again, and a night that went by without its run showed the
result of the night before.

## What was changed (core migration 0087)

- **Every job the service knows is in the status, with its last run,** asked for by itself. `never` where there is none.
- **`cut off`** where a run began and nobody runs it any more: whoever runs a job holds its lock, and the status looks for it. **`missed`** where a night is over and its
  job did not run, with the hour it was due. When a night is due stands in one place, which the service's own timer asks too.
- **How the run before it ended** stands beside `running`, `cut off` and `missed`, so that nothing hides a failure.
- **Old runs of the frequent jobs go:** those that did nothing after 30 days, those that failed after a year, in parts of 20,000, for at most a minute a night. A shop that
  is upgraded late has more than one statement could delete in its time. What did something stays, every nightly run, and the last of each job.
- **A clean-up that fails is said beside the files' answer** and doesn't fail the job; and it runs also when a file can't be ended.

By hand on a practice shop: 700,000 old runs in 36 parts, 3.8 s, the longest part 0.13 s.

## What it must do

| Promise | Tests |
|---|---|
| a night that failed is there after a thousand other runs, with why; one that was cut off too | `the_status_keeps_the_last_run_of_every_job` |
| a job that runs is told from one that was cut off | `a_job_that_runs_is_told_from_one_that_was_cut_off` |
| a job that never ran, and a night that did not happen | `a_night_that_did_not_happen_is_told` |
| what may go goes, and nothing else | `empty_runs_go_after_thirty_days` |
| part by part, the rest the next night; an error fails nothing else | `old_runs_go_part_by_part` |
| in a whole shop: a difference found at night is still said in the morning | the end-to-end run, one check more |

## Not done

- **Nobody is told by it:** whoever doesn't look doesn't see it. The watch that does is a change of its own.
- **A job of a module this version is built without:** the service doesn't know it, so it is not in the status, and its old runs stay.
- **No install was made with this build.** 536 checks in a practice shop, where they ran; 571 on an install, counted and not yet seen.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/last-job-runs.red.log` | on main's sources the four new tests of OPS-012 fail, and OPS-005 with its new step. OPS-013 needs the new setting and is not in it: its proof are the breaks |
| Green | `evidence/last-job-runs.green.log` | they pass, with the other tests of the jobs and the night; every test of the workspace is in the whole check |
| The shop | `evidence/last-job-runs-shop.green.log` | the end-to-end run in a practice shop: 536 of 536 |
| Breaks | `evidence/last-job-runs-breaks.red.log` | 14 of 14 caught |
| Older breaks | `evidence/last-job-runs-older-1.red.log`, `-2` | the status without its jobs, and two of the night's hour, aimed at the new code: caught again |
| The whole check | `evidence/last-job-runs-workspace.green.log` | `check: all passed`, on main: 1,882 tests pass, none fails, 5 are ignored; 2,755 break anchors, each on one line |

## Run it again

```
cargo test -p ledgerd --test operations --test old_runs
verification/M8/last-job-runs-mutations.sh        # exits 1 when every break is caught
```
