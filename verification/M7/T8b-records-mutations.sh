#!/usr/bin/env bash
# The tests of M7's task 8b tested: each line below breaks, on purpose, a promise of the lists and the records files
# (design m7-shared-services.md, "Task 8b: what reading the code settled"; ACC-026, EXD-004's import, EXD-005). A
# break of the import's planner or of the records file's writer is tested by those crates' own unit tests; a break of
# the gate's lists by the gate's list tests; a break of the seam or tql by the records tests through the real service.
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files
# it changes:
#   CARGO_INCREMENTAL=0 verification/M7/T8b-records-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
I=crates/ledger-control/src/imports.rs
G=crates/ledger-gate/src/lists.rs
M=crates/ledger-services/src/exports/mod.rs
L=crates/ledger-services/src/lib.rs
T=crates/tql/src/main.rs
files="$I $G $M $L $T"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_unit() {
  scripts/capped cargo test -p ledger-services -p ledger-control --lib --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_gate() {
  if ! scripts/capped cargo test -q -p ledger-gate --test lists --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test lists --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_service() {
  if ! scripts/capped cargo test -q -p ledgerd --test records --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test records --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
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

# --- the import's planner and the records file's writer (their unit tests: ledger-control, ledger-services) --------
runner=unit
breaks "the import keeps the guard's apostrophe" $I \
  '        _ => Ok(Value::String(ledger_api::file::unguarded(text).to_string())),' \
  '        _ => Ok(Value::String(text.to_string())),'
breaks "an attribute's column is not proposed" $I \
  '    if !word.eq_ignore_ascii_case("attribute") {' \
  '    if true {'
breaks "the word attribute is taken in lower case only" $I \
  '    if !word.eq_ignore_ascii_case("attribute") {' \
  '    if word != "attribute" {'
breaks "a merged party is in the file" $M \
  '                record["merged_into"].is_null() && record["redacted"] != json!(true)' \
  '                record["redacted"] != json!(true)'
breaks "an erased party is in the file" $M \
  '                record["merged_into"].is_null() && record["redacted"] != json!(true)' \
  '                record["merged_into"].is_null()'
breaks "the roles are joined so the import cannot split them" $M \
  '                                    .join(";"),' \
  '                                    .join(" "),'
breaks "an attribute's column is dropped" $M \
  '            attributes.dedup();' \
  '            attributes.clear();'
breaks "a closed variant is in the file" $M \
  '                    if variant["status"] == json!("closed") {' \
  '                    if false {'
breaks "a number is written as text, guarded" $M \
  '        Value::Number(number) => Cell::number(number.to_string()),' \
  '        Value::Number(number) => Cell::text(number.to_string()),'

# --- the gate's lists (the gate's list tests) ---------------------------------------------------------------------
runner=gate
breaks "account.list without its empty accounts" $G \
  '                and ($2::text is null or a.kind = $2) \' \
  '                and ($2::text is null or a.kind = $2) and exists (select 1 from kernel.balance b where b.business_id = a.business_id and b.account_id = a.id) \'
breaks "a location is seen outside its unit" $G \
  '                and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id)) \' \
  '                and true \'
breaks "the whole business's accounts are hidden" $G \
  '                and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id)) \' \
  '                and (foundation.sees_unit(a.org_unit_id)) \'
breaks "the kind narrows nothing" $G \
  '                and ($2::text is null or a.kind = $2) \' \
  '                and ($2::text is null or true) \'
breaks "the unit narrows nothing" $G \
  '                and ($3::text is null or starts_with(u.path, $3)) \' \
  '                and ($3::text is null or true) \'
breaks "a unit the business does not have is taken" $G \
  '            if path.is_none() {' \
  '            if false {'
breaks "a personal field is withheld from nobody" $G \
  '        if kind == "party" && !held.contains("personal") {' \
  '        if false {'
breaks "a withheld field is still in the row" $G \
  '                map.retain(|key, _| !PARTY_PERSONAL.contains(&key.as_str()) || !kept_out(key));' \
  '                map.retain(|_, _| true);'
breaks "a unit filter widens sight" $G \
  '                and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id)) \' \
  '                and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id) or $3::text is not null) \'
breaks "withheld is empty" $G \
  '        Ok(json!({"type": kind, "records": records, "withheld": withheld}))' \
  '        Ok(json!({"type": kind, "records": records, "withheld": Vec::<Value>::new(), "kept": withheld}))'
breaks "the names are read past the view that masks them" $G \
  '               join kernel.party_version_seen v on v.business_id = p.business_id and v.party_id = p.id \' \
  '               join kernel.party_version v on v.business_id = p.business_id and v.party_id = p.id \'
breaks "a personal read is not logged" $G \
  '            let personal = !redacted' \
  '            let personal = false'
breaks "a list longer than the limit is given" $G \
  '        if found > self.export_max_rows {' \
  '        if found > self.export_max_rows + 1 {'

# --- the seam and tql (the records tests, through the real service) ---------------------------------------------------
runner=service
breaks "the records file is sent to the gate" $L \
  '        "export.records" => exports::records(gate, principal, inputs).await,' \
  '        "export.records.not" => exports::records(gate, principal, inputs).await,'
breaks "tql takes no word for what the file holds" $T \
  '        && words[..2] == ["export", "records"]' \
  '        && words[..2] == ["export", "record"]'

echo
echo "$caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
