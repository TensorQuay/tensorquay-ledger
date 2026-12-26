#!/usr/bin/env bash
# The tests of M6's task 5, tested: each line below breaks, on purpose, a promise of the backup, the restore or the
# replay of a held command:
# - a backup with its checksum;
# - a damaged backup refused;
# - the grants restored;
# - a held command sent again held still.
# Then the held-command test, the hard stop and the restore drill are run. Every break must make at least one of them
# fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M6/T5-restore-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
G=crates/ledger-gate/src/lib.rs
B=scripts/backup
R=scripts/restore
files="$G $B $R"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-gate --test approvals --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test hard_stop --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test approvals --no-fail-fast a_held_command 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test hard_stop --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  verification/M6/T5-restore-drill.sh >/dev/null 2>&1 || echo "FAIL the restore drill"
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

breaks "a held command sent again is a conflict" $G \
  '        if stored_command == "approval.request"' '        if false && stored_command == "approval.request"'
breaks "a backup without its checksum" $B \
  '( cd "$(dirname "$file")" && sha256sum "$(basename "$file")" > "$(basename "$file").sha256" )' 'true'
breaks "a damaged backup is restored" $R \
  '( cd "$(dirname "$file")" && sha256sum --quiet -c "$(basename "$file").sha256" ) \' 'true \'
breaks "the grants are not restored" $R \
  'pg_restore -h 127.0.0.1 -U ledger_owner -d "$database" --no-owner --role=ledger_owner --exit-on-error < "$file"; then' 'pg_restore -h 127.0.0.1 -U ledger_owner -d "$database" --no-owner --no-privileges --role=ledger_owner --exit-on-error < "$file"; then'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
