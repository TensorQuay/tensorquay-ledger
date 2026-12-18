# Verification report: M8: the worked example pack, an online seller's

| | |
|---|---|
| Milestone | M8 |
| Task | The worked example of `docs/PACKS.md`: a small trade pack written the way an outside contributor would write one, with its cases first |
| Cases | ONL-001 to ONL-008 (`docs/design/test-cases/phase-1-first-shop.md`, section 20) |
| Date | 18 December 2026 |
| Verdict | Passed. Red: the eight tests fail with no pack; green: 8 of 8 pass; 6 breaks of 6 caught |

## What the pack is

`packs/trade/online-seller-1.0.toml`, a `trade` pack for a small shop that sells online. It brings:

| Entry | What it makes |
|---|---|
| `[[roles]]` `part-time-helper` | A role for a person who helps in the shop |
| `[[permissions]]` | The helper may read the customers (`read:record.list`), and nothing else: no journals |
| `[[fields]]` `party.channel` | Where a customer buys: `website`, `marketplace`, `social` or `stall` |
| `[[rules]]` `online-seller.journal.limit` | A journal over S$2,000.00 waits for the owner's approval |
| `[[reports]]` `takings-by-channel` | Money taken in, by the customer's channel |

The pack adds no accounts: the shop's own accounts are its business, made by the shop (the tests make `CASH` and
`SALES`).

## What writing it found

Writing the example as a contributor would found two things, both now in the guide:

1. **A fault in the installer**, fixed in its own pull request first (`verification/M8/PCK-report-own-field.md`, case
   PCK-023): a pack could not save a report grouped by a field the same pack adds. ONL-005 needs that fix.
2. **A gap in the guide.** Removing a pack is refused while a role it made is granted (the M7 design, migration 0039),
   as it is while a field holds values. `docs/PACKS.md` said only "while anything uses what the pack made"; the
   first form of ONL-007 granted the role and expected removal to go through. The guide now names the four uses
   that refuse a removal (an account with entry lines, a field that holds values, a role that is granted, a
   calculation with values posted), and that saved reports and measures retire with the pack. ONL-007 and ONL-008
   were rewritten to match; no code changed.

## Tests

`crates/ledgerd/tests/pack_online_seller.rs`, one test per case, each through `ledgerd pack` and `tql` as a shop
would use them, on a fresh database:

| Case | Test | What it shows |
|---|---|---|
| ONL-001 | `onl_001_the_pack_previews_installs_and_installs_again_changing_nothing` | The dry run writes nothing; the install makes each object; the same install again writes nothing |
| ONL-002 | `onl_002_a_customer_s_sales_channel_is_one_of_the_list` | `marketplace` is kept; `fax` is refused, naming the allowed values |
| ONL-003 | `onl_003_a_journal_over_two_thousand_dollars_waits_for_the_owner` | S$2,000.00 posts (exit 0); S$2,000.01 waits (exit 3), naming the rule |
| ONL-004 | `onl_004_the_business_s_own_rule_cannot_loosen_the_trade_s` | The shop's own looser rule (over S$10,000.00) leaves S$2,500.00 waiting; a shop rule under the pack's code is refused (exit 5, "trade layer") |
| ONL-005 | `onl_005_takings_by_channel` | Four customers on four channels, cash sales to each: one row per channel, equal to the answer key |
| ONL-006 | `onl_006_a_part_time_helper_reads_customers_and_posts_nothing` | A person with only the helper role reads the customers, and is refused a journal (exit 5, `forbidden`) |
| ONL-007 | `onl_007_removal_retires_what_the_pack_made_and_keeps_the_role` | Removal retires 4 (rule, field, permission, report) and keeps 1 (the role): S$2,500.00 posts, the channel and the report are refused, the role can still be given and gives nothing |
| ONL-008 | `onl_008_removal_is_refused_while_the_pack_s_field_and_role_are_used` | With a customer's channel set and the role granted, removal is refused (exit 4) naming both; nothing is written and the rule still holds |

## Red and green

| Run | Result | Log |
|---|---|---|
| Red: the eight tests, written before the pack (the pack file is not there) | 8 of 8 fail: the pack file cannot be read | `evidence/ONL-online-seller.red.log` |
| Green: the eight tests, with the pack | 8 of 8 pass | `evidence/ONL-online-seller.green.log` |

## Breaks

`verification/M8/ONL-online-seller-mutations.sh` breaks the pack file itself, each the way a contributor could get it
wrong, and runs the eight tests: **6 of 6 caught** (run time in the log).

| Break | Caught by |
|---|---|
| the helper's permission reads the accounts, not the customers | ONL-006 |
| the role is made for agents, not people | ONL-006, ONL-007, ONL-008 |
| a channel the shop sells through is left out | ONL-005 |
| the limit holds S$2,000.00 itself (`>=` for `>`) | ONL-003 |
| the rule watches customers, not journals | all eight: the pack no longer installs (ONL-001 installs only) |
| the report adds both sides of each sale (`amount_total` for `amount_in`) | ONL-005 |

Log: `evidence/ONL-online-seller-mutations.log`.

## Not changed

- No code: the example runs on main as it is, with the installer fix of PCK-023.
- The pack is an example, not a pack for real books: its limit and channels are made up for the cases.
