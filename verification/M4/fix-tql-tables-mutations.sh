#!/usr/bin/env bash
# The tests of the fix to tql's tables (found by the rehearsal of M4's hand-check sheet), tested: each line below breaks
# what a person reads in one way, on purpose, and the tests of tql are run. Every break must make at least one test fail, and keep the code valid, so that it
# fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with nothing unstaged in the file it changes:
#   . .dev/local.env && verification/M4/fix-tql-tables-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/tql/src/main.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() {
  scripts/capped cargo test -p tql --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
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

T=crates/tql/src/main.rs

breaks "a command is told by the shape of its result" $T \
  '        let command = preview || reply.idempotency_key().is_some();' '        let command = preview;'
breaks "a preview is called done" $T \
  '        if preview {' '        if false {'
breaks "a list of words is taken for rows" $T \
  '                    .filter(|rows| !rows.is_empty() && rows.iter().all(Value::is_object))' '                    .filter(|rows| !rows.is_empty())'
breaks "nothing is shown as a blank" $T \
  '        Value::Null => "none".into(),' '        Value::Null => String::new(),'
breaks "a list of words is shown as JSON" $T \
  '        Value::Array(items) if items.iter().all(Value::is_string) => {' '        Value::Array(items) if items.is_empty() && false => {'
breaks "describe shows its first list" $T \
  '        } else if name == "describe" {' '        } else if name == "describe!" {'
breaks "describe does not say which inputs are required" $T \
  '                let required = if spec.required { "required" } else { "" };' '                let required = "";'
breaks "describe names an input, not its flag" $T \
  '                    format!("  --{}", flag_of(spec)),' '                    format!("  --{}", spec.name),'
breaks "describe leaves out the choices" $T \
  '                let what = if spec.choices.is_empty() {' '                let what = if true {'
breaks "describe gives a rule's code, not its words" $T \
  '        .map(|rule| format!("  {}\n", cell(&rule["words"])))' '        .map(|rule| format!("  {}\n", cell(&rule["code"])))'
breaks "describe's errors lose their exit codes" $T \
  '        .map(|error| format!("{} {}", cell(&error["code"]), cell(&error["exit"])))' '        .map(|error| cell(&error["code"]))'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
