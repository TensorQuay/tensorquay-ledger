# Verification report: M3, task 6: limits

| | |
|---|---|
| Milestone | M3 Access and structure |
| Task | T6 of `docs/design/m3-access-structure.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: a permission's limits on what one command may move and on how many commands a day are kept, counted from committed events, reversed ones included, and two commands at once cannot both be the last allowed |

## What was built

- **Limits on a permission** (`migrations/0016_limits.sql`): `permission.set` takes `limits` (`amount_minor` with
  `currency`, `quantity`, `per_day`), each a number written as text, and refuses any other name.
- **`ledger-control`**: `authorize` gives a `Permit`: where the command may land, and the limits that apply (the
  actor's and, for an agent, its person's). `keep_limits` checks them inside the command's own transaction: the sum of
  a journal's positive amounts in the limit's currency; the sum of its positive quantities, by the database, exactly;
  and the count of the holder's committed commands of that permission since the start of the business's day, an
  agent's for its person included, after a lock per holder and permission.
- **A narrowing set by command works**: `allowed_inputs` may be a word or words separated by commas, as well as a list.
- **The gate** keeps the limits before it plans, for a commit and a preview alike. Over a limit: `forbidden`, exit 5,
  `access.limit-amount`, `access.limit-quantity` or `access.limit-per-day`, with the holder, what was asked and the
  most allowed.

## What it must do

| Case | Test (`crates/ledger-gate/tests/limits.rs`) | Result |
|---|---|---|
| ACC-002 | `acc_002_limits_per_command_and_per_day_reversed_ones_included` (2,000.00 yes; 2,000.01 no; the eleventh no; the eleventh after one was reversed, still no; nothing refused written) | Passed |
| An agent and its person | `an_agents_commands_count_against_its_persons_limit` | Passed |
| Quantity; what a limit may name | `a_quantity_limit_and_what_a_limit_may_name` | Passed |
| Two at once | `two_at_once_cannot_both_be_the_last_one_allowed` | Passed |
| A narrowing set by command | `an_input_narrowed_by_command_is_a_word_or_words` | Passed |
| Moved on | Sixteen migrations | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test limits --test roles -p ledgerd --test migrate -p ledger-kernel --test schema
timeout 2400 verification/M3/T6-limits-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6-limits.red.log` | Before the code: `permission.set` takes no limits; a word does not narrow |
| `evidence/T6-limits.green.log` | All pass |
| `evidence/T6-check.green.log` | The whole check: 314 Rust tests, 44 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T6-limits-mutation.red.log` | Nine breaks, nine caught, on the first run: no amount too much; no quantity too much; no day too busy; the last allowed one more; two at once counted apart (no lock); an agent's commands not its person's; a reversed command no longer counting; a word narrowing nothing; a limit naming anything |

## What self-verification found

- **A fault of task 4, found while writing these tests**: `permission.set` takes `allowed_inputs` as pairs of texts,
  but the check read only lists, so a narrowing set by a command could never match. A test was written first; the
  check now reads a word or words too.
- **A fault in my test**: a key used by the setup was used again for a journal, which the gate rightly answered with a
  conflict. Renamed.
- **The design was corrected** (marked "as built, task 6"): limits on the permission, not on the grant; the text forms.

## Not covered

- Limits per week or month; limits in rules with conditions (M5).
- Approval above a limit instead of refusal (M4).

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T6-limits.red.png`, `evidence/T6-limits.green.png` | Failing, then passing |
| `evidence/T6-limits-mutation.red.png` | The nine breaks, each caught |
| `evidence/T6-check.green.png` | The whole check, all passed |
