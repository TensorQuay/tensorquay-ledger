#!/usr/bin/env bash
# The tests of M7's task 5f, tested: each line below breaks, on purpose, a promise of saved reports (RPT-012). Then the
# planner's tests, the gate's saved reports and the packs through ledgerd and tql are run. Every break must make at
# least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T5f-saved-reports-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
K=migrations/0046_saved_reports.sql
K94=migrations/0094_report_words.sql
R=crates/ledger-gate/src/reports.rs
H=crates/ledger-gate/src/handlers/reports.rs
P=crates/ledger-services/src/packs/plan.rs
GP=crates/ledger-gate/src/packs.rs
files="$K $K94 $R $H $P $GP"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-services --test pack_plan --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test saved_reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-services --test pack_plan --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test saved_reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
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

breaks "a report saved again leaves its earlier version live" $K \
  "   where s.business_id = b and s.code = code and s.retired_event_id is null;" "   where s.business_id = b and s.code = code and s.retired_event_id is null and false;"
breaks "a retired report still runs" $K94 \
  "   where s.business_id = b and s.code = code and s.version = held.version;" "   where s.business_id = b and s.code = code and s.version = held.version and false;"
breaks "a report the installer saves is the business's" $K \
  "          case when coalesce(by_installer, false) then 'pack' else 'business' end, ev);" "          case when false then 'pack' else 'business' end, ev);"
breaks "the next version of a report is not the next" $K \
  "  select coalesce(pg_catalog.max(s.version), 0) + 1 into next_version" "  select coalesce(pg_catalog.max(s.version), 0) + 2 into next_version"
breaks "a report's name is kept when it is empty" $K \
  "  values (b, code, next_version, nullif(pg_catalog.btrim(coalesce(r ->> 'name', '')), ''), question," "  values (b, code, next_version, coalesce(r ->> 'name', 'unnamed'), question,"
breaks "a period given at the run is ignored" $R \
  "            question.insert(\"period\".into(), period.clone());" "            let _ = period;"
breaks "the answer does not name the report" $R \
  "        answer[\"report\"] = json!({\"code\": code, \"version\": saved.get::<i32, _>(0), \"name\": saved.get::<Option<String>, _>(1)});" "        answer[\"report\"] = Value::Null;"
breaks "a retired report is run" $R \
  "              where s.business_id = \$1::uuid and s.code = \$2 and s.retired_event_id is null\"," "              where s.business_id = \$1::uuid and s.code = \$2 \","
breaks "the list shows retired reports" $R \
  "               from control.saved_report s where s.business_id = \$1::uuid and s.retired_event_id is null\"," "               from control.saved_report s where s.business_id = \$1::uuid \","
breaks "a question that does not build is saved" $H \
  "ledger_control::reports::build(&model, &asked, step.business, &today)" "Ok::<_, Vec<String>>((&model, &asked, &today))"
breaks "the report's own code is kept in its question" $H \
  "            question.remove(\"code\");" "            question.get(\"code\");"
breaks "a pack's report is kept when the pack is removed" $P \
  "        \"report\" => (\"report.retire\", serde_json::json!({\"code\": code}))," "        \"no-such-kind\" => (\"report.retire\", serde_json::json!({\"code\": code})),"
breaks "a changed report stops an upgrade" $P \
  "                        \"rule\" | \"calculation\" | \"permission\" | \"measure\" | \"report\"" "                        \"rule\" | \"calculation\" | \"permission\" | \"measure\""
breaks "the core's measures are not known to the planner" $GP \
  "            core: CORE_MEASURES, // a report may ask for the core's measures" "            core: &[\"cost_total\"],"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
