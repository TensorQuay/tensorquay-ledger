# Verification report: M4, task 9: `tql apply -f`, a file of commands

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T9 of `docs/design/m4-gate-tql.md` (CLI-012, CLI-018, SIM-006) |
| Date | 1 December 2026 |
| Verdict | **Verified**: a file of commands is run line by line as `tql` would run each alone, with one report and the worst outcome as its exit code; the same file applied again replays and writes nothing twice; `--stop-on-error` stops at the first failure; the simulator writes a world as such a file, and every command in it matches the service's own description |

## What was built

- **`tql apply -f <file> [--stop-on-error]`:**
  - One command or read per line, in `tql`'s words, quoted as in a shell. Single quotes keep everything. Double quotes
    keep everything except `\"` and `\\`. Outside quotes, a backslash keeps the next character. Nothing is expanded.
  - A line that is empty or starts with `#` (after spaces) is skipped. A `#` inside a line is text.
  - A file may not use `tql`'s own words: `apply` and `describe` with anything after them, and `commands` and
    `status` alone (`status get`, the read, runs). An unclosed quote is also invalid. Either way, nothing on that line
    is sent and the file goes on.
  - A command line without `--key` or `--dry-run` gets the key `f<digest>-<line>`. The digest is the first 16 hex of the
    SHA-256 of the file's bytes, and lines count from 1, comments included. A line's own `--key` is kept. Previews and
    reads get no key.
  - The registry is asked for once for the whole file. Each line runs through the same code as a single command.
  - The report is one envelope, kind result: `file`, `digest`, `lines` (each with `line`, `words`, `key`, `exit`,
    `reply`), `counts` (all eight outcomes) and `stopped_at`.
  - As a table: one row per line (line, outcome, words cut to 60 characters, the rule or message), then where it
    stopped, then the counts.
  - The exit code is the worst outcome, in the order 1, 6, 5, 4, 2, 3, 0.
- **`ledger-sim tql-file --profile <name> [--seed <n>] [--days <n>]`:**
  - A heading comment, then every step of the replay (the setup, then each command), quoted for a shell.
  - A step the answer key refuses follows the comment `# expect: refused by <rule>`.
  - The simulator still depends on no crate of the workspace.
- `tql` takes the `sha2` crate (0.11.1, already used by the gate).

**Decisions recorded in the design** (section 7, "As built, task 9"):
- which lines get a key;
- an invalid line reports no key;
- the counts include zeros;
- the end-to-end test applies two days (the second day holds the planted refusal).

## What it must do

