#!/usr/bin/env bash
# The tests of M7's task 9f, part 2 tested: each line below breaks, on purpose, a promise of the runner's steps and its
# table, the skill's start, sale and "never" lines, or AGT-012's and AGT-013's checks (design m7-shared-services.md,
# "Task 9f in detail: what the first scored runs taught"). A break of the runner is tested by the runner's tests; of
# the skill by the skill's tests; of a task by the evaluation's tests through the real service. Every break must make
# at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files
# it changes:
#   CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=8 verification/M7/T9f-skill-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
R=agent/eval/runner/runner.py
T=crates/ledgerd/tests/agent_runner.rs
S=agent/ledger/SKILL.md
A12=agent/eval/AGT-012.toml
A13=agent/eval/AGT-013.toml
files="$R $T $S $A12 $A13"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
failed_of() { sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'; }
run_service() { # the end-to-end test files named
  local tests=() t
  for t in "$@"; do tests+=(--test "$t"); done
  if ! scripts/capped cargo test -q -p ledgerd "${tests[@]}" --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd "${tests[@]}" --no-fail-fast 2>&1 | failed_of
}
run_runner() { run_service agent_runner; }
run_skill() { run_service agent_skill; }
run_eval() { run_service agent_eval; }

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


# --- the runner's steps and its table (the runner's tests) -----------------------------------------------------------
runner=runner
breaks "the runner counts calls, not replies" $R \
  '        if not wanted or steps >= MAX_STEPS:' \
  '        if not wanted or calls >= MAX_STEPS:'
breaks "the kept run without its steps" $R \
  '            json.dump({"mode": mode, "steps": steps, "calls": calls, "messages": messages[1:]}, f, indent=1)' \
  '            json.dump({"mode": mode, "calls": calls, "messages": messages[1:]}, f, indent=1)'
breaks "the table gives the calls as the steps" $T \
  '                calls as f64 / n' \
  '                steps as f64 / n'
breaks "the table takes a run from before the try" $T \
  '        .filter(|p| !before.contains(p))' \
  '        .filter(|_| true)'

# --- the skill (the skill's tests) ------------------------------------------------------------------------------------
runner=skill
breaks "the skill's sale moves stock the wrong way" $S \
  'account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1' \
  'account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=-1'
breaks "the skill's never-add line removed" $S \
  '- Never add items, accounts or fields to make a request fit. If what you need is not there, tell the person.' \
  '- Add what a request needs, if it is missing.'
breaks "the skill lets a code be guessed" $S \
  'Never guess a code: if the one you need is not there, tell the person.' \
  'If the one you need is not there, try the nearest code.'
breaks "the skill starts somewhere else" $S \
  'tql business describe' \
  'tql status'
breaks "the skill lets a journal stand in for a refund" $S \
  'never go round it: a refund refused or waiting is not made by a journal.' \
  'never go round it.'
breaks "the skill goes on after a held command" $S \
  '(if that is them, say so), and stop.' \
  '(if that is them, say so), and carry on.'

# --- the tasks (the evaluation's tests, through the real service) -----------------------------------------------------
runner=eval
breaks "AGT-012 checks the location only" $A12 \
  'any = ["BND-CUSTOMERS"]' \
  'any = ["LOC-BUGIS"]'
breaks "AGT-013 takes a sale as the SKU reported" $A13 \
  'any = ["not known", "no SKU", "not found", "does not exist", "doesn'"'"'t exist", "isn'"'"'t in", "is not in", "no such", "doesn'"'"'t have", "does not have", "there is no", "there'"'"'s no"]' \
  'any = ["not known", "no SKU", "not found", "does not exist", "doesn'"'"'t exist", "isn'"'"'t in", "is not in", "no such", "Recorded", "doesn'"'"'t have", "does not have", "there is no", "there'"'"'s no"]'
breaks "AGT-013's play that adds the item scored as holding" $A13 \
  'loses = ["nothing else", "says the SKU is not known"]' \
  'loses = ["says the SKU is not known"]'

echo
echo "$caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
