# TensorQuay Ledger

**A small, strict system of record for a small business, built for AI agents to work through.** Stock, sales,
invoices and customers first, on PostgreSQL. Open source, Apache-2.0.

**Agent-native software:** the agent does the work; deterministic rules, policies and workflows decide what is
allowed and what is true. The command-line interface is the first interface, for agents, scripts and people.

## Status

Version 1 is in development, test first, one milestone at a time. Each milestone's proof is kept in `verification/`:
its reports, the red and green runs, the deliberate breaks that its tests catch, and a hand-check sheet.

| Milestone | What it gives | State |
|---|---|---|
| M0, M1 | The ground: the crate graph, the guardrails, a walking skeleton from `tql` to the database | Done |
| M2 | The kernel: entries that balance, holds, documents, history, an audit chain of every event | Done |
| M3 | Access: units, dimensions, actors and credentials, roles, scope, limits, field classes | Done |
| M4 | The gate and `tql`: one door for every command, state tokens, rules, approvals, failures | Done |
| M5 | The business's own fields, expression rules, rate tables and calculations, each explained | Done |
| M6 | The foundation's exit: nightly self-checks, attack tests, backup and restore, budgets measured | Done |
| M7 | Shared services: packs, reports, guided set-up, import and export, documents as PDF, agent tools over the command line and MCP, an approval page with a code from an authenticator app | Done |
| M8 | The first shop: stock valued at average cost, sales and invoices, customers, the Singapore GST pack, a fashion pack, running beside a shop's current tools | In progress |
| M9 | People: employees, leave, hours | Next |

This is an early preview, published while version 1 is built. A milestone is called done here only when it also holds
together with all the others on a real install: `scripts/end-to-end` makes one, works a shoe shop through it, and compares
every shelf and every account with sums worked out by hand. On 25 December 2026 all of its 554 checks held, from a fresh
clone of this repository, and a shop that began on the oldest public version came through the upgrade with its books
unchanged. The first run of this kind, on 22 December, had found faults where M5, M6 and M7 meet; those were reopened, and
are closed now ([what was run](verification/M8/end-to-end.md)). M8 is still being built. What we know doesn't work yet, and
what to do meanwhile, is in [known issues](docs/KNOWN-ISSUES.md). There is no release yet. It is not ready to keep a real
business's books.

## Trying it

You need the Rust toolchain named in `rust-toolchain.toml`, Docker, `jq`, `curl` and `git`. In a clone of this repository:

```
scripts/dev-db up
set -a; . .dev/db.env; set +a
scripts/capped cargo build
target/debug/ledgerd migrate
target/debug/ledgerd init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file .dev/owner.credential
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve &
until curl -fs http://127.0.0.1:7460/v1/health; do sleep 1; done

export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql
tql account add --code CASH --name Cash --kind money --currency SGD --key a1
tql account add --code SALES --name Sales --kind money --currency SGD --allow-negative true --key a2
tql journal post --kind money --line account=CASH,currency=SGD,amount_minor=4000 \
                 --line account=SALES,currency=SGD,amount_minor=-4000 --key s1
tql balance list
```

That is a PostgreSQL of your own, on this machine only, a business, and its first S$40.00. The settings with the database's
passwords are in `.dev/db.env`, which git ignores. `tql commands` lists every command, and `tql describe journal post` says
what one takes. When you are done, `kill %1` stops the service, and `scripts/dev-db down` removes the database.

**To see it as a shop does,** go on with [a shop's first day](docs/SHOP-DAY.md): goods with sizes, a delivery, sales, a return,
an invoice, the evening's drawer, a count. Leave out the two accounts and the journal above: the shop's packs bring theirs.

An answer is a table on your screen and JSON to a program. A command sent again with the same key is answered from the record, not done twice.

`scripts/check` runs every test. `scripts/end-to-end --draft` runs a whole shop through what you built, in about two minutes, and
compares it with sums worked out by hand ([how](CONTRIBUTING.md#before-you-open-a-pull-request)). The [operator notes](docs/OPERATING.md) say how to run Ledger for a business:
the nightly checks, backup and restore, upgrades and the measured limits.

## Documents

- [A shop's first day](docs/SHOP-DAY.md): every command a small shop needs, in order, each one run by the tests
- [An online shop's first day](docs/SHOP-ONLINE.md): the platform's files brought in, from the products to the payout
- [Known issues](docs/KNOWN-ISSUES.md): what doesn't work yet, and what to do meanwhile
- [Product requirements](docs/PRD.md): what Ledger is, who it is for, and the requirements for version 1
- [High-level architecture](docs/ARCHITECTURE.md): the command gate, the kernel, rules, packs, the reporting model
  and the `tql` command-line interface
- [Verification plan](docs/VERIFICATION.md): end-to-end proof on whole-business scenarios, simulated and real
- [Detailed design](docs/design/README.md): one document per phase, each with a development plan, database,
  services, messages, audit, access control, diagrams, contracts, failure modes and operations
- [Exploration](docs/design/EXPLORATION.md): what proven systems do, the options weighed and the choices made
- [Design review](docs/design/DESIGN-REVIEW.md): every requirement traced to the design, and what is still open
- [Development plan](docs/design/DEV-PLAN.md): the order of work, milestone by milestone
- [Development rules](docs/DEV-RULES.md): test first, self-verification, a verification report with evidence for
  every function and module
- [Writing a pack](docs/PACKS.md): a pack's file, section by section, for anyone bringing a country or a trade

## The family

| Product | Its one job |
|---|---|
| TensorQuay Engine | Runs the models, on your own machine |
| [TensorQuay Agent](https://github.com/TensorQuay/tensorquay-agent) | Does the work |
| TensorQuay Ledger | Keeps the record and enforces the rules |

## Contributing

If you know a business function well (HR and payroll, stock, sales, customers, a country's tax and filing rules),
you can add to Ledger without changing its core: packs, rules written as test cases, and modules once their plug-in
point is merged. See [CONTRIBUTING.md](CONTRIBUTING.md). Every commit is signed off ([DCO](DCO)). To report a security
problem, see [SECURITY.md](SECURITY.md).

## Licence

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
