# Verification report: M8, the Ledger set up in the Agent in one step

| | |
|---|---|
| Milestone | M8 |
| Task | T14c: `scripts/agent-plugin` |
| Cases | PLG-001 to PLG-013 |
| Date | 30 December 2026 |
| Base | ``4c584af`` (main) |
| Verdict | **Done against a stand-in for the Agent.** Every break caught, the whole check passes. The door was tried on the real Docker, with a stand-in for the Ledger behind it. Not yet on a real install, and not with the real Agent (T14f) |

## What was wrong

A shop that gets the Agent and the Ledger had its connector, its profile and its skill made by hand, from two manuals, each time otherwise. And as the Agent stands today it could not have worked: its settings page takes no connector that is plain http or has an authority of its own, and its gateway does not reach the Ledger's port.

## What it does now

- **One command** makes a small closed network, a door in it, the connector with a key per person, and the profile "Bookkeeper" with the Ledger's skill.
- **The door passes `/mcp/compact` and nothing else:** neither the approval page nor `/connect`, health or `/v1` answers on the Agent's side.
- **The Agent's gateway comes back, or everything is as it was:** its own check reads the file first, then the script waits for the connector, and puts file, network and door back if it doesn't come.
- **It restarts the gateway only at a word,** and says how many tasks work at that moment.
- **Run again, it changes nothing;** after an upgrade it puts right what is out of date. What somebody changed by hand is named and left.
- **The token** of the Agent's administrator goes to one address, and is in no message, no file and no argument.
- **An upgrade of the Ledger says** when the Agent isn't connected any more; a removal of the Ledger stops while the Agent is set up, names the command that takes it out, and goes on only with `--leave-the-agent`. That command needs no Ledger that runs.
- **A door made anew** stands beside the old one until it answers; if it doesn't, the old one is back.
- **`--check`** ends with 1 when there is no way, 2 when it can't be told, 3 when something was changed but the way holds.
- **The skill** speaks of the connector's three tools too. It stays within its 1,050 words.

## Evidence

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/agent-plugin.red.log` | 31 fail on main's sources |
| Green | `evidence/agent-plugin.green.log` | 48 pass, none fails |
| Breaks | `evidence/agent-plugin-breaks-*.red.log` | 41 of 41 caught |
| Older breaks | `evidence/agent-plugin-older-*.red.log` | those on the skill's lines that changed: 31 of 31 caught |
| A shop's whole life | `evidence/agent-plugin-walk.green.log` | every step holds |
| The whole check | `evidence/agent-plugin-workspace.green.log` | `check: all passed`: 2,471 tests pass, none fails, 6 are ignored; 3,929 break anchors, each on one line |

## Not done

- **A real install.** `install_test.sh` has the door's steps now, and `agent-plugin-install-mutations.sh` its breaks. Neither has been run: installs have an hour of their own on this machine.
- **The real Agent.** The stand-in takes what its published interface takes (18.6.4) and reads its file as its manual says. That its gateway takes the block, and that an agent works through it, is for the joint test.
- **Two machines, and `tql` in the Agent's sandbox:** they wait for the answer on TLS. The allow-list too, as only `tql` would use it.
- **The Agent's own upgrade** makes its gateway anew, off the Ledger's network. The command has to be run again; `--check` says so.
- **The copies of the Agent's file** (`gateway.toml.before-ledger-...`) stay and add up, one for each restart. Nobody deletes them but its administrator.
- **A range used further away,** behind the router, can't be seen from this machine: `--subnet`.

## Run it again

```
scripts/tests/agent_plugin_test.py
scripts/tests/install_test.sh                  # with the door, on a real install
verification/M8/agent-plugin-mutations.sh     # exits 1 when every break is caught
verification/M8/agent-plugin-install-mutations.sh   # the same, by real installs
```
