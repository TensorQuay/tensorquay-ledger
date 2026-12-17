# Verification report: M7, task 9c: the commands as MCP tools

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T9c of `docs/design/m7-shared-services.md` ("Task 9c in detail") |
| Cases | F-AG-1 ("Ledger also publishes its commands and the reporting model as tools over the Model Context Protocol ... both pass through the same gate"); F-AG-6 to F-AG-8 through the tools |
| Date | 8 December 2026 |
| Verdict | Passed. 16 tests of 16; 23 breaks of 23 caught (the second run; the first missed one, a test that was too weak); 34 of 34 in three earlier scripts run again |

## What was built

- **`POST /mcp`, in `ledgerd`:** the Model Context Protocol over stateless streamable HTTP. Each message is
  answered with one JSON object, with no session and no stream.
  - Methods: `initialize` (the version asked for when known: `2025-06-18`, `2025-03-26`), `ping`, `tools/list`,
    `tools/call`.
  - A notification, or a client's response, is answered `202` with no body; `GET /mcp` is `405`.
- **The tools:** every command and read of the business's registry as it stands (94 on a new business). Each is
  made from what `describe` says:
  - the summary;
  - the live rules that apply, in their words, and the example in `tql`'s words;
  - for a command, how to use it: propose with `dry_run`, compare, then send again with the same `key`.

  Each tool's `inputSchema` comes from the inputs, the business's own fields among them, with a command's settings
  (`dry_run`, `key`, `change_reason`, `state_token`) and annotations: a read only reads; a command deletes nothing and
  is idempotent with a key.
- **A call goes through the same calls as the HTTP paths:** `ledger_services::run_as` for a command,
  `Gate::read_as` for a read, signed in by the same `Authorization` header. The result's `structuredContent` is the
  service's envelope, and its `content` is the same envelope as text. A refusal, a hold or a forbidden command is a
  result with `isError: true`, so the model reads which rule applied and what would satisfy it.
- **Refused before any tool:**
  - no credential, or one not known: `401` with `WWW-Authenticate: Bearer`;
  - a request from a web page (an `Origin` header): `403`;
  - a protocol version the service does not know: `400`;
  - not JSON, or a batch: `-32700`, `-32600`;
  - an unknown method or tool: `-32601`, `-32602`.
- **`docs/OPERATING.md`:** reaching the ledger as an MCP server, with the same agent's credential as the connector's
  key.

## What it must do

