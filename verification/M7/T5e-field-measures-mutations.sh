#!/usr/bin/env bash
# The tests of M7's task 5e, tested: each line below breaks, on purpose, a promise of a measure over a field and of a
# pack's measures (RPT-006, RPT-014). Then the builder's tests, the planner's, the gate's field measures and the packs
# through ledgerd and tql are run. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T5e-field-measures-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
K=migrations/0045_field_measures.sql
# M8, task 8a: 0056 replaces control.install_measure; the five breaks in it are anchored there now
N=migrations/0056_measure_filter_window.sql
# M8, task 8b-1: 0057 replaced control.pack_object_use, task 8b-2's 0058 again, task 3's 0061 again, and task 6b's
# 0068 again, and task 8b-3's 0069 again; its two breaks are anchored there now
Q=migrations/0069_variant_groupings.sql
# control.pack_object_use is replaced in 0077 (M8, what a removed pack leaves behind)
L0077=migrations/0077_settings_in_profile.sql
# the journal's view as it is now: M8's task 8b-3 replaced 0045's, with the line's variant and its item's code, and 0085 that,
# where a line of a place goes by the place
V85=migrations/0085_stock_by_place.sql
B=crates/ledger-control/src/reports.rs
R=crates/ledger-gate/src/reports.rs
G=crates/ledger-gate/src/packs.rs
P=crates/ledger-services/src/packs/plan.rs
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
D0095=migrations/0095_reports_by_day.sql
files="$K $N $Q $V85 $B $R $G $P $L0077 $L0079 $D0095"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-control --test reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --test pack_plan --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test field_measures --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-services --test pack_plan --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test field_measures --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "the view gives a line's fields of every class" $D0095 \
  "         kernel.custom_seen(l.business_id, 'line', coalesce(c.custom, '{}'::jsonb)) as line_fields" "         coalesce(c.custom, '{}'::jsonb) as line_fields"
breaks "a field that is not a number is summed" $N \
  "    if aggregate <> 'count' and f.data_type not in ('whole', 'decimal', 'money') then" "    if false then"
breaks "a pack's measure takes the code of a measure of the core" $N \
  "  if found and held.origin <> 'pack' then" "  if false then"
breaks "a column that is not the subject's is measured" $N \
  "    if not exists (select 1 from information_schema.columns c" "    if false and not exists (select 1 from information_schema.columns c"
breaks "a field of a party is measured" $N \
  "    if pg_catalog.split_part(field, '.', 1) <> 'line' or s.line_fields_column is null then" "    if false then"
breaks "a measure installed again leaves its earlier version live" $N \
  "   where m.business_id = b and m.code = code and m.origin = 'pack' and m.retired_event_id is null;" "   where m.business_id = b and m.code = code and m.origin = 'pack' and m.retired_event_id is null and false;"
breaks "the installer uninstalls a measure of the core" $K \
  "  if not found or held.origin <> 'pack' then" "  if not found then"
breaks "a line's field that holds values counts as unused" $L0079 \
  "      select pg_catalog.count(*) into n from kernel.line_custom c where c.business_id = b and c.custom ? f.slot;" "      select pg_catalog.count(*) into n from kernel.line_custom c where c.business_id = b and c.custom ? f.slot and false;"
breaks "a measure the business's own measure reads counts as unused" $L0079 \
  "       and m.expression ~ ('\\m' || code || '\\M');" "       and false;"
breaks "a measure over a field needs no class" $B \
  "                        needs.push((what, field.class.clone()));" "                        drop(what);"
breaks "a line's field as a grouping needs no class" $B \
  "                    needs.push(of_the_line);" "                    drop(of_the_line);"
breaks "a field's values are summed as text" $B \
  "                    Some((read.clone(), format!(\"{read}::numeric\")))" "                    Some((read.clone(), read.clone()))"
breaks "a count over a field is given as text" $B \
  "                let decimal = measure.field.is_some() && measure.aggregate != Aggregate::Count;" "                let decimal = measure.field.is_some();"
breaks "a measure whose field is retired stays in the model" $R \
  "           and (m.field_name is null or exists ( \\" "           and (true or exists ( \\"
breaks "the service may install a measure" $G \
  "    \"measure.install\"," "    \"measure.installed\","
breaks "a pack's measure is kept when the pack is removed" $P \
  "        \"measure\" => (\"measure.uninstall\", serde_json::json!({\"code\": code}))," "        \"no-such-kind\" => (\"measure.uninstall\", serde_json::json!({\"code\": code})),"
breaks "a changed measure stops an upgrade" $P \
  "                        \"rule\" | \"calculation\" | \"permission\" | \"measure\"" "                        \"rule\" | \"calculation\" | \"permission\""
breaks "a dropped measure stops an upgrade" $P \
  "                \"rule\" | \"permission\" | \"measure\" | \"report\" => retiring(&held.kind, &held.code)," "                \"rule\" | \"permission\" | \"report\" => retiring(&held.kind, &held.code),"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
