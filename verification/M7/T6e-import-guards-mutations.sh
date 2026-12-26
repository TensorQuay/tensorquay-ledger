#!/usr/bin/env bash
# The tests of M7's task 6e, tested: each line below breaks, on purpose, a promise of what guards an import (IMP-010,
# IMP-013, IMP-014, and a batch applied again). Then the gate's tests of import and the import through ledgerd and tql
# are run, with the test that every command is reached through tql (CLI-010).
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T6e-import-guards-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
G=crates/ledger-gate/src/imports.rs
H=crates/ledger-gate/src/handlers/imports.rs
C=migrations/0051_import_guards.sql
S=crates/ledger-services/src/imports.rs
# these functions are replaced in 0080 (M8, erased means erased)
L0080=migrations/0080_erased_means_erased.sql
files="$G $H $C $S $L0080"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test import_apply --test import_guards --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test import_apply --test tql_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p tql --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --lib imports:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p tql --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test import_guards --test import_apply --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test import_apply --test tql_service --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

# the gate
breaks "a batch applied is not planned for apply" $G \
  "            \"import.apply\" => &[\"previewed\", \"partly_applied\", \"applied\"]," "            \"import.apply\" => &[\"previewed\", \"partly_applied\"],"
breaks "import.cancel does something else" $H \
  "        \"select control.cancel_import(\$1)\"," "        \"select control.preview_import(\$1)\","

# the database
breaks "a batch applied or partly applied is cancelled" $L0080 \
  "  if batch.state not in ('uploading', 'uploaded', 'mapped', 'previewed') then" "  if batch.state not in ('uploading', 'uploaded', 'mapped', 'previewed', 'applied', 'partly_applied') then"
breaks "a batch cancelled is not said to be cancelled already" $L0080 \
  "      case when batch.state = 'cancelled' then 'it is cancelled already'" "      case when false then 'it is cancelled already'"
breaks "a batch cancelled keeps its state" $L0080 \
  "  update control.import_batch i set state = 'cancelled' where i.business_id = b and i.code = code" "  update control.import_batch i set state = batch.state where i.business_id = b and i.code = code"
breaks "the answer does not say what the batch was" $L0080 \
  "  was := batch.state;" "  was := 'uploaded';"
breaks "a batch applied is not recorded again" $L0080 \
  "  if batch.state not in ('previewed', 'partly_applied', 'applied') then" "  if batch.state not in ('previewed', 'partly_applied') then"

# the service's step
breaks "a row committed by another apply at the same moment is called applied" $S \
  "                    None if ran.is_replayed() => json!({\"row\": row, \"outcome\": \"done\"})," "                    None if false => json!({\"row\": row, \"outcome\": \"done\"}),"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
