#!/usr/bin/env bash
# Breaks for the look at the SQL that breaks write (M8, BLD-032): PostgreSQL takes every broken text. Each must make
# scripts/tests/broken_sql_test.sh fail. Run from the repository's root:
#   verification/M8/broken-sql-mutations.sh
# Exit 1 = all caught, 2 = some missed, 3 = not restored. It builds nothing, and needs the development database.
set -u
cd "$(git rev-parse --show-toplevel)"
A=scripts/check-broken-sql
files="$A"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
caught=0; missed=0
restore() { git checkout -q -- $files; }
trap restore EXIT
breaks() { # description, file, the text as it is, the text broken
  local what="$1" file="$2" from="$3" to="$4" failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if [ "$(grep -cF -- "$from" "$file")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$file"
  failed="$(scripts/tests/broken_sql_test.sh 2>&1 | grep -E '^FAIL ' | sed -E 's/^FAIL //; s/ \(.*$//' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}
breaks 'a text that PostgreSQL refuses goes by' $A \
  '        if said[number] is None:' \
  '        if said[number] is None or script:'
breaks 'what a broken text makes stays' $A \
  '{len(what)}.sql\n;rollback;")' \
  '{len(what)}.sql\n;commit;")'
breaks 'the texts are read as one, and an open quote swallows the next' $A \
  '\\i /tmp/@/{len(what)}.sql\n;rollback;' \
  '{text}\n;rollback;'
breaks 'the modules are left out' $A \
  'for folder in ["migrations", *sorted(glob.glob("crates/ledger-mod-*/migrations", root_dir=root))]' \
  'for folder in ["migrations"]'
breaks 'only the first place of a break is read' $A \
  '        for at in texts:' \
  '        for at in texts[:1]:'
breaks 'every text is tried after the last migration' $A \
  '            if of == path:' \
  '            if path == order[-1]:'
breaks 'a migration that is itself refused is passed over' $A \
  '        if script is None:' \
  '        if script is None and not order:'
breaks 'a text that is not there counts as tried' $A \
  '                if whole.count(words[at]) != 1:' \
  '                if False:'
breaks 'its database stays' $A \
  'self.inside("dropdb", "-U", "postgres", "--force", "--if-exists", self.name)' \
  'self.inside("true", self.name)'
breaks 'nobody is told how to get a database' $A \
  '        if made.returncode:' \
  '        if made.returncode and False:'
if scripts/tests/broken_sql_test.sh >/dev/null 2>&1; then echo "restored: the tests pass again on the tool as it is"; else echo "NOT RESTORED: the tests fail on the tool as it is"; exit 3; fi
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
