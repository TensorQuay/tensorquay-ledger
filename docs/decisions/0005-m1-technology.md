# 0005. The technology of the walking skeleton

| | |
|---|---|
| Date | 24 November 2026 |
| Status | Decided, before the code of milestone M1 |
| Concerns | Milestone M1; `../ARCHITECTURE.md`, sections 14 and 17; `../design/m1-walking-skeleton.md` |

## Decision

| Part | Choice | Why |
|---|---|---|
| Database | PostgreSQL 18, in a container for development, the image pinned by its digest | A supported major version; it makes time-ordered ids itself |
| Ids | UUID version 7, made by the database | They sort by time, which keeps indexes compact, and need no coordinator |
| Kernel functions | PL/pgSQL, owned by `ledger_owner`, run with the owner's rights and a fixed search path. The service role may only execute them | The invariants hold even if the service has a fault; the function is the last line of defence |
| Database access from Rust | `sqlx`, with queries checked against the schema when the code is built, and the query data kept in the repository so that a build needs no database | The architecture asks for SQL checked at build time |
| Migrations | Plain numbered SQL files in `migrations/`, built into the service and applied by `ledgerd migrate` as the owner role | One binary can bring a database up to date. No second tool at run time |
| Service | `tokio` and `axum`, HTTP with JSON | Widely used, maintained, and the same family as the driver |
| Command line | A blocking HTTP client (`ureq`) and our own small reader of arguments | `tql` builds its commands from the registry at run time, so a parser generated from code does not fit. A small binary that starts fast |
| Numbers | Quantities as decimal strings on the wire and `numeric` in the database; money as whole minor units. The service checks the form and does no arithmetic | One place computes, exactly. No floating point anywhere |
| Times | RFC 3339 with an offset on the wire, checked by the service, stored with time zone | The business's own day matters (case SIM-008) |
| Listening | The loopback address only, until credentials exist (M3). Any other address is refused at start | M1 has no authentication |
| Secrets | Read from the environment at run time. Development passwords are made by `scripts/dev-db` and kept in a file git ignores | Rule 13 of the development rules |

## Dependencies added

Named here by family; exact versions are in `Cargo.lock`, and each crate's manifest says why it needs each one.

- `ledger-api`: `serde`, `serde_json`.
- `ledger-kernel`, `ledger-gate`: `sqlx` (PostgreSQL, the `tokio` runtime, no TLS, macros, migrations, UUID, time, JSON), `tokio`, `uuid`, `time`.
- `ledgerd`: `axum`, `tokio`.
- `tql`: `ureq` (no TLS in M1), `serde_json`.
- A development tool, not a dependency of the code: `sqlx-cli`, to prepare and check the query data.

## Consequences

- A change to a query or to the schema must refresh the query data; the check fails if they disagree.
- The tests of levels 1 and 2 need a running PostgreSQL. The check says so and fails; it does not skip.
- TLS for `tql` is added when the service first listens beyond this machine (M3), with its own decision.
- Until the first release, migrations may be rewritten in place. From the first release they are forward-only.
