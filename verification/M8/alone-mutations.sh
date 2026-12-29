#!/usr/bin/env bash
# A business of one person (milestone M8, task 11), tested: each line below breaks, on purpose, a promise of it. What a rule holds is another
# person's to approve as long as there is one who could; else the agent's person decides, and a person's own word counts. Every break must
# make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/alone-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="a person" verification/M8/alone-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=crates/ledger-gate/src/lib.rs
R=crates/ledger-control/src/rules.rs
W=crates/ledger-gate/src/waiting.rs
D=crates/ledger-gate/src/describe.rs
P=crates/ledgerd/src/page.rs
M=migrations/0101_who_may_approve.sql
files="$G $R $W $D $P $M"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test alone --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --lib --no-fail-fast rules::
    scripts/capped cargo test -p ledger-gate --test alone --no-fail-fast
    scripts/capped cargo test -p ledgerd --test approval_page who_is_alone --no-fail-fast; } 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
missed=0; caught=0; matched=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  matched=$((matched+1))
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks 'who decides is not asked again: nobody else is taken for granted' $G \
  'if alone && let Some(other) = self.another_could(number, asked, others).await? {' \
  'if alone && number.is_empty() && let Some(other) = self.another_could(number, asked, others).await? {'
breaks 'nobody ever decides what their own agent asked' $G \
  'if alone && let Some(other) = self.another_could(number, asked, others).await? {' \
  'if alone && let Some(other) = Some("another") {'
breaks 'whoever may approve counts, able to run it or not' $G \
  'Ok(waiting::may(may)?.decides())' \
  'Ok(waiting::may(may)?.decides() || !who.is_empty())'
breaks 'what somebody asked themselves is never theirs' $G \
  'if own && proposed {' \
  'if own {'
breaks 'a key decides where there is a page' $G \
  'if (alone || their_agents) && on_page.is_none() {' \
  'if (alone || their_agents) && on_page.is_some() {'
breaks 'the answer doesn'\''t say that a key decided' $G \
  'done.warnings.extend(by_key);' \
  'let _ = by_key;'
breaks 'the history doesn'\''t say that there was no other' $G \
  'if approval.alone {' \
  'if approval.alone && approval.given && approval.request.is_empty() {'
breaks 'the list doesn'\''t say that nobody else could' $W \
  'if matches!(yours, May::Alone) {' \
  'if matches!(yours, May::No) {'
breaks 'the page doesn'\''t say why it is theirs' $P \
  'if may["approve"] == true && may["nobody_else"] == true {' \
  'if may["approve"] == true && may["nobody_else"] == "yes" {'
breaks 'who may approve nothing is asked where it lands in no shop' $M \
  'pg_catalog.jsonb_array_length(coalesce(a -> '\''units'\'', '\''[]'\''::jsonb)) > 0 or exists (' \
  'true or exists ('
breaks 'somebody alone reads that rules hold them' $D \
  'Ok((!others).then(|| {' \
  'Ok((others && person.is_empty()).then(|| {'
breaks 'the agent is told that nobody may approve' $G \
  'if !a_list(&others)?.is_empty() {' \
  'if !a_list(&others)?.is_empty() || !own {'
breaks 'the person is named beside those who could' $G \
  'if !a_list(&others)?.is_empty() {' \
  'if a_list(&others)?.len() > 99 {'
breaks 'a person alone still waits for nobody' $G \
  'let own_word = principal.kind == "person" && approval.is_none();' \
  'let own_word = false;'
breaks 'the word of a person counts beside a manager too' $G \
  '&& a_list(&who_approves(&mut tx, &json!(landed), &principal.actor, None, false).await?)?' \
  '&& Vec::<Value>::new()'
breaks 'the word of an agent counts as that of its person' $G \
  'let own_word = principal.kind == "person" && approval.is_none();' \
  'let own_word = approval.is_none();' \
  'a_list(&who_approves(&mut tx, &json!(landed), &principal.actor, None, false).await?)?' \
  'a_list(&who_approves(&mut tx, &json!(landed), &principal.actor, None, false).await?)?.iter().filter(|one| one.as_str() != principal.on_behalf_of.as_deref()).collect::<Vec<_>>()'
breaks 'the event does not say that nobody was asked' $G \
  'if !nobody_to_ask.is_empty() {' \
  'if nobody_to_ask.len() > 99 {'
breaks 'the person is not told of the rule' $R \
  'told.chain(warnings.iter().cloned()).collect()' \
  'told.take(0).chain(warnings.iter().cloned()).collect()'
breaks 'an effect this program does not know gives way as well' $R \
  'rules.iter().all(|rule| rule["effect"] == "approval")' \
  '!rules.is_empty()'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
