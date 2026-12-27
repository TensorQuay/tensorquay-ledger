# Verification report: M8: two years of a busy shop, a day at a time

| | |
|---|---|
| Milestone | M8 |
| Task | T10a, third part: `shop-busy` and `ledger-sim run-world` (design, section 3.4) |
| Cases | SIM-024, SIM-032 to SIM-034 (`crates/ledgerd/tests/busy_world.rs`), and the world's own (`shop_busy.rs`, `run_world.rs`) |
| Date | 27 December 2026 |
| Base | `e523b82` (main) |
| Verdict | **Done.** Red first, every break caught, the practice shop runs, the whole check passes. The two years themselves are still to run: see below |

## What it is

The other worlds are made whole and kept, which years of a busy shop don't allow. This one is **made, sent, compared and forgotten a day at a time.** At each day's end:

- **every balance,** each variant at each place and each money account, against books the world keeps by itself: its own average cost, its own tax;
- **what the day moved,** each money account and each variant, in and out apart, by the reports' own question. A sum that is right at the end and was booked on another day is found on the evening of its day; a sale booked twice and taken back nets to nothing, and is found too.

And when the days are done, the money of every day once more: what was booked later on a day gone by.

The first day that differs ends the run and names what differs, with both amounts. A run that was stopped is gone on with: the days before are made again and not sent, and a command sent twice has its key.

One place, styles in ten sizes, one style in five popular; a delivery for each style that runs low; sales with GST in them, in cash, by card and by PayNow; one refund for fifty sales; every thirtieth day a pair that isn't there.

## The two years

**Still to run.** The first run of the full size, 20,000 variants and 500 sales a day, was ended by hand after 130 days and 65,000 sales. Until then every balance agreed on every evening, and so did what each day moved. It was ended because of what it had found: the reports' question for one day took five seconds by then and grew with each day (next section). It runs again whole when that is mended.

The small shop of the cases (200 variants, 40 sales a day) agrees over 31 days in every run of the tests.

## What it found in the ledger, before it ran whole

- **A report of one day read every entry since the beginning:** 0.4 seconds after ten days, 5 after 130; at about 250 days it would have failed at the ten seconds a statement may take. Mended next, in a change of its own.
- The jobs that watch the stock fell 61,000 events behind (`feed-reads-on`), and never read a sale (`low-on-sales`): both mended.
- **A delivery takes no earlier day:** `stock.receive` has no `effective_at`. One of 31 January that is entered on 1 February stands in February. Not mended here. The world books its deliveries undated and compares them in the balances alone.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/run-world.red.log` | the four cases fail on main's simulator, which knows no `run-world` |
| Green | `evidence/run-world.green.log` | the simulator's tests, the four cases, the older worlds and the load client: 202 pass, none fails |
| Breaks | `evidence/run-world-breaks.red.log` | 16 of 16 caught |
| The whole check | `evidence/run-world-workspace.green.log` | `check: all passed`: 2,136 tests pass, none fails, 5 are ignored; 3,224 break anchors, each on one line |

**What the first versions didn't see.** Three breaks went unnoticed in their first series: nothing tested whether a wrong answer to one command is seen, as every command of the cases was answered rightly, nor whether a list cut short is. And a second reader found that a run with nothing left to do said "730 days, no problem" without a question to the service, and that goods were compared in their balances alone. A finished run compares its last day again now, and the goods are asked by day.

## Not done

- **The event that made a figure differ** is not looked for: the day, the account and both amounts are named.
- **Papers, holds, tasks, warnings and the figures of an answer** are not looked at; no sale names a customer; every line has one tax code.
- Goods are asked on the evening of their day, not once more at the end.
- One place, one currency, no counts and no exchanges: `shop-small` and `shop-branches` have those.
- The database of the measurement does not wait for the disk at each sale, as a shop's does.

## Run it again

```
cargo test -p ledger-sim && cargo test -p ledgerd --test busy_world
LEDGER_CREDENTIAL=... ledger-sim run-world --url <a business with the stock and sales packs> --days 730 --state <file>
verification/M8/run-world-mutations.sh     # exits 1 when every break is caught
```
