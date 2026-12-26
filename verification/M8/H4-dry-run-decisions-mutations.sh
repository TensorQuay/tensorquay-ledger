#!/usr/bin/env bash
# A dry run of a decision (case GAT-030), tested: each line below breaks, on purpose, the promise that a dry run of
# approval.approve or approval.reject decides nothing (no event, the request still pending, no refusal kept, nothing
# under its key) and shows what the decision would do, on the gate and through tql. Every break must make at least one
# of the tests named in run_tests fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the file it changes:
#   verification/M8/H4-dry-run-decisions-mutations.sh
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
  scripts/capped cargo test -p ledger-gate --test approvals --no-fail-fast -- gat_030 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast -- through_tql_leaves_the_request_pending 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

breaks "a dry run is taken for a decision" $G \
  '        let dry_run = sent_digest.is_none();' '        let dry_run = false;'
breaks "a dry-run rejection closes the request" $G \
  '        if shown_only {' '        if false {'
breaks "a dry-run rejection shows another status" $G \
  '        let mut result = json!({"request": number, "status": "rejected"});' \
  '        let mut result = json!({"request": number, "status": "pending"});'
breaks "a dry-run approval commits the held command" $G \
  '                    (!dry_run).then_some(digest.as_str()),' '                    Some(digest.as_str()),'
breaks "a dry run that would be refused closes the request as refused" $G \
  '            Err(error) if dry_run => Err(error),' '            Err(error) if dry_run && false => Err(error),'
breaks "a dry run that would be refused answers another code" $G \
  '            Err(error) if dry_run => Err(error),' \
  '            Err(error) if dry_run => Err(ErrorBody { code: ErrorCode::Refused, ..error }),'
breaks "a dry-run decision answers as done, not as a preview" $G \
  '            Ok(done) if digest.is_none() => done.warnings.into_iter().fold(' \
  '            Ok(done) if false => done.warnings.into_iter().fold('

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
