#!/usr/bin/env bash
# The tests of M5's task 7, tested: each line below breaks, on purpose, follow-ups: run once, never blocking, naming
# their cause, a refused one opening a task and not run again, the templates, who may mark one done, the job's
# permit. Then the follow-up tests are run, at the gate and through the real service. Every break must make at least
# one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M5/T7-follow-ups-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
G=crates/ledger-gate/src/lib.rs
R=crates/ledger-control/src/rules.rs
M=migrations/0027_follow_ups.sql
# M8: control.add_follow_up and close_follow_up are replaced in 0073
L0073=migrations/0073_follow_up_chain.sql
files="$G $R $M $L0073"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test follow_ups --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test follow_ups --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test follow_ups --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test follow_ups --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "a follow-up run is not marked done" $G \
  "\"select '{}'::jsonb from (select control.follow_up_done(\$1 #>> '{}')) done\"," "\"select '{}'::jsonb\","
breaks "a follow-up blocks its command" $R \
  '(of("refuse"), of("warn"))' '([of("refuse"), of("follow-up")].concat(), of("warn"))'
breaks "the follow-up's event does not name its cause" $G \
  'reference: follow["cause"].as_str().unwrap_or_default().to_string(),' 'reference: String::new(),'
breaks "a refused follow-up opens no task" $G \
  '"followup.close",' '"followup.none",'
breaks "a refused follow-up waits to be run again" $L0073 \
  "update control.follow_up x set status = 'refused', refused_event_id = ev, reason = d ->> 'why'" "update control.follow_up x set status = 'waiting', refused_event_id = ev, reason = d ->> 'why'"
breaks "the templates are not filled in" $L0073 \
  "if d -> 'inputs' ? pg_catalog.btrim(written #>> '{}', '{}') then" "if false then"
breaks "any actor marks a follow-up done" $G \
  '        let follow_up = principal.kind == "job"' '        let follow_up = principal.kind != "no one"'
breaks "the job's permit covers any command" $G \
  "and f.command = \$3 and f.status = 'waiting')\"," "and \$3 = \$3 and f.status = 'waiting')\","

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
