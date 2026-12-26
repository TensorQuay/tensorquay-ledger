#!/usr/bin/env bash
# The status keeps the last run of every job, and the runs that did nothing go (milestone M8), tested: each line below breaks, on
# purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored after
# each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/last-job-runs-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="hangs" verification/M8/last-job-runs-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0087_last_job_runs.sql
G=crates/ledger-gate/src/jobs.rs
files="$K $G"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  # tql and ledger-sim are started by two of the tests: without them those fail in every run and hide a break nobody catches
  if ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1 || ! scripts/capped cargo test -q -p ledgerd --test old_runs --test operations --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test operations --test old_runs --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0; matched=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  matched=$((matched+1))
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks 'what was cut off hides how the last one ended' $K \
  "if word in ('running', 'cut off', 'missed') then" \
  "if word in ('running', 'missed') then"
breaks 'what was cut off is said to run' $K \
  "case when r.status = 'running' then 'cut off'" \
  "case when r.status = 'running' then 'running'"
breaks 'what runs is said to be cut off' $K \
  "if word = 'running' and not control.job_is_held(b, one ->> 'kind') then" \
  "if word = 'running' then"
breaks 'a night that went by is not told' $K \
  '      if r.finished_at < night_due then' \
  '      if false then'
breaks 'the night that is not over counts' $K \
  "control.last_night((one ->> 'at')::time, night_due - interval '1 second') n;" \
  "control.last_night((one ->> 'at')::time, night_due + interval '1 second') n;"
breaks 'when it began is not said' $K \
  "      'started_at', case when word <> 'missed' then r.started_at end," \
  "      'started_at', null,"
breaks 'only one part goes in a night' $G \
  '                    if part < i64::from(most) {' \
  '                    if part <= i64::from(most) {'
breaks 'the clean-up knows no end of its time' $G \
  '                    if began.elapsed() >= time {' \
  '                    if began.elapsed() >= time * 2 + CLEAR_FOR {'
breaks 'a clean-up that fails fails the files' $G \
  '                files.map(|mut done| {' \
  '                rest.clone().and(files).map(|mut done| {'
breaks 'an empty run stays for ever' $G \
  '            .bind(EMPTY_RUN_DAYS)' \
  '            .bind(EMPTY_RUN_DAYS * 1000)'
breaks 'a failed run stays for ever' $G \
  '            .bind(FAILED_RUN_DAYS)' \
  '            .bind(FAILED_RUN_DAYS * 1000)'
breaks 'a nightly run goes too' $G \
  '            .filter(|kind| matches!(self.nightly_at(kind), Ok(None)))' \
  '            .filter(|kind| self.nightly_at(kind).is_ok())'
breaks 'one that did something goes too' $K \
  "coalesce(r.outcome -> 'count', r.outcome -> 'acted') = '0'::jsonb" \
  'true'
breaks 'the last of a kind goes too' $K \
  'and r.started_at < last.started_at' \
  'and r.started_at <= last.started_at'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
