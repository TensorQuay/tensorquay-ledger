#!/usr/bin/env bash
# The tests of M1's first task, tested: each line below breaks a tool in one way, on purpose, and the tool tests
# are run. Every break must make at least one test fail. The tools are restored after each, and at the end.
#
# Run from the root of the repository, with nothing unstaged in the two files it changes:
#   verification/M1/T1-ground-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f .dev/local.env ] && . .dev/local.env
graph=scripts/check-crate-graph
db=scripts/dev-db
if ! git diff --quiet -- "$graph" "$db"; then echo "unstaged changes in the files to be broken: stage or commit them first" >&2; exit 64; fi
restore() { git checkout -q -- "$graph" "$db"; }
trap restore EXIT

missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" file="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$file")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$file"
  failed="$(scripts/tests/tools_test.sh 2>&1 | grep -E '^FAIL ' | sed -E 's/^FAIL //; s/ \(.*$//' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "the service may depend on anything at all" "$graph" \
  'return other not in permitted[1]' 'return True'
breaks "a crate with no row in the design is let through" "$graph" \
  'if rule_for(crate, rules) is None:' 'if False:'
breaks "a rule that says 'and below' is not followed downward" "$graph" \
  'if "and below" in first:' 'if False:'
breaks "the settings file can be read by others" "$db" \
  'chmod 600 "$settings"' 'chmod 644 "$settings"'
breaks "the service role is given the owner's password" "$db" \
  "alter role ledger_app password '\$(setting LEDGER_DB_APP_PASSWORD)';" "alter role ledger_app password '\$(setting LEDGER_DB_OWNER_PASSWORD)';"
breaks "up prints the administrator's password" "$db" \
  'echo "dev-db: running ($where); its settings are in $shown" ;;' 'echo "dev-db: running ($where); $(setting LEDGER_DB_ADMIN_PASSWORD)" ;;'

if scripts/tests/tools_test.sh >/dev/null 2>&1; then echo "restored: the tests pass again on the tools as they are"; else echo "NOT RESTORED: the tests fail on the tools as they are"; exit 3; fi
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
