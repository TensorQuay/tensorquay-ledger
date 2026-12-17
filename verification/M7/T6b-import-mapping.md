# Verification report: M7, task 6b: an import's mapping

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T6b of `docs/design/m7-shared-services.md` ("Task 6b in detail") |
| Cases | IMP-002, IMP-003, IMP-004 (`docs/design/test-cases/phase-1-first-shop.md`, section 5) |
| Date | 7 December 2026 |
| Verdict | Passed. 763 tests pass; 53 breaks of 53 caught, and 143 of 143 in eight earlier scripts run again |

## What was built

- **The proposal:** `import.describe` (read), and `tql describe import <batch>`. The headers, three sample values of
  each column, each header matched to a field by its name or a synonym, and the required fields nothing is proposed
  for.
- **The mapping:** `import.map` (command, group `master-data`). Which field each column fills, the values every row
  takes, and what apply does with a code the business already holds. Registry `m7.9`.
- **A new field with the mapping:** `ledger-services::imports` runs `field.add` for each field, then `import.map`,
  each its own command with its own event. `ledgerd` gives every command to `ledger_services::run_as`, which gives
  the gate all but the ones it runs in steps.
- **The pure part,** `ledger-control::imports`: the targets of a kind, the proposal, the check of a mapping, a text
  of a file as the value its command takes. No database.
- **Migration 0048:** the batch gains `mapping`, `mapping_digest`, `mapping_alg`, `mapped_event_id`;
  `control.map_import`.
- **A handler is told when it is a preview** (`Step.preview`): `import.map` takes a new field as there in a preview
  only.
- **The fixtures say `organisation`,** as `party.add` does (they said `company`).
- **A correction to M5's task 1, found on the way:** the harness of `crates/ledgerd/tests/serve.rs` stops its service
  when a test lets go of it. Design: `docs/design/m5-dictionary-rules-calculations.md`, "Correction to task 1".

## What it must do

