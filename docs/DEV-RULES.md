# TensorQuay Ledger: Development Rules

| | |
|---|---|
| Status | Binding. Hard rules set by the founder on 24 November 2026 |
| Applies to | Every change to code, migrations, cases and scripts in this repository |
| Reads with | `design/DEV-PLAN.md` (the order of work), `VERIFICATION.md` (how Ledger is proven) |

## 1. The hard rules

1. **Phase by phase.** Work follows the milestones of `design/DEV-PLAN.md` in order. A later milestone does not
   start while an earlier one is not verified.
2. **Test first.** Every function and every module is built red, green, refactor:
   - write the test or the case;
   - run it and keep the failing run (red);
   - write the code;
   - run it and keep the passing run (green);
   - clean up with the tests still green.
3. **Self-verification is a must.** The developer proves the work before calling it done. "It should work" is not a
   state; only "verified" and "not verified" exist.
4. **Every function and module has a verification report with evidence.** The evidence is run logs and screenshots.
   No report, not done.
5. **Evidence comes from running, never from writing.** Logs are captured by the verify script, with the commit,
   the time and the tool versions. Every evidence file is listed with its SHA-256 in a manifest.
6. **Failures are kept.** A failing run is evidence too. A report states plainly what failed and what was not
   verified.
7. **One door.** From the first line of code, the record is written only through the gate and the kernel functions.
8. **Nothing merges on a red check.** The check command runs format, lint, every test, the case suite, and the
   audit of reports and evidence.
9. **A decision record before the code it concerns** (`decisions/`).
10. **Documents stay true.** A change that alters a design updates the design in the same change.
11. **Capped builds.** Compile and test jobs run with a limit on memory and on parallel jobs.
13. **No secret and no private information, ever.** The repository is to be public. No credential, key, token or
    password, no file that holds them, no private name, address or path is committed: not in code, not in a test, not
    in a document, not in evidence. Tests that need a secret build a false one from pieces. Configuration that needs a
    real one reads it from the environment at run time.
12. **Commits.** Commits made by the team carry the project's identity, `TensorQuay <dev@tensorquay.com>`, as author
    and as committer; a maintainer's clone says so with `git config ledger.maintainer true`, and its commit hook then
    refuses any other identity. A contributor commits under their own name. Every commit, ours included, is signed off
    by its author (`git commit -s`; the Developer Certificate of Origin, `DCO`). One task, one commit. A commit that
    changes code or migrations names its report in a `Verified-by:` line. Hooks are never bypassed. No attribution
    lines; no private names or paths in any file.

## 2. The verification report

One report per task of a work package (a module). Function-level tests appear in it by name, with their results
taken from the logs.

| Part | Content |
|---|---|
| What was built | The module and its functions, in two or three lines |
| What it must do | The requirement ids and the case ids it satisfies |
| Run it again | The exact commands, so anyone can repeat the proof |
| Red | The failing run before the code: the log file and one line on why it failed |
| Green | The passing run after the code: the log file and the counts of tests and cases |
| Screenshots | The files, each with one line on what it shows |
| Not covered | What this report does not prove, and known limits |
| Environment | Commit, toolchain versions, operating system, date and time |
| Verdict | Verified, or not verified, with the reason |

**Where.** `verification/<milestone>/<package>-<name>.md`, with its evidence in
`verification/<milestone>/evidence/` and the hashes in `verification/<milestone>/MANIFEST.sha256`.

**When.** Before the commit that completes the task. A milestone closes with a summary report that links every
report in it and states the result of the milestone's exit test.

## 3. What counts as evidence

| Evidence | For | How it is made |
|---|---|---|
| A run log | Every test and case run | Captured by `scripts/verify`, whole and unedited |
| A terminal screenshot | Command-line work | An image of the captured session, made from the log by `scripts/term-shot` and labelled with the log it came from |
| A screen screenshot | Anything with a screen: a rendered page, a document, later the counter till | Taken from the real screen or the rendered file |
| A database proof | Kernel and gate work | The query and its result in the log: balances, events, the hash chain |

A screenshot never replaces its log; the log is the authority, the image is for the reader. The capture tool
changes one thing in a log: the repository's own path, the home directory and the temporary directory become `.`,
`~` and `<tmp>`, so no private path enters the repository.

## 4. How the rules are enforced

| Rule | Enforced by |
|---|---|
| Nothing merges on a red check | The pre-commit hook runs the check command |
| A report for every change to code | The commit-message hook refuses a commit that changes code or migrations without a `Verified-by:` line naming a report that exists |
| Evidence is real | The check command recomputes every hash in every manifest and fails on a difference, a missing file, or a file git does not track |
| Evidence tells the truth | A log named green must record a pass and a log named red a failure; a report may name only evidence that exists |
| The developer reads the evidence | Before a commit, the developer reads the captured logs and looks at the images; a passing exit code is not enough |
| No secret, no file that holds secrets | The commit hook scans what is staged, and the check scans every tracked file, with `scripts/scan-secrets`. It names the file and line and never prints the secret |
| The project's identity on every commit of ours | In a maintainer's clone, the commit hook refuses a commit made under any other identity than the one in `.githooks/identity`; the check before publishing reads the author and committer of every commit, and accepts another identity only on a commit its author signed off |
| Every commit signed off | The commit-msg hook refuses a commit without its author's `Signed-off-by:` line; `scripts/check-signoff <range>` checks a pull request's commits |
| The history is clean before it is public | `scripts/scan-secrets --publish-check` scans every version of every file and every commit message, for secrets and for the names on the machine's own list. It must pass before the repository is first pushed |
| No attribution lines, no private names or paths | The hooks scan the message and the staged files. Private paths are refused by the hook itself; private names by a list kept on each machine, outside the repository |
| A pack in main never changes | `scripts/check-packs`, run by the check, compares every pack but those for tests with main: a shop holds the digest of the file it installed. A change is a new version |
| Capped builds | Builds and tests are started through `scripts/capped` |
| The crates depend only as the design allows | `scripts/check-crate-graph`, run by the check, compares the real crate graph with the table of `design/DEPENDENCIES.md` |
| The database of development holds no shared secret | `scripts/dev-db` makes its passwords on the developer's machine, in a file git ignores; the check fails without the database and never skips the tests that need it |

## 5. Who verifies

- The developer verifies their own work and writes the report.
- Anyone can repeat the proof from the report's commands.
- The founder reviews the reports at each checkpoint of `design/DEV-PLAN.md`.
