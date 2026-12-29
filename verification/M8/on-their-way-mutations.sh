#!/usr/bin/env bash
# Goods on their way (milestone M8), tested: each line below breaks, on
# purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored after
# each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/on-their-way-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="closed by hand" verification/M8/on-their-way-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=crates/ledger-mod-stock/migrations/0016_on_their_way.sql
R=crates/ledger-mod-stock/src/late.rs
L=crates/ledger-mod-stock/src/low.rs
B=crates/ledger-mod-stock/src/lib.rs
files="$M $R $L $B"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test late --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test late --no-fail-fast 2>&1 \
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

breaks 'the last day allowed is late already' $M \
  'where b.today - (d.effective_at at time zone b.zone)::date > b.days' \
  'where b.today - (d.effective_at at time zone b.zone)::date >= b.days'
breaks 'who sent it has the task too' $M \
  '       and foundation.sees_unit(z.org_unit_id)' \
  '       and true'
breaks 'half a day is not counted' $M \
  "~ '^[0-9]{1,4}(\.[0-9]+)?\$'" \
  "~ '^[0-9]{1,4}\$'"
breaks 'what has come is missing still' $M \
  '                     where x.sent - x.arrived - x.lost > 0),' \
  '                     where x.sent > 0),'
breaks 'the task is everybody'\''s' $M \
  "'location', late ->> 'to', 'days', late -> 'days')," \
  "'days', late -> 'days'),"
breaks 'the days of the business are not asked' $M \
  "then pg_catalog.trim_scale(mod_stock.setting('stock.transit_days')::numeric)" \
  'then 7'
breaks 'what arrived keeps its task' $R \
  '        .map(|task| close(task, "it isn'\''t late any more"))' \
  '        .take(0).map(|task| close(task, "it isn'\''t late any more"))'
breaks 'closed by hand it comes the next night' $R \
  'row["rests"] != true' \
  'row["rests"] != 7'
breaks 'the list is everybody'\''s' $M \
  "'transfers', many, 'location', late ->> 'to')," \
  "'transfers', many),"
breaks 'the list counts those of every shop' $M \
  "     where pg_catalog.upper(r.value ->> 'to') = pg_catalog.upper(m ->> 'to');" \
  '     where true;'
breaks 'every shop'\''s are one list' $R \
  'places.entry(to(row)).or_default()' \
  'places.entry("LOC-B").or_default()'
breaks 'closed by hand it rests a day too long' $M \
  'r.subject_key = l.id::text) <= l.allowed, false))' \
  'r.subject_key = l.id::text) <= l.allowed + 1, false))'
breaks 'closed by hand it comes a day too soon' $M \
  'r.subject_key = l.id::text) <= l.allowed, false))' \
  'r.subject_key = l.id::text) < l.allowed, false))'
breaks 'a wall of tasks' $R \
  '        if rows.len() > EACH {' \
  '        if rows.len() > EACH * 100 {'
breaks 'the list stays when few are left' $R \
  '        if let Some(task) = open {' \
  '        if let Some(task) = open.filter(|_| false) {'
breaks 'the oldest is not the first' $M \
  'order by l.sent_on, l.number) from late l)' \
  'order by l.sent_on desc, l.number) from late l)'
breaks 'all late ones of a night have one key' $L \
  '"transfer.flag" => format!("{command}-{}{}", of("transfer"), of("to")),' \
  '"transfer.flag" => format!("{command}-{}", of("sku")),'
breaks 'the night does not look' $L \
  '            due.extend(crate::late::actions(&late));' \
  '            due.extend(crate::late::actions(&late).into_iter().take(0));'

breaks 'what the night goes by is told to everybody' $R \
  '            if principal.kind != "job" {' \
  '            if principal.kind == "nobody" {'
breaks 'the other place is dropped without a word' $M \
  "  if m ->> 'to' is not null then" \
  "  if false then"
breaks 'where it left is dropped without a word' $M \
  "  if m ->> 'from' is not null or coalesce((m ->> 'by_transit')::boolean, false) then" \
  '  if false then'
breaks 'it is taken in by the way itself' $M \
  "    if mod_stock.kind_of(b, place.id) = 'in-transit' then" \
  '    if false then'
breaks 'the other place is not said' $M \
  "'to', place.code, 'instead_of', meant.code)" \
  "'to', place.code)"
breaks 'the rights are asked where it was sent' $M \
  "case when command = 'stock.move' and m ->> 'to' is not null then" \
  'case when false then'
breaks 'the place that takes it in is not asked first' $B \
  '                && !inputs["of"].is_null()' \
  '                && inputs["of"].is_null()'


[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
