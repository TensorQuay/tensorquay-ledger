#!/usr/bin/env bash
# A variant's attributes as fields of the dictionary (task 8b-2; case FSH-005; design m8-shop-track.md, section 8.1),
# tested: each line below breaks, on purpose, the promise that a variant field is a text or a choice, never required,
# public or internal, keeping its name and, while held, its type; that an item field and a variant field never share a
# live name (at add, rename and restore); that a field is not added over values variants already hold that it would
# not take; that a new variant's attributes fit the live variant fields, take no value of a retired one, and never
# carry an item field's name (FSH-005); and that a variant field held by variants holds its pack back. Every break must
# make at least one of the tests named in run_tests fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T8b2-variant-fields-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
V=migrations/0058_variant_fields.sql
# control.pack_object_use, as task 3 (0061) replaced it, task 6b (0068) again and task 8b-3 (0069) again
V61=migrations/0069_variant_groupings.sql
# control.pack_object_use is replaced in 0077 (M8, what a removed pack leaves behind)
L0077=migrations/0077_settings_in_profile.sql
D=crates/ledger-gate/src/handlers/dictionary.rs
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
files="$V $V61 $D $L0077 $L0079"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test variant_fields --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --test pack_plan --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledger-gate --test variant_fields --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-services --test pack_plan --no-fail-fast -- a_pack_s_variant_field 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast -- a_pack_s_variant_fields 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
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

breaks "a variant field takes any data type" $V \
  "  if new.data_type not in ('text', 'choice') then" "  if false then"
breaks "a variant field takes required" $V \
  "  if new.required then" "  if false then"
breaks "a variant field takes a default" $V \
  "  if new.default_value is not null then" "  if false then"
breaks "a variant field takes class cost or personal" $V \
  "  if new.field_class not in ('public', 'internal') then" "  if false then"
breaks "an item field and a variant field share a live name" $V \
  "    other := case new.record_type when 'item' then 'variant' else 'item' end;" "    other := 'none';"
breaks "the name is kept apart at add only, not at rename or restore" $V \
  "     and (tg_op = 'INSERT' or new.name <> old.name or old.status <> 'active') then" "     and (tg_op = 'INSERT') then"
breaks "a variant field is renamed" $V \
  "  if tg_op = 'UPDATE' and new.name <> old.name then" "  if false then"
breaks "a variant field's type changes while variants hold it" $V \
  "  if tg_op = 'UPDATE' and new.data_type <> old.data_type" "  if false and new.data_type <> old.data_type"
breaks "a variant field is added over values variants hold that it would not take" $V \
  "    if held > 0 then" "    if false then"
breaks "every value held that it would not take is named, not up to three" $V \
  "               order by 1 limit 3) x;" "               order by 1) x;"
breaks "a declared attribute's value is not checked" $V \
  "      why := kernel.field_misfit(f, v);" "      why := null;"
breaks "a retired variant field's attribute is taken" $V \
  "    elsif found then" "    elsif false then"
breaks "an item field's name is taken as a variant's attribute (FSH-005)" $V \
  "                   where x.business_id = new.business_id and x.record_type = 'item' and x.name = name" \
  "                   where x.business_id = new.business_id and x.record_type = 'none' and x.name = name"
breaks "a party field's name is refused as a variant's attribute too" $V \
  "                   where x.business_id = new.business_id and x.record_type = 'item' and x.name = name" \
  "                   where x.business_id = new.business_id and x.record_type in ('item', 'party') and x.name = name"
breaks "a variant written in its table is checked on update only" $V \
  "create trigger item_variant_attributes_checked before insert or update of attributes on kernel.item_variant" \
  "create trigger item_variant_attributes_checked before update of attributes on kernel.item_variant"
breaks "a variant field held by variants counts as unused at removal" $L0079 \
  "      select pg_catalog.count(*) into n from kernel.item_variant v where v.business_id = b and v.attributes ? f.name;" \
  "      select pg_catalog.count(*) into n from kernel.item_variant v where v.business_id = b and v.attributes ? 'none';"
breaks "the gate's record_type has no variant" $D \
  "    .choices(&[\"item\", \"party\", \"line\", \"variant\"])" "    .choices(&[\"item\", \"party\", \"line\"])"

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
