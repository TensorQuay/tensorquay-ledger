#!/usr/bin/env bash
# The installer's five new sections (milestone M8, task 3; design m8-shop-track.md, section 20), tested: each line below
# breaks, on purpose, a promise of the sections. A document type's counter goes on through an upgrade and a number is
# never worked out again; the core's type is the core's; a link kind is written as named; a tax code's rate is read on
# the document's date; the first template whose condition holds draws the document, none holding is refused, and only
# the core's names are taken; a setting's value is checked against its shape, never set backwards, kept through an
# upgrade, and holds back its removal; a pack's setting keeps off business.* and the set-up's answers; account.add sets
# task 2b's flag; the settings epoch moves with every change, and the managers have the group settings; a pack's
# type and tax code in use hold back its removal at the plan; the page shows the template's text. Every break must
# make at least one of the tests named in run_tests fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T3-sections-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=migrations/0061_installer_sections.sql
# control.pack_object_use, as task 6b (0068) replaced 0061's and task 8b-3 (0069) replaces it again: the two breaks of
# what uses an object are anchored there
M68=migrations/0069_variant_groupings.sql
# control.pack_object_use is replaced in 0077 (M8, what a removed pack leaves behind)
L0077=migrations/0077_settings_in_profile.sql
T=crates/ledger-control/src/templates.rs
P=crates/ledger-services/src/packs/plan.rs
GP=crates/ledger-gate/src/packs.rs
PR=crates/ledger-services/src/exports/printed.rs
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
# control.set_setting as it runs now
L0097=migrations/0097_country_packs.sql
# control.set_setting as it runs now
L0098=migrations/0098_registered_for_tax.sql
files="$M $M68 $T $P $GP $PR $L0077 $L0079 $L0097 $L0098"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test pack_sections --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --test pack_plan_sections --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledger-gate --test pack_sections --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-services --test pack_plan_sections --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-services --lib --no-fail-fast -- printed 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast -- a_pack_s_sections 2>&1 \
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

# numbering
breaks "the counter reset by an upgrade" $M \
  "  on conflict on constraint numbering_pkey do update set prefix = excluded.prefix, first_status = excluded.first_status;" \
  "  on conflict on constraint numbering_pkey do update set prefix = excluded.prefix, first_status = excluded.first_status, next_no = 1;"
breaks "a document's number worked out again from the current prefix" $M \
  "  on conflict on constraint numbering_pkey do update set prefix = excluded.prefix, first_status = excluded.first_status;" \
  "  on conflict on constraint numbering_pkey do update set prefix = excluded.prefix, first_status = excluded.first_status; update kernel.document x set number = prefix || pg_catalog.right(x.number, 6) where x.business_id = b and x.doc_type = doc_type;"
breaks "the core's type definable by a pack" $M \
  "  if doc_type = any (kernel.core_doc_types()) then" "  if false then"
breaks "a type retired while it has documents" $M \
  "  select pg_catalog.count(*) into n from kernel.document x where x.business_id = b and x.doc_type = doc_type;" \
  "  n := 0;"
# link kinds
breaks "a link kind written the wrong way round" $M \
  "  values (b, kind, from_type, to_type)" "  values (b, kind, to_type, from_type)"
# tax codes
breaks "a tax code's rate read on one day, not the document's" $M \
  "  row := control.find_rate_row(pg_catalog.jsonb_build_object('table', t.rate_table, 'keys', t.rate_keys, 'on', on_day));" \
  "  row := control.find_rate_row(pg_catalog.jsonb_build_object('table', t.rate_table, 'keys', t.rate_keys, 'on', '2024-01-01'::date));"
breaks "a tax code retired while a line carries it" $M \
  "  select pg_catalog.count(*) into n from kernel.document_line l where l.tax_code = code and l.business_id = b;" \
  "  n := 0;"
# templates
breaks "the first template drawn whether its condition holds or not" $T \
  "            Ok(_) => {}" "            Ok(_) => return Ok(Some(template)),"
breaks "a template's unknown name let through at the plan" $P \
  "            for unknown in ledger_control::templates::unknown_names(&given, printed) {" \
  "            for unknown in ledger_control::templates::unknown_names(&Value::Null, printed) {"
breaks "amounts drawn in minor units" $T \
  "    format!(\"{sign}{}.{:02}\", whole / 100, whole % 100)" "    format!(\"{sign}{whole}\")"
# settings
breaks "a setting's account shape not checked" $L0098 \
  "    if kind is distinct from pg_catalog.split_part(s.shape, ':', 2) then" "    if false then"
breaks "a setting's choice not checked" $L0098 \
  "    if not value = any (pg_catalog.string_to_array(pg_catalog.substr(s.shape, 8), '|')) then" "    if false then"
breaks "a setting set backwards" $L0098 \
  "    if from_day < today and not s.until_used then" "    if false and not s.until_used then"
breaks "a setting from a date taken without its date" $L0098 \
  "    if from_day is null then" "    if false then"
breaks "the default read over the business's own value" $L0079 \
  "           'value', coalesce(v.value, s.default_value), 'valid_from', v.valid_from, 'default', v.value is null)" \
  "           'value', coalesce(s.default_value, v.value), 'valid_from', v.valid_from, 'default', v.value is null)"
breaks "a setting retired while the business has set it" $L0079 \
  "  if control.setting_in_force(b, code) then" \
  "  if false then"
breaks "setting.set leaves the settings epoch where it was" $L0098 \
  "  perform control.raise_settings_epoch(); -- a value set" "  -- a value set"
breaks "an install leaves the settings epoch where it was" $L0079 \
  "  perform control.raise_settings_epoch(); -- a setting defined" "  -- a setting defined"
breaks "the group settings given to staff, not the managers" $M \
  "  values (new.id, 'manager', 'group:settings', 'all', null);" "  values (new.id, 'staff', 'group:settings', 'all', null);"
breaks "the prefix business. let through" $GP \
  "    if code.starts_with(RESERVED_SETTING_PREFIX) {" "    if false {"
breaks "a set-up answer repeated under a module's name" $GP \
  "        .find(|(_, spellings)| spellings.contains(&last))" "        .find(|(_, spellings)| spellings.contains(&code))"
# removal at the plan, and the page
breaks "a document type with documents counts as unused at removal" $L0079 \
  "    return case when n > 0 then pg_catalog.format('it has %s document%s', n, case when n = 1 then '' else 's' end) end;" \
  "    return null;"
breaks "a tax code on a line counts as unused at removal" $L0079 \
  "    return case when n > 0 then pg_catalog.format('it is on %s line%s', n, case when n = 1 then '' else 's' end) end;" \
  "    return null;"
breaks "the page leaves out all but the title" $PR \
  "            self.page.lines.push(Line { x, y, size, text });" "            let _ = (x, y, size, text);"
# the accounts section
breaks "account.add's flag not set" $M \
  "    update kernel.account a set valued_by_variant = true, cost_account_id = cost" \
  "    update kernel.account a set valued_by_variant = false, cost_account_id = null"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
