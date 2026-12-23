#!/usr/bin/env bash
# Reading one's own request (case GAT-029), tested: each line below breaks, on purpose, the promise that whoever made
# a request may read it, and no one else without the approval right. Every break must make at least one test of
# crates/ledger-gate/tests/own_requests.rs fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/H1-own-requests-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=crates/ledger-gate/src/lib.rs
A=crates/ledger-gate/src/handlers/approvals.rs
files="$G $A"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
run_rust() {
  if ! scripts/capped cargo build -q -p ledger-gate --test own_requests >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test own_requests --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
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

runner=rust
breaks "no one may read the request they made" $G \
  '            (proposed && for_the_same) || made_for' '            (proposed && for_the_same) && made_for'
breaks "anyone may read any request" $G \
  '                Ok(false) => return Reply::error(&correlation, error),' '                Ok(false) => {}'
breaks "the agent that proposed it may not read it" $G \
  '            let proposed = principal.actor == proposer;' '            let proposed = principal.actor == proposer && person.is_none();'
breaks "the person it was made for may not read it" $G \
  '            let made_for = person.as_ref() == Some(&principal.actor);' '            let made_for = false;'
breaks "an agent acting for someone else still reads it" $G \
  '            let for_the_same = principal.on_behalf_of == person;' '            let for_the_same = true;'
breaks "any agent of the person reads it" $G \
  '            let made_for = person.as_ref() == Some(&principal.actor);' \
  '            let made_for = person.as_ref() == Some(&principal.actor) || (person.is_some() && principal.on_behalf_of == person);'
breaks "an agent reads what its person proposed directly" $G \
  '            let proposed = principal.actor == proposer;' \
  '            let proposed = principal.actor == proposer || principal.on_behalf_of.as_ref() == Some(&proposer); let for_the_same_or = principal.on_behalf_of.as_ref() == Some(&proposer); if for_the_same_or { return true; }'
breaks "a request that does not exist is told apart from another's" $G \
  '        Ok(row.is_some_and(|row| {' '        Ok(row.is_none_or(|row| {'
breaks "the event named is not the one that decided it" $G \
  'v.id = p.decided_event_id \' 'v.id = p.request_event_id \'
breaks "the description does not say who may read it" $A \
  '; whoever made the request may read it, and the person their agent made it for' ''

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
