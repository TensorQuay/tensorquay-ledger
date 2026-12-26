#!/usr/bin/env bash
# A period that is running (milestone M8), tested: each line below breaks, on purpose, a promise of it. A window that counts
# back, and the day a record's fields are read as of, end today while the period is running; the answer, the page and the
# measure's definition say so; and no test names a day still to come without saying why. Every break must make at least one of
# the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/new-year-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="window" verification/M8/new-year-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=crates/ledger-control/src/reports.rs
R=crates/ledger-gate/src/reports.rs
P=crates/ledger-services/src/exports/page.rs
D=scripts/check-test-dates
files="$C $R $P $D"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-control --test measure_windows --test reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test measure_windows --test report_fields --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --test measure_windows --test reports --no-fail-fast
    scripts/capped cargo test -p ledger-gate --test measure_windows --test report_fields --no-fail-fast
    scripts/capped cargo test -p ledger-services --lib --no-fail-fast; } 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/tests/test_dates_test.sh 2>&1 | grep -E '^FAIL '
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

breaks 'a window counts back from a day still to come' $C \
  '        (Some(to), true) => to.min(today),' \
  '        (Some(to), true) => to,'
breaks 'a period wholly to come ends today' $C \
  '        (Some(to), false) => to,' \
  '        (Some(to), false) => to.min(today),'
breaks 'a period to come without a last day ends before it begins' $C \
  '        (None, false) => from.as_deref().unwrap_or(today),' \
  '        (None, false) => today,'
breaks 'a period is not running on its first day' $C \
  '    let begun = from.as_deref().is_none_or(|from| from <= today);' \
  '    let begun = from.as_deref().is_none_or(|from| from < today);'
breaks 'a window that ends today holds what is dated ahead' $C \
  '                if to.as_deref() != Some(last_day.as_str()) {' \
  '                if false {'
breaks 'the statement leaves out the window'\''s days before the period' $C \
  '                Window::Trailing(days) => days_before(&last_day, days - 1),' \
  '                Window::Trailing(_) => from.clone(),'
breaks 'two windows of the same days are said twice' $C \
  '    window_days.dedup();' \
  '    window_days.truncate(9);'
breaks 'the days of several windows are said in any order' $C \
  '    window_days.sort_unstable();' \
  '    window_days.reverse();'
breaks 'four weeks are said as 28 days' $C \
  'n % 7 == 0 && *n > 7' \
  'n % 7 == 0 && *n > 70'
breaks 'a definition does not say that a running period ends today' $C \
  ' last day, or to today while it is running"' \
  ' last day"'
breaks 'the answer does not say where the window ended' $R \
  '"window_to": statement.window_to,' \
  '"window_to": Value::Null,'
breaks 'the answer does not say it in words' $R \
  '"window_words": window_words,' \
  '"window_words": Value::Null,'
breaks 'the page does not say what days were counted' $P \
  'if let Some(words) = answer["window_words"].as_str() {' \
  'if let Some(words) = answer["window_word"].as_str() {'
breaks 'the check takes today for a day still to come' $D \
  '(int(year), int(month), int(day or 1)) > (today' \
  '(int(year), int(month), int(day or 1)) >= (today'
breaks 'the check does not see a month' $D \
  '(?:-([0-3][0-9]))?(?![0-9])' \
  '(?:-([0-3][0-9]))(?![0-9])'
breaks 'the check refuses the years that mean later' $D \
  'FROM_YEAR = 2080' \
  'FROM_YEAR = 2100'
breaks 'the check lets any year of this century pass' $D \
  'FROM_YEAR = 2080' \
  'FROM_YEAR = 2027'
breaks 'the check takes an empty reason' $D \
  'later than today: *\S' \
  'later than today:'
breaks 'the check does not read the line above' $D \
  ' and not WHY.search(above)' \
  ''
breaks 'the check looks at the crates that read no clock too' $D \
  '        if crate in FREE:' \
  '        if False:'
breaks 'the check is content with a folder without tests' $D \
  '    if not files:' \
  '    if False:'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
