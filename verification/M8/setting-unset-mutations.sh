#!/usr/bin/env bash
# A setting's value taken back (milestone M8), tested: each line below breaks, on purpose, a promise of it. The default holds again
# from a day on, never backwards; what held and what is to come stay as they are; and a pack can go once no value of the business
# holds or will. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/setting-unset-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="pack" verification/M8/setting-unset-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0079_setting_unset.sql
H=crates/ledger-gate/src/handlers/sections.rs
# control.set_setting as it runs now
L0098=migrations/0098_registered_for_tax.sql
files="$K $H $L0098"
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
     || ! scripts/capped cargo test -q -p ledger-gate --test pack_sections --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test profiles --test shop_from_nothing --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --test pack_sections --no-fail-fast
    scripts/capped cargo test -p ledgerd --test shop_from_nothing --test profiles --no-fail-fast; } 2>&1 \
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

breaks 'a value said for a later day is lost' $L0098 \
  'if from_day > today and (held ->>' \
  'if false and (held ->>'
breaks 'a value is taken back from the past' $L0098 \
  '  elsif from_day < today then -- a day that is over' \
  '  elsif false then'
breaks 'nothing to take back is taken back' $L0098 \
  '  if held is null then' \
  '  if false then'
breaks 'a setting from a date takes no day' $L0098 \
  '  if s.from_a_date and from_day is null then' \
  '  if false then'
breaks 'who keeps settings is not told' $L0098 \
  '  perform control.raise_settings_epoch(); -- a value taken back' \
  '  perform 1;'
breaks 'a later value is not named' $L0098 \
  '                                                                    '\''valid_from'\'', from_day, '\''set_again_from'\'', later,' \
  '                                                                    '\''valid_from'\'', from_day,'
breaks 'a value to come does not hold the setting' $K \
  '      or exists (select 1 from days d, here where d.valid_from > here.today and d.value is not null)' \
  '      or false'
breaks 'a value taken back holds the setting' $K \
  '  select coalesce((select d.value is not null from days d, here where d.valid_from <= here.today order by d.valid_from desc limit 1), false)' \
  '  select coalesce((select true from days d, here where d.valid_from <= here.today order by d.valid_from desc limit 1), false)'
breaks 'the first of a day'\''s values counts' $K \
  '     order by v.valid_from, v.seq desc' \
  '     order by v.valid_from, v.seq'
breaks 'a setting without its pack takes a value' $L0098 \
  'x.code = code and x.retired_on is null; -- one that went with its pack is none' \
  'x.code = code;'
breaks 'a setting that another pack brings stays retired' $K \
  '        from_a_date = excluded.from_a_date, retired_on = null;' \
  '        from_a_date = excluded.from_a_date;'
breaks 'a setting without its pack is listed' $H \
  'where s.business_id = current_setting('\''ledger.business_id'\'')::uuid and s.retired_on is null), '\''[]'\''), \' \
  'where s.business_id = current_setting('\''ledger.business_id'\'')::uuid), '\''[]'\''), \'
breaks 'the refusal does not say how to take it back' $K \
  '                then pg_catalog.format('\''the business has set its own value; to take it back: tql setting unset --code %s'\'', code) end;' \
  '                then '\''the business has set its own value'\'' end;'
breaks 'a profile names a value taken back' $K \
  '     where d.retired_on is null and control.setting_in_force(d.business_id, d.code)' \
  '     where d.retired_on is null and exists (select 1 from control.setting_value v where v.business_id = d.business_id and v.code = d.code)'
breaks 'a setting without its pack has a label' $K \
  'd.code = any (codes) and d.retired_on is null' \
  'd.code = any (codes)'
breaks 'one without a default is not told' $L0098 \
  'case when s.default_value is null then' \
  'case when false then'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
