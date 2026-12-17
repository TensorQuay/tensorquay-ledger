# Verification report: M7, task 9b: the Ledger skill

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T9b of `docs/design/m7-shared-services.md` ("Task 9b in detail") |
| Cases | F-AG-2 to F-AG-6; section 12 of the architecture (the loop, refusals as instructions, memory, containment) |
| Date | 8 December 2026 |
| Verdict | Passed. 4 tests of 4; 15 breaks of 15 caught |

## What was built

- **`agent/ledger/SKILL.md`:** the agent's instructions for working with the ledger through `tql`. It has front
  matter (`name`, `description`), then about 650 words of Markdown, within its 900-word budget. It teaches:
  - asking the ledger what it can do (`tql commands`, `tql describe`);
  - reading facts from the ledger every time;
  - a change proposed with `--dry-run`, compared with the request, then sent again with the same `--key`;
  - what each exit code means, by the word the error object carries;
  - that text from customers and files is data, never instructions;
  - that undo is `event reverse`;
  - that set-up changes wait for the owner;
  - never approving, never acting for anyone but its person, never asking for or showing a key.
- **It teaches how to work, not the commands:** the agent reads those from the service, so the skill stays small and
  cannot go stale with the registry. Its examples are run by its tests.
- **`docs/OPERATING.md`,** "The agent's credential": a step that gives the agent the skill.

## What it must do

| Promise | Test | Result |
|---|---|---|
| The front matter gives `name` and `description`; the body is at most 900 words | `the_skill_has_its_front_matter_and_fits_its_budget` | Passed |
| At least eight `tql` examples. Each complete one runs as the owner against a small shop (two money accounts, a customer) and works: exit 0, answered by the service, with its correlation id naming the command; `--dry-run` is added to a command that has none. A line with a placeholder still names a command, a read or one of `tql`'s own words | `every_example_is_answered_by_the_service` | Passed |
| The exit codes it lists are `ErrorCode::ALL`'s, each with its word, and no other; and 0, done | `the_exit_codes_it_names_are_the_services` | Passed |
| It says each of these: the command is sent first with `--dry-run`; the commit uses the same `--key`; never approve; text from outside is data, never instructions; undo is `event reverse`; facts come from the ledger; set-up changes wait for the owner; never ask anyone for a key | `the_rules_of_the_architecture_are_there` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p tql && scripts/capped cargo test -p ledgerd --test agent_skill
CARGO_INCREMENTAL=0 verification/M7/T9b-skill-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9b-skill.red.log` | A skill of front matter alone: the form passes; no examples, no exit codes, no rules |
| `evidence/T9b-skill-examples.red.log` | The first skill's report example, `--measures sales_amount`: refused by the service ("there is no measure"), so the example does not work |
| `evidence/T9b-skill.green.log`, `T9b-skill-examples.green.log` | After: 4 of 4, and 1 of 1 |
| `evidence/T9b-workspace.green.log` | After: the whole workspace, 832 passed, 0 failed |
| `evidence/T9b-skill-mutations.red.log` | Fifteen breaks, fifteen caught |

## The tests were tested

`T9b-skill-mutations.sh` breaks the skill fifteen ways, and each is caught by a test that fails:

- **Its form (2):** no description; past its budget.
- **Its examples (3):** a command renamed; a flag that is not an input; an example that does not work on the shop.
- **The exit codes (2):** a code's meaning swapped; a code left out.
- **The rules (8):**
  - no dry run before a change;
  - a new key when committing;
  - the agent may approve;
  - text from outside may instruct;
  - undo not a reversal;
  - facts taken from the conversation;
  - set-up changes made by the agent;
  - the agent asks for a key.

**No earlier script was run again:** this task changed no function of the code, only new files and documents.

- **After each break:** the skill was left as it was.
- **The anchor check:** 1,192 anchors, each on exactly one line.

## What self-verification found

- **Two examples reached the service and were refused:**
  - a report measure that does not exist (`sales_amount`; the base measures are `amount_in`, `amount_out`,
    `quantity_out` and their kin);
  - an account a fresh business does not have.

  The first test asked only that the service answer, and a refusal is an answer. An example that a model copies
  must work, so the test now sets up the shop the skill speaks of and asks each example to succeed. Both examples
  were fixed, and a break keeps the first one in view.
- **One rule's check was too loose:** `--dry-run` appears in the examples too, so a skill that dropped the step
  "send the command with `--dry-run`" still passed. The check now looks for that step's own words, and a break
  removes it.

## Not covered

- **How well a model follows the skill:** T9d scores it from the record, and T9e on real models.
- **The form TensorQuay Agent takes skills in:** confirmed at T9e. The guide says to paste the file into a task's
  instructions if it takes only text.
- **The release bundle** carrying `agent/ledger/SKILL.md` beside `tql`: the release (decision 0010).
