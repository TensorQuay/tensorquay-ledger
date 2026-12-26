#!/usr/bin/env bash
# The tests of M7's task 9e, tested: each line below breaks, on purpose, a promise of the runner that plays a model as
# the agent (design m7-shared-services.md, "Task 9e in detail"). Every break must make at least one of the runner's
# tests fail (crates/ledgerd/tests/agent_runner.rs: a stand-in model, the real service and `ledger-sim eval`). The file
# is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the file it changes:
#   verification/M7/T9e-runner-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
R=agent/eval/runner/runner.py
files="$R"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# the runner is not built: its tests run it as it stands. The programs it drives are built once, here.
{ scripts/capped cargo build -q -p ledger-sim -p tql && scripts/capped cargo test -q -p ledgerd --test agent_runner --no-run; } >/dev/null 2>&1 || { echo "the build failed" >&2; exit 64; }
run_tests() {
  scripts/capped cargo test -p ledgerd --test agent_runner --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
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

breaks "the model is not given the Ledger skill" $R \
  '    messages = [{"role": "system", "content": skill()}, {"role": "user", "content": request}]' \
  '    messages = [{"role": "system", "content": ""}, {"role": "user", "content": request}]'
# re-pointed in M7, task 9f: the limit counts steps (a reply of the model), not tool calls
breaks "twenty steps, not twelve" $R \
  'MAX_STEPS = 12' 'MAX_STEPS = 20'
breaks "the model's key is kept with the run" $R \
  '            json.dump({"mode": mode, "steps": steps, "calls": calls, "messages": messages[1:]}, f, indent=1)' \
  '            json.dump({"mode": mode, "steps": steps, "calls": calls, "key": model_key(), "messages": messages[1:]}, f, indent=1)'
breaks "the agent's credential goes back to the model" $R \
  '    return f"exit {done.returncode}\n{done.stdout}{done.stderr}"' \
  '    return f"exit {done.returncode} {env['"'"'LEDGER_CREDENTIAL'"'"']}\n{done.stdout}{done.stderr}"'
breaks "a tool's answer never reaches the model" $R \
  '            messages.append({"role": "tool", "tool_call_id": call.get("id", ""), "content": said})' '            pass'
breaks "the MCP path gets only run_tql" $R \
  '    tools = [TQL_TOOL] if mode == "tql" else mcp_tools()' '    tools = [TQL_TOOL]'
breaks "the model's first words are the answer, not its last" $R \
  '        answer = reply.get("content") or answer' '        answer = answer or reply.get("content") or ""'
breaks "a header is sent without a key" $R \
  '    if key:' '    if True:'
breaks "tql runs without the agent's credential" $R \
  '        "LEDGER_CREDENTIAL": setting("LEDGER_CREDENTIAL"),' '        "LEDGER_CREDENTIAL": "",'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the runner as it is"; exit 3; fi
echo "restored: the tests pass again on the runner as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
