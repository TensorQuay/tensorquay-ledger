# Verification report: M8, task T9a: which article a line of a platform's order is

| | |
|---|---|
| Milestone | M8 |
| Task | T9a, `docs/design/m8-shop-track.md`, section 31 |
| Cases | The tests below |
| Date | 26 December 2026 |
| Base | `e3a819d` (main, payouts, refunds and first stock by file) |
| Verdict | **Done.** Shown on the sources before the change. Every break was caught, 30 of 30. The whole check passes |

## What it is

Many small shops give their articles no SKU, or one SKU to all sizes. Until now a line without a SKU of ours was a fault: thirty orders of one shirt were thirty faults, and
none said what to do. Now an owner brings the orders in as they are and answers one question for each article.

- **Three columns may say what was sold:** the SKU, the platform's own id of the article, or its words ("Linen shirt - S").
- **What nobody knows is asked once,** over the whole file, the article in most orders first, with what it was sold at. It is answered by eight letters
  (`tql import answer`), so nobody types the platform's words again. The other orders are booked meanwhile; answered, the file is applied again.
- **One SKU for all sizes sells no wrong size,** in this file or in the next, where one size may come alone: that it stands for several is remembered.
- **Two products of one name are two,** by their SKUs or their ids.
- **What a file was read by is shown,** so a wrong answer is seen before it sells. It can be put right, by a person, for the orders to come.

## What it must do

The table of design section 31.2: thirteen tests in `crates/ledgerd/tests/orders.rs`.

## Red, green, breaks

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/find-items.red.log` | 39 of the 52 tests pass, as they are the orders' own; the 13 new ones fail, each for want of the change |
| Green | `evidence/find-items.green.log` | 145 pass, 0 fail: the 52, the files' 28, those of the imports, the till's rules, the packs' words, and the module's own |
| Breaks | `evidence/find-items-breaks.red.log` | 30 of 30 caught, in two runs: in the first one went unnoticed, that a line nobody has named says so. The words were right; the test asks for them now (`evidence/find-items-breaks-2.red.log`) |
| The whole check | `evidence/find-items-workspace.green.log` | `check: all passed`: 2,020 tests pass, none fails, 5 are ignored |

- **The first version was read by somebody else before it ran.** Two faults, both a wrong article sold with nobody told: a SKU for all sizes was taken for an article's as soon as
  one size was booked, and one answer for two products of one name. Its order of looking and its memory are what came of it.

- **The end-to-end practice:** 540 of 540 checks hold.

## Not done

- **How many orders wait** counts those too that are not paid or were booked by hand.

- **A line that is no article** (gift wrapping, a tip, a donation) asks like any other. Answering with a charge is later.
- **A product renamed in the middle of a file** has two words under one SKU and asks twice. Asking once too often sells no wrong size.
- **Which sales went by a wrong answer** is not counted.
- **The words of a line may hold a person's name** (a mug with one on it): they are shown to who holds the class `personal`; the answer that was given keeps them.

## Run it again

```
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test orders
verification/M8/find-items-mutations.sh     # exits 1 when every break is caught
```
