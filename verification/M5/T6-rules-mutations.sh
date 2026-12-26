#!/usr/bin/env bash
# The tests of M5's task 6, tested: each line below breaks, on purpose, rules of the expression kind: judging, the
# strictest effect, the order of layers, the command's date, the unit, who writes which layer, the facts, the check
# when saved, the words of a refusal. Then the tests of task 6 are run. Every break must make at least one of them
# fail. The files are restored after each.
#
# Run from the root of the repository, with nothing unstaged in the files it changes:
#   verification/M5/T6-rules-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
E=crates/ledger-control/src/expressions.rs
R=crates/ledger-control/src/rules.rs
K=crates/ledger-gate/src/handlers/configuration.rs
X=crates/ledger-expr/src/check.rs
M=migrations/0026_expression_rules.sql
# the command's day is read in the gate since M8, not where the rules are judged
G=crates/ledger-gate/src/lib.rs
files="$E $R $K $X $M $G"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-gate --test expression_rules --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-expr --test satisfy --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test expression_rules --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-expr --test satisfy --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a rule that cannot be evaluated is taken as false" $E \
  'Err(error) => judged.push(refusal(error.message)),' 'Err(_) => {}'
breaks "the strictest effect does not win" $R \
  'if !refusing.is_empty() {' 'if false && !refusing.is_empty() {'
breaks "refusing rules are not ordered by layer" $R \
  'refusing.sort_by_key(|rule| layer_rank(rule["layer"].as_str().unwrap_or("business")));' 'refusing.sort_by_key(|rule| rule["code"].as_str().map(str::to_string));'
breaks "today is used, not the command's date" $G \
  '.map(|dated| dated.day.as_str()),' '.map(|dated| dated.day.as_str()).filter(|_| false),'
breaks "a rule applies outside its unit" $M \
  'and (x.org_unit_id is null or exists (' 'and (true or exists ('
breaks "rule.set writes a rule of another layer" $M \
  "if coalesce(r ->> 'layer', 'business') <> 'business' then" "if false then"
breaks "the amount counts negative lines" $E \
  '&& !m.is_negative()' ''
breaks "a journal command's plan has no lines" $E \
  'if plan.group == JOURNALS {' 'if plan.group == "no group" {'
breaks "a condition is not checked when saved" $K \
  '.map_err(|why| format!("condition: {why}")),' '.or(Ok::<(), String>(())),'
breaks "a refusal names only its first rule" $R \
  'let message = rules.iter().map(words).collect::<Vec<_>>().join("; ");' 'let message = words(first);'
breaks "the words that would satisfy it are reversed" $X \
  'Op::Gt => "at most ",' 'Op::Gt => "at least ",'
breaks "a rule for a group may read a fact one of its commands lacks" $E \
  'common.retain(|name, ty| theirs.get(name) == Some(ty));' 'common.extend(theirs);'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
