# 0007. The gate's modules, the state token, rules before the evaluator, approvals

| | |
|---|---|
| Date | 30 November 2026 |
| Status | Decided, before the code of milestone M4 |
| Concerns | Milestone M4; `../ARCHITECTURE.md`, sections 6 and 7; `../design/phase-0-foundation.md`, sections 5 and 9.2; `../design/m4-gate-tql.md` |

## Decision

| Part | Choice | Why | Rejected |
|---|---|---|---|
| The gate's shape | A registry of handlers behind one trait (`definition`, `reads`, `landing`, `facts`, `execute`) and a pipeline that knows only the trait | A new command touches nothing else (open for extension, closed for change); module crates (M7 on) implement the same trait | Keeping one function that matches every command name (39 now, hundreds with the modules) |
| What the state token covers | The versions of the balances, records and documents the command's outcome depends on, named by the handler from its inputs, with a digest of the command and its inputs; checked under the kernel's own row locks before anything is written | Exact: a change to anything the preview read is a conflict, and nothing else is; the lock closes the gap between the check and the write | A token over the whole database's last event (every unrelated write would be a conflict); a token over the preview's output (a change that leaves the output equal would pass unseen) |
| Signing the token | Not signed | A forged token can do no more than a commit without a token, which is judged on the state as it is (GAT-015) | An HMAC (a key to keep and rotate, for no protection gained) |
| Rules before the evaluator | The rule store with its final columns (layer, unit, dates, effect) and a `kind`; M4 builds one kind, `threshold` (a fact over a bound); M5 adds the kind `expression` behind the same `RuleSet` seam | Approvals need something that holds a command (GAT-012), and M5's evaluator is the largest piece of phase 0; the seam lets M4 finish the gate without waiting, and M5 add a kind without changing it | Moving approvals to M5 (the gate stays incomplete for a milestone); a stand-in rule hard-coded in the gate (thrown away in M5) |
| Approval commits on the state at that moment | The held command runs again, as its proposer, through the whole pipeline at approval, with the rule that held it set aside | What was true when it was proposed may not be true now (GAT-018); the approver decides on the present | Committing the plan made at proposal (it could oversell or break a rule that changed) |
| Who may approve | A person; not the proposer (nor an agent proposer's person, except for "propose only"); holding the approval permission where the command lands; allowed to run the command, within their own limits | Separation of duties; F-AG-6; an approver cannot authorize more than they could do themselves (ACC-018) | Anyone with the approval permission (a manager could approve any amount) |
| Faults for tests | Fault points compiled only under a test feature; a break script checks the release build has none | A crash test needs a moment inside the transaction; the release must not carry the hook | Killing the service at a random time (a test that passes by luck) |

## Consequences

- Task 1 of M4 moves every command into a handler with no change in behaviour: the whole suite and every earlier
  break script must pass on it unchanged.
- The cases RUL-001, 002 and 005 stay in M5, run on the expression kind; M4's own tests touch the same edges with the
  threshold kind.
- `kernel.event` gains `approved_by`, in the hash only where set, as `on_behalf_of` did.
