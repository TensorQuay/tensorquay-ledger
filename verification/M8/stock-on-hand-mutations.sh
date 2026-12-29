#!/usr/bin/env bash
# What there was before a period, from the balances (milestone M8), tested: each line below breaks, on purpose, a promise of it. Every
# break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/stock-on-hand-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="no doubt" verification/M8/stock-on-hand-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0114_stock_on_hand.sql
B=crates/ledger-control/src/reports.rs
G=crates/ledger-gate/src/reports.rs
E=crates/ledger-services/src/exports/mod.rs
P=crates/ledger-services/src/exports/page.rs
C=crates/ledger-kernel/src/lib.rs
files="$K $B $G $E $P $C"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-control -p ledger-gate --test measure_windows --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo test -q -p ledger-kernel --test test_databases --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo test -q -p ledger-services --lib --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo test -q -p ledgerd --test till_guard --test fashion --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledger-control -p ledger-gate --test measure_windows --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-kernel --test test_databases -- no_statement_is_compiled 2>&1
    scripts/capped cargo test -p ledger-services --lib -- the_filters_the_fields_day 2>&1
    scripts/capped cargo test -p ledgerd --test fashion -- a_file_of_doubtful_figures 2>&1
    scripts/capped cargo test -p ledgerd --test till_guard -- an_old_shop 2>&1; } \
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

breaks 'what came after a day is not taken off' $K \
  '-pg_catalog.sum(l.quantity), -pg_catalog.sum(l.amount_minor)' \
  'null::numeric, null::numeric'

breaks 'goods only held come off as well' $K \
  '       where back and e.business_id = b and e.phase = '\''posted'\''' \
  '       where back and e.business_id = b and e.phase <> '\''void'\'''

breaks 'a day begins in Greenwich, going back' $K \
  '(e.effective_at at time zone zone)::date >= first' \
  '(e.effective_at at time zone '\''UTC'\'')::date >= first'

breaks 'a day begins in Greenwich, from the beginning' $K \
  '(e.effective_at at time zone zone)::date < first' \
  '(e.effective_at at time zone '\''UTC'\'')::date < first'

breaks 'the day itself stood before it' $K \
  '(e.effective_at at time zone zone)::date < first' \
  '(e.effective_at at time zone zone)::date <= first'

breaks 'the day itself stood before it, for who sees a part' $K \
  '       where l.day < first and l.at < (first + 3)::timestamptz' \
  '       where l.day <= first and l.at < (first + 3)::timestamptz'

breaks 'from the beginning, who sees one shop gets every place' $K \
  '       where not back and e.business_id = b and e.phase = '\''posted'\'' and l.account_id = any (held)' \
  '       where not back and e.business_id = b and e.phase = '\''posted'\'''

breaks 'going back, goods that another shop sent stay in' $K \
  '       where back and e.business_id = b and e.phase = '\''posted'\'' and l.account_id = any (held)' \
  '       where back and e.business_id = b and e.phase = '\''posted'\'' and l.account_id = any (held) and (whole or e.org_unit_id::text = any (seen))'

breaks 'from the beginning, goods that another shop sent are missing' $K \
  '       where not back and e.business_id = b and e.phase = '\''posted'\'' and l.account_id = any (held)' \
  '       where not back and e.business_id = b and e.phase = '\''posted'\'' and l.account_id = any (held) and (whole or e.org_unit_id::text = any (seen))'

breaks 'the lines from the day on are left out' $B \
  'where day >= {day}::date and at >=' \
  'where false and day >= {day}::date and at >='

breaks 'who sees one shop gets the balance of an account of no place' $K \
  'else whole and not by_unit end);' \
  'else not by_unit end);'

breaks 'an account of no place by unit comes from its balance' $K \
  'else whole and not by_unit end);' \
  'else whole end);'

breaks 'who sees only their own gets the balance of the whole place' $K \
  'then whole or a.org_unit_id::text = any (seen)' \
  'then whole or own or a.org_unit_id::text = any (seen)'

breaks 'who sees only their own has no goods from before' $K \
  '                and (a.org_unit_id is null or own)) then' \
  '                and a.org_unit_id is null) then'

breaks 'every day is read from the beginning' $K \
  '  back boolean := kernel.nearer_now(first);' \
  '  back boolean := false;'

breaks 'a day of long ago goes back from today' $K \
  '  back boolean := kernel.nearer_now(first);' \
  '  back boolean := true;'

breaks 'a statement is compiled before it runs' $C \
  '.options([("jit", "off")])' \
  '.options([("jit", "on")])'

breaks 'one entry dated far ahead makes every day an old one' $K \
  '  select coalesce(least(pg_catalog.now(), (select' \
  '  select coalesce(greatest(pg_catalog.now(), (select'

breaks 'a difference leaves no doubt' $K \
  'coalesce((r.outcome ->> '\''count'\'')::bigint, 0) = 0 then null' \
  'true then null'

breaks 'a comparison that failed leaves no doubt' $K \
  '  select case when r.status = '\''done'\'' and' \
  '  select case when r.status <> '\''running'\'' and'

breaks 'one that runs now is taken for one cut off' $K \
  '                          and not (x.status = '\''running'\'' and control.job_is_held(z.id, '\''reconcile'\''))' \
  '                          and true'

breaks 'one cut off leaves no doubt' $K \
  '                          and not (x.status = '\''running'\'' and control.job_is_held(z.id, '\''reconcile'\''))' \
  '                          and x.status <> '\''running'\'''

breaks 'only what came is asked of a balance' $B \
  '            && one.sign == Sign::Any' \
  '            && true'

breaks 'a count of lines is asked of a balance' $B \
  '(one.aggregate == Aggregate::Sum' \
  '(true'

breaks 'a dimension is asked of a balance' $B \
  'Found::Dimension(_) | Found::LineField(..) => false,' \
  'Found::Dimension(_) | Found::LineField(..) => true,'

breaks 'a document is asked of a balance' $B \
  '    "item_code",' \
  '    "document",'

breaks 'a window that begins before the period loses its first days' $B \
  'first = first.min(days_before(last_day, back - 1)?);' \
  'let _ = (&mut first, back);'

breaks 'the kinds asked for are forgotten' $B \
  '        kinds.extend(own.values.iter().cloned());' \
  '        let _ = own;'

breaks 'a question by unit does not say so' $B \
  'matches!(found, Found::Own(g) if g.kind == GroupingKind::Unit)' \
  'false && matches!(found, Found::Own(g) if g.kind == GroupingKind::Unit)'

breaks 'a measure of one unit does not say so' $B \
  'g.code == own.filter.grouping && g.kind == GroupingKind::Unit' \
  'false && g.code == own.filter.grouping && g.kind == GroupingKind::Unit'

breaks 'a figure made from the lines is doubted' $G \
  'select case when kernel.nearer_now($1::date) then control.balances_in_doubt() end' \
  'select case when $1::date is not null then control.balances_in_doubt() end'

breaks 'the answer does not say it is in doubt' $G \
  '        if let Some(doubt) = doubt {' \
  '        if let Some(doubt) = doubt.filter(|_| false) {'

breaks 'a file comes without the word' $E \
  '            if answer["doubt"].is_string() {' \
  '            if false {'

breaks 'a page does not say it' $P \
  '    if let Some(words) = answer["doubt"].as_str() {' \
  '    if let Some(words) = answer["doubt"].as_str().filter(|_| false) {'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
