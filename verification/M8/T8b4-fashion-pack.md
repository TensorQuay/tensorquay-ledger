# Verification report: M8, T8b-4: the exchange settings and the fashion pack

| | |
|---|---|
| Milestone | M8 |
| Task | T8b-4: an exchange's window and same-item checks, dated settings read by the sales module; the fashion pack (design `docs/design/m8-shop-track.md`, sections 25.2.2 to 25.2.4) |
| Cases | FSH-001, FSH-002, FSH-003, FSH-004, FSH-006, FSH-007, FSH-008, and the tests below |
| Date | 21 December 2026 |
| Base | `b3f04d5` (main, task 8b-3 merged) |
| Verdict | **Done.** Every promise of sections 25.2.2 and 25.2.3 has a test that passes. Each was red first but two that keep what 5c built (no check while unset), which pass before the code by design. The break series caught 13 of 13. Section 25 is corrected in place. The whole check passes |

## What it is

An exchange has two checks, each a dated setting the sales module reads on the exchange's own day and whose meaning it
owns: `sales.exchange_window_days` (more days than it after the sale's day is refused, `exchange.window`) and
`sales.exchange_same_item` (every new line the item of a line given back, else `exchange.another-item`, "Record a
refund and a sale."). Both are checked before the kernel is called, so a refusal writes nothing and takes no number.
Unset, or defined by no pack, is no check. The fashion pack, `packs/trade/fashion-retail-1.0.toml`, defines both (14
days, a closed list of 7 to 30, and true, each from a date), its item and variant fields, measures, business measures
and starter reports.

## What was changed

- **The sales module's migration 0006** (`0006_exchange_settings.sql`): `mod_sales.exchange` again, 0004's with, before
  the kernel's call, the exchange's day (its moment in the business's zone, else today), the sale named by `of` (its row
  locked by `kernel.refund_of_named`, as the kernel then locks it again) and its day, the window read on the
  exchange's day, and the same item: each return's item looked up on the sale's lines (by `line`, else by SKU), every
  new line's item one of them.
- **The module** (`src/lib.rs`): `exchange.record`'s summary names the two settings; version 6
  (`tests/registry_version.rs`).
- **The fashion pack** (`packs/trade/fashion-retail-1.0.toml`), kind `trade`, requiring `stock`, `sales` and
  `customers` (1.x): item `category`, `season`, `collection`, variant `size`, `colour`; the two settings; the measures
  `units_sold`, `units_received_in`, `sold_4w` (trailing 28 days); the business measures `units_received`,
  `sell_through`, `weekly_sales_4w`, `weeks_of_cover`; the reports `sell-through-by-season`, `sell-through-by-size`
  and `units-sold-by-size`.
- **Section 25** corrected in place (below) and given its "As built" lines.

## What it must do

| Promise | Tests |
|---|---|
| not defined, or defined and never set: an exchange 60 days after its sale taken, as 5c | `fashion.rs`: `no_window_unless_set` |
| the window read on the exchange's day: dated before the value's day, taken; on it, refused | `the_window_read_on_the_exchange_s_day` |
| the same item `false` or not defined: a shoe for a bag taken | `another_item_unless_set` |
| a refusal takes no number, and comes before the kernel's own (a wrong payment too) | `a_refusal_takes_no_number` |
| FSH-001: 14 days taken (sold at 00:30, the business's day, not UTC's), 15 refused with the sale, its day, 15 and 14, nothing written | `fsh_001_an_exchange_after_the_window` |
| FSH-002: a shoe for a bag refused, every new line counted; then a refund and a sale | `fsh_002_an_exchange_for_another_item` |
| FSH-003: 60.00 → 65.00: cash +5.00, GST R- +4.95, S- −5.37, net −0.42 | `fsh_003_an_exchange_to_a_dearer_size` |
| FSH-004: 65.00 → 60.00 by card: card clearing −5.00, GST net +0.42 | `fsh_004_an_exchange_to_a_cheaper_size` |
| FSH-006: removal refused while 3 items hold a season; none: removed with its settings, measures and reports | `fsh_006_the_pack_removed_while_items_hold_a_season` |
| FSH-007: the world's nine days with and without the pack: every entry line equal, the exchange taken in both | `sales_service.rs`: `fsh_007_the_world_with_and_without_the_pack` |
| FSH-008: 30 from a day: 15 days taken from it; an exchange dated before it, recorded after, refused at 14 | `fsh_008_the_window_30_from_1_march` |
| the window's bounds: 6 and 45 invalid, naming the list; 30 taken | `the_window_s_bounds` |
| the pack's measures by season, the empty notes, the starter reports run | `the_pack_s_measures_answer` |
| every object the pack's, the defaults 14 and true from a date; removal refused while the window is set; `requires` without `sales` refused at the plan | `the_pack_installs_and_goes` |
| the rest unchanged | `ledgerd`'s refunds (35), purchases (22), sales service (8), modules (4), migrate (3), serve (19), and the whole check |

The cases' days are counted back from today: a value set from a day can never be set before today (`setting.set`),
so FSH-008's "30 from 1 March, set on 28 February" is "30 from today", and its exchanges are dated today and
yesterday, their sales 15 and 26 days before.

## Run it again

```
scripts/verify M8 T8b4-fashion green -- scripts/capped cargo test -p ledgerd --test fashion --no-fail-fast
scripts/verify M8 T8b4-world green -- scripts/capped cargo test -p ledgerd --test sales_service fsh_007 --no-fail-fast
scripts/verify M8 T8b4-registry green -- scripts/capped cargo test -p ledger-mod-sales --test registry_version --no-fail-fast
scripts/verify M8 T8b4-neighbours green -- scripts/capped cargo test -p ledgerd --test refunds --test purchases --test sales_service --test modules --test migrate --test serve --no-fail-fast
verification/M8/T8b4-fashion-pack-mutations.sh
scripts/verify M8 T8b4-workspace green -- scripts/check
```

Every build and run used `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0`. The service tests run the built `tql` and
`ledger-sim`: build them first (`cargo build -p tql -p ledger-sim`).

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red, fashion | `evidence/T8b4-fashion.red.log` | before any code: the 11 tests of 8b-4's checks and pack fail (no pack file; no window refusal; the kernel's `exchange.payments` where `exchange.window` is due); the 10 of 8b-3 and the 2 "unless set" pass |
| Red, world | `evidence/T8b4-world.red.log` | FSH-007 fails: no fashion pack to install |
| Green, fashion | `evidence/T8b4-fashion.green.log` | the 23 fashion tests pass: 8b-3's 10 and 8b-4's 13 |
| Green, world | `evidence/T8b4-world.green.log` | FSH-007 passes |
| Green, registry | `evidence/T8b4-registry.green.log` | the sales module's version 6, its digest |
| Green, neighbours | `evidence/T8b4-neighbours.green.log` | `ledgerd`'s refunds (35), purchases (22), sales service (8, FSH-007 among them), modules (4), migrate (3), serve (19) |
| The whole check | `evidence/T8b4-workspace.green.log` | `scripts/check`, run with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0`: all passed; the test services, format, lint, the fault points, the tests (1559), the modules alone, the crate graph, licences, the guard tests (74), the tool tests (71), break anchors (2106), secrets, the evidence audit |

**The green runs took tries.** The whole check's first try failed at the format: an assertion edited after the
code was not formatted (`cargo fmt --all`, layout only); the fashion green was run again on the formatted file.

**Tests changed after the red run:** `fsh_006_the_pack_removed_while_items_hold_a_season` and
`the_pack_installs_and_goes` asked for the removal's words as section 25 wrote them ("field item.season: ...",
`setting.in-use`); the plan writes "field [item.season]: it holds values in 3 items" and "setting
[sales.exchange_window_days]: the business has set its own value". The tests ask for those; section 25 is corrected.

## Breaks

`verification/M8/T8b4-fashion-pack-mutations.sh`, run by `scripts/verify`
(`evidence/T8b4-fashion-pack-mutations.red.log`): 13 of 13.

| Break | Tests that fail |
|---|---|
| the window read on today, not the exchange's day | 2 (`fsh_008_the_window_30_from_1_march`, `the_window_read_on_the_exchange_s_day`) |
| the sale's day taken as the exchange's | 4 |
| the window >=: the 14th day refused | 1 (`fsh_001_an_exchange_after_the_window`) |
| the days counted in UTC | 1 (`fsh_001_an_exchange_after_the_window`) |
| unset read as 0 days | 3 |
| the same item unset read as true | 1 (`another_item_unless_set`) |
| the same-item check any for all | 1 (`fsh_002_an_exchange_for_another_item`) |
| a return's item taken as its SKU | 5 |
| the checks after the kernel's call | 1 (`a_refusal_takes_no_number`) |
| the pack's default not 14 | 3 |
| the window's list wider than 7 to 30 | 2 (`the_pack_installs_and_goes`, `the_window_s_bounds`) |
| units_received's sign dropped | 1 (`the_pack_s_measures_answer`) |
| weeks of cover over one week's sales, not four | 1 (`the_pack_s_measures_answer`) |

The tests pass again on the restored code. Each break's anchor is one line, found on exactly one line.

**The series took two runs.** The first caught 12 of 13: its break "unset read as 0 days" changed only the guard,
and the comparison still read the unset window as nothing, so no exchange was refused. The break was rewritten to
read an unset window as 0 days in the comparison itself, and the whole series run again: that run is the evidence.

**Not tested:** the lock order (the sale's row locked by the module, then again by the kernel in the same transaction:
no test sees a second lock by the same transaction); `sold_4w`'s 28 days and sell-through's `on_hand_start` (the tests
receive and sell in one day; the measures' windows are 8b-1's, tested there).

**Earlier tasks' breaks:** none was anchored on 0004's `mod_sales.exchange`, which 0006 replaces (T5a and T5c break
`mod_sales.record` and `mod_sales.not_future`, which 0006 still uses as they are). The anchor check finds all
2106 anchors on exactly one line.

## Found on the way

1. **A saved report that reads `on_hand_start` needs a period with a first day.** Section 25.2.3 gave the sell-through
   reports none; the installer refused them. They save `2000-01-01..`, as the stock pack's `stock-on-hand` does
   (question 1 to the lead, answered: as done, the relative period listed in 25.7).
2. **The removal's words** are the plan's, with the object in brackets; section 25 is corrected.

## Deviations from sections 25.2.2 and 25.2.3

1. The sell-through reports' saved period, as above.
2. The removal's words, as above (corrected in place).

## Changed after review: the tests pass at any hour

The lead's whole check, run at 00:18 (+08), failed three fashion tests (`a_refusal_takes_no_number`,
`another_item_unless_set`, `fsh_002_an_exchange_for_another_item`): they dated today's sales at 10:00 (+08), which is
in the future, and refused as such, from 00:00 to 10:00. The runs above were in the evening.

- `fashion.rs`: a sale of today is recorded now, with no `effective_at` (`moment`); a past day's stays at 10:00, and an
  exchange is dated only on a past day (else now). Now is never in the future and always today, and it keeps the
  order the tests need (a sale before its exchange). A past day keeps a fixed hour because FSH-001 depends on it: its
  sale at 00:30 and its exchange at 10:00 the day before today are days apart in the business's zone and one more in
  UTC.
- `refunds.rs`, `sim_011_a_back_dated_sale` (task 5c): today's sale by staff was dated `{today}T00:30:00+08:00`, in the
  future from 00:00 to 00:30; it is dated this moment, read from the database, and the test asserts it is today.

**The sweep:** every moment the tests build from a day (`grep` for `T<hh>:<mm>` after a variable day, in every crate's
tests). The others cannot fail by the hour: a past day (`{yesterday}T15:00`, `{yesterday}T07:00`); a fixed date in the
past; a journal posting or a document made directly, which may be dated in the future (`measure_windows.rs`,
`pack_business_measures.rs`, `expression_rules.rs`, `pack_sections.rs`, `dated_postings.rs`); or a moment meant to be in
the future (`customers.rs`: tomorrow's 08:00, `consent.at-future`). The shop world, replayed by `sales_service.rs` and
`purchases.rs`, dates no command today at a fixed hour: they passed at 00:24.

| Run | Evidence | What it shows |
|---|---|---|
| Red, clock | `evidence/T8b4-clock.red.log` | at 00:21 (+08): the three tests fail, `effective_at ... is in the future` |
| Green, clock | `evidence/T8b4-clock.green.log` | at 00:24: the 23 fashion tests pass |
| Green, refunds | `evidence/T8b4-clock-refunds.green.log` | at 00:25: the 35 refund tests pass |
| The whole check | `evidence/T8b4-clock-workspace.green.log` | from 00:26 to 00:33 (+08), `scripts/check` lean: all passed; the tests (1559), the guard tests (74), the tool tests (71), break anchors (2106), secrets, the evidence audit |

## Not done

- **A relative saved period** for saved reports (this season, this month, the last 30 days), so a sell-through report
  needs no period when run: a core change, listed in section 25.7.

## Open

None for 8b-4.
