# Verification report: M7, task 7b, part 2: `tql setup`

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T7b of `docs/design/m7-shared-services.md` ("Task 7 in detail"), part 2 of 2 |
| Cases | P1-01 ("a new business answers a few questions and is ready for its first sale"), F-IN-4; SET-012 to SET-018, SET-022, SET-023 |
| Date | 10 and 11 December 2026 |
| Verdict | Passed. 916 tests pass (928 with the fault points); 35 breaks of 35 caught, and 130 of 130 in six earlier scripts run again. A business is set up from the set-up's own questions, end to end through `tql` |

## What was built

- **Three reads reach the set-up** (group `configuration`, registry `m7.15`); they change nothing:
  - `setup.questions`: the questions in order, each with its default (the first day's: tomorrow by the business's
    clock) and how one line answers it (`form`); the currencies the set-up knows.
  - `setup.answer --question <code> [--line <text>] [--answers <text>]`: the answers so far with one line's answer
    in them, as a file's text, and the answer as read; or refused, naming the question and why. No line takes the
    default.
  - `setup.plan --answers <text>`: the business's name, the answers' digest, the profile they make, each opening as
    the `journal.post` it is with its key, and the next steps in `tql`'s words; or refused, naming each question at
    fault.
- **They are served from the pure set-up** (`ledger-control::setup`): `answer_line` reads one line by the question's
  shape (codes split on commas and spaces; places as `CODE name; ...`; amounts as `CODE amount; ...`, or one amount
  when money is kept in one place) and judges it by `Answers::parse`, keeping only that question's faults; `plan_of`
  gives the plan.
- **`tql setup`** makes the set-up as the person who runs it: `setup.plan`, then `profile.apply` with the key
  `setup:<digest>:profile`, then each opening's `journal.post` with its own key. Its answer names the business, the
  digest, the profile's outcome, each opening (replayed or not) and the next steps.
  - `--answers <file>`: from a file; `--dry-run`: the profile's steps and the openings listed, nothing made.
  - `--ask [--save <file>]`: the questions on standard error, the answers read from standard input line by line,
    each checked by the service and asked again with why when refused; written to `setup.toml`, never over a file
    that is there; then applied. Input that ends early: refused, nothing written, nothing made.
  - Neither, on a terminal: asked, the plan shown, then "Apply? [y/N]". Neither, without a terminal: refused at once,
    exit 4, with the usage: an agent never waits on a prompt.
- **The skill** (`agent/ledger/SKILL.md`, "A new business"): the agent asks the questions in the conversation, checks
  each with `setup answer`, and shows the owner the dry run; the set-up is the owner's.
- **`docs/OPERATING.md`**, "Set up a new business": the three ways, the file, what it makes, who may, and what comes
  next.

## What it must do

