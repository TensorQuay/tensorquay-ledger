#!/usr/bin/env bash
# The tests of M7's task 4b, tested: each line below breaks, on purpose, a promise of a pack's upgrade (PCK-009, PCK-010,
# PCK-019, PCK-022). Then the planner's tests, the installer's gate tests, the packs through ledgerd and tql, and the
# interrupted upgrade (a build with the fault points) are run. Every break must make at least one of them fail. The files
# are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T4b-upgrade-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
U=migrations/0040_pack_upgrade.sql
G=crates/ledger-gate/src/lib.rs
P=crates/ledger-services/src/packs/plan.rs
I=crates/ledger-services/src/packs/installer.rs
files="$U $G $P $I"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-services --test pack_plan --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test installer --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --features fault-points --test packs_interrupted --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-services --test pack_plan --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test installer --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --features fault-points --test packs_interrupted --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a lower version begins an upgrade" $U \
  "            > (pg_catalog.split_part(held.version, '.', 1)::integer, pg_catalog.split_part(held.version, '.', 2)::integer) then" "            <> (pg_catalog.split_part(held.version, '.', 1)::integer, pg_catalog.split_part(held.version, '.', 2)::integer) then"
breaks "a pack of another kind begins this one's upgrade" $U \
  "    elsif held.state = 'installed' and held.kind = r ->> 'kind'" "    elsif held.state = 'installed' and true"
breaks "an object set again stays under its old version" $U \
  "      do update set made_by_version = excluded.made_by_version, event_id = excluded.event_id, retired_event_id = null;" "      do nothing;"
breaks "what is the same is sent again" $P \
  "                Some(held) if held.inputs.as_ref() == Some(&step.inputs) => {}" "                Some(held) if held.inputs.is_none() && false => {}"
breaks "a field, an account or a table changes in place" $P \
  "                        \"rule\" | \"calculation\" | \"permission\" | \"measure\"" "                        _"
breaks "a version that is not higher is an upgrade" $P \
  "        if !under_way && !Version::parse(&pack.version).is_some_and(|held| held < header.version) {" "        if false {"
breaks "a pack that requires it is left unsatisfied" $P \
  "                if needed == code && !in_range(range, header.version) {" "                if false {"
breaks "a field in use is dropped" $P \
  "                \"field\" => match &held.used {" "                \"field\" => match &None::<String> {"
breaks "a dropped rule stops the upgrade" $P \
  "                \"rule\" | \"permission\" | \"measure\" | \"report\" => retiring(&held.kind, &held.code)," "                \"no-such-kind\" | \"permission\" | \"measure\" | \"report\" => retiring(&held.kind, &held.code),"
breaks "an upgrade from the same file is run again" $I \
  "        \"installed\" if same_file => {" "        \"installed\" if false => {"
breaks "another file takes over an upgrade under way" $I \
  "        \"upgrading\" if same_file => {}" "        \"upgrading\" if true => {}"
breaks "the list leaves out what an object was made with" $G \
  "                                                 'inputs', e.inputs)) \\" "                                                 'inputs', null::jsonb)) \\"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
