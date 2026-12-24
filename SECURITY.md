# Security

Ledger holds a business's records and money. If you find a way to read or change what you should not, to write past
the command gate, to break or forge the audit chain, or to make Ledger reveal a secret, please tell us privately.

## How to report

- **Use GitHub's private reporting:** the **Security** tab of this repository, then **Report a vulnerability**. Only
  the maintainers see it.
- **Do not open a public issue,** pull request or discussion about it until it is fixed.
- Say what you found, how to reproduce it, and what it lets someone do. A failing test is the best report.

## What happens next

- We aim to acknowledge a report within a week, and to agree with you on a date to publish once a fix is out.
- We credit reporters who wish it.

## Scope

- In scope: everything in this repository: the gate, the kernel and its migrations, the service, `tql`, the
  simulator and the scripts.
- Out of scope: a machine that is already compromised, and attacks that need the database's administrator password.
  The audit chain is there to make such changes detectable, and the nightly verification to report them. They find a
  change to an event or to the books it wrote, unless whoever made it also worked out every later hash anew: only a hash
  noted outside the machine shows that ([how](docs/OPERATING.md#the-nightly-checks)). They don't find every other change
  yet: see the [known issues](docs/KNOWN-ISSUES.md).

There is no paid bounty.
