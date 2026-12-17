# Verification report: M6, task 9: the schema order, the release gate, the operator notes

| | |
|---|---|
| Milestone | M6 Foundation exit |
| Task | T9 of `docs/design/m6-foundation-exit.md` ("Task 9 in detail"; section 11) |
| Cases | DEP-002; BLD-014 and BLD-015 (new); the release gate of section 11 |
| Date | 5 December 2026 |
| Verdict | **Verified.** Every foreign key points to its own schema or a lower one (DEP-002, planned from M2 and found unbuilt). The history passes the publish check, which now also refuses private paths, outside e-mail addresses and real phone numbers. The release gate passes on the repository. The operator notes are written, each claim checked against the code. What a script cannot settle is left for the founder: the trademark search (written up), the protection of `main`, and the go |

## What was built

- **`TestDb::foreign_keys_out_of_order`** reads the catalog after the migrations and names each key that points upward
  or across modules, and each table in `reporting`.
- **`scripts/scan-secrets --publish-check`** also refuses, anywhere in the history:
  - a private path;
  - an e-mail address other than the project's and the reserved example domains;
  - a phone number written with its country code, outside the fixtures' made-up ranges.

  It reads the list of private names from the repository's common folder, so it works in a worktree.
- **`scripts/release-gate`** names each failing piece:
  - the publish check;
  - the Apache-2.0 licence;
  - README, CONTRIBUTING, SECURITY, CODE_OF_CONDUCT, the issue and pull request templates;
  - the PRD's status line.
- **The public files**, written for a stranger.
  - The README gained a status table and a quick start. The quick start was run word for word on a fresh database:
    two accounts, a sale answered with its two balances, the balance list, the commands, and the same sale sent again
    answered `replayed: true`.
- **`docs/OPERATING.md`:** settings, the first start, health and status, the log, the nightly jobs, backup and restore,
  upgrading, and the limits measured in task 8.
- **The PRD's status line** says what is true.
- **The service's refusal of an address beyond this machine** gave a stale reason ("until there are credentials, M3").
  It now gives the real one: until the service speaks TLS, a credential must not cross a network.

## What it must do

| Case | Test | Result |
|---|---|---|
| DEP-002: the migrations point no key upward or across | `dep_002_the_migrations_point_no_key_upward_or_across` | Passed |
| A key planted from `foundation` to `kernel` is named | `dep_002_a_key_from_foundation_to_kernel_is_named` | Passed |
| A module points down to `control`, never across to another module | `dep_002_a_module_points_down_to_control_but_never_across_to_another_module` | Passed |
| A table in `reporting` is named | `dep_002_a_table_in_reporting_is_named` | Passed |
| BLD-014: the project's address, the example domains and the made-up numbers pass; a private path, another address and a real-looking number are each refused; digits without a country code are not taken for a number; the list of names is read in a worktree | `scripts/tests/guard_test.sh` (6 cases) | Passed |
| BLD-015: the gate passes with every piece; names each missing file, the missing issue templates, another licence, an Apache licence of another version, the stale status line, a failing publish check | `scripts/tests/guard_test.sh` (10 cases) | Passed |
| The release gate on this repository | `scripts/release-gate` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9-dep-002.red.log` | Before the code: the catalog check does not exist |
| `evidence/T9-gate.red.log` | Before the code: 13 guard cases fail (no new refusals, no gate, the worktree's list not found) |
| `evidence/T9-gate.green.log` | After: the catalog's tests, the guard tests (60) and the gate on this repository |
| `evidence/T9-gate-mutations.red.log` | Eleven breaks, eleven caught |

## The tests were tested

Eleven breaks in `T9-gate-mutations.sh`, each caught:
- a key may point one schema up;
- a module may point to another module;
- a table in reporting is not looked for;
- a private path is let through;
- any e-mail address is let through;
- any phone number is let through;
- the list of private names is looked for in `.git` only;
- the gate ignores the publish check;
- the gate takes any licence;
- the gate forgets the code of conduct;
- the gate takes the stale status line.

## What self-verification found

- **The first run of the breaks missed "the gate takes any licence".** The test used an MIT licence, which the gate's
  "Apache License" check alone refuses, so the version check went untested. An Apache licence of version 1.1 is now
  refused by a case of its own.

- **The first phone rule took 41 digests in the history for phone numbers:** diff lines begin with `+`, and SHA-256
  digests often begin with digits. A number must now stand alone, and its country code never begins with 0. Step
  numbers written `+00001` were the last false hits.
- **The list of private names was read from `.git/info`,** which a worktree does not have (its `.git` is a file). The
  check was failing there for the wrong reason.
- **Two lines of the first draft of the operator notes were not true.** It said requests are logged (they are not:
  every command is in the record) and misquoted the newer-schema refusal. Both were corrected against the code.

## For the founder

- **The name:** a first screen found no "TensorQuay" anywhere. Neighbours are TENSORWAVE AI, TENSORBAY, TENSORZERO,
  CRYPTOQUAY and TensorQ, and Red Hat's Quay registry. The recommendation is a free check of the official US and
  Singapore registers before the repository goes public.
- **The protection of `main` and GitHub's private vulnerability reporting** are set when the repository is public.
- **The address in the code of conduct** (`dev@tensorquay.com`) must be one somebody reads.
- **The go.**
