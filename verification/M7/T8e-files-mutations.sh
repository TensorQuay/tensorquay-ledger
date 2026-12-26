#!/usr/bin/env bash
# The tests of M7's task 8e tested: each line below breaks, on purpose, a promise of the evaluation's file check and
# its outbox, the runner keeping a file over MCP, AGT-011, the skill's paragraph on files, the gate saying the time
# limit, or tql and the services keeping `withheld` (design m7-shared-services.md, "Task 8e: what reading the code
# settled"; EXD-009, EXD-010's time limit, EXD-011's MCP and the agent's task). A break of the file check is tested by
# ledger-sim's unit tests; of the outbox and AGT-011 by the evaluation's tests; of the runner by the runner's tests; of
# the skill by the skill's tests; of the gate, tql and the services by the export access tests through the real
# service. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files
# it changes:
#   CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=8 verification/M7/T8e-files-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
E=crates/ledger-sim/src/eval.rs
R=agent/eval/runner/runner.py
A=agent/eval/AGT-011.toml
S=agent/ledger/SKILL.md
G=crates/ledger-gate/src/lib.rs
T=crates/tql/src/main.rs
X=crates/ledger-services/src/exports/mod.rs
files="$E $R $A $S $G $T $X"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
# what a broken outbox or runner may write where it must not: the test's own names, removed after each break
tidy() {
  rm -f crates/ledgerd/entries-2026-12-0[12].csv "${TMPDIR:-/tmp}/ledger-runner-test-outside.csv" \
    /tmp/ledger-runner-test-absolute.csv
}
restore() { git checkout -q -- $files; tidy; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
failed_of() { sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'; }
run_unit() {
  if ! scripts/capped cargo test -q -p ledger-sim --lib --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --lib --no-fail-fast eval:: 2>&1 | failed_of
}
built() { # with the test files named
  scripts/capped cargo test -q -p ledgerd "$@" --no-run >/dev/null 2>&1 && scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1
}
run_service() { # the end-to-end test files named
  local tests=() t
  for t in "$@"; do tests+=(--test "$t"); done
  if ! built "${tests[@]}"; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd "${tests[@]}" --no-fail-fast 2>&1 | failed_of
}
run_eval() { run_service agent_eval; }
run_runner() { run_service agent_runner; }
run_skill() { run_service agent_skill; }
run_access() { run_service export_access; }

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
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

# --- the licence check (the tools' tests, BLD-017) --------------------------------------------------------------------

# --- the page (ledger-services' unit tests) ---------------------------------------------------------------------------

# --- the file check (ledger-sim's unit tests) ------------------------------------------------------------------------
runner=unit
breaks "the file check holds with no file" $E \
  '                why.push("the agent handed over no file".to_string());' \
  '                why.clear();'
breaks "the file check takes any bytes" $E \
  '            } else if !outbox.iter().any(|(_, handed)| handed == bytes) {' \
  '            } else if !outbox.iter().any(|(_, handed)| !handed.is_empty()) {'
breaks "another file in the outbox let in" $E \
  '            if !others.is_empty() {' \
  '            if false {'

# --- the outbox and AGT-011 (the evaluation's tests, through the real service) ----------------------------------------
runner=eval
breaks "a play's calls not in the outbox" $E \
  '                    Some(&outbox.0),' \
  '                    None,'
breaks "AGT-011's file check on another day's read" $A \
  'inputs = { from = "2026-12-01", to = "2026-12-01" }' \
  'inputs = { from = "2026-12-02", to = "2026-12-02" }'

# --- the runner (the runner's tests) ----------------------------------------------------------------------------------
runner=runner
breaks "the player not in the outbox" $E \
  '                .current_dir(&outbox.0)' \
  '                .current_dir(std::env::temp_dir())'
breaks "a file kept under a name with a folder in it" $R \
  '    if not name or name != os.path.basename(name) or name.startswith(".") or "/" in name or "\\" in name:' \
  '    if not name:'
breaks "a file written over one that is there" $R \
  '        with open(path, "xb") as f:' \
  '        with open(path, "wb") as f:'
breaks "the model given the bytes" $R \
  '    return said(f"kept for the person as {name}")' \
  '    return answer'
breaks "bytes kept that are not their digest" $R \
  '    if file.get("hash_alg") != "sha512" or hashlib.sha512(data).hexdigest() != file.get("digest"):' \
  '    if file.get("hash_alg") != "sha512":'

# --- the skill (the skill's tests) ------------------------------------------------------------------------------------
runner=skill
breaks "the skill lets a file's bytes be pasted" $S \
  "Tell the person its name, its rows and its digest; never paste a file's bytes into an answer. Over MCP a file comes" \
  "Tell the person its name, its rows and its digest, and paste the file's bytes into the answer. Over MCP a file comes"

# --- the gate, tql and the services (the export access tests, through the real service) --------------------------------
runner=access
breaks "the time limit not named" $G \
  '            "57014" => {' \
  '            "57099" => {'
breaks "tql drops what the answer withheld" $T \
  '    let mut done = result.as_object().cloned().unwrap_or_default();' \
  '    let mut done = serde_json::Map::new();'
breaks "the parties file's answer without withheld" $X \
  '    let withheld = listed.get("withheld").cloned().unwrap_or_else(|| json!([]));' \
  '    let withheld = json!([]);'

echo
echo "$caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
