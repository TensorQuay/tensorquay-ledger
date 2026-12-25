# Contributing to TensorQuay Ledger

Thank you for looking. Ledger keeps a small business's record, so it is built slowly and checked hard. These are the
rules every change follows, ours included.

Ledger is meant to be extended by people who know a business function well: HR and payroll, stock, sales and
invoices, customers, a country's tax and filing rules, the way one trade works. You do not have to know the whole
code base to add one of these. This page says what you can add, how to propose it, and how a change is accepted.

## What you can contribute

Ledger grows by five kinds of extension ([decision 0020](docs/decisions/0020-how-a-business-function-plugs-in.md)).
Each has its own place, and none of them changes the core.

| Kind | What it holds | Where | Open |
|---|---|---|---|
| **Pack** | Data, not code, in one text file: a country's rates, bands, holidays and required fields; a trade's document types, roles and fields; a module's starter set-up | `packs/`: how to write one is in [docs/PACKS.md](docs/PACKS.md) | Now |
| **Rules as test cases** | A business rule written as a case: what is given, what is done, what must follow. You need no code for this: someone can build from your case | `docs/design/test-cases/` | Now |
| **Module** | One business function (for example Leave, Purchases, a customer pipeline): its commands, records, jobs and reports, in its own crate and its own schema, plugged into the command gate | `crates/ledger-mod-<name>` ([decision 0018](docs/decisions/0018-modules-plug-into-the-gate.md)) | When the module plug-in point is merged (task T2c of [M8](docs/design/m8-shop-track.md)); propose now |
| **Country adapter** | One government's file format and the way it is sent, for one filing | With its design | Propose first |
| **Fixes, tests, documents** | A bug fixed with the test that shows it; a clearer page | Anywhere | Now |

Not taken: a change to the kernel or to the expression language without a design decision agreed first; anything that
works for one customer only (a business's own rules are its set-up, made through commands, not code); and anything
that writes around the command gate.

A module may use the gate, the foundation services, the kernel and the API. It may not read another module's tables,
change the kernel, or hold anything specific to one country or one trade: that belongs in a pack. Decision 0020 says
what a module may add and what it may not.

## Propose first

Before you build a module or a country adapter, open an issue with the **extension** template. Say who uses it, which
records and commands it needs, the rules it must keep, and the first cases you would test. A maintainer answers with
where it fits, what already exists that it should use, and anything that would stop it being taken. This saves you
from building something we cannot merge.

A pack, a test case or a fix needs no proposal: send it.

## If you know the business but not the code

The most useful thing an expert can give is the rules, written down exactly: how leave is earned and carried over,
how a refund changes stock and tax, which fields a government's form wants and in what format, with the source. Write
them as cases in the table format of `docs/design/test-cases/`, or in an issue with the **idea** template, with real
figures made up for the example. Each case becomes a test before any code is written.

## The rules of the build

1. **Test first.** Write the test that shows what is missing, run it, and see it fail for the right reason. Then write
   the code, and see it pass.
2. **Every change is verified, and the proof is kept.** A change to code comes with a verification report under
   `verification/` that says what was built, which tests show it, and where the red and green runs are kept
   (`scripts/verify <milestone> <name> red|green -- <command>` records them). See
   [the development rules](docs/DEV-RULES.md).
3. **The tests are tested.** A verification report names the deliberate breaks of its code
   (`verification/**/*-mutations.sh`) and shows that each one makes a test fail.
   When your change touches a line that an older break aims at, `scripts/break-again <break script> [<words>]` runs that
   break again by the tests that saw it last time, and by every test before it says "missed".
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
scripts/dev-db up
scripts/check
git config core.hooksPath .githooks
```

The first line starts a PostgreSQL of your own, on this machine only. `scripts/check` runs the format, the lints, every
test, the tools' tests and the scans. The last line sets the project's hooks: the check and the message rules, at each commit.

`scripts/check` must pass before a pull request is reviewed. `scripts/capped` runs a command with limits on memory
and parallel jobs, for a small machine: `LEDGER_MEM_MAX` (12G) and `LEDGER_BUILD_JOBS` (4).

## Before you open a pull request

`scripts/check` tests each part. The end-to-end run tests them together, as one shoe shop meets them: through `tql`, by an
owner, a manager, staff and agents, with the right answers worked out by hand. Run it on what you built:

```
scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/end-to-end --draft
```

It takes about two minutes, makes shops of its own in the development database and takes them down again. It needs Python 3.10
or newer, and nothing to install for it. Its last lines say how many checks hold, and it exits 0 only when all of them do.

**When a check fails:**

- Read its words and the line `saw:` below it. The words say what a shop may count on; `saw:` is what your build answered.
- **Is it about your change?** Then one of the two is wrong. If it is the check, change it in your pull request and say why.
  Never make it say more than it tests.
- **Isn't it?** Run it on `main` too. If it fails there as well, the fault isn't yours: say so in your pull request, and open
  an issue with the check's words and its `saw:`. If it holds on `main`, it is about your change after all.
- "But a whole run has ... checks": one was added or lost. When you add one, raise the number in
  `verification/end-to-end/run.py`. When you didn't, a step ended early.

**A change to a command, a rule or a pack** adds a check here, in the file of its subject under `verification/end-to-end/`. The
expected figure is worked out by hand and written beside it; nothing expected is ever read from Ledger.

`scripts/end-to-end` without `--draft` does the same on a real install, with https, a backup restored and, where there is a
browser, the approval page. It needs Docker and 20 GB free, and takes about four minutes once the programs are built. You need it only when you change
`scripts/install`, `scripts/backup`, `scripts/restore`, https or the approval page. A maintainer runs it before each release,
with `--from`: an older version's shop brought up to the new one. It is not part of `scripts/check`, which needs no install.

## Sign your work

Every commit carries a sign-off: a last line `Signed-off-by: Your Name <you@example.com>`, with the name and address
of the commit's author. `git commit -s` adds it. By signing off you certify the
[Developer Certificate of Origin](DCO): that you wrote the change, or otherwise have the right to submit it, under this
project's license. Ledger is under the [Apache License 2.0](LICENSE); what you contribute is under the same license.
No other agreement is asked of you.

Commit under your own name. Use an address you are happy to see in public: it stays in the history.

## A pull request

- One change per pull request, with its verification report.
- The commit message says what changed and why, starting with its kind: `feat`, `fix`, `docs`, `test`, `refactor`,
  `build` or `chore`. A code change names its report: `Verified-by: verification/<milestone>/<report>.md`. The last
  line is your sign-off.
- Describe how you checked it, and anything you did not check.
- A maintainer reviews every pull request against the rules above and the design it belongs to. Expect questions:
  the record a business keeps for years depends on them.

## Reporting a problem

- A bug or an idea: open an issue with one of the templates.
- A security problem: **do not open an issue.** See [SECURITY.md](SECURITY.md).

By taking part you agree to the [code of conduct](CODE_OF_CONDUCT.md).
