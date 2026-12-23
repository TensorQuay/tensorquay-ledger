#!/usr/bin/env bash
# The README's first steps run as they are printed (milestone M8), tested: each line below takes away, on purpose, one
# part of that promise. Every break must make at least one check of scripts/tests/tools_test.sh or guard_test.sh fail. The file is restored
# after each. It builds nothing: the steps run the programs built before, target/debug/tql and ledgerd.
#
# Run from the root of the repository, with nothing unstaged in README.md, scripts/dev-db and scripts/capped:
#   verification/M8/first-steps-mutations.sh
# It exits 1 when every break was caught (the checks failed, as they must), and 2 when a break went unnoticed.
set -u
cd "$(git rev-parse --show-toplevel)" || exit 3
R=README.md
D=scripts/dev-db
C=scripts/capped
git diff --quiet -- $R $D $C || { echo "stage or commit $R, $D and $C first"; exit 3; }
restore() { git checkout -q -- $R $D $C; }
trap restore EXIT
caught=0; missed=0
run_tests() { { scripts/tests/tools_test.sh; scripts/tests/guard_test.sh; } 2>&1 | grep -E '^FAIL|^tool tests'; }
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  failed="$(run_tests | grep '^FAIL.*\(dev-db:\|BLD-021\|BLD-006\)')"
  restore
  if [ -n "$failed" ]; then caught=$((caught+1)); echo "CAUGHT   $what"; printf '%s\n' "$failed" | sed 's/^/           /'
  else missed=$((missed+1)); echo "MISSED   $what: no check fails"; fi
}

breaks "nothing makes the ledger's own database" $D \
  'create database ledger owner ledger_owner;' ''
breaks "the database belongs to the administrator" $D \
  'create database ledger owner ledger_owner;' 'create database ledger;'
breaks "the steps never read the settings" $R \
  'set -a; . .dev/db.env; set +a' ''
breaks "the steps don't wait until the service answers" $R \
  'until curl -fs http://127.0.0.1:7460/v1/health; do sleep 1; done' ''
breaks "a step names an option that does not exist" $R \
  'tql journal post --kind money --line account=CASH' 'tql journal post --kind money --lines account=CASH'
breaks "the build's number of jobs has the service's setting again" $C \
  'jobs="${LEDGER_BUILD_JOBS:-4}"' 'jobs="${LEDGER_JOBS:-4}"'

if run_tests | grep -q '^FAIL'; then echo "NOT RESTORED: the checks fail on the files as they are"; exit 3; fi
echo "restored: the checks pass again on the files as they are"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
