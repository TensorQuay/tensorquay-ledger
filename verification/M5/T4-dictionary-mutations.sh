#!/usr/bin/env bash
# The tests of M5's task 4, tested: each line below breaks, on purpose, the data dictionary: old and retired names,
# core fields, slots, defaults, required fields, a line's place, the dictionary's freshness, the kernel's guard, and
# what an update keeps. Then the dictionary's tests are run. Every break must make at least one of them fail. The
# files are restored after each.
#
# Run from the root of the repository, with nothing unstaged in the files it changes:
#   verification/M5/T4-dictionary-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
D=crates/ledger-gate/src/dictionary.rs
G=crates/ledger-gate/src/lib.rs
M=migrations/0024_dictionary.sql
V=migrations/0034_versions_carried.sql
# M8, task 8b-2: 0058 replaces kernel.add_field (a field of a variant); its break is anchored there now
A=migrations/0058_variant_fields.sql
files="$D $G $M $V $A"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-gate --test dictionary --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test dictionary --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "an old name is accepted" $D \
  '.any(|old| old == name)' '.any(|old| old == name && false)'
breaks "a retired field's name is not named as retired" $D \
  'if mine().any(|f| f.name == name && !f.is_live()) {' 'if false && mine().any(|f| f.name == name && !f.is_live()) {'
breaks "the default is not applied" $D \
  '&& !inputs.contains_key(&field.name)' '&& false && !inputs.contains_key(&field.name)'
breaks "a required field is asked for on update too" $D \
  '.push(field.spec(adds && field.required && field.default.is_none()));' '.push(field.spec(field.required && field.default.is_none()));'
breaks "a renamed field's values are read by the name it was added with" $G \
  "select (select coalesce(jsonb_object_agg(f.name, kv.value), '{}')" \
  "select (select coalesce(jsonb_object_agg((select n.name from foundation.field_name n where n.business_id = f.business_id and n.field_id = f.id order by n.from_event_id limit 1), kv.value), '{}')"
breaks "a line's fault does not name its line" $G \
  'validate(&spec.fields, record, &format!("{field}[{}].", index + 1))?;' 'validate(&spec.fields, record, "")?;'
breaks "the dictionary is kept after it changed" $G \
  '&& kept.epoch == epoch' '&& kept.epoch >= 0'
breaks "the registry tql reads leaves the fields out" $G \
  'if let Some(target) = self.catalogue().dictionary_target(&info.name) {' 'if let Some(target) = self.catalogue().dictionary_target(&info.name).filter(|_| false) {'
breaks "a core field can be retired, renamed or changed" $M \
  "if f.origin = 'core' then" "if false then"
breaks "a retired field's slot is used again" $A \
  "select coalesce(max(pg_catalog.substr(x.slot, 2)::integer), 0) + 1 into next_slot" \
  "select coalesce(max(pg_catalog.substr(x.slot, 2)::integer) filter (where x.status = 'active'), 0) + 1 into next_slot"
breaks "the kernel takes a slot no field has" $M \
  "    if not found then" "    if not found then continue; end if; if false then"
breaks "the kernel takes a value for a retired field" $M \
  "if f.status <> 'active' then" "if false then"
breaks "the kernel takes a value that does not fit its field" $M \
  "why := kernel.field_misfit(f, v);" "why := null;"
breaks "an update loses the values it does not give" $V \
  "    merged := coalesce(src_values, '{}'::jsonb);" "    merged := '{}'::jsonb;"
breaks "a version another event made takes values" $V \
  "select i.id, v.version, v.created_event_id into rec_id, ver, made_by" "select i.id, v.version, ev into rec_id, ver, made_by"
breaks "a field's type changes while values are stored" $M \
  "    if exists (select 1 from kernel.record_custom r where r.business_id = b and r.custom ? f.slot)" \
  "    if false and exists (select 1 from kernel.record_custom r where r.business_id = b and r.custom ? f.slot)"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
