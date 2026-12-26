#!/usr/bin/env bash
# An approval the gate refused, sent again under its key (case APR-011; GAT-018), tested: each line below breaks, on
# purpose, the promise that it answers its first refusal, as it was given, its code too, on every route (the gate,
# tql, the approval page). Every break must make at least one of the tests named in run_tests fail. The file is
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the file it changes:
#   verification/M8/H3-refused-press-mutations.sh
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
  scripts/capped cargo test -p ledger-gate --test approvals --no-fail-fast -- gat_018 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast -- \
    a_second_press_after_a_refused_approval_gives_the_first_answer \
    an_approval_refused_and_sent_again_with_its_key_gives_the_first_refusal \
    an_approval_from_the_page_is_the_gates_own a_second_reject_press_says_rejected_again 2>&1 \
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

breaks "a refused approval keeps no refusal" $G \
  '                if let Some(digest) = sent_digest {' '                if let Some(digest) = sent_digest.filter(|_| false) {'
breaks "the refusal is kept in another actor's name" $G \
  '                                     "actor": principal.actor, "refusal": &error}))' \
  '                                     "actor": "someone-else", "refusal": &error}))'
breaks "the refusal is kept with another digest of the inputs" $G \
  '                        .bind(json!({"key": key, "command": "approval.approve", "inputs_digest": digest,' \
  '                        .bind(json!({"key": key, "command": "approval.approve", "inputs_digest": "another",'
breaks "the refusal's code is not kept: every one is kept as refused" $G \
  '                                     "actor": principal.actor, "refusal": &error}))' \
  '                                     "actor": principal.actor, "refusal": (ErrorBody { code: ErrorCode::Refused, ..error.clone() })}))'
breaks "a refused approval is replayed as done again" $G \
  '        if stored_command == "approval.approve"' '        if false && stored_command == "approval.approve"'
breaks "the kept refusal is passed over for the fallback" $G \
  '                return Ok(Some(kept));' '                let _ = kept;'
breaks "the fallback is not a refusal" $G \
  '            .with_fact("status", "refused");' \
  '            .with_fact("status", "refused"); let mut refusal = ErrorBody { code: ErrorCode::Invalid, ..refusal };'
breaks "the fallback names no rule" $G \
  '            if let Some(rule) = result["rule"].as_str() {' '            if let Some(rule) = None::<&str> {'
breaks "the page answers a refused request itself, as rejected" $G \
  '                && (asked["status"] == json!("committed") || asked["status"] == json!("rejected"))' \
  '                && asked["status"] != json!("pending")'
# H5: "the page sends a committed request to the gate again" is no longer a break: since H5 the gate's replay of a
# committed approval is its first answer, so the page shows the same either way (its tests pass with it in). In its
# place, a fault the page can still make on that path:
breaks "the page tells a committed request as rejected" $G \
  '                    approved: asked["status"] == json!("committed"),' '                    approved: false,'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
