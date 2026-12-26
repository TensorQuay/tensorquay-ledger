#!/usr/bin/env bash
# The breaks of earlier tasks whose lines M8 task 2c rewrote (the module seam: the catalogue per gate, kinds of job as
# words, the import kinds as values, the installer's sections moved to the gate), run again where they are now. Each is
# also in its own task's script, re-pointed there to the same text; this one runs only these, each with the tests its
# own script runs for it. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M8/T2c-moved-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
files="crates/ledger-control/src/imports.rs crates/ledger-gate/src/handlers/configuration.rs crates/ledger-gate/src/handlers/imports.rs crates/ledger-gate/src/imports.rs crates/ledger-gate/src/jobs.rs crates/ledger-gate/src/lib.rs crates/ledger-gate/src/packs.rs crates/ledger-services/src/packs/plan.rs crates/ledgerd/src/serve.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# the tests of one break: cargo test arguments, one run per ";"; a break that does not build is counted as not run
run_tests() {
  local spec
  if ! scripts/capped cargo build -q -p tql -p ledger-sim -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  IFS=';' read -ra specs <<< "$1"
  for spec in "${specs[@]}"; do
    # shellcheck disable=SC2086
    if ! scripts/capped cargo test -q $spec --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
    # shellcheck disable=SC2086
    scripts/capped cargo test $spec --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  done
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken, the tests
  local what="$1" src="$2" from="$3" to="$4" tests="$5" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests "$tests")"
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

breaks "M1 T5-gate: an unknown command has a handler of last resort" crates/ledger-gate/src/lib.rs \
  'let Some(handler) = self.catalogue().command(command) else {' 'let Some(handler) = self.catalogue().command(command).or(self.catalogue().command("account.add")) else {' \
  "-p ledger-gate"
breaks "M4 T4-rules: a rule may name a command that does not exist" crates/ledger-gate/src/handlers/configuration.rs \
  '        Some(name) if catalogue.command(name).is_none() => {' '        Some(name) if false && catalogue.command(name).is_none() => {' \
  "-p ledger-gate;-p ledger-control;-p ledgerd"
breaks "M6 T1-jobs: a pass runs only expiry" crates/ledger-gate/src/jobs.rs \
  '        for kind in self.job_kinds() {' '        for kind in ["expire"] {' \
  "-p ledger-gate --test jobs;-p ledgerd --features fault-points --test jobs;-p ledgerd --test follow_ups"
breaks "M6 T1-jobs: a kind's work is not run" crates/ledger-gate/src/jobs.rs \
  '            "expire" => self.expire_due().await.map(|count| json!({"count": count})),' '            "expire" => Ok(json!({"count": 0})),' \
  "-p ledger-gate --test jobs;-p ledgerd --features fault-points --test jobs;-p ledgerd --test follow_ups"
breaks "M6 T2-nightly: anyone writes the job's report or checkpoint" crates/ledger-gate/src/lib.rs \
  '        if (jobs::JOB_ONLY.contains(&command) || handler.job_only()) && principal.kind != "job" {' '        if false && (jobs::JOB_ONLY.contains(&command) || handler.job_only()) && principal.kind != "job" {' \
  "-p ledger-gate --test nightly --test jobs;-p ledgerd --test first_day"
breaks "M7 T1-pack-plan: an unknown section is let through" crates/ledger-services/src/packs/plan.rs \
  "        if known.list.iter().any(|def| def.name() == section.name) {" "        if true {" \
  "-p ledger-services --test pack_plan"
breaks "M7 T5f-saved-reports: the core's measures are not known to the planner" crates/ledger-gate/src/packs.rs \
  "            core: CORE_MEASURES, // a report may ask for the core's measures" "            core: &[\"cost_total\"]," \
  "-p ledger-services --test pack_plan;-p ledger-gate --test saved_reports;-p ledgerd --test packs"
breaks "M7 T6b-import-mapping: a row of parties becomes another command" crates/ledger-control/src/imports.rs \
  "        command: \"party.add\"," "        command: \"party.update\"," \
  "-p ledger-control --lib;-p tql;-p ledger-gate --test import_mapping --test imports;-p ledgerd --test imports --test tql_service --test serve"
breaks "M7 T6b-import-mapping: an attribute is a target of every kind" crates/ledger-control/src/imports.rs \
  "        .filter(|_| kind.kind == \"items\")?;" "        .filter(|_| true)?;" \
  "-p ledger-control --lib;-p tql;-p ledger-gate --test import_mapping --test imports;-p ledgerd --test imports --test tql_service --test serve"
