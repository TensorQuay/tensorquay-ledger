#!/usr/bin/env bash
# A committed approval sent again under its key (case GAT-017), tested: each line below breaks, on purpose, the promise
# that the approver sending the same approval again gets back its first answer (the same result, as a replay, under
# the key), on the gate and through tql, and that no one else gets it under that key: not the proposer, not another
# approver, not the approver for another request. Every break must make at least one of the tests named in run_tests
# fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the file it changes:
#   verification/M8/H5-committed-replay-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=crates/ledger-gate/src/lib.rs
files="$G"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test approvals --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test approvals --no-fail-fast -- gat_017 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast -- a_committed_approval_sent_again_with_its_key_gives_its_first_answer 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "a committed approval is answered as a conflict again" $G \
  '        if command == "approval.approve"' '        if false && command == "approval.approve"'
breaks "any approver's key answers whoever sends it" $G \
  '            && approver.as_deref() == Some(principal.actor.as_str())' '            && approver.is_some()'
breaks "the event's actor is taken for the approver" $G \
  '            && approver.as_deref() == Some(principal.actor.as_str())' '            && stored_actor == principal.actor'
breaks "the request sent is not compared" $G \
  '                .is_some_and(|number| *sent == json!({"request": number}))' '                .is_some_and(|_| true)'
breaks "the request is left in the answer" $G \
  '                fields.remove("request");' '                fields.get("request");'
breaks "the answer is not marked as a replay" $G \
  '                Reply::result(correlation, first).with_key(key).replayed(),' \
  '                Reply::result(correlation, first).with_key(key),'
breaks "the answer does not give the key back" $G \
  '                Reply::result(correlation, first).with_key(key).replayed(),' \
  '                Reply::result(correlation, first).replayed(),'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
