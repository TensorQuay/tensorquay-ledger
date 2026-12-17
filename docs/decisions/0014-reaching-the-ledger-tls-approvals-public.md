# 0014. Reaching the ledger: TLS by a proxy in front, approvals on one page, scored agent runs, a public snapshot

| | |
|---|---|
| Date | 8 December 2026 |
| Status | Decided by the founder, 8 December 2026 ("agreed", to the proposal of the same day) |
| Concerns | D12 (PRD); P1-10, P1-11, P1-12; `../design/m7-shared-services.md`, section 2 and "Task 9 in detail"; decision 0009, rule 1; the public repository (M6) |

## Context

Four questions had waited on the founder since M7's design: how the service speaks TLS when an agent reaches it at an
https address (D10); how a person approves a held command without `tql` (D12); who runs the agent's scored runs on a
model, local and hosted (P1-11's done-when); and how the repository becomes public, now that its history holds made-up
test addresses and numbers that the publish check refuses. A fifth, a trademark search, needed his yes to start.

## Decision

1. **TLS: a Caddy proxy in front of `ledgerd`,** as one more container of the install. TLS 1.3 only, with the hybrid
   key exchange `X25519MLKEM768` (decision 0009, rule 1). On a shop's own network it uses its own local certificate
   authority; with a public name, a certificate from Let's Encrypt. `ledgerd` keeps listening on this machine alone.
   TLS in `ledgerd` itself can come later; nothing here prevents it.
2. **Approvals (D12): a minimal approval page, option (a).** One screen:
   - the agent posts its link;
   - the person signs in with a one-time code and sees the held command in plain words;
   - they approve or reject it.

   It is served behind the same proxy. The agent can never approve (F-AG-6), and a shop's owner will not use a command
   line, so this is the path a real shop has. It is the one screen of version 1 besides the counter till.
3. **Scored agent runs (T9e):**
   - **local:** a local model, served on the company's own GPU in an off-peak slot;
   - **hosted:** one account in the founder's name, with US$20 of prepaid credit and automatic reload off;
   - **the same tasks:** both are scored by the same harness (T9d), from the record.
4. **A trademark search, free:** the public registers (USPTO, IPOS, WIPO) are searched for "TensorQuay", and the use of
   "Ledger". Filing stays the founder's call.
5. **The public repository is a fresh snapshot:** one clean commit of the tree as it stands on the day. This
   repository stays private, with its whole history, as the archive. No history is rewritten.

## Consequences

- **M7's order of work:**
  1. T9c (merged);
  2. T9d, the harness;
  3. the proxy;
  4. the approval page;
  5. T9e, once the account and the slot are ready.

  M7 closes by the end of December.
- **The product's name is always "TensorQuay Ledger",** never "Ledger" alone (the search's first pass: LEDGER is a
  registered mark of a maker of crypto wallets, in the software classes).
- **The publish check stays as strict as it is;** it is run on the snapshot before it is published.
