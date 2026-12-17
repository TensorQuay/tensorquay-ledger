# 0006. Access and structure

| | |
|---|---|
| Date | 30 November 2026 |
| Status | Decided, before the code of milestone M3 |
| Concerns | Milestone M3; `../ARCHITECTURE.md`, sections 8 and 14; `../design/m3-access-structure.md` |

## Decision

| Part | Choice | Why | Rejected |
|---|---|---|---|
| Credentials | Bearer credentials `tqk1_<id>_<secret>`, a 256-bit random secret; the database keeps its SHA-256 only, which the service role cannot read; checked by a database function; shown once | A random secret of that size needs no slow hash; the id finds the row without a scan; the prefix lets the secret scanner find a leaked one | Passwords (people would choose weak ones; agents need none); a slow password hash (no gain for random secrets, a cost on every request) |
| Where scope is enforced | Twice: the gate before planning, row-level security on every read | The gate gives the clear refusal; the database makes a wrong query harmless | The gate only (one bug from a leak); the database only (refusals without reasons) |
| How the database knows the scope | The gate resolves the actor's units from the grants and the tree, and sets them in the session for one transaction; the policies read only the session | The kernel's policies must not read `control` (ring rule, `DEPENDENCIES.md`, section 3) | Policies that join the grants (an upward dependency, and slower) |
| What a permission names | A command, a group of commands, or a read; with a scope kind, limits, and allowed inputs | A new command in a granted group needs no new permission: open for extension | One row per command per role (every new command touches every role) |
| Freshness of cached access | An access epoch per business, raised in the same transaction as any change to access or to the tree, read inside every request's transaction | A revoke takes effect on the very next command; no timer, no message bus | A time-to-live (a revoked credential would work until it expires from the cache) |
| The unit of a document | Given in the inputs, else the common ancestor of its locations' units, else the root; its entries and lines carry the same unit | One document, one unit (F-OR-1); a transfer between two units belongs to whoever covers both | A unit per line (a document split across units cannot be scoped) |
| Dimensions on lines | A JSON object of codes, checked by the kernel when the line is written; value codes never change | Lines are append-only, so a check at write time holds forever; codes read well in reports | A link table per line (more joins for no added safety on append-only rows) |
| Agents | Effective permissions are the intersection of the agent's and its person's; the event records both; the hash chain includes `on_behalf_of` only where set | F-RB-4 and F-AG-7; old events keep their hashes | A union, or the person's rights alone |

## Consequences

- Every test that talks to the service needs a credential; the test helpers issue one per test.
- `ledgerd` still listens on this machine only until TLS arrives (phase 1).
- The `cost` field class and the approval commands are designed here but proven in M5 and M4.
