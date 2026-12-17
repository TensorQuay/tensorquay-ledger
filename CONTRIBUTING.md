# Contributing to TensorQuay Ledger

Thank you for looking. Ledger keeps a small business's record, so it is built slowly and checked hard. These are the
rules every change follows, ours included.

## The rules of the build

1. **Test first.** Write the test that shows what is missing, run it, and see it fail for the right reason. Then write
   the code, and see it pass.
2. **Every change is verified, and the proof is kept.** A change to code comes with a verification report under
   `verification/` that says what was built, which tests show it, and where the red and green runs are kept
   (`scripts/verify <milestone> <name> red|green -- <command>` records them). See
   [the development rules](docs/DEV-RULES.md).
3. **The tests are tested.** A verification report names the deliberate breaks of its code
   (`verification/**/*-mutations.sh`) and shows that each one makes a test fail.
4. **One door.** Every write goes through the command gate and the kernel's functions. Nothing writes a table
   directly; no code path skips the rules, the permissions or the audit chain.
5. **Nothing secret, nothing private.** No key, token, password, private address or real person's details in code,
   tests, fixtures, logs or commit messages. Fixtures use the example domains and the made-up numbers you will find in
   the tests.
6. **A dependency is a decision.** A new crate, or a new edge between crates, needs a reason written down
   (`docs/design/DEPENDENCIES.md`); the check refuses an edge the design does not allow.

## Running the check

You need the Rust toolchain named in `rust-toolchain.toml`, Docker (for a local PostgreSQL), `jq` and `git`.

```
. .dev/local.env 2>/dev/null; scripts/dev-db up     # a PostgreSQL of your own, on this machine only
scripts/check                                       # format, lints, every test, the tools' tests, the scans
```

`scripts/check` must pass before a pull request is reviewed. `scripts/capped` runs a command with limits on memory
and parallel jobs, for a small machine.

## A pull request

- One change per pull request, with its verification report.
- The commit message says what changed and why, starting with its kind: `feat`, `fix`, `docs`, `test`, `refactor`,
  `build` or `chore`. A code change names its report: `Verified-by: verification/<milestone>/<report>.md`.
- Describe how you checked it, and anything you did not check.

## Reporting a problem

- A bug or an idea: open an issue with one of the templates.
- A security problem: **do not open an issue.** See [SECURITY.md](SECURITY.md).

By taking part you agree to the [code of conduct](CODE_OF_CONDUCT.md).
