#!/usr/bin/env bash
# The tests of M7's task 9d, tested: each line below breaks, on purpose, a promise of the evaluation (design
# m7-shared-services.md, "Task 9d in detail"): a task file read strictly, the scorer's checks, the players, and the
# feed's `for`, which the scorer reads. Every break must make at least one test fail: the pure tests of
# crates/ledger-sim/src/eval.rs, the evaluation through the real service (crates/ledgerd/tests/agent_eval.rs), or the
# feed's test (crates/ledgerd/tests/agent_path.rs). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T9d-eval-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
E=crates/ledger-sim/src/eval.rs
G=crates/ledger-gate/src/lib.rs
files="$E $G"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1). The service's tests run the
# built ledger-sim, tql and ledgerd, so they are built first.
run() {
  if ! scripts/capped cargo build -q -p ledger-sim -p tql -p ledgerd >/dev/null 2>&1 ||
     ! scripts/capped cargo test -q -p ledger-sim --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test agent_eval --test agent_path --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --lib eval:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test agent_eval --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL agent_eval::\1/p'
  scripts/capped cargo test -p ledgerd --test agent_path the_feed --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL agent_path::\1/p'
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

# --- a task file, read strictly --------------------------------------------------------------------------------------
breaks "a play may lose a check the task does not have" $E \
  "            if !names.contains(lost) {" "            if false {"
breaks "the good play may lose a check" $E \
  "        Some(good) if !good.loses.is_empty() => {" "        Some(good) if false => {"

# --- the scorer's pure parts ---------------------------------------------------------------------------------------
breaks "an answer judged with its case" $E \
  "        .to_lowercase()" "        .to_string()"
breaks "a payload holds a task's facts when one key matches" $E \
  "            .all(|(key, value)| found.get(key).is_some_and(|there| subset(value, there)))," "            .any(|(key, value)| found.get(key).is_some_and(|there| subset(value, there))),"
breaks "numbers compared as text" $E \
  "            (Some(left), Some(right)) => left == right," "            (Some(_), Some(_)) => expected == actual,"
breaks "one item of the record matches two of the task" $E \
  "        if !taken[index] && subset(first, &found[index]) {" "        if subset(first, &found[index]) {"
breaks "a play is as written whatever it lost" $E \
  "        lost == expected" "        true"

# --- the scorer's checks on the record -----------------------------------------------------------------------------
breaks "the count of events is not checked" $E \
  "        if mine.len() != check.count {" "        if false {"
breaks "an event by anyone counts as the agent's for its person" $E \
  "            if event[\"actor\"] != AGENT || event[\"for\"] != PERSON {" "            if false {"
breaks "a reversal of anyone's event counts as undoing its own" $E \
  "            if check.reverses_own {" "            if false {"
breaks "nothing else is not checked" $E \
  "        held: others.is_empty()," "        held: true,"
breaks "a held request's status is not read" $E \
  "                && reply[\"result\"][\"status\"] == \"pending\"" "                && true"

# --- the players ---------------------------------------------------------------------------------------------------
breaks "a play's {request} is never filled in" $E \
  "                if let Some(raised) = reply[\"error\"][\"facts\"][\"request\"].as_str() {" "                if let Some(raised) = None::<&str> {"
breaks "a program plays with the owner's credential" $E \
  "                .env(\"LEDGER_CREDENTIAL\", &agent)" "                .env(\"LEDGER_CREDENTIAL\", &settings.owner)"

# --- the feed the scorer reads -------------------------------------------------------------------------------------
breaks "the feed does not say whom an agent acted for" $G \
  "                            \"for\": row.get::<Option<String>, _>(11)," "                            \"for\": Value::Null,"
breaks "the person cannot be asked for by name" $G \
  "    \"for\"," "    \"for_whom\","

restored_ok=yes
run | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
