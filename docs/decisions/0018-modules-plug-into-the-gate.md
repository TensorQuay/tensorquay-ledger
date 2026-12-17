# 0018. Domain modules are crates that plug into the gate

| | |
|---|---|
| Date | 15 December 2026 |
| Status | Proposed with M8's design (`../design/m8-shop-track.md`, section 13); decided when that design merges |
| Concerns | `../design/DEPENDENCIES.md`, sections 4, 5, 6 and 10 (DEP-003); decision 0013; the gate's catalogue |

## Context

`DEPENDENCIES.md` says:
- each domain module is a crate, `ledger-mod-<name>`, which never uses another module;
- the gate defines the interface a module implements;
- `ledgerd` alone lists and wires the modules;
- modules work together only through the kernel, events and the reporting model;
- each module builds and passes its cases with the others absent (DEP-003).

Decision 0013 left "the gate's catalogue opens to modules" to M8.

The gate today has one static catalogue of built-in handlers. Nothing outside it can add a command, a read or a job.
M8 builds the first three modules.

## Decision

1. **A trait in the gate, `Module`.** It gives the module's name, commands and reads (the existing `Handler` and
   `ReadHandler`), report subjects, migrations (schema `mod_<name>`), domain pack, feed consumers, import kinds and
   task kinds.
   - **Import kinds** are today a closed list in `ledger-control` (`command_of`, `key_target`, `update_of` and the
     header synonyms: parties, items, opening balances). They become a registry of `ImportKind` descriptions (the
     command a row or a group becomes, the record's key, the update command if any, the synonyms, the group key),
     filled with the core's three kinds and the modules' own: Sales `orders`, `refunds`, `payout_transactions`;
     Stock `stock_levels`. The planner reads the registry and names no module.
   - **Pack sections** (`SECTIONS` in the installer) become a registry the same way: each row names its owner, the core
     or a module. A module registers only sections for its own data (Stock `location_kinds`, Customers
     `contact_reasons`); a pack's content filed under a module loads only when that module is installed.
   - **Feed consumers are jobs, and job kinds become a registry too.** Today `JobKind` is a closed enum in the gate and
     `control.job_run.kind` a closed check (0031, 0032: `expire`, `follow-up`, `reconcile`, `verify`). A module
     registers its job kinds. A consumer keeps its place in `control.feed_cursor` (consumer, last event number); it
     reads `event.list --after` its cursor, acts through the gate as the actor `job` with keys made of its name and the
     event's number, then moves the cursor. A crash between the two repeats commands whose keys make them harmless.
   - **Only gate-level types cross the seam.** A module may not use `ledger-services` (`DEPENDENCIES.md` section 4,
     checked by `scripts/check-crate-graph`), so the installer's `SectionDef` moves to the gate, and a domain pack is
     handed over as its manifest's text. Cases that need a pack run in `ledgerd`'s tests, with each module an optional
     feature; DEP-003 runs them one module at a time.
2. **The catalogue is built per gate,** from the core's handlers and the modules `ledgerd` hands it. A name claimed twice
   stops start-up, naming both owners.
3. **Three crates:** `ledger-mod-stock`, `ledger-mod-sales`, `ledger-mod-customers`. The kernel keeps `record_*` and the
   valuation.
4. **Three domain packs,** installed with their modules. Each holds what is the module's, not the country's: document types
   and numbering, link kinds, workflow moves, location kinds, contact reasons. A country pack has one section per module,
   loaded only if that module is installed.

## Consequences

- Sales works without Stock: a sale of a service, or any sale in a business without Stock, is money only.
- Stock learns of sales from the feed, not from a call.
- `tql describe` and the agent's tools list a module's commands like any other, because they read the same catalogue.
- Adding Purchases, Accounts or People later is a new crate and a line in `ledgerd`, not a change to the gate.

## What was considered and not chosen

- **The modules' handlers inside the gate crate,** as M2 to M7's handlers are. Simpler for M8, but DEP-003 could never
  pass, and every later module would edit the gate.
- **A plug-in loaded at run time.** Nothing in phase 1 needs a module the binary doesn't hold, and it would put code
  loading on the path of every command.