| Case | Test | Result |
|---|---|---|
| SET-012 (P1-01): `tql setup --answers setup.toml` on a new business: exit 0; the profile export holds `BUGIS`, `LOC-BUGIS`, `CASH`, `SALES`, `OPENING`, `BND-OPENING`, `cashier`; `CASH` holds SGD 200.00; the next steps given | `set_012_and_014_a_business_set_up_from_its_answers_and_again` | Passed |
| SET-012: a step refused stops the set-up with that step's answer: a business with a role `cashier` of its own; no opening posted | `set_012_a_step_refused_stops_the_set_up` | Passed |
| SET-013: ready for the first sale: the items and the stock counted before the first day imported (`--fixed "effective_at:2026-12-13T00:00:00+08:00"`), a pair sold for cash: `LOC-BUGIS` 4 and 3, `CASH` 259.00, `SALES` -59.00 | `set_013_ready_for_the_first_sale` | Passed |
| SET-014: the same answers again: no new event, every step a replay, the same digest | `set_012_and_014_...` | Passed |
| SET-015: `--dry-run` lists the profile's steps and the openings (at the day before's start, `+08:00`); nothing made | `set_015_and_017_a_dry_run_and_no_terminal` | Passed |
| SET-016: `--ask` from standard input: an empty line takes `[SGD]`; `owner` refused with why and asked again; the same digest as the file's; `setup.toml` written | `set_016_and_023_the_questions_from_standard_input` | Passed |
| SET-017: no `--answers` and no `--ask`, standard input not a terminal: exit 4 naming both, nothing asked, written or made | `set_015_and_017_...` | Passed |
| SET-018: a person whose role is `staff` is refused (exit 5) by each read and by `tql setup`, no event | `set_022_the_set_up_s_three_reads`, `set_018_only_the_configuration_group_sets_up` | Passed |
| SET-022: the three reads: questions in order with tomorrow's default and each form; one line answered (the default, `MYR`, `SG` refused exit 4 naming `currency`); the plan with the business's offset; a plan at fault naming `currency` and `first_day`. Pure: each shape read from a line, bad lines refused by their question alone, the plan's next steps | `set_022_the_set_up_s_three_reads`, `set_022_a_line_answers_its_question`, `set_022_the_plan_of_whole_answers` | Passed |
| SET-023: `--ask` with `setup.toml` there: exit 4 before the first question, the file as it was, nothing made; input ending early: exit 4, nothing written or made | `set_016_and_023_...` | Passed |
| The skill's examples answered by the service (`tql setup questions`, `tql setup answer ...`); the registry (`m7.15`) | `agent_skill.rs`, `registry_version.rs` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-services --test setup_answers
scripts/capped cargo test -p ledger-gate --test setup_reads --test registry_version
scripts/capped cargo test -p ledgerd --test setup --test agent_skill
CARGO_INCREMENTAL=0 timeout 14000 verification/M7/T7b-setup-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7b-lines.red.log` | Before `answer_line` and `plan_of` (each refusing, "not built yet"): the two pure tests fail |
| `evidence/T7b-lines.green.log` | After: they pass |
| `evidence/T7b-reads.red.log` | Before the reads: "there is no read setup.questions" |
| `evidence/T7b-reads.green.log` | After: the reads' test passes |
| `evidence/T7b-tql-setup.red.log` | Before `tql setup`: all five end-to-end tests fail, "there is no command or read setup" |
| `evidence/T7b-tql-setup.green.log` | After: they pass |
| `evidence/T7b-part2.green.log` | The whole workspace, built again from clean: 916 passed, 0 failed (1 ignored: the scored runs on a real model, by hand) |
| `evidence/T7b-setup-mutations.red.log` | 35 of 35 |
| `evidence/T7b-part2-rerun-*.red.log` | Six earlier break scripts run again on part 2's code: 130 of 130 caught |

## The tests were tested

Thirty-five breaks in `T7b-setup-mutations.sh`. Each was caught by a test that fails, none by a build that fails:

- **One line answers one question (9; SET-022):**
  - a line answers another question;
  - an empty line does not take the default;
  - the first day's empty line is not tomorrow;
  - codes are split on commas only;
  - a place's name is its code;
  - one amount is never the one place's;
  - the amounts are put in `[setup]`;
  - a line's own faults are not told;
  - questions not answered yet are judged.
- **What the whole answers come to (3; SET-022):**
  - the plan has no openings;
  - the openings take effect on the first day itself;
  - a cashier is granted everywhere.
- **The three reads (8; SET-022) and who may run them (SET-018):**
  - the first day's default is today;
  - tomorrow is the day after;
  - the plan is at UTC, not the business's offset;
  - a line is read as its question;
  - the answers so far are dropped;
  - an opening has no key;
  - a fault is a refusal, not a bad input;
  - staff may set up.
- **The opening stock through the service (1; SET-019 end to end, in SET-013):** an opening row is checked against no
  account.
- **`tql setup` (14; SET-012 to SET-017, SET-023):**
  - the set-up's reads are not reached by their words;
  - without a terminal, the questions are asked anyway;
  - `--ask` writes over a file;
  - the answers asked are not written;
  - a dry run applies, or asks instead of answering;
  - the profile's key differs each run;
  - an opening is posted as a dry run;
  - an opening is named by the account it comes from;
  - an opening replayed is not said;
  - the default is not shown in brackets;
  - the answers so far are not sent;
  - the answers kept are the answer alone;
  - a refused answer stops the set-up.

**Six earlier scripts were run again,** each because part 2 changed or moved the code its breaks sit in. They were
found by a scan of every break script's anchors against part 2's changes: an anchor within 25 lines of a changed line.

| Script | Caught | Why again |
|---|---|---|
| M7 `T7b-answers` | 34 of 34 (second run; the first caught 33 and could not run one: its line had moved into the shared function, so the break was re-pointed to the opening's `effective_at`) | Part 1's set-up: each question gained its one-line form, and the openings' time moved into a function the plan shares |
| M7 `T7a-profile` | 33 of 33 | `tql setup` is read before `tql profile`, just above its words |
| M7 `T9b-skill` | 15 of 15 | The skill gained "A new business", between the lines these breaks change (above it and in "Never" below) |
| M7 `T10b-link` | 18 of 18 | The same: its break on the approval link's line is in that "Never" section |
| M4 `T8-tql` | 18 of 18 | `tql`'s request was moved into its own function (`send`) for the set-up's reads |
| M3 `T3-actors` | 12 of 12 | The same move: the credential is sent from `send` |

- **Moved onto part 1 as merged:** part 2 was written on part 1 before part 1's last fixes; those were kept (a money
  row of 0 tried by the import planner's test, the two breaks on the core's `manager`), and part 2's own versions of
  the files it changed.

## What self-verification found

- **The core already ships `manager`.** The first end-to-end run (SET-012) was refused at the profile's second step:
  "the code manager is already used by a role". The set-up made its own `manager`, which part 1's pure tests could not
  see. A starting role now says whether the core ships it; nothing is made for the core's.
- **The gate refuses an empty text input** ("is not text"), so "no line" and "no answers yet" are inputs left out,
  not empty: the reads' descriptions and the design say so, and `tql` leaves them out.
- **`tql setup questions` was taken by the set-up itself:** the skill's example, run against the service, was refused
  by `tql setup`'s own words. Only `tql setup` alone or with its flags is the command; `tql setup <word>` is a read.
- **A line no break could reach:** an answer's file was given its format twice; the first was removed.
- **Part 1's script, run again, could not run one break:** "an opening takes effect on the first day" named the line
  that part 2 moved into `opening_time`, which the plan shares (part 2's own script breaks it there). It now breaks
  where the openings use it, their `effective_at`; the script was run again.
- **Writing the breaks:** the three reads each named their group by the same line as other reads, so none could be
  broken alone; they now share one constant, `SETUP_GROUP`. SET-014 now checks each step said it was a replay, not
  only that no event was made.

## Not covered

- **The terminal's own path** (`tql setup` alone on a terminal: the plan shown, "Apply? [y/N]") is not run by a test:
  no test has a terminal. Its parts are the dry run's and the apply's, both tested.
- **`--answers` with `--ask`, or `--dry-run` without `--answers`,** are refused as usage; no test gives them.
- **Install** (task 7c): a new machine from nothing to `tql setup`.
