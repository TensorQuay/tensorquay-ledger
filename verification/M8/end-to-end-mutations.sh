#!/usr/bin/env bash
# The end-to-end run tested: does it notice? Each line below breaks one thing on purpose: a refusal of Ledger's that passes, a
# balance changed behind its back, a check that isn't made, a thing left standing, an install that is there already. The run on
# a practice shop must say so each time. The files are restored after each. About two minutes a break.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files it changes:
#   verification/M8/end-to-end-mutations.sh
# or only the breaks whose description matches a pattern: ONLY="balance" verification/M8/end-to-end-mutations.sh
# It exits 1 when every break was caught (the run failed, as it must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=packs/domain/sales-1.3.toml
E=verification/end-to-end
files="$G $E/run.py $E/made.py $E/installs.py $E/erased_and_the_books.py"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
work="$(mktemp -d)"; there="e2e-there-$$"
db="${LEDGER_DEV_DB_NAME:-ledger-dev-db}"
restore() { git checkout -q -- $files; }
trap 'restore; docker network rm "ledger-$there" >/dev/null 2>&1; rm -rf "$work"' EXIT
practice() { docker exec "$db" psql -U postgres -Atc "select datname from pg_database where datname like 'e2e\\_%' order by 1"; }
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  practice > "$work/before"
  scripts/end-to-end --draft > "$work/out" 2>&1; ended=$?
  sed -nE 's/^  (FAIL|BROKE) +(.*)$/FAIL \2/p; s/^(but a whole run has .*|a whole run has .*)$/FAIL \1/p' "$work/out"
  [ "$ended" = 0 ] || echo "FAIL the run ends with $ended"
  # what it left standing: named, and removed here, those databases only
  practice | comm -13 "$work/before" - | while read -r left; do
    echo "FAIL a practice shop's database is left behind"
    docker exec "$db" psql -U postgres -qc "drop database if exists \"$left\" with (force)" >/dev/null 2>&1
  done
  # an install that is there already is not the run's: it must refuse the name, and make nothing
  docker network create "ledger-$there" >/dev/null 2>&1
  python3 -B - "$E" "$work" "$there" <<'P' || echo "FAIL a name that an install has already is taken"
import sys
sys.path.insert(0, sys.argv[1])
from installs import Installs
from made import Refused

real = Installs.__new__(Installs)
try:
    real.not_there_yet(sys.argv[3])
except Refused:
    sys.exit(0)
sys.exit(1)
P
  docker network rm "ledger-$there" >/dev/null 2>&1
}
missed=0; caught=0; matched=0
breaks() { # description, file, the text as it is (one line), the text broken, what the run must say
  local what="$1" src="$2" from="$3" to="$4" says="$5" out failed
  if [ -n "${ONLY-}" ] && ! grep -qE -- "$ONLY" <<<"$what"; then return; fi
  matched=$((matched+1))
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(grep -E '^FAIL ' <<<"$out" | sed -E 's/^FAIL +//' | sort -u)"
  if grep -qF -- "$says" <<<"$failed"; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(wc -l <<<"$failed") line(s) say so"; sed 's/^/           /' <<<"$failed" | cut -c1-200
  else
    missed=$((missed+1)); echo "MISSED   $what: nothing says \"$says\""; sed 's/^/           /' <<<"$failed" | cut -c1-200
  fi
}

breaks "the counter's agent gives money back by itself" $G \
  'propose = true # a refund' \
  'propose = false # a refund' \
  "a refund it only proposes"
breaks "a cent more in one balance, behind Ledger's back" $E/erased_and_the_books.py \
  '    rows = shop.read("balance list")["balances"]' \
  '    shop.change("update kernel.balance set amount_posted_minor = amount_posted_minor + 1 where ctid = (select b.ctid from kernel.balance b join kernel.account a on a.id = b.account_id where a.code = $$CASH$$ limit 1)"); rows = shop.read("balance list")["balances"]' \
  "balances equal the hand-made key"
breaks "the last step isn't run, and every check that is made holds" $E/run.py \
  '    for step in steps:' \
  '    for step in steps[:-1]:' \
  "a whole run has"
breaks "a step stands in no list" $E/run.py \
  '    (people_and_roles.who_gets_in, EVERYWHERE),' \
  '' \
  "the run ends with 1"
breaks "what was made is left standing" $E/made.py \
  '        for removal in reversed(self.removals):' \
  '        for removal in []:' \
  "a practice shop's database is left behind"
breaks "an install that is there already is taken for the run's own" $E/installs.py \
  '                if output("docker", kind, "inspect", "-f", "{{.Name}}", thing):' \
  '                if False:' \
  "a name that an install has already is taken"

echo
[ "$matched" -gt 0 ] || { echo "no break matches ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the run doesn't hold on the code as it is"; exit 3; fi
echo "restored: the run holds again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
