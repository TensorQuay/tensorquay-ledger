# 0012. Packs are installed by the installer, not through the gate

| | |
|---|---|
| Date | 6 December 2026 |
| Status | Proposed with M7's design (`../design/m7-shared-services.md`, section 3.1); decided when that design merges |
| Concerns | Packs (P1-01); the rule layers of M5 (`control.install_rule`); `../design/phase-1-first-shop.md`, section 9.6 |

## Context

A pack brings a domain, a country or a trade to a business:
- fields;
- rules in its layer;
- rate tables and calculations;
- roles;
- accounts.

Phase 1's design sketched its install as a command of the gate, `pack.install`, with a dry run (section 9.6).

M5 drew a line since then. Rules of the module, country and trade layers are written by the installer, the schema's
owner, never by the service (`control.install_rule` is revoked from the service's role). A lower layer may tighten a
higher one but never loosen it, and the business's own rules are the lowest.

A pack holds exactly such rules. If installing one were a command of the gate, any credential granted that command
could write a rule above the business's own. That includes an agent's credential granted it by mistake. The line would
then be a matter of permissions, not of roles in the database.

## Decision

1. **A pack is installed, upgraded and removed by `ledgerd pack install | upgrade | remove`, signed in as the schema's
   owner,** as `migrate` and `init` are. The running service cannot install a pack.
2. **The installer is the gate over the owner's connection,** as `ledgerd init` uses it to issue the first credential.
   Each object a pack makes is an ordinary command with its own event:
   - the actor is `installer`, built in like `job`;
   - the key is `pack:<code>@<version>:<object>`, so an install that is repeated, or interrupted and run again, makes
     nothing twice.
3. **Two locks keep the service out.** The gate refuses the installer's commands (`pack.begin`, `pack.finish`,
   `pack.retire`, `rule.install`) to any other principal. The database refuses their functions to the service's role.
4. **An install is a sequence of commands, not one transaction,** because the kernel writes one event in a
   transaction. A pack is Installing until its last step; a run again finishes it; `pack remove` takes it back.
5. **The dry run stays.** `--dry-run` shows the plan and writes nothing. The plan is always made again from the file as
   it is at install.
6. **A manifest is data only:** TOML, with expressions in the M5 language. It is read by the `packs` module of
   `ledger-services` into a plan, or into faults that name their section and entry, without the database.
7. **Upgrades add versions and never rewrite. Removal retires and keeps history.** Removal is refused while anything
   uses what the pack made, or while another installed pack requires it (DEP-004).

## Consequences

- **Installing a pack needs the owner's settings,** on the machine that holds them: the shop's operator, or the hosted
  service's operator later. An agent can prepare a pack and show its dry run. It cannot install one.
- **Phase 1's section 9.6 is superseded** in its door, not its steps: the loader, the preview and the commit are as
  sketched.
- **The pack registry of the hosted service (M11) installs through the same installer,** run by the operator.
