# Verification report: a fix to `tql`: its tables show the real service's answers as a person needs them

| | |
|---|---|
| Milestone | M4 (found by the rehearsal of the hand-check sheet, task 10; the fault is in task 8's tables) |
| Date | 1 December 2026 |
| Verdict | **Verified** |

## The fault

Task 8 gave a person tables: a command as one line, a read's list as rows, a single record as "field: value" lines.
`tql` told a command from a read by the shape of its result. A result with no list was taken for a command, and the
first list found was shown as the rows. The fake service of task 8's tests answered commands with results that held no
list, so the tests passed. The real service's answers broke that rule three ways, and the first rehearsal of M4's
hand-check sheet showed each:

- `tql approval approve ... --output table` showed a table of balances, not `done: approval.approve`. A command's result
  holds the balances it moved, so its list was taken for a read's rows. The same was true of `journal post`.
- `tql approval get ... --output table` printed blank lines. The request's `approvers` is a list of names, which `tql`
  took for rows of records with no fields.
- `tql describe journal post --output table` showed only the error codes. The description's lists (inputs, rules,
  errors) are kept in name order, so `errors` came first and was the only thing shown.

The answers themselves were right throughout: the envelope, the JSON output and every exit code. Only what a person
reads in a terminal was wrong.

## The fix

- **A command is told by its envelope.** A command's answer carries its idempotency key, or is a preview; a read's
  never does. A command is one line, `done: <name>`, and a preview says `preview: <name> (nothing written)`. Before
  this fix a dry run also said "done".
- **A read's rows are a list of records** (objects), not any list. Otherwise each field is a line. A list of words is
  shown as the words (`approvers: owner, mgr`), and nothing as `none`. A held command names its approvers the same way.
- **`describe` has a view of its own:**
  - the name, kind and summary;
  - the permission (`command:journal.post, group:journal or group:*`);
  - the inputs by their flags, with kind, "required" and the choices;
  - the rules that apply, in words;
  - the example;
  - the error codes with their exit codes;
  - the registry version.

## What it must do

| Case | Test (`crates/tql/tests/tql.rs`) | Result |
|---|---|---|
| A command whose result holds a list is one line; a preview says nothing was written | `a_command_whose_result_holds_a_list_is_one_line_and_a_preview_says_nothing_was_written` | Passed |
| A held command names its approvers as words | `a_held_command_names_its_approvers_as_words` | Passed |
| A record is its fields; a list of words is joined, nothing is "none" | `a_record_is_its_fields_with_lists_of_words_joined_and_nothing_as_none` | Passed |
| `describe` gives everything, not only the errors | `describe_as_a_table_gives_everything_not_only_the_errors` | Passed |
| Everything of task 8 and 9 | the other 33 tests of `tql.rs` | Passed |

Against the real service, the proof is the second rehearsal of the hand-check sheet, run on this fix; its log is
kept with task 10's evidence.

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-tql-tables.red.log` | Before the fix: the four tests fail, each showing what the rehearsal showed (the balances, `["owner","mgr"]`, blank lines, only the errors) |
| `evidence/fix-tql-tables.green.log` | After it: 37 pass |
| `evidence/fix-tql-tables-check.green.log` | The whole check |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/fix-tql-tables-mutation.red.log` | Eleven breaks, eleven caught: a command told by the shape of its result; a preview called done; a list of words taken for rows; nothing shown as a blank; a list of words shown as JSON; describe showing its first list; describe not saying which inputs are required, naming an input instead of its flag, leaving out the choices, giving a rule's code instead of its words, or dropping the exit codes |

## What it teaches

A fake service shows what `tql` does with the answers the tests imagined. The rehearsal ran `tql` against the real
service's answers, which hold more than the fake's did. Every table now has a test whose fake answer has the real
answer's shape: a command's result with its balances, a request with its list of approvers, and the whole description.
