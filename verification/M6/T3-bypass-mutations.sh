#!/usr/bin/env bash
# The tests of M6's task 3, tested: each line below breaks, on purpose, a defence against getting round the gate:
# - one event a transaction;
# - one credential a request;
# - the body limit, in the service's own answer;
# - the business's write lock taken first;
# - a key sent twice at once answered as a replay.
# Then the bypass tests at the kernel, the gate and the real service are run. Every break must make at least one of
# them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M6/T3-bypass-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
G=crates/ledger-gate/src/lib.rs
S=crates/ledgerd/src/serve.rs
E=migrations/0023_hash_alg.sql
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# M8, the chain whole: these functions are replaced in 0082
L0082=migrations/0082_the_chain_whole.sql
files="$G $S $E migrations/0059_valuation.sql $L0082"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-kernel --test functions --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test bypass --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test bypass --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-kernel --test functions --no-fail-fast byp_ 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test bypass --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test bypass --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then echo "NOT ASKED $what"; return; fi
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

breaks "a transaction writes two events" $L0082 \
  '  if pg_catalog.current_setting('\''ledger.event_written'\'', true) = '\''yes'\'' then' \
  '  if false then'
breaks "a request with two credentials is signed by the first" $S \
  '    if given.next().is_some() {' '    if false && given.next().is_some() {'
breaks "the body limit is the framework's, not ours" $S \
  '        .layer(DefaultBodyLimit::max(MAX_BODY))' '        .layer(DefaultBodyLimit::max(4 * MAX_BODY))'
breaks "a writer does not take the business's lock first" $G \
  '        sqlx::query("select pg_advisory_xact_lock(hashtextextended($1, 726500118))")' '        sqlx::query("select $1::text")'
breaks "a key sent twice at once fails instead of replaying" $G \
  '                    if key_taken(&error)' '                    if false && key_taken(&error)'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
