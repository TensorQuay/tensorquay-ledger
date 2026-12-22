#!/usr/bin/env bash
# The tests of the check's stamp (BLD-019), tested: each line below breaks scripts/check, scripts/check-stamp or the hook in one way, on
# purpose, and the guard tests are run. Every break must make at least one test fail. The file is restored after each.
#
# Run from the root of the repository, with nothing unstaged in the files it changes:  verification/M8/build-check-stamp-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
files="scripts/check scripts/check-stamp .githooks/pre-commit"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  failed="$(scripts/tests/guard_test.sh 2>&1 | grep -E '^FAIL ' | sed 's/^FAIL //')"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else missed=$((missed+1)); echo "MISSED   $what: no test fails"; fi
}

breaks "the digest is not compared" scripts/check-stamp '[ "$(digest 2>/dev/null || true)" = "$kept" ] || exit 1' 'true'
breaks "a stamp never grows old" scripts/check-stamp '[ "$age" -lt 7200 ]' 'true'
breaks "a file git does not know is let through" scripts/check-stamp '[ -z "$(git ls-files --others --exclude-standard -- "${code[@]}")" ]' 'true'
breaks "a file that differs from the index is let through" scripts/check-stamp 'git diff --quiet -- "${code[@]}" ||' 'true ||'
breaks "every page under the design is a record, the cases too" scripts/check-stamp "':(exclude,glob)docs/design/m[0-9]*.md'" "':(exclude)docs/design'"
breaks "the crate table is a record" scripts/check-stamp "':(exclude,glob)docs/decisions/*.md'" "':(exclude,glob)docs/design/D*.md'"
breaks "a failed check keeps the old stamp" scripts/check 'scripts/check-stamp drop' 'true'
breaks "the hook asks for the records only, whatever was checked" .githooks/pre-commit 'if scripts/check-stamp fresh; then' 'if true; then'
breaks "the stamp is one for all worktrees" scripts/check-stamp 'git rev-parse --absolute-git-dir' 'git rev-parse --path-format=absolute --git-common-dir'

echo "caught $caught, missed $missed"
[ "$missed" = 0 ] && exit 1 || exit 2
