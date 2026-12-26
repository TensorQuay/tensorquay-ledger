#!/usr/bin/env bash
# The journal's commands find nothing out of the session's reach (milestone M8, after fix-reach), tested: each line below
# breaks, on purpose, a promise of it. document.move, hold.post, hold.void and event.reverse answer for a document, a
# hold or an event out of reach as for one that does not exist. A hold is in reach by its unit, or as its actor's own;
# the job finds every hold to void it, not to post it. An event is in reach when every unit it touched is: its entries',
# its documents', its lines' locations' but the transit one's; or as its actor's own; one that touched none answers as
# before. kernel.in_reach says no of a document without a unit. Every break must make at least one of the tests named in
# run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/fix-reach-2-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="hold" verification/M8/fix-reach-2-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0071_reach_journal.sql
E=migrations/0083_events_in_reach.sql
files="$K $E"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test reach --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test reach --no-fail-fast 2>&1 \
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

breaks 'document.move: the reach check removed' $K \
  '  if not found or not kernel.in_reach(d) then' \
  '  if not found then'
breaks 'hold.post and hold.void: the reach check removed' $K \
  '  if not found or not kernel.hold_in_reach(h, action) then' \
  '  if not found then'
breaks 'event.reverse: the reach check removed' $E \
  '  if first_event is null or not kernel.event_in_reach(first_event) then' \
  '  if first_event is null then'
breaks 'one unit seen is enough for event.reverse' $E \
  '          or not exists (select 1 from kernel.event_units($1) u where not coalesce(foundation.sees_unit(u), false)))' \
  '          or not exists (select 1 from kernel.event_units($1)) or exists (select 1 from kernel.event_units($1) u where coalesce(foundation.sees_unit(u), false)))'
breaks 'an event with no unit not in reach' $E \
  '          or not exists (select 1 from kernel.event_units($1) u where not coalesce(foundation.sees_unit(u), false)))' \
  '          or exists (select 1 from kernel.event_units($1)) and not exists (select 1 from kernel.event_units($1) u where not coalesce(foundation.sees_unit(u), false)))'
breaks 'the locations an event'\''s lines move not counted' $E \
  '     where a.org_unit_id is not null and pg_catalog.upper(a.code) is distinct from pg_catalog.upper(ev.transit)' \
  '     where false'
breaks 'the transit location counted' $E \
  '     where a.org_unit_id is not null and pg_catalog.upper(a.code) is distinct from pg_catalog.upper(ev.transit)' \
  '     where a.org_unit_id is not null'
breaks 'the documents an event made or moved not counted' $E \
  '      from ev join kernel.document_status s on s.business_id = ev.business_id and s.event_id = ev.id' \
  '      from ev join kernel.document_status s on false'
breaks 'the actor'\''s own event not in reach' $E \
  '     and (coalesce(foundation.sees_own_event(foundation.current_business(), $1), false)' \
  '     and (false'
breaks 'the actor'\''s own hold not in reach' $K \
  '  select coalesce(foundation.sees_unit(h.org_unit_id) or foundation.sees_own_event(h.business_id, h.event_id), false)' \
  '  select coalesce(foundation.sees_unit(h.org_unit_id), false)'
breaks 'the job does not find a hold to void it' $K \
  '      or (coalesce(action = '\''void'\'', false)' \
  '      or (false'
breaks 'the job finds a hold to post it' $K \
  '      or (coalesce(action = '\''void'\'', false)' \
  '      or (true'
breaks 'the coalesce taken out of in_reach' $K \
  '  select coalesce(foundation.sees_unit(d.org_unit_id) or foundation.sees_own_event(d.business_id, d.created_event_id), false)' \
  '  select foundation.sees_unit(d.org_unit_id) or foundation.sees_own_event(d.business_id, d.created_event_id)'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
