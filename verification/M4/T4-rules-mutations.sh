#!/usr/bin/env bash
# The tests of M4, task 4, tested: each line below breaks the rules in one way, on purpose, and the tests of the gate,
# control and the service are run. The last two are breaks of M3 and M4 whose lines this task changed (also in their
# own scripts, with their new text), run again where they are now. Every break must make at least one test fail, and
# keep the code valid, so that it fails the test it is for (M2, task 2). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T4-rules-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 4 (30 November 2026): where a command lands is now found for every command (rules apply there), and a
# reply is built from what was done (with its warnings); the breaks that pointed at those lines point there now.
# M4, task 5 (30 November 2026): a hold is now kept as a request; the break that pointed at the old hold points at
# the verdict, where a hold is made.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-control/src/rules.rs migrations/0019_rules.sql crates/ledger-gate/src/lib.rs crates/ledger-gate/src/handlers/configuration.rs migrations/0020_approvals.sql migrations/0074_every_rule_that_held.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate, and the service's tests run the built tql: both are rebuilt first.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  if ! scripts/capped cargo build -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  # TESTS=<arguments>: a part of them, for a few breaks (what a part catches, all of them catch)
  scripts/capped cargo test ${TESTS:--p ledger-gate --test rules --test documents --test scope} --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

R=crates/ledger-control/src/rules.rs
M=migrations/0019_rules.sql
G=crates/ledger-gate/src/lib.rs
C=crates/ledger-gate/src/handlers/configuration.rs
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0020=migrations/0020_approvals.sql
# M8, after the third fix: control.judge is replaced in 0074, every rule that held a request
L0074=migrations/0074_every_rule_that_held.sql
breaks "a refusal does not win over a hold" $R \
  '    if !refusing.is_empty() {' '    if false {'
breaks "the bound itself counts as over" $L0074 \
  "   where value > (condition ->> 'over')::numeric" "   where value >= (condition ->> 'over')::numeric"
breaks "a rule for some roles applies to everyone" $L0074 \
  '       and (pg_catalog.cardinality(x.roles) = 0 or exists (' '       and (true or exists ('
breaks "a rule at a unit applies everywhere" $L0074 \
  '       and (x.org_unit_id is null or exists (' '       and (true or exists ('
breaks "a rule's dates are ignored" $L0074 \
  '       and (x.valid_from is null or x.valid_from <= this.day) and (x.valid_to is null or x.valid_to >= this.day)' '       and true'
breaks "a retired rule still applies" $L0074 \
  "     where x.retired_event_id is null and x.kind = 'threshold'" "     where x.kind = 'threshold'"
breaks "a rule in one currency judges another" $L0074 \
  "                  and upper(line ->> 'currency') = x.condition ->> 'currency')" '                  and true)'
breaks "a warning is lost" $G \
  '                    reply = reply.with_warning(warning);' '                    let _ = warning;'
breaks "a held command is done" $R \
  '    } else if !holding.is_empty() {' '    } else if false && !holding.is_empty() {'
breaks "the rules see no lines" $G \
  '                "lines": judged_lines,' '                "lines": [],'
breaks "a rule may name a command that does not exist" $C \
  '        Some(name) if catalogue.command(name).is_none() => {' '        Some(name) if false && catalogue.command(name).is_none() => {'
breaks "M3 T5 (moved): a command lands anywhere" $G \
  '        if !reach.all && landed.iter().any(|unit| !reach.covers(unit)) {' '        if false && landed.iter().any(|unit| !reach.covers(unit)) {'
breaks "M1 T5 (moved): a dry run is called a result" $G \
  'Reply::preview(&correlation, done.result)' 'Reply::result(&correlation, done.result)'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
