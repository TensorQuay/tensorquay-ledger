#!/usr/bin/env bash
# The tests of M7's task 1a, tested: each line below breaks, on purpose, a promise of "a rule belongs to its layer"
# (RUL-015 to RUL-020). Then the layers' tests, M5's rules' tests and the list of what the service's role may call are
# run. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T1a-rule-layers-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0036_rule_layers.sql
files="$M"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-gate --test expression_rules --test holds --test rule_layers --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test rule_layers --test expression_rules --test holds --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a rule of another layer may take a live rule's place" $M \
  '     and o.retired_event_id = new.created_event_id and o.layer <> new.layer' '     and o.retired_event_id = new.created_event_id and false'
breaks "the table does not look at a new rule's layer" $M \
  'create trigger rule_keeps_its_layer before insert on control.rule' 'create trigger rule_keeps_its_layer before delete on control.rule'
breaks "a business retires a rule of any layer" $M \
  "  if held <> 'business' then" "  if false then"
breaks "the installer's door retires a business rule" $M \
  "  if held = 'business' then" "  if false then"
breaks "the installer's retiring has no event of its own" $M \
  "    'command', 'rule.uninstall', 'inputs', pg_catalog.jsonb_build_object('code', code), 'result', retired," "    'command', 'rule.other', 'inputs', pg_catalog.jsonb_build_object('code', code), 'result', retired,"
breaks "the service's role is given the installer's door" $M \
  'revoke all on function control.retire_installed_rule(text) from public;' 'grant execute on function control.retire_installed_rule(text) to ledger_app;'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
