#!/usr/bin/env bash
# The tests of M1's third task, tested: each line below breaks the schema, the migrations or the kernel's settings
# in one way, on purpose, and the tests of ledger-kernel and ledgerd are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M1/T3-schema-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="migrations/0001_foundation.sql migrations/0002_kernel.sql crates/ledger-kernel/src/lib.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() { scripts/capped cargo test -p ledger-kernel --test schema --test settings --no-fail-fast 2>&1; }

missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^test .* \.\.\. FAILED$' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "the first event may have a previous hash, and a later one may lack it" migrations/0002_kernel.sql \
  'check ((seq = 1) = (prev_hash is null))' 'check (true)'
breaks "two accounts may share a code that differs only in case" migrations/0002_kernel.sql \
  'create unique index account_code_key on kernel.account (business_id, upper(code));' \
  'create unique index account_code_key on kernel.account (business_id, code);'
breaks "a line may move a quantity of zero" migrations/0002_kernel.sql \
  '(variant_id is not null and quantity is not null and quantity <> 0' '(variant_id is not null and quantity is not null'
breaks "a balance may be kept twice when a part of its key is empty" migrations/0002_kernel.sql \
  'unique nulls not distinct (business_id, account_id, variant_id, currency),' 'unique (business_id, account_id, variant_id, currency),'
breaks "a function's search path is not fixed" migrations/0001_foundation.sql \
  'set search_path = pg_catalog, pg_temp' 'set search_path = public, pg_temp'
breaks "the service role may write the kernel tables" migrations/0001_foundation.sql \
  'alter default privileges for role ledger_owner in schema kernel grant select on tables to ledger_app;' \
  'alter default privileges for role ledger_owner in schema kernel grant select, insert, update, delete on tables to ledger_app;'
breaks "every function is open to everyone" migrations/0001_foundation.sql \
  'alter default privileges for role ledger_owner revoke execute on functions from public;' '-- (no revoke)'
breaks "the kernel migrates as any role" crates/ledger-kernel/src/lib.rs \
  'if who != OWNER {' 'if false {'
breaks "the settings show the password when printed" crates/ledger-kernel/src/lib.rs \
  '.field("password", &"(hidden)")' '.field("password", &self.password)'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
