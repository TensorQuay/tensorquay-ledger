#!/usr/bin/env bash
# The tests of M7's task 7b, part 1, tested: each line below breaks, on purpose, a promise of the guided set-up's
# questions and answers (SET-007 to SET-011), the opening balances as an import (SET-019, SET-020) or the business named
# by status.get (SET-021). Then the set-up's tests, the pure import planner's, and the gate's describe and import mapping
# tests are run.
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T7b-answers-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
S=crates/ledger-control/src/setup.rs
C=crates/ledger-control/src/currencies.rs
N=crates/ledger-control/src/imports.rs
G=crates/ledger-gate/src/lib.rs
files="$S $C $N $G"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q --tests -p ledger-control -p ledger-services -p ledger-gate >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --lib --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-services --test setup_answers --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test describe --test import_mapping --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

# the questions (SET-007)
breaks "the currency's default is another" $S \
  "        default: Given::Text(\"SGD\")," "        default: Given::Text(\"USD\"),"
breaks "the first day has no default of tomorrow" $S \
  "        default: Given::Tomorrow," "        default: Given::Nothing,"
breaks "the starting roles are not both offered by default" $S \
  "        default: Given::Text(\"manager, cashier\")," "        default: Given::Text(\"manager\"),"

# the answers, checked by their question (SET-008)
breaks "a format this build does not know is read" $S \
  "            if format != Some(FORMAT) {" "            if false {"
breaks "a currency not known is read" $S \
  "            Some(Value::String(code)) if digits_of(code).is_some() => code.clone()," "            Some(Value::String(code)) => code.clone(),"
breaks "a date that does not read is the first day" $S \
  "            Some(Value::String(day)) if Date::parse(day).is_ok() => day.clone()," "            Some(Value::String(day)) => day.clone(),"
breaks "a place's code in small letters is read" $S \
  "                    if !is_code(code) {" "                    if false {"
breaks "two places of the same code are read" $S \
  "                    } else if locations.iter().any(|seen| seen.code == code) {" "                    } else if false {"
breaks "a role the set-up does not offer is read" $S \
  "            if !STARTING_ROLES.iter().any(|offered| offered.code == role) {" "            if false {"
breaks "an opening for a place money is not kept is read" $S \
  "                    if !money.contains(account) {" "                    if false {"
breaks "an amount that is not of the currency is read" $S \
  "                        Err(why) => faults.push(Fault::new(\"opening_cash\", account, why))," "                        Err(_) => {}"

# the profile the answers make (SET-009)
breaks "a place's unit is not under the business" $S \
  "                (\"under\", text(\"ROOT\"))," "                (\"under\", text(&place.code)),"
breaks "a place's account is not LOC-<code>" $S \
  "                (\"code\", text(&format!(\"LOC-{}\", place.code)))," "                (\"code\", text(&place.code)),"
breaks "a place's account is not in its unit" $S \
  "                (\"unit\", text(&place.code))," "                (\"unit\", text(\"ROOT\")),"
breaks "a money account is not in the currency" $S \
  "            (\"currency\", text(&answers.currency))," "            (\"currency\", text(\"USD\")),"
breaks "OPENING may not go below zero" $S \
  "    (\"OPENING\", \"Opening balances\", \"money\", true, true)," "    (\"OPENING\", \"Opening balances\", \"money\", true, false),"
breaks "a cashier holds the journal everywhere" $S \
  "            (\"group:journal\", \"location\")," "            (\"group:journal\", \"all\"),"
breaks "the core's manager is made again" $S \
  "        core: true," "        core: false,"
breaks "the core's roles are not left out" $S \
  "        .filter(|role| !role.core && answers.roles.iter().any(|code| code == role.code))" "        .filter(|role| answers.roles.iter().any(|code| code == role.code))"

# the openings (SET-010)
breaks "an opening takes effect on the first day, not the day before" $S \
  "                    \"effective_at\": at," "                    \"effective_at\": format!(\"{}T00:00:00{offset}\", answers.first_day),"
breaks "an opening of 0 is posted" $S \
  "            (minor != 0).then(|| {" "            true.then(|| {"
breaks "an opening's key is not the answers'" $S \
  "                    key: format!(\"setup:{}:opening:{account}\", &answers.digest[..32])," "                    key: format!(\"setup:opening:{account}\"),"
breaks "an opening puts money into OPENING" $S \
  "                        {\"account\": \"OPENING\", \"amount_minor\": -minor, \"currency\": answers.currency}," "                        {\"account\": \"OPENING\", \"amount_minor\": minor, \"currency\": answers.currency},"

# the digest (SET-011)
breaks "the digest follows the file's order of places" $S \
  "        locations.sort_by(|a, b| a.code.cmp(&b.code));" "        locations.sort_by(|_, _| std::cmp::Ordering::Equal);"

# the currencies
breaks "VND has two minor digits" $C \
  "    (\"VND\", 0)," "    (\"VND\", 2),"
breaks "an amount with more places than its currency is read" $C \
  "        (units % over == 0).then(|| units / over)" "        Some(units / over)"
breaks "an amount below zero is read" $C \
  "    if amount.is_negative() {" "    if false {"

# the opening balances as an import (SET-019, SET-020)
breaks "a stock opening comes out of OPENING" $N \
  "                        {\"account\": \"BND-OPENING\", \"sku\": sku, \"quantity\": format!(\"-{quantity}\")}," "                        {\"account\": \"OPENING\", \"sku\": sku, \"quantity\": format!(\"-{quantity}\")},"
breaks "an amount on a place that holds things is read" $N \
  "                if value(\"amount\").is_some() {" "                if false {"
breaks "an opening of no quantity is read" $N \
  "                if !above_zero(quantity) {" "                if false {"
breaks "a money opening of 0 is read" $N \
  "                    Ok(minor) if minor > 0 => minor," "                    Ok(minor) => minor,"
breaks "an opening's update is refused in a variant's words" $N \
  "        faults.push(if kind.kind == \"opening_balances\" {" "        faults.push(if false {"

# the business named by status.get (SET-021)
breaks "status.get names no business" $G \
  "            \"business\": business," "            \"business\": null,"
breaks "the offset is always ahead of UTC" $G \
  "    let sign = if seconds < 0 { '-' } else { '+' };" "    let sign = '+';"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
