# 0013. The report builder is ring 1C, the read is the gate's, and the model holds words, not SQL

| | |
|---|---|
| Date | 6 December 2026 |
| Status | Proposed with M7's task 5 (`../design/m7-shared-services.md`, "Task 5 in detail"); decided when that task merges |
| Concerns | The reporting model (P1-07); `../design/DEPENDENCIES.md`, sections 4 and 7; `../design/m7-shared-services.md`, section 4 |

## Context

M7's design, section 4, set out the reporting model before the code under it was read for this task: four tables, two
subjects, a builder, and `report.query`. `DEPENDENCIES.md` names `ledger-services` for "reporting".

Reading the code found five points where that design would not hold, or would cost more than it gives:

- **A read is served from the gate's catalogue only.** It is described, permitted and listed from there, and `tql`
  builds its words from that list. No other crate can add a read to it. The gate cannot use `ledger-services`, which
  stands above it.
- **Modules work together through the reporting model** (`DEPENDENCIES.md`, section 5). A module may use the gate and
  ring 1C, never `ledger-services`.
- **A base measure as "a fragment of SQL"** would put SQL text in a table. Whoever can write that row writes SQL that
  the service runs.
- **Copies go stale.** A dimension or a field copied into the model's groupings must be kept in step with every
  `dimension.*` and `field.*` command.
- **A partial sum is a wrong figure.** An answer that says "the time limit stopped it" beside half the rows invites a
  reader to use the half.

## Decision

1. **The builder is `ledger_control::reports` (ring 1C): pure, with no database and no clock.** The read `report.query`
   is the gate's, as every read is. `ledger-services` keeps what composes the gate's commands: a pack's measures and
   its saved reports.
2. **The model holds words, not SQL.** A base measure is an aggregate (`sum`, `count`, `min`, `max`, `avg`), a column of
   its subject and a sign (`any`, `positive`, `negative`). Every name is a plain word, checked by its table; the builder
   quotes it. Base measures stay the installer's: the business defines measures only as arithmetic over measures.
3. **The journal has one subject, `journal_line`.** A balance as of a day is asked with a period that has no start.
   There is no `balance_on`.
4. **A dimension or a field is a grouping by being one.** It is resolved from the business's dimensions and dictionary
   when the question is asked. `control.report_grouping` holds the core's and the packs' groupings only.
5. **A question the time limit stops has no answer:** an error, exit 1, and no row.

## Consequences

- **`DEPENDENCIES.md`, section 4:** the row of `ledger-control` names the report builder; the row of `ledger-services`
  says what of reporting it keeps. No edge of the crate graph changes.
- **A subject is a view and a row.** The view is code (a migration); the row names it. A pack cannot bring a subject
  until packs can bring views, which nothing in phase 1 needs.
- **A base measure cannot say everything SQL can.** A measure that needs more (a ratio of sums) is a business measure
  over base measures. A measure that needs a join is a new column of the subject's view.
- **When the gate's catalogue opens to modules (M8),** the read stays where it is: a module adds its subjects, not a
  second way to ask.

## What was considered and not chosen

- **The builder in `ledger-services`, the gate handing it a session.** The read would not be in the catalogue: not
  described, not listed, permitted by a path of its own.
- **Opening the catalogue to other crates now.** It is M8's work, with M8's cases. Doing it here for one read would
  move a dozen tested lines of the gate without a module to prove the seam.
- **SQL fragments written by the installer only.** Safe by who writes them, not by what they are. Words are safe by
  both.
