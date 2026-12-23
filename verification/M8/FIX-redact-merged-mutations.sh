#!/usr/bin/env bash
# The tests of the fix "merged duplicates are one person" (migration 0062), tested: each line below breaks the fix in
# one way, on purpose, and the tests of erasing and merging are run. Every break must make at least one test fail.
# The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M8/FIX-redact-merged-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), 2 when a break went unnoticed and 3 when
# the tests fail on the code as it is.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
# these functions are replaced in 0080 (M8, erased means erased)
L0080=migrations/0080_erased_means_erased.sql
files="migrations/0062_redact_merged.sql $L0080"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  scripts/capped cargo test -p ledger-gate --test redact_merge --no-fail-fast 2>&1
}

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

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.
F=migrations/0062_redact_merged.sql
breaks "a party merged in its turn leaves its duplicates behind" $F \
  '   where p.business_id = new.business_id and p.merged_into_id = new.id;' '   where false;'
breaks "a redaction erases only the party named" $L0080 \
  '     where p.business_id = b and (p.id = root or p.merged_into_id = root)' '     where p.business_id = b and p.id = pid'
breaks "a duplicate's code erases only the duplicate" $L0080 \
  '  select p.id, p.code, coalesce(p.merged_into_id, p.id) into pid, pcode, root from kernel.party p' '  select p.id, p.code, p.id into pid, pcode, root from kernel.party p'
breaks "the merged parties keep their names" $L0080 \
  '   where v.business_id = b and v.party_id = any (ids);' '   where v.business_id = b and v.party_id = pid;'
breaks "the merged parties are not marked redacted" $L0080 \
  '   where p.business_id = b and p.id = any (ids);' '   where p.business_id = b and p.id = pid;'
breaks "the answer leaves the others out" $L0080 \
  "   where p.business_id = b and p.id = any (ids) and p.id <> pid;" "   where false;"

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
