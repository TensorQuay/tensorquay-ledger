#!/usr/bin/env bash
# The feed of events shows a session the events in its reach, and a reference taken at another shop names no document
# (milestone M8), tested: each line below breaks, on purpose, a promise of it. Every break must make at least one of the
# tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/fix-reach-4-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="reference" verification/M8/fix-reach-4-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0083_events_in_reach.sql
G=crates/ledger-gate/src/lib.rs
# task 9a restates these functions: their breaks are made where they are now
OK=migrations/0090_orders.sql
files="$K $G $OK"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test reach --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test reach --no-fail-fast 2>&1 \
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

breaks 'the feed not asked what it may show' $G \
  'e.seq <= $4 and kernel.event_listed(e.id) order by' \
  'e.seq <= $4 order by'
breaks 'a wait never looks again' $G \
  '            if newest == Some(now) && std::time::Instant::now() < until {' \
  '            if newest.is_some() && std::time::Instant::now() < until {'
breaks 'an event of no unit shown to everyone' $K \
  '          and (exists (select 1 from kernel.event_units($1))' \
  '          and (true'
breaks 'whoever sees everything does not see events of no unit' $K \
  '  select coalesce(pg_catalog.current_setting('\''ledger.scope'\'', true), '\'''\'') = '\''all'\''' \
  '  select false'
breaks 'an entry'\''s unit not counted' $K \
  '    select e.org_unit_id as unit from ev join kernel.entry e on e.business_id = ev.business_id and e.event_id = ev.id' \
  '    select e.org_unit_id as unit from ev join kernel.entry e on false'
breaks 'a reference'\''s document named to everyone' $OK \
  '       and d.status not in ('\''reversed'\'', '\''voided'\'') and kernel.in_reach(d);' \
  '       and d.status not in ('\''reversed'\'', '\''voided'\'');'
breaks 'a reference'\''s document named to no one' $OK \
  '       and d.status not in ('\''reversed'\'', '\''voided'\'') and kernel.in_reach(d);' \
  '       and false;'
breaks 'a linked document named to everyone' $K \
  '    select l.kind, case when kernel.in_reach(o) then o.number end as other into link' \
  '    select l.kind, o.number as other into link'
breaks 'a look has no end' $G \
  '            let end = (from + EVENT_STRETCH).min(now.max(from));' \
  '            let end = now.max(from);'
breaks 'an empty page has no way on' $G \
  '                let next = (full || more).then(|| format!("{CURSOR_PREFIX}{through:x}"));' \
  '                let next = full.then(|| format!("{CURSOR_PREFIX}{through:x}"));'
breaks 'a full page skips what it did not show' $G \
  '                    .filter(|_| full)' \
  '                    .filter(|_| false)'
breaks 'a wait stays in a stretch with nothing in it' $G \
  '                if end < now && std::time::Instant::now() < until {' \
  '                if false {'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
