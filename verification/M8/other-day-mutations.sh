#!/usr/bin/env bash
# The day an entry is recorded for (milestone M8), tested: each line below breaks, on purpose, a promise of it. An agent's
# command for another day than the business's today waits for its own person, beside whatever rule holds it; everybody is
# told the day in words when it isn't today; the day is the business's, whatever offset the time was written with. Every
# break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/other-day-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="the page" verification/M8/other-day-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=crates/ledger-gate/src/lib.rs
R=crates/ledger-control/src/rules.rs
D=crates/ledger-gate/src/describe.rs
C=crates/ledger-gate/src/handlers/configuration.rs
I=crates/ledger-services/src/imports.rs
P=crates/ledgerd/src/page.rs
E=crates/ledger-sim/src/eval.rs
K=packs/domain/sales-1.1.toml
O=docs/OPERATING.md
files="$G $R $D $C $I $P $E $K $O"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo build -q -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test agents_sell --test approval_page --test shop_from_nothing --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control -p ledger-sim --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test agents_sell --test approval_page --no-fail-fast
    scripts/capped cargo test -p ledgerd --test shop_from_nothing -- an_agent_s_journal_pays_out
    scripts/capped cargo test -p ledger-control -p ledger-sim --lib --no-fail-fast; } 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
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

breaks 'an agent'\''s other day is not held' $G \
  '            && let Some(dated) = dated.as_ref().filter(|dated| dated.ago != 0)' \
  '            && let Some(dated) = dated.as_ref().filter(|_| false)'
breaks 'today, named, is held too' $G \
  '            && let Some(dated) = dated.as_ref().filter(|dated| dated.ago != 0)' \
  '            && let Some(dated) = dated.as_ref()'
breaks 'a person'\''s other day is held too' $G \
  '        if principal.kind == "agent"' \
  '        if principal.kind != "nobody"'
breaks 'nobody is told the day' $G \
  '        warnings.extend(dated.as_ref().and_then(rules::Dated::warning));' \
  '        warnings.extend(dated.as_ref().and_then(|_| None::<Value>));'
breaks 'the agent'\''s person may not decide it' $R \
  'pub const GATES_OWN: [&str; 2] = [PROPOSE_ONLY, OTHER_DAY];' \
  'pub const GATES_OWN: [&str; 2] = [PROPOSE_ONLY, "nothing"];'
breaks 'one hold of the gate'\''s own is enough for the agent'\''s person' $R \
  '        && codes.all(|code| code.as_str().is_some_and(|code| GATES_OWN.contains(&code)))' \
  '        && codes.any(|code| code.as_str().is_some_and(|code| GATES_OWN.contains(&code)))'
breaks 'the day as written, not the business'\''s' $G \
  '                                          else (n.at::timestamptz at time zone b.time_zone)::date end as day) d \' \
  '                                          else left(n.at, 10)::date end as day) d \'
breaks 'a rule on date reads today for every day' $G \
  '                    .filter(|dated| dated.input == "effective_at")' \
  '                    .filter(|_| false)'
breaks 'a rule may take the gate'\''s own code' $C \
  '    if let Some(code) = given("code").filter(|code| ledger_control::rules::GATES_OWN.contains(code))' \
  '    if let Some(code) = given("code").filter(|_| false)'
breaks 'an agent'\''s file of another day runs row by row' $I \
  '    if principal.kind == "agent" {' \
  '    if false {'
breaks 'the page does not say the day' $P \
  '    if let Some(dated) = request["dated"].as_str() {' \
  '    if let Some(dated) = request["no-day"].as_str() {'
breaks 'today by Greenwich'\''s clock' $D \
  '              cross join lateral (select now() at time zone b.time_zone as here, now() at time zone '\''UTC'\'' as there) t \' \
  '              cross join lateral (select now() at time zone '\''UTC'\'' as here, now() at time zone '\''UTC'\'' as there) t \'
breaks 'a day input nobody looks at' $R \
  'pub const DAYS: [&str; 3] = ["effective_at", "as_of", "paid_on"];' \
  'pub const DAYS: [&str; 3] = ["effective_at", "as_of", "as_of"];'
breaks 'an impossible day tried as a fault' $G \
  '            && let Some(text) = value.as_str().filter(|text| !exists(text))' \
  '            && let Some(text) = value.as_str().filter(|_| false)'
breaks 'rules that cannot be judged are no rules' $G \
  '    given.as_array().ok_or_else(|| {' \
  '    static NONE: Vec<Value> = Vec::new(); given.as_array().or(Some(&NONE)).ok_or_else(|| {'

breaks 'the rule of the notes names another role' $O \
  '--over 15000 --roles back-office-agent' \
  '--over 15000 --roles assistant-agent'
breaks 'the rule of the notes is for refunds' $O \
  '--code agent-cash-out --applies-to command:journal.post' \
  '--code agent-cash-out --applies-to command:refund.record'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
