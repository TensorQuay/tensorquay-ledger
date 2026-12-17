# 0003. Case files are written in TOML and read strictly

| | |
|---|---|
| Date | 24 November 2026 |
| Status | Decided |
| Concerns | Work package P0-02; `../VERIFICATION.md`, section 3 |

## Decision

- A case is one TOML file, named after its id (`KER-003.toml`), anywhere under `cases/`.
- TOML, not YAML: it allows comments, has no meaning in its indentation, and its Rust parser is maintained and
  widely used. The first draft of the verification plan showed YAML; the plan now shows TOML.
- Cases are read strictly. An unknown key, a missing field, an id of the wrong form, a requirement id of the wrong
  form, an empty step, an exit code that does not go with the expected error: each is refused when the case is
  read, with a message that starts with the field at fault. A case that contradicts itself must never reach a run.
- An id is an area of two to four capitals or digits and three digits. It is used once, in the whole tree.

## Dependencies added

`serde` (with `derive`) and `toml`, for the simulator crate only.

## Consequences

- A case can be reviewed like code and checked without running anything.
- New kinds of step (a message to the agent, a file) are added as new keys of a step, with their own tests.
