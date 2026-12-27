#!/usr/bin/env bash
# Grouping by a variant's field (milestone M8, task 8b-3; design m8-shop-track.md, section 25.2.1), tested: each line
# below breaks, on purpose, a promise of it. A report groups by `variant.<field>` through the subject's variant column
# (the journal's variant_id), as by an item's or a party's field: the field's name a bind, the variants' fields joined
# once with a left join (a variant without the attribute groups under empty), only the live fields of a class the
# session holds. The journal's view keeps its scope exactly and gains the variant and the item's code; item_code is a
# core grouping. A subject without a variant column says so; subject.install takes one, checked against its view. A
# field's holders are named by their record type: "3 items", "2 parties". Every break must make at least one of the
# tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T8b3-variant-groupings-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="scope" verification/M8/T8b3-variant-groupings-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0069_variant_groupings.sql
# the journal's view is replaced in 0085 (M8, a line of a place goes by the place)
V=migrations/0085_stock_by_place.sql
# control.pack_object_use is replaced in 0077 (M8, what a removed pack leaves behind)
L0077=migrations/0077_settings_in_profile.sql
B=crates/ledger-control/src/reports.rs
G=crates/ledger-gate/src/reports.rs
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
D0095=migrations/0095_reports_by_day.sql
files="$K $V $B $G $L0077 $L0079 $D0095"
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
     || ! scripts/capped cargo test -q -p ledgerd --test fashion --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --test reports --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test fashion --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-control --test reports --no-fail-fast 2>&1 \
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

# the builder
breaks 'a field'\''s name written into the SQL, not bound' $B \
  'format!("({alias}.fields ->> {})", binds.add(&field.name))' \
  'format!("({alias}.fields ->> '\''{}'\'')", field.name)'
breaks 'the fields joined with an inner join: a variant without the attribute dropped' $B \
  '" left join control.record_fields_on({kind}' \
  '" join control.record_fields_on({kind}'
breaks 'a variant'\''s field joined on the item'\''s column' $B \
  '"variant" => subject.variant_column.as_deref(),' \
  '"variant" => subject.item_column.as_deref(),'
breaks 'a subject without a variant column not said so' $B \
  '"variant" => subject.variant_column.is_some(),' \
  '"variant" => true,'
# the gate's model
breaks 'the model reads no variant column' $G \
  "'variant_column', s.variant_column, " \
  ''
breaks 'the model leaves out the variant fields' $G \
  "f.record_type in ('party', 'item', 'variant', 'line')" \
  "f.record_type in ('party', 'item', 'line')"
# the migration
breaks 'the journal'\''s view without its scope' $D0095 \
  "or e.org_unit_id::text = any (" \
  "or true or e.org_unit_id::text = any ("
breaks 'item_code read from the SKU' $D0095 \
  'i.code as item_code' \
  'v.sku as item_code'
breaks 'a new business'\''s journal has no variant column' $K \
  "          'variant_id')" \
  "          null)"
breaks 'a new business has no grouping item_code' $K \
  "(b, 'journal_line', 'item_code', 'column', 'item_code', 'core')," \
  "(b, 'journal_line', 'item', 'column', 'item', 'core'),"
breaks 'a variant'\''s fields read without the class check' $K \
  'and foundation.holds_class(f.field_class) and v.attributes ? f.name' \
  'and v.attributes ? f.name'
breaks 'a retired variant field read' $K \
  "f.record_type = 'variant' and f.status = 'active'" \
  "f.record_type = 'variant'"
breaks 'subject.install keeps no variant column' $K \
  "r ->> 'party_column', r ->> 'item_column', r ->> 'variant_column')" \
  "r ->> 'party_column', r ->> 'item_column', null)"
breaks 'subject.install does not check the variant column against its view' $K \
  "r ->> 'item_column', r ->> 'variant_column']) x" \
  "r ->> 'item_column']) x"
breaks '"records" again in the words' $L0079 \
  "case when n = 1 then 'item' else 'items' end" \
  "case when n = 1 then 'record' else 'records' end"
breaks 'two parties said as one' $L0079 \
  "case when n = 1 then 'party' else 'parties' end" \
  "case when n = 1 then 'party' else 'party' end"

# Not here: the journal's variant column and the grouping item_code set for a business that existed before 0069 (every
# test makes its business after the migrations; the statements are the ones a new business's ship_report_model runs,
# which are broken above). `r.kind = f.record_type` in the count of a field's holders changes nothing a test can see:
# a slot is the business's, never shared between record types.

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