| Case | Test | Result |
|---|---|---|
| The targets of a kind are the inputs of the command a row becomes, the business's own fields among them; an item's row is the item and its one variant; an attribute is a target by its name, of items only; opening balances are mapped with set-up | `imports::tests::the_targets_are_the_inputs_of_the_command_a_row_becomes` | Passed |
| IMP-002, pure: each header matched by its name or a synonym, whatever its case and punctuation; a name before a synonym; a field proposed once; an unmatched header left for the person; the required fields the proposal does not fill | `imports::tests::imp_002_a_mapping_is_proposed` | Passed |
| A mapping is read from its inputs and the proposal: the columns named, the proposal taken, a column left out with `-`, fixed values; what is not a mapping | `imports::tests::a_mapping_is_read_from_its_inputs_and_the_proposal` | Passed |
| IMP-003, pure: nine faults, each named by its column and its field | `imports::tests::imp_003_a_mapping_s_faults_are_named_by_column_and_field` | Passed |
| A text of a file as the value its command takes: text stays text; a whole number; yes or no; a list of codes | `imports::tests::a_text_of_a_file_as_the_value_its_command_takes` | Passed |
| IMP-002 at the gate: the columns with their samples (the first three values that are not empty) and the proposal; the targets; a field of the business's own is a target and is proposed from the moment it is added; the samples of a parties file are shown to who holds the class `personal` and the read is logged, and are left out for anyone else; an items file's samples are no one's personal data; opening balances have no target yet, and say why | `imp_002_a_mapping_is_proposed` | Passed |
| IMP-003 at the gate: a field that does not exist; a date column on a number field; a column of grades on a choice of other words; a required field nothing fills; a field filled twice; a column that is not there; a fixed value its field does not take; nothing mapped. Exit 4 each, by column and field; the batch stays Uploaded and nothing is written. Then a mapping that stands: the mapping kept whole, its SHA-512, the batch Mapped; the same mapping said another way has the same digest; a column with no value fits any field; an attribute of items; a batch still uploading is not mapped; staff may not map | `imp_003_a_mapping_is_checked_against_the_dictionary` | Passed |
| IMP-004 at the gate: a new field is taken as there in a preview only, and checked as a field (a column none of whose values it takes); a name that is no code, a type that is none, no name, a field given twice, and a field of the record's own (`phone`, `name`) are each refused in their own words; the command itself adds no field | `imp_004_a_new_field_is_taken_as_there_in_a_preview_only` | Passed |
| IMP-002 through `tql`: `describe import <batch>` is the read of that batch; `describe import upload` is still the command's description; a service without the read is told so in `tql`'s words | `imp_002_describe_import_asks_for_a_batch_s_proposal` | Passed |
| IMP-002, IMP-003, IMP-004 through `tql` and the running service: the proposal of the messy file; a field that does not exist refused, the batch still Uploaded; a mapping with a fault and a new field adds no field; a preview writes nothing; who may not add a field cannot add one through an import; then `field.add` (key `map-1:field:grade`) and `import.map` (key `map-1`), two events by the person; the field is in the dictionary and the mapping uses it; sent again with its key, every step is a replay | `imp_002_to_004_a_file_is_mapped_through_tql` | Passed |
| A service test that ends early leaves no service behind, even one started without the stop setting | `a_service_whose_test_ends_early_is_stopped` (`ledgerd/tests/serve.rs`) | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-control --lib imports::
scripts/capped cargo test -p ledger-gate --test import_mapping
scripts/capped cargo test -p tql
scripts/capped cargo test -p ledgerd --test imports --test serve
CARGO_INCREMENTAL=0 timeout 14000 verification/M7/T6b-import-mapping-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6b-pure.red.log` | Before the pure part: its five tests fail |
| `evidence/T6b-gate.red.log` | Before the command and the read: "there is no command import.map" |
| `evidence/T6b-tql.red.log` | Before `tql describe import` and the service's steps: the two tests fail |
| `evidence/T6b-harness.red.log` | Before the harness's stop: a service let go of by its test is left running |
| `evidence/T6b-import-mapping.green.log` | After: the whole workspace, 763 passed, 0 failed (05:39 Singapore time, inside the night's four hours) |
| `evidence/T6b-import-mapping-mutations.red.log` | Fifty-three breaks, fifty-three caught (05:44 to 06:05 Singapore time) |
| `evidence/T6b-rerun-*.red.log` | Eight earlier break scripts run again: 143 breaks, all caught (to 07:52) |

Every test of this part was written before its code.

## The tests were tested

Fifty-three breaks in `T6b-import-mapping-mutations.sh`, each caught by a test that fails (none by a build that
fails):

- **The pure part (24):**
  - a row of parties becomes another command; when a record takes effect is a target; a variant's SKU need not be
    given; an attribute is a target of every kind; an attribute may be called anything;
  - a header is compared with its punctuation; a header's case matters; a field is proposed for every column that
    matches; a synonym is looked for before a name; the synonyms of one kind are every kind's; what is not required
    is called missing;
  - a column given as `-` still fills something; the proposal is taken unasked; any way with duplicates is taken; a
    mapping of nothing is a mapping; a column beyond the file is mapped; a field that is not one is mapped;
  - two columns fill one field; a column and a fixed value fill one field; a fixed value its field does not take is
    let through; a required field nothing fills is let through;
  - yes is read as no; a list of codes is read as one code; a number is read a place off.
- **The gate's reading of a batch (10):**
  - the samples of a parties file are shown to anyone; the samples of every file are personal; a read of personal
    samples is not logged; four sample values are given; an empty value is a sample;
  - the proposal does not know the business's own fields; a mapping is checked without them;
  - any text is a value of any field; one value that fits does not save its column; an empty value is a value that
    does not fit.
- **The command (7):**
  - a column's values are not looked at; the answer does not say which fields came with the mapping;
  - a new field is taken as there for real; a new field is not taken as there in a preview; a field of the record's
    own is brought as new; a new field is brought twice; a new choice takes any value.
- **The database (3):** a batch still uploading is mapped; the digest is not the mapping's; a mapped batch is not
  called mapped.
- **The service's steps (6):**
  - a refused mapping adds its field all the same; the field's step has the mapping's own key; the field is added to
    another record;
  - a preview adds the field; a preview writes the mapping;
  - `ledgerd` gives a mapping with a new field straight to the gate.
- **`tql` (2):** `describe import` does not name its batch; a service without the proposal is asked all the same.
- **The harness of `serve.rs` (1):** it lets go of its service without stopping it.

**Eight earlier scripts were run again,** each because this task changed what it breaks:

| Script | Caught | Why again |
|---|---|---|
| M7 `T6a-import-upload` | 51 of 51 | The gate's imports, their handlers, the check of inputs and `tql` |
| M5 `T4-dictionary` | 16 of 16 | The dictionary is now also read inside a command's own transaction |
| M5 `T5-classes` | 13 of 13 | The same, and a new read of the class `personal` |
| M1 `T6-service` | 11 of 11 | `ledgerd` gives a command to `ledger-services`; one break is inside that function |
| M3 `T3-actors` | 12 of 12 | The same path, as a signed-in caller |
| M1 `T7-tql` | 14 of 14 | `tql` gained `describe import` |
| M4 `T8-tql` | 18 of 18 | The same, and the list of reads |
| M5 `T1-test-services` | 8 of 8 | The harness of `serve.rs` gained its stop |

- **After the run:** no file left broken, no service left running, no stray file.
- **Not run again:** M4 `T7-failures` and the night fix's script. They break other parts of `ledgerd`'s `serve.rs`;
  none of their breaks is inside the one function this task changed there (checked break by break).
- **The anchor check:** 944 anchors, each on exactly one line.

## What self-verification found

- **I had a rule of the system wrong.** My test said a manager may not add a field. A manager may: "fields only"
  (ACC-011, migration 0025). The test failed, and I read the rule. The person who may not is now one who may bring
  master data in and nothing else.
- **A row lock the service's role may not take.** The command read the batch `for update`; the service's role may
  read that table, not change it, and the database refused. The batch is locked where it is written, by the function
  that writes it.
- **Two checks said the same thing in two places.** Writing the breaks showed that a break of either would go
  unnoticed behind the other:
  - a batch still uploading was refused by the command and again by the function. The function keeps it;
  - what apply does with a duplicate was kept in the mapping and again in a column. The mapping keeps it.
- **Two tests were too loose to catch their own breaks** and were made exact before the run: a service without the
  read (the test now asks for `tql`'s own words), and a column with no value at all (it now has a test).
- **The first break run missed one break,** "a field of the record's own is brought as new". The test asked only that
  the refusal held the word `phone`; with the check gone, the next refusal lists the party's fields, `phone` among
  them. The five cases of a new field now ask for each refusal's own words, and a second case names `name`.
- **That first run was made at night, and two of its re-runs ended `NOT RESTORED`.** The cause was not this task's:
  every test service ran the nightly jobs (M6). It was fixed first (`verification/M7/fix-night-services.md`), and
  every break of this task was run again after it. No break evidence of the first run is kept.
- **A break of M1's task 6 left a service running.** The harness of `serve.rs` stopped its service only at a test's
  end. A test first (a service let go of is gone), then the stop, then its break.
- **Who may list is not who may map.** A person with the group `master-data` alone maps a file and cannot list the
  batches (`import.list` is `master-data-read`). The built-in roles hold both. Left as it is, and written down here.

## Not covered

- **Translating values** (`company` to `organisation`, `Y` to a grade). A mapping maps columns; the preview names a
  value its field does not take.
- **Synonyms of a business's own, or a pack's.** The list is plain data in `ledger-control`.
- **The mapping of opening balances:** with set-up (task 7).
- **A field's old name as a header.** A header is matched by the field's name now, and by the list of synonyms.
- **The preview and apply:** parts 6c and 6d. `on_duplicate` is kept with the mapping and used there.
