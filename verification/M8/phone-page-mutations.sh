#!/usr/bin/env bash
# The tests of the approval page on a phone tested: each line below breaks, on purpose, one promise (why a request waits stands
# before what was sent; in a sale's lines each cell names its column, as the row of names isn't shown there; the name cannot end
# its attribute). Every break must make at least one test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the file it changes:
#   verification/M8/phone-page-mutations.sh
# or only the breaks whose description matches a pattern: ONLY="attribute" verification/M8/phone-page-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
P=crates/ledgerd/src/page.rs
files="$P"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --bin ledgerd --test approval_page --no-run >/dev/null 2>&1 || ! scripts/capped cargo build -q -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledgerd --bin ledgerd page::
    scripts/capped cargo test -p ledgerd --test approval_page the_page_says_the_day_and_the_agents_person_decides
  } 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
missed=0; caught=0; matched=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ -n "${ONLY-}" ] && ! grep -qE -- "$ONLY" <<<"$what"; then return; fi
  matched=$((matched+1))
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(grep -E '^FAIL ' <<<"$out" | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(wc -l <<<"$failed") test(s) fail"; sed 's/^/           /' <<<"$failed"
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "what was sent stands before why it waits" $P \
  '    body.push_str(&format!("<table>{inputs}</table>"));' \
  '    body.insert_str(0, &format!("<table>{inputs}</table>"));'
breaks "a cell doesn't name its column" $P \
  '"<td data-name=\"{}\">{}</td>",' \
  '"<td title=\"{}\">{}</td>",'
breaks "a column's name put into its attribute as it is" $P \
  '                                escaped(c),' \
  '                                c.clone(),'
breaks "the row of names isn't marked for the style" $P \
  '"<table class=\"lines\"><tr class=\"names\">{head}</tr>{rows}</table>"' \
  '"<table class=\"lines\"><tr>{head}</tr>{rows}</table>"'
breaks "an empty cell is shown" $P \
  '.lines .names,.lines td:empty{display:none}' \
  '.lines .names{display:none}'
breaks "a code breaks inside a word" $P \
  'code{overflow-wrap:anywhere;' \
  'code{word-break:break-all;'

echo
[ "$matched" -gt 0 ] || { echo "no break matches ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
