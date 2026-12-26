#!/usr/bin/env bash
# A second press on the approval page (case APR-011), tested: each line below breaks, on purpose, the promise that the
# same decision sent again gets the same answer, in the same words. Every break must make at least one of the two
# second-press tests of crates/ledgerd/tests/approval_page.rs fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/H2-second-press-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=crates/ledger-gate/src/lib.rs
P=crates/ledgerd/src/page.rs
files="$G $P"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_page() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast -- \
    an_approval_from_the_page_is_the_gates_own a_second_reject_press_says_rejected_again 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_page)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "the second press looks for a status the table never holds (the bug)" $G \
  '                    approved: asked["status"] == json!("committed"),' '                    approved: asked["status"] == json!("approved"),'
breaks "every second press says approved" $G \
  '                    approved: asked["status"] == json!("committed"),' '                    approved: true,'
breaks "every second press says rejected" $G \
  '                    approved: asked["status"] == json!("committed"),' '                    approved: false,'
breaks "the second press is sent to the gate again" $G \
  '        if kept == "same" {' '        if kept == "same" && false {'
breaks "the page words the second answer the other way round" $P \
  '        Ok(PageDecision::Already { approved }) => {' '        Ok(PageDecision::Already { approved }) => { let approved = !approved;'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