| Promise | Test | Result |
|---|---|---|
| Each kind's schema; a list of records with its fields and their requirements | `mcp::tests` (2) | Passed |
| A command's tool: its inputs, the four settings, the live rule, the example, "propose it first with dry_run true", the annotations; a read's: no settings, read only | `mcp::tests` (2) | Passed |
| Tool names one to one with the registry; no input of the registry takes a setting's name; arguments split into inputs and typed settings; the version asked for when known | `mcp::tests` (4) | Passed |
| `initialize` names the version asked for, and the newest for an unknown one; `ping` | `initialize_names_the_version_asked_for_and_the_newest_otherwise` | Passed |
| A notification is answered `202`, with no body | `a_notification_is_accepted_with_no_body` | Passed |
| `tools/list`: one tool for each command and read; the business's own field among `party_add`'s inputs; each live rule's words, as `describe` gives them, in `journal_post`'s description | `every_command_and_read_is_a_tool_made_from_the_business_as_it_stands` | Passed |
| A read's result is the HTTP read's; the text is the envelope | `a_read_through_mcp_is_the_reads_own_answer` | Passed |
| A dry run writes nothing; the commit writes once, its `change_reason` the event's reason; sent again with its key, nothing more | `a_dry_run_writes_nothing_and_a_commit_with_its_key_writes_once` | Passed |
| A refusal names its rule; a hold names its request; an agent's `approval_approve` is forbidden; each `isError: true`, nothing written | `a_refusal_a_hold_and_a_forbidden_command_are_results_marked_as_errors` | Passed |
| Through the stand-in gateway, over TLS with the hybrid exchange only: an agent's call records the agent and its person; the client sent the stand-in only | `through_the_gateway_an_agents_tool_call_records_the_agent_and_its_person` | Passed |
| 401 with `WWW-Authenticate: Bearer`, unsigned or unknown; 403 with an `Origin`; 400 for an unknown version; `-32700`, `-32600` (a batch), `-32601`, `-32602`; `GET` 405 | `what_mcp_refuses_before_any_tool` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledgerd --bin ledgerd mcp::
scripts/capped cargo build -p tql && scripts/capped cargo test -p ledgerd --test mcp
CARGO_INCREMENTAL=0 verification/M7/T9c-mcp-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9c-mcp-pure.red.log` | Before the pure parts (stubs): seven of eight fail; the registry's own test passes (after the name of a setting was changed, see below) |
| `evidence/T9c-mcp-service.red.log` | `serve.rs` as on `main`, without the route: eight of eight fail ("there is nothing at POST /mcp") |
| `evidence/T9c-mcp-pure.green.log`, `T9c-mcp-service.green.log` | After: 8 of 8, and 8 of 8 |
| `evidence/T9c-workspace.green.log` | After: the whole workspace, 848 passed, 0 failed |
| `evidence/T9c-mcp-mutations.red.log` | Twenty-three breaks, twenty-three caught (the second run) |
| `evidence/T9c-rerun-*.red.log` | Three earlier break scripts run again |

## The tests were tested

Twenty-three breaks in `T9c-mcp-mutations.sh`, each caught by a test that fails, not by a failed build:
- **The tools (10):**
  - the version asked for not named;
  - tool names keeping the dot;
  - a choice's words left out;
  - required inputs not listed;
  - inputs that are not there taken;
  - a tool made without its live rules;
  - a command's tool not saying how to use it;
  - a read given a write's annotations;
  - a read given a command's settings;
  - a dry run written as text taken.
- **The call (6):**
  - tools listed from the bare registry, not `describe`;
  - an unknown tool run as another;
  - `dry_run` ignored;
  - the key ignored;
  - the change's reason dropped;
  - a refusal not marked as an error.
- **Refused before any tool (7):**
  - a page's request taken;
  - an unknown version taken;
  - an unsigned request answered 200;
  - the refusal not naming the bearer scheme;
  - a batch taken as its first message;
  - a notification answered;
  - `GET` taken as a message.

**Three earlier scripts were run again,** because this task changed `serve::router`, where one of their breaks is:

| Script | Caught |
|---|---|
| M1 `T6-service` | 11 of 11 |
| M4 `T8-tql` | 18 of 18 |
| M6 `T3-bypass` | 5 of 5 |

- **After each run:** no file was left broken.
- **The anchor check:** 1,215 anchors, each on exactly one line.

## What self-verification found

- **Two inputs of the registry already take the natural names of a request's "why":**
  - `approval.reject` takes `reason`;
  - `followup.close` takes `why`.

  The design first chose `why`. The test that no input takes a setting's name found the clash before any code. The
  setting is `change_reason`, and the test stays, so a later input cannot take it.
- **The reason was not proven to reach the record.** A test now asks that `change_reason` be the event's reason, and a
  break that drops it is caught.
- **A test of the usage line was too weak:** it asked only for "dry_run", which the line's "dry_run false" still held
  when "propose it first" was removed. The first break run missed that break. The test now asks for the step's own
  words, and the second run catches it.
- **My first test of a hold used the owner's sale:** the owner's sale of three pairs is not held, a manager's is
  (GAT-012). The agent, which works for a manager, makes the held sale.
- **The work's own slip:** one edit of a test did not apply (formatting had split the line). A break run was started
  on the old test, then stopped, and nothing was left broken. The edit was made again and checked before the second
  run.

## Not covered

- **Listing only the tools an actor may use:** every tool is listed, and the gate judges each call. The gate cannot yet
  say what an actor may do without running it.
- **Prompts and resources** of the protocol: not needed by the agent's loop.
- **The MCP address over https:** the TLS answer, as for `tql`. The gateway test proves the client's side over TLS.
- **The size of the tool list for a small model:** 94 tools with their schemas. T9d and T9e measure whether a model
  copes, or needs the list cut down.
- **A real TensorQuay Agent connector:** T9e.
