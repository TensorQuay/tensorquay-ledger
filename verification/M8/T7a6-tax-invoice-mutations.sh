#!/usr/bin/env bash
# The supplier's tax invoice of a receipt (milestone M8, task 7a, SGP-013), tested: each line below breaks a promise of it on purpose: the day
# its tax is claimed, what an undoing does, which one holds, what is warned of and who may say it. Every break must make at least one of the
# tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T7a6-tax-invoice-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="undone" verification/M8/T7a6-tax-invoice-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0111_tax_invoice_of_a_receipt.sql
M=crates/ledger-mod-stock/migrations/0015_tax_invoice.sql
L=crates/ledger-mod-stock/src/lib.rs
G=crates/ledger-gate/src/tax_returns.rs
C=crates/ledger-control/src/tax_returns.rs
files="$K $M $L $G $C"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test gst_return --test reach --test chain_whole --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test gst_return --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test reach --no-fail-fast -- the_invoice_of_another 2>&1
    scripts/capped cargo test -p ledgerd --test chain_whole --no-fail-fast 2>&1; } \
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

breaks 'the day the goods came counts all the same' $K \
  'case when x.reverses_entry_id is null then i.day::timestamp at time zone z.time_zone' \
  'case when x.reverses_entry_id is null then x.effective_at'
breaks 'the invoice'\''s day by another clock' $K \
  'case when x.reverses_entry_id is null then i.day::timestamp at time zone z.time_zone' \
  'case when x.reverses_entry_id is null then i.day::timestamp at time zone '\''Pacific/Kiritimati'\'''
breaks 'what is undone leaves before it came' $K \
  'else greatest(x.effective_at, i.day::timestamp at time zone z.time_zone) end as at,' \
  'else x.effective_at end as at,'
breaks 'what is undone never was claimed' $K \
  'else greatest(x.effective_at, i.day::timestamp at time zone z.time_zone) end as at,' \
  'else i.day::timestamp at time zone z.time_zone end as at,'
breaks 'claimed on both days' $K \
  'and (e.invoice is not null or not exists (select 1' \
  'and (true or not exists (select 1'
breaks 'the first one said holds' $K \
  'and o.nth > i.nth)) e' \
  'and o.nth < i.nth)) e'
breaks 'each one said is claimed' $K \
  'and o.nth > i.nth)) e' \
  'and o.nth < 0)) e'
breaks 'what is undone takes an invoice' $K \
  'perform kernel.stock_status_is(d, '\''posted'\'');' \
  'null;'
breaks 'an invoice of a day to come' $K \
  'if day > (pg_catalog.now()' \
  'if false and day > (pg_catalog.now()'
breaks 'the number with the spaces round it' $K \
  'said text := pg_catalog.btrim(coalesce(number, '\'''\''));' \
  'said text := coalesce(number, '\'''\'');'
breaks 'the same number in small letters is another' $K \
  'pg_catalog.upper(i.number) = pg_catalog.upper(said)' \
  'i.number = said'
breaks 'another supplier'\''s invoice is the same' $K \
  ' and kernel.supplier_of(i.document_id) = kernel.supplier_of(paper);' \
  ';'
breaks 'one that was undone still counts as the same' $K \
  'and o.status = '\''posted'\''' \
  ''
breaks 'nobody hears that no return has it' $K \
  'is distinct from '\''true'\'' then' \
  '= '\''nobody'\'' then'
breaks 'warned of in the same month' $K \
  '<> pg_catalog.to_char(day, '\''YYYY-MM'\'') then' \
  '<> pg_catalog.to_char(day, '\''YYYY'\'') then'
breaks 'nobody hears that the tax moves' $K \
  '<> pg_catalog.to_char(day, '\''YYYY-MM'\'') then' \
  'is null then'
breaks 'it moves from the day the goods came, whatever was said before' $K \
  ''\''Compare the copy of what you filed'\'', coalesce(counted, came), day));' \
  ''\''Compare the copy of what you filed'\'', came, day));'
breaks 'a number without a day is taken' $M \
  'if (m ->> '\''invoice'\'' is null) <> (m ->> '\''invoiced_on'\'' is null) then' \
  'if false then'
breaks 'another shop'\''s receipt is found' $M \
  'd kernel.document := mod_stock.document_named('\''stock_receipt'\'', m ->> '\''receipt'\'');' \
  'd kernel.document := kernel.stock_document('\''stock_receipt'\'', m ->> '\''receipt'\'');'
breaks 'the warnings stay in the database' $L \
  'all.remove("told")' \
  'all.remove("untold")'
breaks 'a receipt with its invoice is named as one without' $G \
  'w.doc_type = '\''stock_receipt'\'' and w.invoiced_on is null' \
  'w.doc_type = '\''stock_receipt'\'''
breaks 'an undoing is named as a receipt without an invoice' $G \
  'having min(w.undone) = '\''no'\'' and sum(w.value_minor) <> 0), ' \
  'having sum(w.value_minor) <> 0), '
breaks 'the papers behind box 5 don'\''t show it' $G \
  'w.invoice, w.invoiced_on \' \
  'null::text as invoice, null::date as invoiced_on \'
breaks 'the return doesn'\''t say which receipt' $C \
  'numbers.first().copied().unwrap_or("<number>")' \
  '"<number>"'
breaks 'the day of an invoice is not covered by the chain' $K \
  ''\''number'\'', i.number, '\''day'\'', i.day)::text' \
  ''\''number'\'', i.number)::text'
breaks 'the number of an invoice is not covered by the chain' $K \
  ''\''nth'\'', i.nth, '\''number'\'', i.number, '\''day'\''' \
  ''\''nth'\'', i.nth, '\''day'\'''
breaks 'an event of before gets another digest' $K \
  'where i.business_id = b and i.event_id = ev having pg_catalog.count(*) > 0), '\'''\'')' \
  'where i.business_id = b and i.event_id = ev), '\'''\'')'
breaks 'an invoice under no event is not looked for' $K \
  'and (not exists (select 1 from kernel.event v where v.business_id = b and v.id = i.event_id)' \
  'and (false'
breaks 'a supplier merged since is another' $K \
  'select coalesce(p.merged_into_id, p.id) from kernel.document d' \
  'select p.id from kernel.document d'
breaks 'who files hears nothing of a tax that moved' $G \
  'from moved m having count(*) > 0), '\''[]'\'')' \
  'from moved m having count(*) < 0), '\''[]'\'')'
breaks 'an invoice said with the goods is said to have moved' $G \
  'where s.said < s.until and s.day' \
  'where s.day'
breaks 'moved within the return is said as well' $G \
  ' and s.day not between $4::date and $5::date \' \
  ' \'
breaks 'moved before its month was over is said as well' $G \
  'and s.until >= (date_trunc('\''month'\'', s.day::timestamp) + interval '\''1 month'\'') at time zone z.tz \' \
  '\'
breaks 'moved from a day without a registration is said as well' $G \
  'and control.setting_on('\''tax.registered'\'', s.day) ->> '\''value'\'' = '\''true'\'' \' \
  '\'
breaks 'the return doesn'\''t say which day it had' $C \
  'format!("{number} on {}", spoken(day))' \
  '{ let _ = day; number.to_string() }'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
