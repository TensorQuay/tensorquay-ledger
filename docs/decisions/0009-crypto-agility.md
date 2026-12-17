# 0009. Cryptographic agility: every digest names its algorithm, and new digests use SHA-512

| | |
|---|---|
| Date | 3 December 2026 |
| Status | Decided, before the code of milestone M5's task T1b |
| Concerns | Milestone M5 (`../design/m5-dictionary-rules-calculations.md`, task T1b); the history chain (M2); credentials (M3); the state token (M4) |

## Context

On 2 December 2026 a joint statement by the US Office of the National Cyber Director, the NSA and CISA said that recent
advances in frontier AI models have implications for cryptographic systems. It said they are not an immediate or widespread
threat, and it urged a faster move to post-quantum readiness. It named no algorithm.

What Ledger uses today:

| Use | What | Where |
|---|---|---|
| The history chain | SHA-256 of each event, chained to the previous one | `kernel.event`; migrations 0003, 0004, 0009, 0014, 0020 |
| The state token | SHA-256 over the current state | `ledger-gate` (M4, task 3) |
| Credentials | A random secret of 256 bits; the database keeps only its SHA-256 | migration 0013; `ledger-gate::authenticate` |

What Ledger does not use: no public-key cryptography (RSA, elliptic curves), no signatures, no TLS (the service listens on
this machine only), and no human passwords (the database's own passwords are made by the set-up and kept in a file git
ignores).

SHA-256 has no known practical attack, classical or quantum. The known quantum speed-up for searching (Grover) halves its
strength, from 256 bits to about 128, which is still far beyond reach. That is why NIST keeps SHA-2 approved. But a digest
stored without the name of its algorithm can only be replaced by rewriting history. That is the thing an append-only ledger
must never do.

## Decision

| Part | Choice | Why | Rejected |
|---|---|---|---|
| Every stored digest names its algorithm | A `hash_alg` column (text, checked against a known list) beside every stored digest: events, credentials, and any later one. The verifier reads the algorithm per row | A weak algorithm can be retired by switching NEW rows. Old rows stay checkable under their own algorithm, and history is never rewritten | An implied algorithm (a switch would mean rehashing history); a version number for the whole database (one row cannot say what made it) |
| New digests use SHA-512 | `pg_catalog.sha512` in the database, `sha2::Sha512` in Rust; existing rows keep `sha256` | About 256 bits of strength even against a quantum search, and the US agencies' own suite for national-security systems (CNSA 2.0) uses SHA-384/512. It costs 32 more bytes a row. Ledger has no users yet, so this is the cheapest moment | Staying on SHA-256 (fine today, less margin); SHA-3 (no built-in function in PostgreSQL, so a second implementation) |
| The chain across a switch | The first SHA-512 event hashes its own content together with the previous event's SHA-256 digest; the verifier walks one chain with mixed algorithms. A row whose `hash_alg` is changed afterwards breaks the chain, because the label is part of what is hashed | The proof is unbroken across the change, and a forged label is caught | Two parallel chains (twice the checking, and two answers to "is history intact?") |
| Credentials | New secrets: 256 bits, digest SHA-512. Old credentials keep working under `sha256` until rotated | Nobody is locked out; rotation retires the old digests | Forcing every key to rotate at the switch |
| Rules for later phases (written now so they are not forgotten) | (1) The service on a network: TLS 1.3 only, with a hybrid post-quantum key exchange (X25519 + ML-KEM-768). (2) Any signature (signed exports, audit seals, webhooks): ML-DSA (FIPS 204), or hybrid Ed25519 + ML-DSA, with the algorithm named in the envelope. (3) Any password a person types is stored with Argon2id, never a plain hash | The places where "harvest now, decrypt later" and forged signatures would matter, decided before they are built | Deciding each when it is built (the default of a library would decide for us) |
| Watching | At each milestone exit, read the latest CISA, NSA and NIST notices. A weakness named in an algorithm Ledger uses opens a task the same day | The 2 December statement named nothing; the next one may | Waiting for a library update to tell us |

## Consequences

- Task T1b in M5 adds the column, switches new digests to SHA-512 by a new migration (the old migrations are not edited),
  proves a chain that switches algorithm verifies end to end, and proves a forged label or a tampered row after the switch is
  caught.
- The answer keys of the simulator worlds compute digests with the row's own algorithm.
- **Added 4 December 2026, from task T1b's detail:**
  - One label per event row covers both its chain hash and its inputs digest. They switch together.
  - The preview token carries its algorithm in its body. It is never stored, so it needs no column.
  - `tql apply`'s file mark (8 bytes of SHA-256 inside the idempotency keys of a file's lines) is an identifier, not
    a protection, and is not switched. Switching it would make a file applied again run again.
- Public material may say "every digest names its algorithm; new digests use SHA-512". It never claims "quantum-proof".
