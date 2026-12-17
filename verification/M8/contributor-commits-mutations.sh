#!/usr/bin/env bash
# The contributor-commit rules, tested: each line below breaks, on purpose, one promise of CONTRIBUTING.md's "Sign
# your work" and decision 0020's outside contributors: the project's identity asked only in a maintainer's clone;
# every commit signed off by its author (the commit-msg hook, and scripts/check-signoff for a pull request's range);
# a contributor's signed-off commit accepted by the check before publishing, an unsigned one refused; and the list of
# private names read by both hooks in a worktree too. Each break must make the guard tests
# (scripts/tests/guard_test.sh, cases BLD-004, BLD-010 and BLD-018) fail. The files are restored after
# each.
#
# Run from the root of the repository, with nothing unstaged in the files it changes (about a minute a break):
#   verification/M8/contributor-commits-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
P=.githooks/pre-commit
M=.githooks/commit-msg
C=scripts/check-signoff
S=scripts/scan-secrets
files="$P $M $C $S"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_guard() {
  scripts/tests/guard_test.sh 2>&1 | grep -E '^FAIL '
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  failed="$(run_$runner | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

runner=guard
breaks "the project's identity is asked of every clone, a contributor's too" $P \
  'if [ -n "$want" ] && [ "$(git config --bool ledger.maintainer 2>/dev/null)" = true ]; then' \
  'if [ -n "$want" ]; then'
breaks "the project's identity is asked of no clone, a maintainer's neither" $P \
  '[ "$(git config --bool ledger.maintainer 2>/dev/null)" = true ]; then' \
  '[ "$(git config --bool ledger.maintainer 2>/dev/null)" = never ]; then'
breaks "a commit needs no sign-off" $M \
  'if ! grep -qxF "Signed-off-by: $author" "$msg"; then' \
  'if false; then'
breaks "a commit signed off by anyone is taken" $M \
  'if ! grep -qxF "Signed-off-by: $author" "$msg"; then' \
  'if ! grep -qE "^Signed-off-by: " "$msg"; then'
breaks "a range is taken whoever signed it off" $C \
  "  if ! git log -1 --format='%B' \"\$c\" | grep -qxF \"Signed-off-by: \$author\"; then" \
  "  if ! git log -1 --format='%B' \"\$c\" | grep -qE '^Signed-off-by: '; then"
breaks "a range with an unsigned commit passes" $C \
  'exit "$bad"' \
  'exit 0'
breaks "the check before publishing takes any other identity" $S \
  '          if printf '"'"'%s\n'"'"' $signed | grep -qxF "$c" && { [ "$k" = "$want" ] || [ "$k" = "$a" ]; }; then continue; fi' \
  '          continue'
breaks "the check before publishing refuses a signed-off contributor's own address" $S \
  '| grep -vixF -f "$work.own" | grep -c .)"' \
  '| grep -c .)"'
breaks "the commit hook reads the list of private names from .git/info, which a worktree does not have" $P \
  'deny="$(git rev-parse --path-format=absolute --git-common-dir)/info/guard-deny"' \
  'deny=".git/info/guard-deny"'
breaks "the message hook reads the list of private names from .git/info, which a worktree does not have" $M \
  'deny="$(git rev-parse --path-format=absolute --git-common-dir)/info/guard-deny"' \
  'deny=".git/info/guard-deny"'

restored_ok=yes
run_guard | grep -qE '^FAIL ' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
