# Verification report: M8: what a paper still needs is said when it is booked

| | |
|---|---|
| Milestone | M8 |
| Task | T7b: a tax invoice to a customer without an address was booked, and nobody heard until the print that it had none |
| Date | 29 December 2026 |
| Base | ``f24a7e5`` (main) |
| Verdict | PASS |

## What it does

- **The answer of an invoice, a quote taken up, a sale, a refund and an exchange warns that its paper waits** (`paper.waits`): what it needs and the command that gives it, in the words the print would refuse with. It asks the template as the print does, as the one who booked it.
- **By when:** a tax invoice in Singapore has to be issued within 30 days from the time of supply (the tax authority, "Invoicing customers", last updated 2 November 2026). The answer names the last day, counted from the paper's own; so does the refusal of the print.
- **It never refuses.** What is booked is booked, also where the question fails.
- **Whoever says yes to a held one is told,** and so is whoever sends it again, for as long as the paper waits.
- **A file of commands says it too:** at a terminal `tql apply -f` prints a line's warnings under it, as the command by itself does. It printed none, of no command; in JSON they were there.
- **On a tax invoice and a credit note the lines say what they hold:** "Total incl. GST", or "Total excl. GST" where the prices are before tax. Until now only the sums below said so.
- **Silent** where the paper can be printed: a receipt, an invoice up to S$1,000, a shop that isn't registered, one that is voided. A try is told nothing, as there is no paper yet.
- **Who may issue a paper and read none** hears it too: the paper is one they made, and its number is in their answer.
- **Who may not see customers' names** hears that, the same whether an address is there or not. Nothing personal is told, so nothing is logged as read.

The days are the template's (`issue_within`), so the core knows no country's. They come with `sg-papers` 1.1; 1.0 stays as it is, and a shop that has it hears the same without the days. Core migration 0110, registry m8.25.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/papers-that-wait.red.log` | 32 fail on main's sources |
| Green | `evidence/papers-that-wait.green.log` | 664 pass, none fails |
| Breaks | `evidence/papers-that-wait-breaks-*.red.log` | 19 of 19 caught |
| Older breaks | `evidence/papers-that-wait-older-*.red.log` | narrowed, see below: 16 of 16 caught |
| A shop's whole life | `evidence/papers-that-wait-walk.green.log` | every step holds. It isn't registered for GST: no paper waits in it |
| The whole check | `evidence/papers-that-wait-workspace.green.log` | `check: all passed`: 2,389 tests pass, none fails, 6 are ignored; 3,658 break anchors, each on one line |

**The older breaks were narrowed.** A break is run again when the text it breaks stands on a line this change wrote, or at most four lines from one: 12 of 43 in T7b2-papers-sg, which breaks version 1.1 and 0110 now, 1 of 37 in T7b-papers, 1 of 11 in T5-gate, 1 of 25 in T9-apply, 1 of 25 in by-group.

## Not done

- **A held one that was approved, sent again by who asked for it,** names its documents and says nothing of their papers. Who approved it was told.
- **The approval page** doesn't show the warning; the command's answer has it.
- **What it costs in time wasn't measured:** each sale asks one short question more, and in a registered shop reads what its paper is drawn from.

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --test papers
verification/M8/papers-that-wait-mutations.sh     # exits 1 when every break is caught
```
