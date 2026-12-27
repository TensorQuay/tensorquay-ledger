#!/usr/bin/env bash
# A report of one day costs what that day's entries cost (milestone M8, case RPT-023), tested: each line below breaks, on purpose,
# a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored
# after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/reports-by-day-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="bound" verification/M8/reports-by-day-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
R=crates/ledger-control/src/reports.rs
G=crates/ledger-gate/src/reports.rs
M=migrations/0095_reports_by_day.sql
E=crates/ledger-gate/src/exports.rs
C=crates/ledger-mod-customers/migrations/0005_purchases_by_day.sql
files="$R $G $M $E $C"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-control --test reports --no-run >/dev/null 2>&1 \
    || ! scripts/capped cargo test -q -p ledger-gate --lib --test reports --no-run >/dev/null 2>&1 \
    || ! scripts/capped cargo test -q -p ledgerd --test purchases --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledger-control --test reports --no-fail-fast rpt_023
    scripts/capped cargo test -p ledger-gate --lib --test reports --no-fail-fast rpt_023
    scripts/capped cargo test -p ledgerd --test purchases --no-fail-fast rpt_023; } 2>&1 \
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

breaks 'the bound is as narrow as the days' $R \
  '    let first = from.map(|from| format!("{at} >= ({from}::date - 2)::timestamptz"));' '    let first = from.map(|from| format!("{at} >= ({from}::date - 0)::timestamptz"));'
breaks 'the end'\''s bound is as narrow as the days' $R \
  '    let last = to.map(|to| format!("{at} < ({to}::date + 3)::timestamptz"));' '    let last = to.map(|to| format!("{at} < ({to}::date + 1)::timestamptz"));'
breaks 'the bound is a day, which the barrier holds back' $R \
  '    let first = from.map(|from| format!("{at} >= ({from}::date - 2)::timestamptz"));' '    let first = from.map(|from| format!("{at} >= {from}::date - 2"));'
breaks 'no bound is set' $R \
  '    if let Some(at) = &at {' '    if let Some(at) = at.as_ref().filter(|_| false) {'
breaks 'the page'\''s other question has no bound' $R \
  '                .flat_map(|at| moments(at, None, Some("$2")))' '                .flat_map(|at| moments(at, None, None))'
breaks 'the gate doesn'\''t find the moment in the view' $G \
  '                       where a.attrelid = to_regclass(format('\''reporting.%I'\'', s.view_name)) and a.attname = '\''at'\'' \' '                       where a.attrelid = to_regclass(format('\''reporting.%I'\'', s.view_name)) and a.attname = '\''never'\'' \'
breaks 'the accountant'\''s file is read from the beginning' $E \
  '        from.then_some("$2"),' '        from.then_some("$2").filter(|_| false),'
breaks 'there is no index' $M \
  'create index entry_effective_key on kernel.entry (business_id, effective_at);' 'create index entry_effective_key on kernel.entry (business_id, phase);'
breaks 'the customers'\'' purchases give no moment' $C \
  '         d.effective_at as at' '         d.effective_at as at_last'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
