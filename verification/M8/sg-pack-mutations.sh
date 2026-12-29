#!/usr/bin/env bash
# Singapore's pack and the registration (milestone M8, task 7a), tested: each line below breaks a promise of the pack, of its
# settings or of the orders' tax code, on purpose. Every break must make at least one of the tests named in run_tests fail. The
# files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/sg-pack-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="registered" verification/M8/sg-pack-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=migrations/0097_country_packs.sql
W=migrations/0098_registered_for_tax.sql
V=migrations/0111_tax_invoice_of_a_receipt.sql
G=packs/country/sg-1.0.toml
H=packs/country/sg-1.1.toml
O=crates/ledger-mod-sales/src/orders.rs
M=crates/ledger-services/src/packs/manifest.rs
I=crates/ledger-services/src/packs/installer.rs
P=crates/ledgerd/src/pack.rs
S=crates/ledger-control/src/setup.rs
files="$C $W $V $G $H $O $M $I $P $S"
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
     || ! scripts/capped cargo test -q -p ledgerd --bin ledgerd --test singapore --test registered --test orders --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --bin ledgerd only_yes --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test singapore --test registered --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test orders --no-fail-fast -- isnt_registered over_the_day not_taxable 2>&1; } \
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

breaks 'a review of a day still to come is taken' $C \
  'if (r #>> '\''{review,0,on}'\'')::date > today then' \
  'if false then'
breaks 'a later version keeps the old review' $C \
  'set review = r #> '\''{review,0}'\''' \
  'set review = coalesce(r #> '\''{review,0}'\'', p.review)'
breaks 'taken back over papers that stand' $W \
  'perform control.setting_not_used(s.code, s.label, from_day); -- the default from a day on is a value as well' \
  'null;'
breaks 'a paper of the day itself is not seen' $C \
  'd.effective_at >= from_day::timestamp at time zone' \
  'd.effective_at >= (from_day + 1)::timestamp at time zone'
breaks 'an offer keeps the day' $C \
  'and exists (select 1 from kernel.entry e where e.business_id = d.business_id and e.document_id = d.id)' \
  'and true'
breaks 'a sale undone was none' $C \
  'd.effective_at >= from_day::timestamp at time zone b.time_zone' \
  'd.effective_at >= from_day::timestamp at time zone b.time_zone and d.status <> '\''reversed'\'''
breaks 'the free day is the last paper'\''s own' $C \
  'at time zone b.time_zone)::date + 1 as free' \
  'at time zone b.time_zone)::date as free'
breaks 'said again, with a change still to come, it is no change' $C \
  'and v.code = holds_already.code and v.valid_from > on_day)' \
  'and v.code = holds_already.code and false)'
breaks 'said again it is a change' $W \
  'if held is not null then' \
  'if false then'
breaks 'said twice for a later day it is written twice' $W \
  'if from_day > today and (held ->> '\''valid_from'\'')::date is distinct from from_day then' \
  'if from_day > today then'
breaks 'a past day is refused though nothing stands' $W \
  'if from_day < today and not s.until_used then' \
  'if from_day < today then'
breaks 'changed over papers that stand' $W \
  'perform control.setting_not_used(s.code, s.label, from_day); -- no paper stands on it' \
  'null;'
breaks 'tax is charged by who is not registered' $W \
  'if registered = '\''false'\'' and (rated or code <> outside) then' \
  'if false then'
breaks 'a line without tax of its own is refused before the registration' $W \
  'if registered = '\''false'\'' and (rated or code <> outside) then' \
  'if registered = '\''false'\'' then'
breaks 'zero-rated by who is not registered' $W \
  'if registered = '\''false'\'' and (rated or code <> outside) then' \
  'if registered = '\''false'\'' and rated then'
breaks 'a registered business is offered the code it may not use' $W \
  'and (registered is distinct from '\''true'\'' or x.code is distinct from outside)' \
  'and true'
