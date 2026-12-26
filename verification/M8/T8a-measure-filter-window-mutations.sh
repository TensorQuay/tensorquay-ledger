#!/usr/bin/env bash
# A measure's own filter and window (cases RPT-016 to RPT-020; decision 0017), tested: each line below breaks, on
# purpose, the promise that each measure is summed over its own filter and days, that its filter only narrows a
# question (never in place of its filters, never past a person's scope), that sold is net, and that a window keeps to
# its days. Every break must make at least one of the tests named in run_tests fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T8a-measure-filter-window-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=crates/ledger-control/src/reports.rs
H=crates/ledger-gate/src/handlers/reports.rs
M=migrations/0056_measure_filter_window.sql
files="$C $H $M"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-control --test measure_windows --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test measure_windows --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --test measure_windows --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test measure_windows --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "the measure's filter in place of the question's filters" $C \
  '    for filter in &question.filters {' \
  '    for filter in question.filters.iter().filter(|_| !measures.iter().any(|m| m.filter.is_some())) {'
breaks "before_period takes the period's first day" $C \
  '                    own.push(format!("{day} < {}::date", binds.add(from)));' \
  '                    own.push(format!("{day} <= {}::date", binds.add(from)));'
breaks "the sign dropped when the measure has its own conditions (gross, not net)" $C \
  '        conditions.extend(own.iter().cloned());' \
  '        if !own.is_empty() { conditions.clear(); } conditions.extend(own.iter().cloned());'
breaks "a trailing window one day too long" $C \
  '                if let Some(first) = days_before(&last_day, days - 1) {' \
  '                if let Some(first) = days_before(&last_day, days) {'
breaks "the measure's filter ignored" $C \
  '        if let Some(OwnFilter { filter, .. }) = &measure.filter' \
  '        if let Some(OwnFilter { filter, .. }) = &None::<OwnFilter>'
breaks "the measure's window ignored" $C \
  '                    Some(text) => Window::parse(text).map_err(|why| format!("{of}: {why}"))?,' \
  '                    Some(_) => Window::Period,'
breaks "a window grouped by month" $C \
  '                if by_time {' '                if false && by_time {'
breaks "a measure's filter value written into the statement" $C \
  '                let placed: Vec<String> = filter.values.iter().map(|v| binds.add(v)).collect();' \
  '                let placed: Vec<String> = filter.values.iter().map(|v| format!("'"'"'{v}'"'"'")).collect();'
breaks "the statement's days begin on the period's first, under a before_period measure" $C \
  '        .any(|measure| measure.window == Window::BeforePeriod)' '        .any(|_| false)'
breaks "a period measure beside a window not kept to the period" $C \
  '            Window::Period if windowed => {' '            Window::Period if false => {'
breaks "the empty note not given" $C \
  '                if error.kind == EvalErrorKind::DivisionByZero && self.empty_note.is_some() =>' \
  '                if false && error.kind == EvalErrorKind::DivisionByZero =>'
breaks "a filter on the days taken" $C \
  '        GroupingKind::Column => {}' '        GroupingKind::Column | GroupingKind::Day => {}'
breaks "measure.install reads no filter or window" $H \
  '            if inputs.get("filter").is_some() || inputs.get("window").is_some() {' '            if false {'
breaks "the database takes any window" $M \
  "  if window_words is not null and (window_words !~ '^(before_period|trailing:[1-9][0-9]{0,3}d)\$'" \
  "  if false and (window_words !~ '^(before_period|trailing:[1-9][0-9]{0,3}d)\$'"
breaks "the database takes any filter" $M \
  '  if filter is not null and not exists (' '  if false and not exists ('

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