| Case | Test | Result |
|---|---|---|
| CLI-012 | `crates/tql/tests/tql.rs`, `cli_012_a_file_of_twenty_commands_is_twenty_outcomes_in_one_report`: 20 outcomes, keys from the digest and the file's line numbers, the registry asked for once | Passed |
| CLI-012 (applied again) | `the_same_file_applied_again_sends_the_same_keys_and_a_changed_file_new_ones` | Passed |
| CLI-018 | `cli_018_five_commands_the_third_refused_then_stop_on_error`: five outcomes and exit 2; then three outcomes, `stopped_at` 4 (the file's own line) and nothing more sent | Passed |
| The worst outcome | `the_exit_code_is_the_worst_outcome_in_its_order`: eight pairs, covering every step of the order | Passed |
| The file's syntax | `a_line_is_quoted_as_in_a_shell_and_nothing_is_expanded`; `a_line_that_is_wrong_before_sending_is_invalid_and_the_file_goes_on`; `a_read_whose_first_word_is_one_of_tql_s_own_is_still_run` (`status get` runs, `status` alone is refused) | Passed |
| Keys | `a_line_keeps_its_own_key_a_preview_and_a_read_send_none` | Passed |
| Table | `the_report_as_a_table_is_a_row_a_line_then_the_counts` | Passed |
| A missing file | `a_file_that_cannot_be_read_or_is_not_named_is_invalid_and_nothing_is_sent` | Passed |
| The file of a world | `crates/ledger-sim/tests/tql_file.rs`: quoting read back by a real shell; one line per step with the answer key's refusals marked; steps made by hand with words no profile holds yet (a space, an apostrophe, `$`, `#`); the program prints the same text | Passed |
| SIM-006, end to end | `crates/ledgerd/tests/apply_file.rs`, `sim_006_and_cli_012_two_days_of_the_shop_as_a_file_applied_twice`. The real service, real `tql` and real simulator: every command and flag in the file is checked against `tql describe`; each line ends as the answer key says (exit 2 for the planted refusal, with its rule); applied again, every command replays and the event count is unchanged | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p tql --test tql
scripts/capped cargo test -p ledger-sim --test tql_file
scripts/capped cargo test -p ledgerd --test apply_file
timeout 3600 verification/M4/T9-apply-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9-tql.red.log` | Before the code: the nine `apply` tests fail (`apply` is not a command yet); the 23 earlier tests pass |
| `evidence/T9-sim.red.log` | The three simulator tests fail against the "not built yet" stubs |
| `evidence/T9-steps-file.red.log` | Found by the first break run: the test of steps made by hand fails against its stub |
| `evidence/T9-apply.red.log` | The end-to-end test fails: the simulator has no `tql-file` yet |
| `evidence/T9-own-words.red.log` | Found while testing the tests: a file refused the read `status get` as `tql`'s own word. The new test fails before the fix |
| `evidence/T9-tql.green.log`, `T9-sim.green.log`, `T9-apply.green.log` | After it: 33, 4 and 1 pass |
| `evidence/T9-check.green.log` | The whole check: 409 Rust tests, 44 guardrail tests, 39 tool tests, 428 break anchors found once each, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T9-apply-mutation.red.log` | Twenty-five breaks, twenty-five caught: the digest not the file's; a comment line sent; `tql`'s own words allowed, and the read `status get` taken for one; a line's own key not kept; a preview given a key; a key not the line's; lines counted from 0; an invalid line reported with a key; the exit code the last failure, not the worst; an error of the service not the worst; a held command as bad as an invalid one; `--stop-on-error` not stopping; a replay counted as done; a single quote never closed; a backslash inside double quotes kept, and one outside quotes taken as plain; the table keeping whole words, putting the counts first, or showing a plain result; the simulator leaving a word with a space plain, not marking a refusal, not quoting a step's words, or not knowing `tql-file`; and M1's "the service away may not be retried", whose line moved into `stopped` |

## What self-verification found

- **A break went unnoticed: the words of a step not quoted.** No word in either profile's worlds needs quoting
  today, so writing them plain changed nothing that any test saw. A party named "Ah Seng's Trading" would have broken
  the file. The writing of steps is now its own function (`steps_file`), tested with steps made by hand that hold such
  words (red: `T9-steps-file.red.log`); `tql_file` gives it the world's steps. The break run was then run again, whole.
- **The read `status get` was refused in a file:** the first rule refused every line whose first word was one of
  `tql`'s own, which also caught the read `status.get` by its words. I found it while writing the breaks, stopped the
  break run, wrote a test (red: `T9-own-words.red.log`), and narrowed the rule: `commands` and `status` are `tql`'s
  own only alone. Two breaks now guard it from both sides.
- **A break anchor of M1 was found twice:** the error envelope `tql` makes when it stops was first copied into
  `apply`, so M1's break "the service away may not be retried" found its line twice. The envelope is now made in one
  place (`stopped`), shared by a single command and a file. The line is unchanged and is run again here.
- **The envelope names its kind `type`:** my first draft of a test read `kind`. It was corrected before the red
  capture, so the red run fails for the right reason only.
- **The first day of the shop holds no refusal:** applying one day would not check a refused line against the answer
  key. The end-to-end test applies two days.
- **Clippy:** two needless borrows after the session refactor, and a complex return type, now named `Answered`.

## Not covered

- A line is not run in parallel; a file runs in order, as written.
- Files larger than memory are not streamed. A file of a day is small.
- There is no `--from-line`: after a stop, the same file is applied again and the lines already done replay.
