#!/usr/bin/env bash
# The tests of M7's task 6b, tested: each line below breaks, on purpose, a promise of an import's mapping (IMP-002,
# IMP-003, IMP-004). Then the pure part's tests, the gate's, tql's, and the mapping through ledgerd and tql are run,
# with the service's own tests (one break is of their harness).
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T6b-import-mapping-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
N=crates/ledger-control/src/imports.rs
G=crates/ledger-gate/src/imports.rs
H=crates/ledger-gate/src/handlers/imports.rs
K=migrations/0048_import_mapping.sql
# control.map_import is replaced by M7's task 6d (a batch partly applied takes a new mapping): its breaks are on the
# definition in force
A=migrations/0050_import_apply.sql
S=crates/ledger-services/src/imports.rs
V=crates/ledger-services/src/lib.rs
Q=crates/tql/src/main.rs
T=crates/ledgerd/tests/serve.rs
files="$N $G $H $K $A $S $V $Q $T"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test import_mapping --test imports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test imports --test serve --test tql_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p tql --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --lib imports:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p tql --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test import_mapping --test imports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test imports --test tql_service --test serve --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a row of parties becomes another command" $N \
  "        command: \"party.add\"," "        command: \"party.update\","
breaks "when a record takes effect is a target" $N \
  "            InputKind::Time | InputKind::Pairs | InputKind::Texts => {}" "            InputKind::Pairs | InputKind::Texts => {}"
breaks "a variant's SKU need not be given" $N \
  "                        ..target_from(field, spec.required && field.required)" "                        ..target_from(field, false)"
breaks "an attribute is a target of every kind" $N \
  "        .filter(|_| kind.kind == \"items\")?;" "        .filter(|_| true)?;"
breaks "an attribute may be called anything" $N \
  "        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));" "        && chars.all(|_| true);"
breaks "a header is compared with its punctuation" $N \
  "        .filter(|c| c.is_alphanumeric())" "        .filter(|_| true)"
breaks "a header's case matters" $N \
  "        .flat_map(char::to_lowercase)" "        .flat_map(|c| [c])"
breaks "a field is proposed for every column that matches" $N \
  "                !taken.contains(&target.field)" "                true"
breaks "a synonym is looked for before a name" $N \
  "    for by in [\"name\", \"synonym\"] {" "    for by in [\"synonym\", \"name\"] {"
breaks "the synonyms of one kind are every kind's" $N \
  "        .filter(|core| core.record == kind.record && core.kind != kind.kind)" "        .filter(|_| true)"
breaks "what is not required is called missing" $N \
  "        .filter(|target| target.required)" "        .filter(|_| true)"
breaks "a column given as - still fills something" $N \
  "                    if field == \"-\" {" "                    if false {"
breaks "the proposal is taken unasked" $N \
  "        if inputs.get(\"proposed\").and_then(Value::as_bool) == Some(true) {" "        if true {"
breaks "any way with duplicates is taken" $N \
  "        if !matches!(on_duplicate, \"skip\" | \"update\") {" "        if false {"
breaks "a mapping of nothing is a mapping" $N \
  "        if columns.is_empty() && faults.is_empty() {" "        if false {"
breaks "a column beyond the file is mapped" $N \
  "        if *column > headers.len() {" "        if false {"
breaks "a field that is not one is mapped" $N \
  "        if target_of(kind, targets, field).is_none() {" "        if false {"
breaks "two columns fill one field" $N \
  "        match filled.get(field.as_str()) {" "        match None::<&usize> {"
breaks "a column and a fixed value fill one field" $N \
  "        if let Some(column) = filled.get(field.as_str()) {" "        if let Some(column) = None::<&usize> {"
breaks "a fixed value its field does not take is let through" $N \
  "        if !fits(&target, value) {" "        if false {"
breaks "a required field nothing fills is let through" $N \
  "    for target in targets.iter().filter(|target| target.required) {" "    for target in targets.iter().filter(|_| false) {"
breaks "yes is read as no" $N \
  "            \"yes\" | \"y\" | \"true\" | \"1\" => Ok(Value::Bool(true))," "            \"yes\" | \"y\" | \"true\" | \"1\" => Ok(Value::Bool(false)),"
breaks "a list of codes is read as one code" $N \
  "            text.split([',', ';', '|'])" "            text.split(['\\u{0}'])"
breaks "a number is read a place off" $N \
  "            .map(Value::from)" "            .map(|n| Value::from(n + 1))"
breaks "the samples of a parties file are shown to anyone" $G \
  "        let may_see = !personal || row.get::<bool, _>(8);" "        let may_see = true;"
