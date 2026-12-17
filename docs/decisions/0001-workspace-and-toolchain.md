# 0001. A Rust workspace with a pinned toolchain

| | |
|---|---|
| Date | 24 November 2026 |
| Status | Decided |
| Source | The founder chose Rust for the service and the command line (PRD, D8) |

## Decision

- One Cargo workspace. Crates live under `crates/` and are added when their milestone starts, not before.
- The toolchain is pinned in `rust-toolchain.toml` (1.100.0), edition 2024. `unsafe` code is forbidden for the whole
  workspace.
- `ledger-sim` (the simulator, the answer-key ledger, the suite runner) depends on no other crate of the workspace,
  so that it can disagree with the service.
- `Cargo.lock` is committed. A dependency is added only with the work package that needs it, and named in that
  package's verification report.
- Builds and tests start through `scripts/capped`, which limits memory and parallel jobs.

## Consequences

- A new contributor needs only `rustup`; the pinned version installs itself.
- Upgrading the toolchain is a change of one file, proven by the whole check.
