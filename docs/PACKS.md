# Writing a pack

A pack brings a domain, a country or a trade to a business: its accounts, fields, roles, permissions, rate tables,
calculations, measures, reports and rules. It is one TOML file of data. It holds no code, and no flow: a flow (an
exchange, a payout) is a module's command, and a pack only sets it up.

This page is for the person writing a pack. How an operator installs, upgrades and removes one is in
[OPERATING.md, Packs](OPERATING.md#packs).

## The header

Every pack begins with `[pack]`, and the header holds these five keys and nothing else:

```toml
[pack]
code = "ref-country"          # the pack's name, unique
kind = "country"              # domain, country or trade
version = "1.0"               # major.minor
publisher = "TensorQuay"      # who stands behind it
requires = [{ code = "ref-domain", version = "1.x" }]   # optional
```

- **`kind`** says the layer its rules are written in: a domain pack writes module rules, a country pack country rules,
  a trade pack trade rules.
- **`requires`** names the packs this one needs: `"1.x"` is any 1.something, `"1.2"` that version only.
- **`[review]`** says who reviewed the pack: `by` (a person and their profession), `on` (the day) and `scope` (what they
  looked at). A country pack without it is shown as "Not reviewed by a qualified accountant. Check it before you file."
  It is part of the file, so a review makes a new version.
- **A fault in the header** is said with every other fault of the header, not only the first, and before anything is
  written.

## The sections

After the header come sections. Each is a list of entries, written `[[name]]`. **An entry holds the inputs of one
command,** the same inputs a person gives that command through `tql`. `tql describe <command>` lists them, with
examples. A section that is not one of these is refused, with the list of the ones there are.

| Section | Command | One entry makes | Named by | May refer to |
|---|---|---|---|---|
| `units` | `unit.add` | a unit of the organisation | `code` | a unit (`under`) |
| `dimensions` | `dimension.define` | a dimension, such as a channel | `code` | |
| `dimension_values` | `dimvalue.add` | one value of a dimension | `dimension` / `code` | a dimension |
| `roles` | `role.add` | a role | `code` | |
| `permissions` | `permission.set` | one permission of a role | `role` / `resource` | a role |
| `accounts` | `account.add` | an account | `code` | a unit |
| `fields` | `field.add` | a field on a record type: `item`, `party`, `line`, or `variant` (a variant's attribute: a text or a choice, its values kept in the variant's attributes by name) | `record_type` . `name` | |
| `measures` | `measure.install` | a base measure for reports, with its own `filter` and `window` if it has them (decision 0017), and its `label` and `unit` (`pieces`, or `percent` for a share: 0.67 is written as 67 %) | `code` | a field |
| `business_measures` | `measure.define` | a business measure: an expression over base measures, such as `units_sold / on_hand_start`, with its `places`, `empty_note`, `label` and `unit` | `code` | the measures its expression reads |
| `reports` | `report.save` | a saved report; `period = "last:90d"` is worked out each time, `heads = "account = Place"` names a column for this report | `code` | measures; the pack's own fields it groups by or filters on |
| `rate_tables` | `ratetable.define` | a rate table | `code` | |
| `rate_rows` | `raterow.set` | one row of a table, from a day | `table` / keys / `valid_from` | a rate table |
| `calculations` | `calculation.define` | a calculation, with its `formula` | `code` | rate tables |
| `rules` | `rule.set` | a rule, in the pack's own layer | `code` | roles, a unit |
| `numbering` | `doctype.define` | a document type, whole: its `prefix`, the status it starts in (`first`) and its `moves` | `doc_type` | |
| `link_kinds` | `linkkind.define` | a kind of link the business allows from one document type to another | `kind` / `from` / `to` | document types |
| `tax_codes` | `taxcode.define` | a tax code, its rate read from a rate table (`rate_table`, `rate_keys`, `rate_value`) on a document's date | `code` | a rate table |
| `templates` | `template.define` | a document template as data: its `doc_types`, a `condition`, its `order`, a `title`, the `header`, `columns` and `totals` from the core's lists, and fixed `text` | `code` | document types |
| `tax_returns` | `taxreturn.define` | a tax return: its `name`, `currency` and `lines`, one for each box, with the authority's `words` and one source: `codes` (with `side` and `take`), `sum_of` (with `less`), `accounts_of` (settings) or `not_covered`; `left_out`, the codes in no box on purpose; `uncoded`, the papers that should name a code. `tql taxreturn get` works it out | `code` | tax codes |
| `settings` | `setting.define` | a setting with its `label`, `shape` and `default`; `from_a_date` when a change takes effect from a date, never backwards; `until_used` beside it when the date may be past, while no paper with tax stands on it or after it | `code` | |

**The order in the file doesn't matter.** The installer makes the sections in the order of this table, so each
object comes after what it refers to. An entry may refer to an object of its own pack, of a pack it `requires`, or of
the core (such as the root unit). Anything else is a fault, said before anything is written.

**A template names only what the core knows.** The header: `number`, `date`, `business_name`, `business_address`,
`business_gst_no`, `customer`, `customer_address`, `customer_uen`, `credit_of`. The columns: `description`, `sku`, `quantity`, `unit_price`, `tax_code`, `tax_rate` (its rate, or without one its code's name), `tax`, `line_total`. The
totals: `before_tax`, `discount`, `tax_by_rate`, `tax_included`, `total`, `other_supplies` (what has no rate, by its code's name), `cash_rounding`. Its condition reads the document:
`total_with_tax`, `tax`, `before_tax`, `currency`, `date`, `doc_type`, `number`, `line_count`, `registered`, `has_customer`, `customer_known` (their address or UEN is there), `corrects_type` and `corrects_total` (of the paper a refund corrects). The first template
whose condition holds draws the document; none holding is refused (`template.none`). `requires` lists the fields of its header it is never drawn
without (`template.field-missing`); a customer's count only where the document names one. `tax_name` is what the tax is called: `GST`.
With it and the column `tax_rate`, the heading of `line_total` says whether the tax is in it: "Total incl. GST" or "Total excl. GST".
`issue_within` is the days after the document's own by which the paper has to be issued: said while something it requires is missing.

**A tax return adds what is entered.** A box is entered in whole units with the cents dropped, or with `enter = "cents"`; `sum_of` adds the boxes
above it as they are entered, as the authority's form does. Each code's value and tax stand in one box at most. What stands in none is said with
the return, unless it is in `left_out`: then it is said as left out on purpose.

**A setting keeps off the set-up's answers.** Its name may not begin with `business.` (the core's), and may not repeat
an answer the set-up takes (currency, time zone, the first day) under any spelling, wherever it is put
(`stock.currency` too): the business answers those once, at the set-up.

**Still to come:** calendars with public holidays (milestone 9). Until they exist, a pack that needs them can begin as
cases (see "Sending a pack").

## An example

From the reference packs in [`packs/reference/`](../packs/reference/), which the tests install (`for_tests = true` in their
header: never for a real shop):

```toml
[[fields]]                    # a choice field on every party
record_type = "party"
name = "grade"
data_type = "choice"
allowed_values = ["G1", "G2", "G3"]

[[rate_tables]]               # days of leave, by grade
code = "leave_days"
name = "Days of annual leave by grade"
keys = { grade = "text" }
values = { days = "number" }

[[rate_rows]]                 # one row, valid from a day: a new rate is a new row, never an edit
table = "leave_days"
keys = { grade = "G2" }
values = { days = "14" }
valid_from = "2026-01-01"

[[rules]]                     # a journal over S$5,000.00 needs approval
code = "ref.country.journal.limit"
applies_to = "group:journal"
effect = "approval"
condition = "amount > 5000.00"
currency = "SGD"
words = "a journal of more than S$5,000.00"
```

## Rules

- **Give every rule its `words`:** one sentence, at most 160 characters, that says what the rule is about, as a shop's
  owner would: "a discount of more than 20 %". Whoever asks and whoever approves reads it first. What the program works
  out from the condition stands beside it in `tql rule list`. Its figures are yours to keep right.

- **Effects:** `refuse`, `approval` (the command waits for a person's yes), `warn`, and `follow-up` (another
  command of the catalogue runs after it, named in `follow_command`).
- **A rule that cannot be evaluated never allows.** For example, a condition that looks up a missing rate-table row is
  an error, never a yes.
- **The layers apply together:** module, country, trade, business. A pack's rule can only add to what a higher layer
  asks. It can't loosen it, and it can't replace or retire another layer's rule.
- **A refusal names the rule and its facts,** so write the `code` for a reader, such as `sg.gst.invoice.number`.

## Upgrades and removal

Write a pack so it can be upgraded and removed (the operator's commands are in OPERATING.md):

- **A file that is in main never changes** (`scripts/check-packs`). A shop holds the digest of the file it installed, and is refused the same
  version from another file. A change, of one word too, is a new version. Packs for tests (`packs/reference/`) are free.
- **An upgrade adds and never rewrites.** A higher version may add objects, set a changed rule, calculation or
  permission again, and drop a rule or a permission. It may not change a field, an account, a role or a table in
  place, or drop a field that holds values. A new rate is a new row with its own `valid_from`.
- **A document type, a tax code, a template and a setting change in place.** A type's prefix may change: its counter
  goes on, and documents numbered before keep their numbers. A setting's label and default may change; the
  business's own value stays, and its shape can't change once a value is set.
- **Removal retires** the pack's rules, fields, permissions, units and dimensions. Its accounts, roles, rate tables,
  rows and calculations are kept, and no longer belong to the pack. Saved reports and measures retire too. Removal is
  refused, naming each, while anything uses what the pack made: an account with entry lines, a field that holds
  values, a role that is granted, a calculation with values posted, a document type with documents, a link kind with
  links, a tax code on a line, a setting the business has set. It is also refused while another pack requires it.

## Sending a pack

A pack is sent as a pull request (see [CONTRIBUTING.md](../CONTRIBUTING.md)), with:

1. **The cases first:** what the pack must make true, as rows in `docs/design/test-cases/`, each with its source.
   A rate or a rule of a country gives the law or the authority's page it comes from.
2. **The pack file,** in `packs/<kind>/<code>-<version>.toml`.
3. **A test that installs it** and proves each case.

Try it on your own install first: `ledgerd pack install <file> --dry-run` shows each step and writes nothing.
