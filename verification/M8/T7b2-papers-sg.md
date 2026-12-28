# Verification report: M8 task 7b, second part: the papers of a shop registered for GST in Singapore

| | |
|---|---|
| Milestone | M8 |
| Task | 7b, second part: tax invoice, simplified tax invoice, receipt and credit note (design `m8-shop-track.md`, section 28) |
| Cases | SGP-004, SGP-007, and the tests of section 28.5 (`crates/ledgerd/tests/papers.rs`, `crates/ledgerd/tests/registered.rs`) |
| Date | 28 December 2026 |
| Base | ``51648cc`` (main) |
| Verdict | PASS |

## What was missing

A shop registered for GST printed plain papers: no registration number, no address, no "Tax Invoice". That isn't what the tax authority asks of it, and our guides told it to print elsewhere.

## What it has now

A pack, `packs/country/sg-papers-1.0.toml`, installed after the Sales pack. Each field stands beside the authority's own words.

| What is printed | The paper |
|---|---|
| an invoice up to S$1,000, GST in it | Simplified Tax Invoice |
| an invoice over it, and a sale over it to a customer whose address or UEN is known | Tax Invoice |
| any other sale | Receipt |
| a refund | Credit Note, with the number and day of what it corrects |
| no GST on it, or a day before the registration | the plain paper, without a word of GST |

- **No paper with a gap in it.** A full tax invoice waits for the customer's address, and its refusal names the command. The sale stands all the same. A till never waits: a receipt asks for no address.
- **An address or a number changed later** leaves an old paper as it was; a slip is put right by the command the refusal names.
- **An erased customer's papers print,** with `[redacted]` for the name and the address.
- **A registered shop that forgets the pack is told,** each time it prints a paper with tax and without its number, and in the set-up's next steps.
- **For every pack:** a field the business has already is taken as it is, with its values, when type and class are the same. Otherwise the pack is refused before anything is made.

Core migration 0106: what a template can't be drawn without, and what the tax is called.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/T7b2-papers-sg.red.log` | the pack isn't there on main's sources: 26 fail on main's sources |
| Green | `evidence/T7b2-papers-sg.green.log` | 490 pass, none fails |
| Breaks | `evidence/T7b2-papers-sg-breaks-*.red.log` | 43 of 43 caught |
| Older breaks | `evidence/T7b2-papers-sg-older-*.red.log` | those over the lines this change goes through: 68 of 68 caught |
| A shop's whole life | `evidence/T7b2-papers-sg-walk.green.log` | every step holds. It isn't registered for GST: the walk prints none of these papers |
| The whole check | `evidence/T7b2-papers-sg-workspace.green.log` | `check: all passed`: 2,332 tests pass, none fails, 6 are ignored; 3,524 break anchors, each on one line |

## Not done

- **No accountant has reviewed these papers.** The pack and the guides say so.
- **A credit note after the registration ended** is the plain refund, by its own day.
- **Not in Singapore dollars:** the plain paper, and the answer says that it lacks the number.
- **No rounding of cash,** so none on a paper.
- **InvoiceNow, self-billing, customer accounting and deposits on bottles** have no paper here.

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledger-control --lib templates
scripts/capped cargo test -p ledgerd --test papers --test registered
verification/M8/T7b2-papers-sg-mutations.sh      # exits 1 when every break is caught
```

`registered_papers_to_look_at` draws them (`-- --ignored`, with `LEDGER_PAPERS_TO` and `LEDGER_PAPERS_FONTS` set).
