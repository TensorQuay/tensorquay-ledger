# 0019. TensorQuay Agent is the Ledger's face; the Ledger is its business plugin

| | |
|---|---|
| Date | 17 December 2026 |
| Status | Proposed, 17 December 2026, at the founder's direction of that day. Point 6 (TLS) waits for the founder's answer |
| Concerns | `../PRD.md` F-AG-1 to F-AG-11; `../ARCHITECTURE.md` sections 12 and 18 (items 12 and 15); decision 0014 (TLS, approvals); M7 tasks 9a to 9c (`tql` for the agent, the skill, MCP); `../design/m8-shop-track.md` task T14 |

## Context

The founder, 17 December 2026: an agent-native product has its model set up at install. The model does the work and
a person guides it. TensorQuay Agent should be the Ledger's face, with the Ledger as a business plugin the agent
drives. The agent must not carry every tool in its prompt: it looks up what it needs. Who a person is in the Agent
must decide who they are in the Ledger, and the person who installs the Ledger owns it.

What the Ledger has (M7):
- one registry, offered three ways: `tql`, HTTP and MCP;
- MCP offers one tool per command or read: 108 on the hand-check install, 110,059 bytes in `tools/list`;
- the Ledger skill (`agent/ledger/SKILL.md`, about 5 KB), which tells the agent to `tql describe` a command before
  its first use.

No model sits inside the Ledger, and its install asks for none.

What TensorQuay Agent has, read in its 18.5.0 code and confirmed by its team on 17 December 2026:
- **The model:** its installer asks for the model server, local or hosted. Model keys stay in its gateway.
- **A plugin is parts, not a package.** A connector (remote MCP, with a bearer key per person held by the gateway), a
  skill folder, an agent profile, an environment image and an allow-list entry, each set up through its admin API.
- **At most 64 tools after a connector's "Only these" filter.** A `tools/list` answer stays under 1 MiB.
- **Keys are each person's own.** A person saves their own key for a connector or a web address; nobody reads it back,
  and an administrator cannot set another person's key. A task gets a stand-in; the gateway swaps in the real key
  only on the way to that key's exact address.
- **`tql` in the sandbox with a stand-in key.** It needs https, and a certificate for the exact address. Only a fixed
  set of variables reaches a task's commands, so `LEDGER_URL` must come from the image.
- **TLS:** the gateway and proxy offer X25519, P-256 and P-384, without ML-KEM. Our proxy accepts the hybrid
  X25519MLKEM768 only (decision 0014), so they cannot connect.
- **No approval before a tool call.** A held command must come back at once as a result.
- **Personal API tokens and the caller's own account** (`POST /api/v1/tokens`, `GET /api/v1/auth/me`), and a
  person's own keys (`PUT /api/v1/connectors/{name}/credential`, `POST /api/v1/host-keys`).

## Decision

1. **Two products, two jobs.** The Agent is the face: the model chosen at its install, the chat on the web, people's
   keys. The Ledger stays the record and the rules: no model, and no screen but the approval page. An approval is
   given only by a person on that page (F-AG-6).
2. **The plugin is installed in one step.** `scripts/agent-plugin` sets up every part through the Agent's admin API:
   - the connector `ledger`, with a bearer key per person, required, and no shared key;
   - the profile "Bookkeeper": the connector and the skill;
   - the environment with `tql`;
   - the Ledger's address on the allow-list.

   The skill folder is copied by hand, the one manual step, until the Agent's API takes skills.

   **As built (note of 28 December 2026, read in the Agent's 18.6.4).** Its API makes no connector that is plain http or
   has an authority of its own, so ours is a marked block in its `gateway.toml`, and its gateway is restarted once. The
   skill is the profile's instructions, so nothing is copied by hand. The environment with `tql` and the allow-list wait
   for point 6: until then `tql` in a sandbox can't connect. The design: `../design/m8-shop-track.md`, section 38.
3. **Tools on demand: MCP gains a compact form.** `/mcp/compact` offers three tools that mirror `tql`:
   - `ledger_commands`: the names, with one line each;
   - `ledger_describe`: one command's inputs, example, rules and errors;
   - `ledger_run`: run a command by name with its inputs and the settings `dry_run`, `key`, `change_reason` and
     `state_token`.

   `/mcp` keeps one tool per command, for clients that want them. Both go through the same gate and give the same
   envelope. The prompt stays the same size whether the Ledger has 50 commands or 500 (F-AG-10).
4. **The command reference is generated, never written by hand.** The plugin's install writes `reference/<area>.md`
   into the skill folder from the installed Ledger's `describe`, one file per area (money, stock, sales, customers,
   people, set-up). It writes them again when a pack or a module is installed, upgraded or removed. The skill points
   at them and at `tql describe`, which is always exact.

   **Not built (note of 28 December 2026).** The compact MCP of point 3 came first. An agent asks for a command's exact
   words when it needs them, with `ledger_describe` or `tql describe`; both answer from the installed Ledger, with its
   packs, and show only what this person may use. A file would be a second copy: out of date after an upgrade, and the
   same for everybody. If the joint test (T14f) shows an agent looking for names in vain, `ledger_commands` is mended.
