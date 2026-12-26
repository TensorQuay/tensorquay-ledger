#!/usr/bin/env bash
# The tests of M6's task 9, tested: each line below breaks, on purpose, a promise of the schema order (DEP-002), of the
# publish check or of the release gate. Then the catalog's tests and the guard tests are run (the guard tests copy
# scripts/scan-secrets and scripts/release-gate into throwaway repositories). Every break must make at least one of them
# fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M6/T9-gate-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
T=crates/ledger-kernel/src/testing.rs
S=scripts/scan-secrets
G=scripts/release-gate
files="$T $S $G"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-kernel --test dependencies --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-kernel --test dependencies --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  bash scripts/tests/guard_test.sh 2>&1 | grep -E '^FAIL '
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

breaks "a key may point one schema up" $T \
  "              where from_rank is null or to_rank is null or to_rank > from_rank \\" "              where from_rank is null or to_rank is null or to_rank > from_rank + 1 \\"
breaks "a module may point to another module" $T \
  "                 or (from_rank = 3 and to_rank = 3 and from_schema <> to_schema) \\" "                 or false \\"
breaks "a table in reporting is not looked for" $T \
  "              where n.nspname = 'reporting' and c.relkind in ('r', 'p') \\" "              where n.nspname = 'nothing' and c.relkind in ('r', 'p') \\"
breaks "a private path is let through" $S \
  "      hits=\"\$(grep -IcE -- '/(home|Users)/[a-z][A-Za-z0-9._-]*/|/srv/[A-Za-z0-9]' \"\$work\")\"" "      hits=\"\$(grep -IcE -- '/nowhere-at-all/' \"\$work\")\""
breaks "any e-mail address is let through" $S \
  "              | grep -viE -- '^dev@tensorquay\\.com\$|@example\\.(com|org|net|invalid)\$' | grep -vixF -f \"\$work.own\" | grep -c .)\"" "              | grep -viE -- '.' | grep -vixF -f \"\$work.own\" | grep -c .)\""
breaks "any phone number is let through" $S \
  "              | sed -E 's/^[^+]*//; s/[^0-9]\$//' | grep -vE -- '^\\+65[ -]?[89]000[ -]?[0-9]{4}\$' | grep -c .)\"" "              | sed -E 's/^[^+]*//; s/[^0-9]\$//' | grep -vE -- '^\\+' | grep -c .)\""
breaks "the list of private names is looked for in .git only" $S \
  "      deny=\"\$(git rev-parse --git-common-dir)/info/guard-deny\"" "      deny=\".git/info/guard-deny\""
breaks "the gate ignores the publish check" $G \
  "if ! out=\"\$(scripts/scan-secrets --publish-check 2>&1)\"; then" "if ! out=\"\$(true)\"; then"
breaks "the gate takes any licence" $G \
  "if ! head -5 LICENSE 2>/dev/null | grep -q \"Apache License\" || ! head -5 LICENSE | grep -q \"Version 2.0\"; then" "if ! head -5 LICENSE 2>/dev/null | grep -q \"Apache License\" || false; then"
breaks "the gate forgets the code of conduct" $G \
  "for f in README.md CONTRIBUTING.md SECURITY.md CODE_OF_CONDUCT.md .github/pull_request_template.md; do" "for f in README.md CONTRIBUTING.md SECURITY.md .github/pull_request_template.md; do"
breaks "the gate takes the stale status line" $G \
  "elif grep -E '^\\| Status \\|' docs/PRD.md | grep -qi \"no code exists\"; then" "elif grep -E '^\\| Status \\|' docs/PRD.md | grep -qi \"zz-never-zz\"; then"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
