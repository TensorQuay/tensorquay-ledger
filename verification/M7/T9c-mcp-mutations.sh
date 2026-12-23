#!/usr/bin/env bash
# The tests of M7's task 9c, tested: each line below breaks, on purpose, a promise of the commands as MCP tools (design
# m7-shared-services.md, "Task 9c in detail"): the tools made from the registry and describe, the call through the
# same gate, and what /mcp refuses before any tool. Every break must make at least one test fail: the pure tests of
# crates/ledgerd/src/mcp.rs or the tests through the real service (crates/ledgerd/tests/mcp.rs). The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T9c-mcp-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=crates/ledgerd/src/mcp.rs
S=crates/ledgerd/src/serve.rs
files="$M $S"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 ||
     ! scripts/capped cargo build -q --tests -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --bin ledgerd mcp:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test mcp --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL mcp::\1/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# --- a tool, made from the registry and describe -------------------------------------------------------------------
breaks "the version asked for is not named" $M \
  "        .and_then(|asked| VERSIONS.iter().find(|known| **known == asked))" "        .and_then(|asked| VERSIONS.iter().find(|known| **known != asked))"
breaks "tool names keep the dot" $M \
  "    name.replace('.', \"_\")" "    name.to_string()"
breaks "a choice's words are left out" $M \
  "        InputKind::Choice => json!({\"type\": \"string\", \"enum\": spec.choices})," "        InputKind::Choice => json!({\"type\": \"string\"}),"
breaks "the required inputs are not listed" $M \
  "        .filter(|spec| spec.required)" "        .filter(|_| false)"
breaks "inputs that are not there are taken" $M \
  "\"required\": required, \"additionalProperties\": false})" "\"required\": required, \"additionalProperties\": true})"
breaks "a tool made without its live rules" $M \
  "        .filter_map(|rule| rule[\"words\"].as_str())" "        .filter_map(|_| None::<&str>)"
breaks "a command's tool does not say how to use it" $M \
  "            \"\\nPropose it first with dry_run true and a key; compare the answer with what was asked; then send \\" "            \"\\nUse it as needed; compare the answer with what was asked; then send \\"
breaks "a read given a write's annotations" $M \
  "        json!({\"readOnlyHint\": true})" "        json!({\"readOnlyHint\": false})"
breaks "a read given a command's settings" $M \
  "    let settings: Vec<(&str, Value)> = if command {" "    let settings: Vec<(&str, Value)> = if true {"
breaks "a dry run written as text is taken" $M \
  "                    .ok_or_else(|| format!(\"dry_run is true or false, not {value}\"))?;" "                    .unwrap_or(false);"

# --- the call, through the same gate -------------------------------------------------------------------------------
breaks "tools listed from the bare registry, not describe" $S \
  "                    Ok(described) => tools.push(crate::mcp::tool_of(&described))," "                    Ok(_) => tools.push(crate::mcp::tool_of(&json!({\"name\": info.name, \"summary\": info.summary, \"kind\": \"command\", \"inputs\": info.inputs}))),"
breaks "an unknown tool is run as another" $S \
  "            let Some(name) = crate::mcp::named(registry, tool) else {" "            let Some(name) = crate::mcp::named(registry, tool).or(Some(\"status.get\".to_string())) else {"
breaks "dry_run is ignored" $S \
  "                    settings.dry_run," "                    false,"
breaks "the key is ignored" $S \
  "                    settings.key.as_deref()," "                    None,"
breaks "the change's reason is dropped" $S \
  "                    reason: settings.change_reason," "                    reason: None,"
breaks "a refusal is not marked as an error" $S \
  "                \"isError\": envelope[\"ok\"] != json!(true)," "                \"isError\": false,"

# --- what /mcp refuses before any tool -----------------------------------------------------------------------------
breaks "a request from a web page is taken" $S \
  "    if headers.contains_key(header::ORIGIN) {" "    if false {"
breaks "a version it does not know is taken" $S \
  "        if !crate::mcp::VERSIONS.contains(&version) {" "        if false {"
breaks "an unsigned request is answered 200" $S \
  "            let mut refused = with_status(StatusCode::UNAUTHORIZED, Reply::error(&id, error));" "            let mut refused = with_status(StatusCode::OK, Reply::error(&id, error));"
breaks "the refusal does not name the bearer scheme" $S \
  "                header::HeaderValue::from_static(\"Bearer\")," "                header::HeaderValue::from_static(\"Basic\"),"
breaks "a batch is taken as its first message" $S \
  "    let Some(message) = message.as_object() else {" "    let Some(message) = message.as_object().or_else(|| message.as_array().and_then(|all| all.first()).and_then(Value::as_object)) else {"
breaks "a notification is answered" $S \
  "    let Some(request_id) = message.get(\"id\").cloned() else {" "    let Some(request_id) = message.get(\"id\").cloned().or(Some(Value::Null)) else {"
breaks "GET is taken as a message" $S \
  "        .route(\"/mcp\", post(mcp_post).get(mcp_get))" "        .route(\"/mcp\", post(mcp_post).get(mcp_post))"

restored_ok=yes
run | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
