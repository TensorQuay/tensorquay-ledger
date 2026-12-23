#!/usr/bin/env bash
# The tests of M5's task 2, tested: each line below breaks, on purpose, the expression language: its grouping, its
# positions, its limits, its words, its text and its guard against floating point. Then the language tests are run.
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with nothing unstaged in the files it changes:
#   verification/M5/T2-language-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
X=crates/ledger-expr/src/lib.rs
T=crates/ledger-expr/tests/language.rs
files="$X $T"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q --tests -p ledger-expr >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-expr --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# a break of a level skips the level below it: adding `*` to the sums alone changed nothing, as the products still took
# it first (found by the first run of this script)
breaks "times is read at the level of plus" $X \
  'self.binary_loop(after, &[("+", Op::Add), ("-", Op::Sub)], Self::product)' \
  'self.binary_loop(after, &[("+", Op::Add), ("-", Op::Sub), ("*", Op::Mul), ("/", Op::Div)], Self::unary)'
breaks "and is read at the level of or" $X \
  'self.binary_loop(after, &[("||", Op::Or)], Self::and)' 'self.binary_loop(after, &[("||", Op::Or), ("&&", Op::And)], Self::not)'
breaks "not binds only its name" $X \
  'let inner = self.compare(Some("!"))?;' 'let inner = self.unary(Some("!"))?;'
breaks "a column is off by one" $X \
  "let column = before.rsplit('\n').next().unwrap_or(\"\").chars().count() + 1;" \
  "let column = before.rsplit('\n').next().unwrap_or(\"\").chars().count() + 2;"
breaks "the character limit is off by one" $X \
  'if characters > limits.max_chars {' 'if characters >= limits.max_chars {'
breaks "a list's items are not counted as nodes" $X \
  'Kind::List(items) => items.iter().map(Node::count).sum(),' 'Kind::List(items) => items.iter().map(Node::count).take(1).sum(),'
breaks "a comparison's words are reversed" $X \
  'Op::Gt => format!("{l} is over {r}"),' 'Op::Gt => format!("{r} is over {l}"),'
breaks "an escaped quote ends the text" $X \
  "if d == '\\\\' {" "if d == '\\\\' && false {"
breaks "input left after an expression is accepted" $X \
  'if !parser.is_end() {' 'if false && !parser.is_end() {'
breaks "the float guard is blind to f64" $T \
  'if word == "f32" || word == "f64" {' 'if word == "f32" {'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
