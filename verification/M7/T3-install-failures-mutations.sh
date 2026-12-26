#!/usr/bin/env bash
# The tests of M7's task 3, tested: each line below breaks, on purpose, a promise of an install that does not go straight
# through (PCK-015 to PCK-018), of a key looked for under the write lock, or of a rate row's keys. Then the gate's tests,
# the packs through ledgerd and tql, and the interrupted install (a build with the fault points) are run. Every break
# must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T3-install-failures-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0038_misfit_missing.sql
G=crates/ledger-gate/src/lib.rs
I=crates/ledger-services/src/packs/installer.rs
files="$M $G $I"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-gate --test calculations --test keys_at_once --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --features fault-points --test packs_interrupted --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test keys_at_once --test calculations --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "the key is not looked for again under the write lock" $G \
  "        if !dry_run && approval.is_none() {" "        if false {"
breaks "the business's own rules judge the installer" $G \
  "        let judged = if principal.kind == \"installer\" {" "        let judged = if false {"
breaks "a rule of a pack's layer does not judge the installer" $G \
  "                    .filter(|rule| rule[\"layer\"] != \"business\")" "                    .filter(|rule| false)"
breaks "a missing key or value fits" $M \
  "  if v is null or pg_catalog.jsonb_typeof(v) = 'null' then" "  if false then"
breaks "a refusal part-way does not say where" $I \
  "                format!(\"{} [{}]: {}\", step.kind, step.code, said(&reply))," "                String::new(),"
breaks "the installer's stop comes a step early" $I \
  "            after_step(number + 1);" "            after_step(number + 2);"
breaks "another file is taken for the install under way" $I \
  "        \"installing\" if same_file => None," "        \"installing\" if true => None,"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
