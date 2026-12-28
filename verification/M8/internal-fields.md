# Verification report: M8: what is marked internal is told to nobody without the class

| | |
|---|---|
| Milestone | M8 |
| Task | A field the owner marked as internal was read by every agent and clerk where it stood on a variant, in an event or in a file |
| Cases | DIC-012 |
| Date | 29 December 2026 |
| Base | ``e75f849`` (main) |
| Verdict | PASS |

## What was wrong

A business gives its own fields a class: `internal` and `cost` are for who holds that class, and no agent's role holds `internal`. An item's own fields were read so. But a variant's stand elsewhere, and the
class was asked in one place only, where a report groups by them. So whoever could read goods, a hosted model too, read them in:

- `record list`, `record get`, `export records` and `stock list`;
- the names of articles in a report, on the page and in its file.

An event told the inputs it was given: an item's internal fields, a variant's and a line's. So did an import's description (the file's first values) and the reasons of its preview.

## What it does now

- **One view gives a variant's attributes** (`kernel.variant_attributes_seen`), without those of a class the session doesn't hold. The service's own role can't read the bare column any more: a read that
  forgets the class fails, and tells nothing.
- **An event** is shown without them, under a field's old name too; that of a file's mapping also without the values it gives the whole file, in what was asked and in what was kept. What is stored, and its hash, stay.
- **A list says what it left out:** `withheld` names a variant's field as a file's column has it, `attribute.<name>`.
- **An import:** no samples of such a column, and no reasons of such a file. A mapping refused because none of a column's values fits names the column and the first value's row, not the value. The row, its column and its outcome stay. In a platform's file the file itself says what an option is called, so no option's values are shown to who
  may not read one of the business's fields of a variant.
- **A held change:** an agent reads it without them, and `withheld` names them. **A person sees it whole**, as with costs: who decides must see what they decide.

The test asks every read the program has, as five readers without the class. A new read that needs an input fails it until somebody says what it is asked with.

Core migration 0107, stock's 0014.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/internal-fields.red.log` | 9 fail on main's sources |
| Green | `evidence/internal-fields.green.log` | 1,217 pass, none fails |
| Breaks | `evidence/internal-fields-breaks-*.red.log` | 29 of 29 caught |
| Older breaks | `evidence/internal-fields-older-*.red.log` | narrowed, see below: 44 of 44 caught |
| A shop's whole life | `evidence/internal-fields-walk.green.log` | every step holds |
| The whole check | `evidence/internal-fields-workspace.green.log` | `check: all passed`: 2,341 tests pass, none fails, 6 are ignored; 3,560 break anchors, each on one line |

**The older breaks were narrowed.** A break is run again when the text it breaks stands on a line this change wrote, or at most four lines from one:
22 of 22 in shelf, 1 of 18 in T8-tql, 5 of 53 in T6b-import-mapping, 6 of 97 in T6c-import-preview, 1 of 43 in T6d-import-apply, 4 of 37 in T7b-papers, 3 of 45 in readable-reports, 1 of 51 in till-guard.

## Not done

- **No test quotes a cell in the note beside a preview's row.** The note is left out with the reason, by the same line of thought, untested.
- **Four reads aren't asked,** as they need a table, a calculation or an answers file: `calculation explain`, `raterow find`, `setup answer`, `setup plan`. None reads an item.

## Run it again

```
scripts/capped cargo test -p ledgerd --test internal_fields
verification/M8/internal-fields-mutations.sh     # exits 1 when every break is caught
```