breaks 'the day it begins is not named' $W \
  'else pg_catalog.format('\'' (it is from %s)'\'', begins) end' \
  'else '\'''\'' end'
breaks 'sold as not registered after it' $W \
  'if registered = '\''true'\'' and code = outside then' \
  'if false then'
breaks 'a line without a code is refused' $W \
  'code := coalesce(line ->> '\''tax_code'\'', case when registered = '\''false'\'' then outside end);' \
  'code := line ->> '\''tax_code'\'';'
breaks 'nobody said it, and a line without a code is taken' $W \
  'case when registered = '\''false'\'' then outside end);' \
  'case when registered is distinct from '\''true'\'' then outside end);'
breaks 'who said nothing is not told what to set' $W \
  'then '\'' (a business that isn'\'''\''t registered for tax needs none: set tax.registered to false)'\'' else '\'''\'' end)' \
  'then '\'''\'' else '\'''\'' end)'
breaks 'the registration of today, not of the paper'\''s day' $W \
  'registered text := kernel.sale_setting('\''tax.registered'\'', day);' \
  'registered text := kernel.sale_setting('\''tax.registered'\'', current_date);'
breaks 'a fee'\''s tax is claimed by who is not registered' $W \
  'if tc.claimable and kernel.sale_setting('\''tax.registered'\'', paid_on) is distinct from '\''false'\'' then' \
  'if tc.claimable then'
breaks 'the return claims it all the same' $V \
  'is distinct from '\''false'\'' then '\''yes'\'' else '\''no'\'' end as claimable' \
  'is distinct from '\''never'\'' then '\''yes'\'' else '\''no'\'' end as claimable'
breaks 'registered without a number' $W \
  'if code = '\''tax.registered'\'' then' \
  'if false then'
breaks 'a number of any day will do' $W \
  'control.setting_on('\''tax.registration_no'\'', x.day)' \
  'control.setting_on('\''tax.registration_no'\'', '\''infinity'\''::date)'
breaks 'a number that ends later is not seen' $W \
  'where v.business_id = foundation.current_business() and v.valid_from > from_day' \
  'where v.business_id = foundation.current_business() and false'
breaks 'the number is taken from a registered business' $W \
  'if code = '\''tax.registration_no'\'' then' \
  'if false then'
breaks '9 % a day late' $G \
  'valid_from = "2024-01-01"' \
  'valid_from = "2024-01-02"'
breaks '8 % is 7' $G \
  'values = { rate = "8" }' \
  'values = { rate = "7" }'
breaks 'a rate without its source' $G \
  '# IRAS, "Prevailing GST rate"' \
  '# "Prevailing GST rate"'
breaks 'rounding is by the line' $G \
  'default = "document"' \
  'default = "line"'
breaks 'no code while not registered' $H \
  'default = "NR"' \
  'default = "OS"'
breaks 'the orders must name a tax code' $O \
  'target("tax_code", Code, false, &[]),' \
  'target("tax_code", Code, true, &[]),'
breaks 'a line not taxable goes out without a word' $O \
  'if code.is_none() && general.is_some() {' \
  'if false {'
breaks 'the set-up does not say yes or no' $S \
  '"flag" => "<true or false>",' \
  '"flag" => "<value>",'
breaks 'the set-up does not say the day' $S \
  '" --valid-from <day>"' \
  '""'
breaks 'half a review is one' $M \
  'if text.is_empty() {' \
  'if false {'
breaks 'a review of last week' $M \
  'if !said[1].is_empty() && !is_day(&said[1]) {' \
  'if false {'
breaks 'the refusal beside a pack for tests says no way' $I \
  'if let (Kind::Country, false, Some(test)) = (header.kind, header.for_tests, test) {' \
  'if let (Kind::Country, true, Some(test)) = (header.kind, header.for_tests, test) {'
breaks 'a pack for tests is not told' $P \
  'if manifest.header.for_tests {' \
  'if false {'
breaks 'a return pressed in passing is a yes' $P \
  'said.trim() == "yes"' \
  'said.trim() != "no"'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
