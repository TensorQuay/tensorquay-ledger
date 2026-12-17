# Verification report: M6, task 8: the budgets, measured

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T8 of `docs/design/m6-foundation-exit.md` ("Task 8 in detail"; section 10.4) |
| Cases | OPS-002 |
| Date | 5 December 2026 |
| Verdict | **Verified. Every budget is met, on a capped machine, with a busy shop of 20,000 variants and a year of its sales.** The first run missed two budgets and found what grew with the shop. That was fixed in task 8a and measured again |

## The machine

- **The shared development machine:** a 24-core Intel Core Ultra 7 270K Plus with 62 GB, capped to stand in for a small
  shop's machine.
- **PostgreSQL 18:** a new container from the pinned image, **2 CPUs and 2 GB**, durable writes (fsync on).
- **`ledgerd`:** a release build, in a systemd scope of **2 CPUs and 1 GB**.
- **The load generator** (`ledger-sim bench`) speaks HTTP to the service from outside both caps.
- **The figures are indicative, not a benchmark of the hardware.**

## The figures (`evidence/T8-budgets.json`, 5 December, 22:05 to 22:22)

| Budget | Target | First run | After task 8a | |
|---|---|---|---|---|
| A command, 95th percentile (5,000 sales one after another) | under 300 ms | 193 ms | **13.8 ms** (median 6.5, 99th 18.9) | Met |
| Commands a second (16 clients, 60 s) | at least 50 | 12 | **193** (95th percentile under load 132 ms) | Met |
| A read as of a date, 95th percentile (1,000 parties as of random days, and 1,000 balances) | under 200 ms | 11 ms | **7.0 ms** (balances 3.4 ms) | Met |
| A year's chain verified | under 2 minutes | refused by the statement limit at 8,161 events | **0.89 s for 209,366 events** (11 parts) | Met |
| The service's memory, peak | under 300 MB | 192 MB | **12 MB** | Met |
| The database for a year (estimate) | 0.5 to 1 GB | | **664 MB** for 209,366 events | Within the estimate |

**After a year of the busy shop** (209,366 events, filled in 15 minutes by 16 clients):
- a sale's 95th percentile is **13.1 ms**;
- a read as of a date is **6.5 ms**.

Neither grew with the record.

Nothing was refused and nothing failed in any step. The set-up of the busy shop (2,405 commands: accounts, 2,000 items
of ten variants, 200 customers, 200 receipts of stock) took 31 s (113 s before task 8a).

## What limits it now

- **One business has one writer at a time** (task 3). So 193 commands a second is the rate of one writer on two capped
  CPUs, and more clients do not raise it. A busy shop's 500 sales a day is a few minutes of that rate.
- **Every command is a durable transaction** with its event hashed into the chain. The commit's flush to disk is part
  of every command's time.

## What was built

- **`ledger-sim bench`:** the load generator, over plain TCP from the standard library (the simulator gains no
  dependency). Steps: `setup`, `latency`, `throughput`, `reads`. Each prints one JSON object of what it measured,
  counting refusals and failures apart from what was recorded.
- **`scripts/bench`:** the whole run on a capped machine, and with `--year` a year of sales and its verification.
  - `--profile` keeps the database's per-statement and per-function costs and prints the costliest (how task 8a's
    causes were found);
  - `--keep` keeps the database server for a look at the plans.

## What it must do

| Case | Test | Result |
|---|---|---|
| The busy shop's set-up names every variant once, ten to an item, each stocked by journals that balance, within the body limit; no key repeats | `the_busy_shop_s_set_up_names_every_variant_and_stocks_it` | Passed |
| Sales balance, alternate goods and money, and their keys never repeat within a run or across runs | `sales_balance_their_keys_never_repeat_and_they_alternate_goods_and_money` | Passed |
| Percentiles by nearest rank, on known samples | `percentiles_are_by_nearest_rank` | Passed |
| Through the real service on a tiny shop: sales before the set-up are counted as refused or failed; after it, every figure is named, nothing refused or failed | `the_load_generator_measures_a_tiny_shop_with_nothing_refused` | Passed |
| The budgets on a capped machine | `scripts/bench --year`, `evidence/T8-budgets.log` | Met (above) |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-sim --test bench
scripts/capped cargo test -p ledgerd --test bench_tiny
scripts/bench --year        # about 20 minutes; writes evidence/T8-budgets.json
CARGO_INCREMENTAL=0 timeout 3500 verification/M6/T8-budgets-mutations.sh
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8-budgets.red.log` | Before the code: the generator's tests do not build (no `ledger_sim::bench`) |
| `evidence/T8-budgets.green.log` | After: the generator's tests and the tiny shop through the real service |
| `evidence/T8-budgets.json`, `evidence/T8-budgets.log` | The capped run with a year, after task 8a |
| `evidence/T8-budgets-mutations.red.log` | Five breaks, five caught |

## The tests were tested

Five breaks in `T8-budgets-mutations.sh`, each caught:
- a percentile is read one rank too high;
- a sale's money does not balance;
- two runs send the same keys;
- the floor is not stocked;
- a refused or failed sale is counted as recorded.

## What self-verification found

- **The first capped run missed two budgets**, and its profile found that a sale's work grew with the shop: task 8a
  (`T8a-hot-path.md`).
- **A refused sale would have been counted as recorded:** the tiny shop's test recorded nothing refused, so a break that
  counted every answer as success went unseen. It now sends sales before the set-up, which must all be counted as
  refused or failed.

## Not covered

- **The machine is one, capped.** A real shop's machine (its disk most of all) gives other figures; the pilot (M8)
  measures one.
- **The shop's other movements** (transfers, receipts during the year, returns) are not in the load. Its sales are the
  most frequent commands and its heaviest.
