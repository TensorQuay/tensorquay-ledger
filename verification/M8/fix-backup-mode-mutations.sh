#!/usr/bin/env bash
# A backup is its owner's only (milestone M8), tested: each line below takes away, on purpose, one part of that promise.
# Every break must make at least one check of scripts/tests/tools_test.sh fail. The file is restored after each. It needs no
# database and no build.
#
# Run from the root of the repository, with nothing unstaged in scripts/backup:
#   verification/M8/fix-backup-mode-mutations.sh
# It exits 1 when every break was caught (the checks failed, as they must), and 2 when a break went unnoticed.
set -u
cd "$(git rev-parse --show-toplevel)" || exit 3
B=scripts/backup
git diff --quiet -- $B || { echo "stage or commit $B first"; exit 3; }
restore() { git checkout -q -- $B; }
trap restore EXIT
caught=0; missed=0
run_tests() { scripts/tests/tools_test.sh 2>&1 | grep -E '^FAIL|^tool tests'; }
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  failed="$(run_tests | grep '^FAIL.*backup:')"
  restore
  if [ -n "$failed" ]; then caught=$((caught+1)); echo "CAUGHT   $what"; printf '%s\n' "$failed" | sed 's/^/           /'
  else missed=$((missed+1)); echo "MISSED   $what: no check fails"; fi
}

breaks "a backup has the mode its caller's umask gives" $B \
  'umask 077' 'umask 022'
breaks "an old part of a looser mode is written on" $B \
  'rm -f "$partial" "$file.sha256"' 'rm -f "$file.sha256"'
breaks "an old SHA-256 of a looser mode is written on" $B \
  'rm -f "$partial" "$file.sha256"' 'rm -f "$partial"'
breaks "a part is left behind when it stops half-way" $B \
  '  rm -f "$partial"; echo' '  echo'

if run_tests | grep -q '^FAIL'; then echo "NOT RESTORED: the checks fail on the script as it is"; exit 3; fi
echo "restored: the checks pass again on the script as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
