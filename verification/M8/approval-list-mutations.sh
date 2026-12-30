#!/usr/bin/env bash
# The list of what waits for approval (milestone M8), tested: each line below breaks, on purpose, a promise of it. The list holds
# what `approval.get` answers and nothing more; `yours` is the gate's own answer to an approval; one request nobody can judge
# hides no other; the page goes by who may decide now. Every break must make at least one of the tests named in run_tests fail.
# The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/approval-list-mutations.sh
# or only the breaks whose description matches a pattern (grep -E):
#   ONLY="agent" verification/M8/approval-list-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
W=crates/ledger-gate/src/waiting.rs
G=crates/ledger-gate/src/lib.rs
D=crates/ledger-gate/src/describe.rs
R=crates/ledger-gate/src/handlers/reads.rs
P=crates/ledgerd/src/page.rs
files="$W $G $D $R $P"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test approval_list --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --test approval_list --no-fail-fast
    scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast; } 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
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

breaks 'one past its time may still be decided' $W \
  'if !pending(&one.asked)' \
  'if false'
breaks 'one past its time still waits' $W \
  'case when p.status = '\''pending'\'' and p.expires_at <= clock_timestamp() then '\''expired'\'' else p.status end as now_is' \
  'p.status as now_is'
breaks 'yours goes by the read, not by who may decide' $W \
  '            return Ok(May::No);' \
  '            return Ok(May::Yes);'
breaks 'the list shows what approval.get refuses' $W \
  'if theirs {' \
  'if theirs || !principal.actor.is_empty() {'
breaks 'a page is cut before the rule' $W \
  'if shown.len() as i64 == limit || looked_at' \
  'if looked_at as i64 >= limit || looked_at'
breaks 'the last to expire is on top' $W \
  '"t.at, t.number",' \
  '"t.at desc, t.number",'
breaks 'an invented cursor is taken' $W \
  'if self.whose(number).await?.is_none() {' \
  'if false {'
breaks 'the inputs are in the list' $W \
  '"asked_by": one.whose.proposer,' \
  '"asked_by": one.whose.proposer, "inputs": one.asked["inputs"],'
breaks 'another day is not said' $W \
  'line["day"] = json!(day.words);' \
  'let _ = day.words;'
breaks 'one request this version cannot run takes the list down' $W \
  '|| self.cannot_run(&one.asked).is_some()' \
  '|| self.cannot_run(&json!({})).is_some()'
breaks 'any no but forbidden is a fault: inputs that cannot be counted' $G \
  'let moves: Value = match &within {' \
  'let moves: Value = match &Ok::<(), ErrorBody>(()) {'
breaks 'a no of the gate is a fault' $W \
  'Err(_) => Ok(May::No),' \
  'Err(error) => Err(error),'
breaks 'the list does not say why nobody can approve it' $W \
  'line["problem"] = json!(problem);' \
  'let _ = problem;'
breaks 'one this version cannot run cannot be rejected' $G \
  'let ends_unknown = decision == Decision::Reject' \
  'let ends_unknown = decision == Decision::Approve'
breaks 'an agent may reject one this version cannot run' $G \
  '&& principal.kind == "person"' \
  '&& !principal.kind.is_empty()'
breaks 'the limits of who decides are not asked' $G \
  'if !permit.is_limited() {' \
  'if permit.ways.len() < 1000 {'
breaks 'an agent answers for itself where its person is asked' $W \
  'let theirs = self.decides_this(&person, one, others).await?;' \
  'let theirs = self.decides_this(principal, one, others).await?;'
breaks 'an agent does not say that it may not see all' $W \
  'answer["note"] = json!(ONLY_WHAT_IT_SEES);' \
  'let _ = ONLY_WHAT_IT_SEES;'
breaks 'an agent counts what it may not see' $W \
  'let sees = principal.kind == "person"' \
  'let sees = !principal.kind.is_empty()'
breaks 'an agent reads its person'\''s number as its own' $W \
  '("waiting_for_your_person", person)' \
  '("waiting", person)'
breaks 'what was not looked at is not said' $W \
  'if count > 0 || more {' \
  'if count > 0 {'
breaks 'the number does not say that it is not all' $W \
  'answer[format!("{name}_or_more")] = json!(true);' \
  'let _ = name;'
breaks 'the status does not say how many wait' $R \
  'gate.waiting_for(principal, &mut status, crate::waiting::MOST_FOR_THE_STATUS)' \
  'gate.waiting_for(principal, &mut json!({}), crate::waiting::MOST_FOR_THE_STATUS)'
breaks 'the description does not say how many wait' $D \
  'self.waiting_for(principal, &mut described, waiting::MOST_LOOKED_AT)' \
  'self.waiting_for(principal, &mut json!({}), waiting::MOST_LOOKED_AT)'
breaks 'the page goes by the approvers noted with the request' $G \
  'Some(now) => now,' \
  'Some(_) => asked["approvers"].as_array().is_some_and(|all| all.iter().any(|who| who == actor)),'
breaks 'the page shows one that waits to anyone who finds it' $G \
  'Some(now) => now,' \
  'Some(_) => true,'
breaks 'one past its time is hidden from its approver on the page' $W \
  'return Ok(None);' \
  'return Ok(Some(May::No));'
breaks 'who decided it does not see it afterwards' $G \
  '["proposed_by", "on_behalf_of", "decided_by"]' \
  '["proposed_by", "on_behalf_of"]'
breaks 'the page hides one this version cannot run' $W \
  'let ends = self.finds(principal, "approval.reject", number).await?;' \
  'let ends = false;'
breaks 'the page does not say why it cannot be approved' $G \
  'shown["problem"] = json!(problem);' \
  'let _ = problem;'
breaks 'the page offers to approve what cannot run' $G \
  'let approves = decides == Some(true) && runs;' \
  'let approves = decides == Some(true);'

breaks 'the status looks at every request' $W \
  'MOST_FOR_THE_STATUS: usize = 30;' \
  'MOST_FOR_THE_STATUS: usize = 1000;'
breaks 'the description looks at the first ones only' $W \
  'MOST_LOOKED_AT: usize = 1000;' \
  'MOST_LOOKED_AT: usize = 30;'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