breaks "M7 T6b-import-mapping: the synonyms of one kind are every kind's" crates/ledger-control/src/imports.rs \
  "        .filter(|core| core.record == kind.record && core.kind != kind.kind)" "        .filter(|_| true)" \
  "-p ledger-control --lib;-p tql;-p ledger-gate --test import_mapping --test imports;-p ledgerd --test imports --test tql_service --test serve"
breaks "M7 T6c-import-preview: an item's row is known by its code" crates/ledger-control/src/imports.rs \
  "        key_target: Some(\"sku\")," "        key_target: Some(\"code\")," \
  "-p ledger-control --lib;-p tql;-p ledger-gate --test import_preview --test import_mapping;-p ledgerd --test imports --test tql_service"
breaks "M7 T6c-import-preview: an items mapping may say update" crates/ledger-control/src/imports.rs \
  "    if mapping.on_duplicate == \"update\" && kind.update.is_none() {" "    if false {" \
  "-p ledger-control --lib;-p tql;-p ledger-gate --test import_preview --test import_mapping;-p ledgerd --test imports --test tql_service"
breaks "M7 T6c-import-preview: a row is known by its name" crates/ledger-gate/src/imports.rs \
  "        kind.key_target.unwrap_or(\"code\")," "        \"name\"," \
  "-p ledger-control --lib;-p tql;-p ledger-gate --test import_preview --test import_mapping;-p ledgerd --test imports --test tql_service"
breaks "M7 T6d-import-apply: the record looks at no row" crates/ledger-gate/src/handlers/imports.rs \
  "            let rows = crate::imports::outcomes_in(" "            let rows = Vec::<Value>::new(); let _ = crate::imports::outcomes_in(" \
  "-p ledger-control --lib;-p tql;-p ledger-gate --test import_apply --test import_preview;-p ledgerd --test import_apply --test tql_service"
breaks "M7 T7a-profile: a business's rule is the installer's" crates/ledger-gate/src/packs.rs \
  "        business: \"rule.set\"," "        business: \"rule.install\"," \
  "-p ledger-services --test profile_plan --test pack_plan;-p ledger-gate --test profile_export;-p ledgerd --test profiles --test tql_service"
breaks "M7 T7a-profile: a business's measure is the installer's" crates/ledger-gate/src/packs.rs \
  "        business: \"measure.define\", // a profile's measure is the business's own" "        business: \"measure.install\"," \
  "-p ledger-services --test profile_plan --test pack_plan;-p ledger-gate --test profile_export;-p ledgerd --test profiles --test tql_service"
breaks "M7 T7b-answers: an opening's update is refused in a variant's words" crates/ledger-control/src/imports.rs \
  "        faults.push(if kind.kind == \"opening_balances\" {" "        faults.push(if false {" \
  "-p ledger-control --lib;-p ledger-services --test setup_answers;-p ledger-gate --test describe --test import_mapping"
breaks "M7 fix-night-services: without the setting the service runs no job" crates/ledgerd/src/serve.rs \
  "        return Ok(kinds.to_vec());" "        return Ok(Vec::new());" \
  "-p ledger-gate --test nightly --test jobs;-p ledgerd --test jobs --test serve"
breaks "M7 fix-night-services: a word that is no kind is passed over" crates/ledgerd/src/serve.rs \
  "        .map(|word| job_kind(kinds, word.trim()))" "        .filter_map(|word| job_kind(kinds, word.trim()).ok().map(Ok))" \
  "-p ledger-gate --test nightly --test jobs;-p ledgerd --test jobs --test serve"
breaks "M7 fix-night-services: a space beside a comma is refused" crates/ledgerd/src/serve.rs \
  "        .map(|word| job_kind(kinds, word.trim()))" "        .map(|word| job_kind(kinds, word))" \
  "-p ledger-gate --test nightly --test jobs;-p ledgerd --test jobs --test serve"
breaks "M7 fix-night-services: the service says the jobs as written, not its own" crates/ledgerd/src/serve.rs \
  "        own.join(\", \")" "        text.split(',').collect::<Vec<_>>().join(\", \")" \
  "-p ledger-gate --test nightly --test jobs;-p ledgerd --test jobs --test serve"
breaks "M8 PCK-report-own-field: a report's groupings are not looked at" crates/ledger-gate/src/packs.rs \
  '        groupings: true,' '        groupings: false,' \
  "-p ledger-services --test pack_plan"
breaks "M8 T8b1-pack-business-measures: a pack's business measure made by the installer's measure.install" crates/ledger-gate/src/packs.rs \
  "        command: \"measure.define\"," "        command: \"measure.install\"," \
  "-p ledger-control --test measure_windows;-p ledger-gate --test pack_business_measures;-p ledger-services --test pack_plan;-p ledgerd --test packs"

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