5. **`tql` in the Agent's environment.**
   - The image is built `FROM` the Agent's runtime image. The binary, a static build, goes in
     `/usr/local/lib/tensorquay-ledger/`, and `/usr/local/bin/tql` is a wrapper that sets `LEDGER_URL` from a build
     argument.
   - `LEDGER_CREDENTIAL` holds the Agent's stand-in, never the key.
   - `tql` already meets the proxy's rules: Bearer only, `SSL_CERT_FILE`, HTTP/1.1, no compression, `HTTPS_PROXY`.
6. **TLS (waits for the founder): the proxy offers X25519MLKEM768 first and also accepts X25519.** This would revise
   decision 0014's hybrid-only rule. A client with the hybrid still uses it. If the answer is no, the Agent reaches the
   Ledger by MCP over http on the machine's own network only, and `tql` in the sandbox waits.
7. **Refusals as the Agent reads them.**
   - A command that a role may not run, or that is held, is a normal tool result (HTTP 200, `isError`), with the
     Ledger's code (`forbidden`, `needs_approval`) and, when held, the request's number and link.
   - HTTP 401 only for a missing, unknown or revoked key.
   - A request with an `Origin` header is still refused: the Agent sends none.
   - **A person, and their agent, may read the requests they made** with `approval.get`: the status (waiting,
     approved, refused, expired) and the event it made. Not other people's requests, and no right to decide. Without
     it, an agent cannot tell "refused" from "still waiting", and may send a held command again under a new key.
8. **Who is who: one key per person's agent, never handed over** (F-AG-11).
   - **The owner is bound at install.** The owner, signed in to the Agent, gives the install a personal Agent API
     token, kept in a file only they can read and deleted after.
     - The install reads who they are (`GET /api/v1/auth/me`) and makes them the Ledger's owner, with their agent
       and its key.
     - It saves that key into the owner's own Agent keys: the connector credential for MCP, and a key for the Ledger's
       exact https address, named `LEDGER_CREDENTIAL`, for `tql`.
     - The key is never shown. The one manual step is the owner's authenticator, for approvals.
     - **Not built (note of 28 December 2026).** The Agent takes a person's key from their own signed-in browser only, and
       no longer by a token (read in its 18.6.4). The owner collects their agent's key at `/connect`, like everybody.
   - **People are added by the owner's agent, under the Ledger's roles:** `actor.add`, `role.grant` with units and
     limits, and an agent actor for the person. Every access change is proposed by the agent and approved by the
     owner (F-AG-5). Then `signin.enrol` gives the person a sign-in link.
   - **Each person collects their own key: "Connect my agent" on the approval page.** The person signs in with their
     authenticator; the page issues their agent's key once; they paste it into their own Agent keys before their
     first task. An administrator never holds a person's key.
   - **Two permission systems, each with its own job.** The Agent's roles say who may use the Agent and change its
     settings. The Ledger's roles, scope, limits and field classes say what each person and each agent may do with
     the business's data. An agent never exceeds its person, its events name both, and it never approves.
   - **Taking access back:** `credential.revoke` stops the key at once; the Agent then tells the person their key was
     refused. Single sign-on between the two comes later: the Agent's connectors take no OAuth today.
9. **A module's commands reach the agent with no change on the Agent's side:** through `tql commands`, the compact
   MCP and the generated reference (decisions 0018 and 0020).

## Consequences

- Version 1 is used as the Agent with the Ledger: "an agent keeps your books; you approve on your phone".
- `tql` stays first class, for agents. People use the Agent's chat, and `tql` when no model is available (F-AG-4).
- New work in M8, task T14, about 6 days, written test first (`../design/m8-shop-track.md`, section 12):
  - T14a the compact MCP;
  - T14b the reference generator (it matches `describe`; it is written again after a pack installs);
  - T14c `scripts/agent-plugin`, with a dry run against a recorded copy of the Agent's API, and the static `tql`;
  - T14d the owner bound at install, and "Connect my agent" on the approval page;
  - T14e a requester reads their own request; the TLS change if the founder agrees;
  - T14f the joint test with the Agent: every case judged from what the Ledger recorded.
- The skill gains a first line: use the tools named like `journal_post` when they are given, else `tql`.
- The Agent's watchers get no keys today, so an agent cannot yet follow the Ledger's feed with a watcher. Notices from
  the feed stay a later item.

## What was considered and not chosen

- **A terminal chat of our own (`tql chat`):** dropped. The Agent is the face, and `tql` is for agents.
- **A model inside the Ledger, set at its install:** a second chat, a second set of model keys, and the same work the
  Agent already does.
- **Only one MCP tool per command:** the prompt grows with every module, and the Agent's limit is 64.
- **A command reference written by hand:** it goes stale against each business's own packs and fields.
- **Waiting for a plugin bundle in the Agent:** not planned. The script gives the same one step now.
- **An administrator pasting each person's key into their Agent account:** the Agent's API does not allow it, and it
  would let the administrator act as anyone.
- **One shared Ledger key for the whole Agent:** everyone would be one Ledger agent; roles and the audit trail lost.
