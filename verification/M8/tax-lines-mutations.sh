#!/usr/bin/env bash
# What a tax return is made of (milestone M8, task 7a), tested: each line below breaks a promise of the subject `tax_line`, on
# purpose. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/tax-lines-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="undone" verification/M8/tax-lines-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
T=migrations/0089_tax_lines.sql
P=crates/ledger-gate/src/packs.rs
D0096=migrations/0096_tax_lines_by_day.sql
files="$T $P $D0096"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test tax_lines --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test reports --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test tax_lines --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-gate --test reports the_model_comes --no-fail-fast 2>&1; } \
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

breaks 'what is undone is not in it' $D0096 \
  'where e.phase = '\''posted'\'' and e.kind = '\''money'\''' \
  'where e.phase = '\''posted'\'' and e.kind = '\''money'\'' and e.reverses_entry_id is null'
breaks 'what is undone goes on the day of its paper' $D0096 \
  '(e.effective_at at time zone b.time_zone)::date as day,' \
  '(first.effective_at at time zone b.time_zone)::date as day,'
breaks 'the day of the paper is that of its undoing' $D0096 \
  '(first.effective_at at time zone b.time_zone)::date as document_day,' \
  '(e.effective_at at time zone b.time_zone)::date as document_day,'
breaks 'what is undone counts a second time' $D0096 \
  '* case when e.reverses_entry_id is null then 1 else -1 end as sign) turned' \
  '* 1 as sign) turned'
breaks 'what is undone is not told apart' $D0096 \
  'case when e.reverses_entry_id is null then '\''no'\'' else '\''yes'\'' end as undone,' \
  ''\''no'\'' as undone,'
breaks 'a refund adds' $D0096 \
  'case when d.doc_type = '\''refund'\'' then -1 else 1 end' \
  'case when d.doc_type = '\''refund'\'' then 1 else 1 end'
breaks 'the value holds the tax' $D0096 \
  'turned.sign * (l.total_minor - coalesce(l.tax_minor, 0)) as value_minor,' \
  'turned.sign * l.total_minor as value_minor,'
breaks 'a line without tax is left out' $D0096 \
  'l.document_id = d.id and l.tax_code is not null' \
  'l.document_id = d.id and l.tax_code is not null and l.tax_minor > 0'
breaks 'the goods'\'' entries count too' $D0096 \
  'where e.phase = '\''posted'\'' and e.kind = '\''money'\''' \
  'where e.phase = '\''posted'\'''
breaks 'a fee is a sale' $D0096 \
  'when d.doc_type in ('\''payout'\'', '\''stock_receipt'\'') then '\''purchase'\'' end as tax_side,' \
  'when d.doc_type in ('\''payout'\'', '\''stock_receipt'\'') then '\''sale'\'' end as tax_side,'
breaks 'a fee has no side' $D0096 \
  'when d.doc_type in ('\''payout'\'', '\''stock_receipt'\'') then '\''purchase'\'' end as tax_side,' \
  'when d.doc_type in ('\''stock_receipt'\'') then '\''purchase'\'' end as tax_side,'
breaks 'a fee is not claimed' $D0096 \
  'then null when t.claimable then '\''yes'\'' else '\''no'\'' end as claimable,' \
  'then null else '\''no'\'' end as claimable,'
breaks 'every shop reads every line' $D0096 \
  'and ((select coalesce(pg_catalog.current_setting('\''ledger.scope'\'', true), '\'''\'')) = '\''all'\''' \
  'and (('\''all'\'') = '\''all'\'''
breaks 'a new business gets no tax lines' $T \
  'perform control.ship_tax_lines(new.id);' \
  'null;'
breaks 'a code on papers may stop being claimed' $T \
  'held.claimable <> coalesce((d ->> '\''claimable'\'')::boolean, true) or ' \
  ''
breaks 'a code on papers may change its side' $T \
  ' or held.applies_to <> coalesce(d ->> '\''applies_to'\'', '\''sale'\''))' \
  ')'
breaks 'a code on no paper may not change' $T \
  'and exists (select 1 from kernel.document_line l where l.business_id = b and l.tax_code = code) then' \
  'then'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
