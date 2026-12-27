#!/usr/bin/env bash
# A line of a place is the place's in every report, whatever unit its entry lands on (milestone M8), tested: each line below
# breaks, on purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/stock-by-place-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="unit" verification/M8/stock-by-place-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
V=migrations/0085_stock_by_place.sql
D0095=migrations/0095_reports_by_day.sql
files="$V $D0095"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-gate --test reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test stock --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --test reports --no-fail-fast -- rpt_001 rpt_005 a_place
    scripts/capped cargo test -p ledgerd --test stock --no-fail-fast -- a_shop_s_manager; } 2>&1 \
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

breaks 'who sees a place'\''s goods goes by the entry' $D0095 \
  '              or p.org_unit_id::text = any (' \
  '              or m.org_unit_id::text = any ('
breaks 'the entry is enough to see another place'\''s goods' $D0095 \
  '              or p.org_unit_id::text = any (' \
  '              or m.org_unit_id::text = any ((select pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('\''ledger.units'\'', true), '\'''\''), '\'','\''))::text[]) or p.org_unit_id::text = any ('
breaks 'everybody sees every place'\''s goods' $D0095 \
  '              or p.org_unit_id::text = any (' \
  '              or true or p.org_unit_id::text = any ('
breaks 'money is nobody'\''s but the owner'\''s' $D0095 \
  '              or e.org_unit_id::text = any (' \
  '              or false and e.org_unit_id::text = any ('
breaks 'a report by unit goes by the entry' $D0095 \
  'm.effective_at, m.document_id, p.code, p.kind, p.org_unit_id' \
  'm.effective_at, m.document_id, p.code, p.kind, m.org_unit_id'
breaks 'who sees only their own sees no goods they moved' $D0095 \
  '                  and foundation.sees_own_event(m.business_id, m.event_id))))' \
  '                  and false)))'
breaks 'goods that are only held count as moved' $D0095 \
  "         and m.phase = 'posted'" \
  "         and m.phase <> 'void'"
breaks 'another business sees these goods' $D0095 \
  "         and p.business_id::text = (select coalesce(pg_catalog.current_setting('ledger.business_id', true), ''))" \
  "         and p.business_id::text <> ''"
breaks 'a line of a place stands in both halves' $D0095 \
  ' and a.id = l.account_id and a.org_unit_id is null' \
  ' and a.id = l.account_id'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