breaks "the samples of every file are personal" $G \
  "        let personal = known.is_none_or(|known| known.personal);" "        let personal = true;"
breaks "a read of personal samples is not logged" $G \
  "    sqlx::query(\"select control.log_read(\$1, 'personal')\")" "    sqlx::query(\"select \$1::text, 'personal'\")"
breaks "four sample values are given" $G \
  "                                           order by r.row_no limit 3) s), '[]'::jsonb) \\" "                                           order by r.row_no limit 4) s), '[]'::jsonb) \\"
breaks "an empty value is a sample" $G \
  "                                             and coalesce(r.cells ->> (k.n - 1), '') <> '' \\" "                                             and true \\"
breaks "the proposal does not know the business's own fields" $G \
  "        let registry = self.registry_now().await?;" "        let registry = self.registry().clone();"
breaks "a mapping is checked without the business's own fields" $G \
  "            info = dictionary::extend(info, target, &fields);" "            let _ = (&fields, target);"
breaks "any text is a value of any field" $G \
  "        .is_ok()" "        .is_ok() || true"
breaks "one value that fits does not save its column" $G \
  "            if fits(target, &value) {" "            if false {"
breaks "an empty value is a value that does not fit" $G \
  "                and coalesce(r.cells ->> \$3::int, '') <> '' \\" "                and true \\"
breaks "a column's values are not looked at" $H \
  "                if target.kind == InputKind::Text {" "                if true {"
breaks "a new field is taken as there for real" $H \
  "                    None if step.preview => targets.push(new_target(field))," "                    None if true => targets.push(new_target(field)),"
breaks "a new field is not taken as there in a preview" $H \
  "                    None if step.preview => targets.push(new_target(field))," "                    None if false => targets.push(new_target(field)),"
breaks "a field of the record's own is brought as new" $H \
  "                    Some(there) if !there.custom => {" "                    Some(there) if !there.custom && false => {"
breaks "a new field is brought twice" $H \
  "                if added.iter().any(|earlier| earlier == name) {" "                if false {"
breaks "a new choice takes any value" $H \
  "        \"choice\" => InputKind::Choice," "        \"choice\" => InputKind::Text,"
breaks "the answer does not say which fields came with the mapping" $H \
  "            done[\"fields_added\"] = json!(added);" "            done[\"fields_added\"] = json!([]);"
breaks "a batch still uploading is mapped" $A \
  "  if batch.state not in ('uploaded', 'mapped', 'previewed', 'partly_applied') then" "  if false then"
breaks "the digest is not the mapping's" $A \
  "         mapping_digest = pg_catalog.encode(pg_catalog.sha512(pg_catalog.convert_to(mapping::text, 'UTF8')), 'hex')," "         mapping_digest = pg_catalog.encode(pg_catalog.sha512(pg_catalog.convert_to(code, 'UTF8')), 'hex'),"
breaks "a mapped batch is not called mapped" $A \
  "         state = 'mapped'," "         state = batch.state,"
breaks "a refused mapping adds its field all the same" $S \
  "    if !would.is_ok() {" "    if false {"
breaks "the field's step has the mapping's own key" $S \
  "        let step_key = key.map(|key| format!(\"{key}:field:{name}\"));" "        let step_key = key.map(|key| format!(\"{key}\"));"
breaks "a preview adds the field" $S \
  "            .run_as(principal, \"field.add\", &step, step_key.as_deref(), dry_run)" "            .run_as(principal, \"field.add\", &step, step_key.as_deref(), false)"
breaks "a preview writes the mapping" $S \
  "    if dry_run {" "    if false {"
breaks "the field is added to another record" $S \
  "        inputs.insert(\"record_type\".into(), json!(record));" "        inputs.insert(\"record_type\".into(), json!(\"item\"));"
breaks "ledgerd gives a mapping with a new field straight to the gate" $V \
  "        \"import.map\" => imports::map(gate, principal, request, key, dry_run).await," "        \"import.map.off\" => imports::map(gate, principal, request, key, dry_run).await,"
breaks "describe import does not name its batch" $Q \
  "                let asked: Vec<String> = [\"import\", \"describe\", \"--batch\", words[2]]" "                let asked: Vec<String> = [\"import\", \"describe\", \"--batch\", words[1]]"
breaks "a service without the proposal is asked all the same" $Q \
  "                if registry.read(\"import.describe\").is_none() {" "                if false {"

# the harness of serve.rs (M5, the correction to task 1 of 7 December 2026)
breaks "the harness lets go of its service without stopping it" $T \
  "        let gone = self.child.kill().and_then(|()| self.child.wait());" "        let gone: std::io::Result<()> = Ok(());"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
