#!/usr/bin/env bash
# A row of a file whose request ended is asked again, or says who said no, and a held command sent again hears what became of it (milestone
# M8), tested: each line below breaks, on purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/ended-requests-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="erased" verification/M8/ended-requests-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
W=migrations/0105_ended_requests.sql
G=crates/ledger-gate/src/imports.rs
L=crates/ledger-gate/src/lib.rs
C=crates/ledger-control/src/imports.rs
S=crates/ledger-services/src/imports.rs
files="$W $G $L $C $S"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test orders --test agents_sell --test reach --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo test -q -p ledger-gate --test approvals --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledgerd --test orders --no-fail-fast an_order_whose_request 2>&1
    scripts/capped cargo test -p ledgerd --test orders --no-fail-fast a_page_booked_under 2>&1
    scripts/capped cargo test -p ledger-gate --test approvals --no-fail-fast a_held_command_sent_again 2>&1
    scripts/capped cargo test -p ledgerd --test agents_sell --no-fail-fast an_agent_s_sale_of_another_day 2>&1
    scripts/capped cargo test -p ledgerd --test reach --no-fail-fast a_booked_request_names 2>&1
    scripts/capped cargo test -p ledger-control --lib --no-fail-fast imports 2>&1; } \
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

breaks 'an expired request is the last word' $W \
  'exit when not found or asked.status in ('\''pending'\'', '\''committed'\'');' \
  'exit when not found or asked.status in ('\''pending'\'', '\''committed'\'', '\''expired'\'');'
breaks 'one refused after its yes is the last word' $W \
  'exit when not found or asked.status in ('\''pending'\'', '\''committed'\'');' \
  'exit when not found or asked.status in ('\''pending'\'', '\''committed'\'', '\''refused'\'');'
breaks 'a no is asked again' $W \
  'if asked.status = '\''rejected'\'' or asked.decided_by is null then' \
  'if asked.decided_by is null then'
breaks 'what an erasure closed is asked again' $W \
  'if asked.status = '\''rejected'\'' or asked.decided_by is null then' \
  'if asked.status = '\''rejected'\'' then'
breaks 'one that waits is asked again' $W \
  'exit when not found or asked.status in ('\''pending'\'', '\''committed'\'');' \
  'exit when not found or asked.status = '\''committed'\''; if asked.status = '\''pending'\'' then try := base || '\'':9'\''; exit; end if;'
breaks 'what was taken back is somebody'\''s no' $W \
  ''\''withdrawn'\'', p.status = '\''rejected'\'' and coalesce(p.decided_by in (p.proposed_by, p.on_behalf_of), false),' \
  ''\''withdrawn'\'', false,'
breaks 'the erasure is not named' $W \
  ''\''erased'\'', p.status <> '\''pending'\'' and p.decided_by is null)' \
  ''\''erased'\'', false)'
breaks 'its command runs under the first key' $G \
  '.get(&row)' \
  '.get(&-row)'
breaks 'an order somebody said no to is run' $G \
  '} else if let Some(why) = tried.and_then(|one| one.ended.as_ref()) {' \
  '} else if let Some(why) = tried.and_then(|one| one.ended.as_ref()).filter(|_| row < 0) {'
breaks 'a row somebody said no to is run' $C \
  'if let Some(why) = &situation.ended {' \
  'if let Some(why) = situation.ended.as_ref().filter(|why| why.is_empty()) {'
breaks 'a held command sent by hand is told that it waits' $G \
  '"expired" | "refused" => "; to ask again, send it under a new key",' \
  '"expired" | "refused" => return None,'
breaks 'a held command somebody said no to is told that it waits' $G \
  '"rejected" => "",' \
  '"rejected" => return None,'
breaks 'a row asked again keeps its refusal' $C \
  '.is_some_and(|(last, before)| of_a_try(last, before))' \
  '.is_some_and(|(last, before)| last.is_empty() && of_a_try(last, before))'
breaks 'nobody is told that the record is old' $S \
  'if behind {' \
  'if behind && plan.batch.is_empty() {'
breaks 'the same page sent again is told it too' $S \
  'recorded.is_replayed() && left(&answer["counts"]) < left(&result["counts"]);' \
  'recorded.is_replayed() && left(&answer["counts"]) <= left(&result["counts"]);'

breaks 'a held command that was booked is said to be held' $G \
  'if end["status"] != "committed" {' \
  'if end["status"] != "" {'
breaks 'a document out of reach is named' $W \
  'and d.created_event_id = p.decided_event_id and kernel.in_reach(d)))' \
  'and d.created_event_id = p.decided_event_id))'
breaks 'who asks is not told what it was booked as' $W \
  'and d.created_event_id = p.decided_event_id and kernel.in_reach(d)))' \
  'and d.created_event_id = p.request_event_id and kernel.in_reach(d)))'
breaks 'its documents are looked for with nobody signed in' $L \
  'let mut theirs = self.session(principal).await?;' \
  'let mut theirs = self.unsigned().await?;'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
