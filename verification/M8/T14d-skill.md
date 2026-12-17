# Verification report: the skill says where a person makes their agent a new key

| | |
|---|---|
| Milestone | M8 Shop track: version 1 |
| Task | T14d, the skill's part: what the agent's skill (`agent/ledger/SKILL.md`) tells an agent whose key no longer works |
| Design | `docs/design/m8-shop-track.md`, section 15 (task T14d); case CON-004 (`docs/design/test-cases/phase-1-first-shop.md`) |
| Date | 17 December 2026 |
| Verdict | **Passed.** Red: the skill's tests fail on main's skill, naming the missing rule; green 5 of 5; 3 breaks of 3 caught; the re-pointed break of M7 caught (18 of 18 in its file); the whole check passed at the commit |

## Why

A refused key gets the same answer as an action the agent may not take: `forbidden`, exit 5 (`ledger-control`'s
`not_permitted`: the answer does not say whether the key or the action was wrong). An agent whose key was revoked or has expired sees
every command forbidden and cannot tell why. Since task T14d, a person makes their agent a key themselves on the
"Connect my agent" page, `/connect`. The skill now names the sign and the way out, on the exit-5 line:

> If even `business describe` is forbidden, tell your person to make you a new key at `/connect`.

The agent still never asks for the key itself ("Never ask anyone for a key").

## The skill's budget

The skill is held to 950 words (`the_skill_has_its_front_matter_and_fits_its_budget`): every word is read on every
turn. Main's skill was 944 words. The first version of the line, three lines in "Where you are", made it 997, and the
commit's whole check refused it. The line is now one sentence, and the approval link's sentence is shorter: "they open
it, sign in with a code from their own app, and decide there" became "they decide there". The skill's "Never" list
still forbids asking anyone for a sign-in code. The sentence a test pins for how a request ended (GAT-029) is kept word
for word. The skill is now 949 words.

## What it must do

**Red first** (`evidence/T14d-skill.red.log`): the skill's tests, with the new phrase among the rules the skill must
state, on main's skill: `the_rules_of_the_architecture_are_there` fails, naming the missing rule.

**Green** (`evidence/T14d-skill.green.log`): the skill's tests, 5 of 5, with the changed skill.

## Breaks (`verification/M8/T14d-skill-mutations.sh`)

3 breaks, 3 caught (`evidence/T14d-skill-mutations.log`); the skill is restored after each.

| Break | Test that fails |
|---|---|
| the skill sends the person to the approval page for a new key | `the_rules_of_the_architecture_are_there` |
| the skill tells the agent to ask for the key itself | `the_rules_of_the_architecture_are_there` |
| the skill grows past its budget with the line said twice | `the_skill_has_its_front_matter_and_fits_its_budget` |

## Breaks of M7 re-pointed

- "the skill does not give the person the link" (`verification/M7/T10b-link-mutations.sh`) named the sentence of the
  approval link that is now shorter; its text follows the sentence. That file was run again whole:
  18 of 18 caught, this one by `the_rules_of_the_architecture_are_there` (`evidence/T14d-skill-m7-link-mutations.log`).
- "the skill starts somewhere else" (`verification/M7/T9f-skill-mutations.sh`) breaks the text `tql business describe`,
  which must be on one line of the skill. The new sentence names the command without `tql`, as the skill does in running
  text (`event reverse`, `approval get`), so that break still names one line; its code is not changed.

## The whole check

`scripts/check`: run by the commit hook on this commit, which is refused unless it passes.

## Logs

`evidence/T14d-skill.red.log` and `.png`, `evidence/T14d-skill.green.log` and `.png`,
`evidence/T14d-skill-mutations.log`, `evidence/T14d-skill-m7-link-mutations.log`.
