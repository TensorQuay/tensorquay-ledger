#!/usr/bin/env bash
# Breaks for the same thing asked twice (M8): each line below breaks, on purpose, a promise of it, and at least one of the tests named in
# run_tests must fail.
# Run from the repository's root, with the development database up (scripts/dev-db up):
#   verification/M8/asked-twice-mutations.sh
# Exit 1 = all caught, 2 = some missed, 3 = not restored.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
A=crates/ledger-gate/src/alike.rs
G=crates/ledger-gate/src/lib.rs
W=crates/ledger-gate/src/waiting.rs
H=crates/ledger-gate/src/handlers/approvals.rs
P=crates/ledgerd/src/page.rs
files="$A $G $W $H $P"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed. Only the tests that ask for this are built and run
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --lib --test approval_list --test alone --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test asked_twice --test approval_page --test till_guard --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --lib --no-fail-fast alike::
    scripts/capped cargo test -p ledger-gate --test approval_list --no-fail-fast another_s_request
    scripts/capped cargo test -p ledger-gate --test approval_list --no-fail-fast a_paper_is_named
    scripts/capped cargo test -p ledger-gate --test alone --no-fail-fast an_owner_s_own_no
    scripts/capped cargo test -p ledger-gate --test alone --no-fail-fast a_look_that_fails
    scripts/capped cargo test -p ledgerd --test asked_twice --no-fail-fast
    scripts/capped cargo test -p ledgerd --test till_guard --no-fail-fast an_old_shop
    scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast a_page_that_does_not_say
    scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast a_page_shown_again
    scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast of_two_presses
    scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast a_paper_the_asker
    scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast what_their_own_agent; } 2>&1 \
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
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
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

breaks 'the list of the rules reads every event' $G \
  'where v.business_id = x.business_id and v.id = x.created_event_id)) order by x.code)' \
  'where v.business_id = x.business_id and v.id::text = x.created_event_id::text)) order by x.code)'
breaks 'the sum alone is like it' $A \
  '(Some(one), Some(other)) if one != other => return false,' \
  '(Some(one), Some(other)) if one.len() > 99 && one != other => return false,'
breaks 'two customers are one' $A \
  '(true, true) => plain(one) == plain(other),' \
  '(true, true) => goods || plain(one) == plain(other),'
breaks 'one that is named and one that is not are two' $A \
  '_ => names_something || matches!(kind, InputKind::Time | InputKind::Date),' \
  '_ => matches!(kind, InputKind::Time | InputKind::Date),'
breaks 'a free word makes it another' $A \
  '|| (FREE_WORDS.contains(&name) && kind != InputKind::Choice)' \
  '|| (FREE_WORDS.contains(&name) && kind == InputKind::Flag)'
breaks 'why goods went is a free word' $A \
  '|| (FREE_WORDS.contains(&name) && kind != InputKind::Choice)' \
  '|| FREE_WORDS.contains(&name)'
breaks 'another sum is like it' $A \
  'let sum: Option<i64> = mine.get::<Option<i64>, _>(3).filter(|_| priced);' \
  'let sum: Option<i64> = mine.get::<Option<i64>, _>(3).filter(|_| priced && number.is_empty());'
breaks 'what a delivery cost counts' $A \
  '            _ => (false, None),' \
  '            _ => (true, None),'
breaks 'what waits since yesterday is not like it' $A \
  'and (p.status = '\''pending'\'' or {ITS_DAY} = $6::date)))",' \
  'and {ITS_DAY} = $6::date))",'
breaks 'what was decided on another day is like it' $A \
  'and (p.status = '\''pending'\'' or {ITS_DAY} = $6::date)))",' \
  'and (p.status <> '\''expired'\'' or {ITS_DAY} = $6::date)))",'
breaks 'an order rejected before is not told' $A \
  'and (r.again or (($7::bigint is null or p.moves is null or (p.moves -> 0 ->> '\''amount_minor'\'')::bigint = $7) \' \
  'and ((r.again and p.status is null) or (($7::bigint is null or p.moves is null or (p.moves -> 0 ->> '\''amount_minor'\'')::bigint = $7) \'
breaks 'what its asker took back is like it' $A \
  'or p.status = '\''rejected'\'' and p.decided_by <> p.proposed_by) \' \
  'or p.status = '\''rejected'\'' and p.decided_by is not null) \'
breaks 'the no of a person to their own agent is not told' $A \
  'or p.status = '\''rejected'\'' and p.decided_by <> p.proposed_by) \' \
  'or p.status = '\''rejected'\'' and p.decided_by <> p.proposed_by and p.decided_by is distinct from p.on_behalf_of) \'
breaks 'a look reads every paper of the shop' $A \
  'w.effective_at >= $3::text::timestamptz and w.effective_at < $4::text::timestamptz \' \
  'w.effective_at + interval '\''0'\'' >= $3::text::timestamptz and w.effective_at + interval '\''0'\'' < $4::text::timestamptz \'
breaks 'a look that fails loses the answer' $G \
  'match self.like_ones_of(principal, its_number).await {' \
  'match Ok::<_, ErrorBody>(match self.like_ones_of(principal, its_number).await { Ok(like) => like, Err(problem) => return problem }) {'
breaks 'a day begins in Greenwich' $A \
  '"select d.day::text, (d.day::timestamp at time zone b.time_zone)::text, \' \
  '"select d.day::text, (d.day::timestamp at time zone '\''UTC'\'')::text, \'
breaks 'a paper that was undone is like it' $A \
  'and w.status not in ('\''reversed'\'', '\''voided'\'') \' \
  'and w.status not in ('\''none'\'') \'
breaks 'a paper is told beside its request' $A \
  '.any(|one| one.request.is_some() && one.request == request)' \
  '.any(|one| one.request.is_none() && one.request == request)'
breaks 'another'\''s request is told' $A \
  'if !finds || undone || !(again || mine.asks_as(&row.get(2))) {' \
  'if undone || !(again || mine.asks_as(&row.get(2))) {'
breaks 'a paper is told to who may not read it' $A \
  'let may_read = self.reads(reader, "document.get", "number", &number);' \
  'let may_read = Some(());'
breaks 'the paper of an approved request is told to who may not read it' $A \
  '.reads(reader, "document.get", "number", paper)' \
  '.reads(reader, "approval.get", "number", paper)'
breaks 'the page is judged by what the asker sees' $A \
  '        self.seen_as(tx, &sight).await?;' \
  '        let _ = sight;'
breaks 'what the page did not show is booked' $A \
  '.find(|one| one.booked() && !pressed.shown.iter().any(|seen| seen == one.number()));' \
  '.find(|one| one.booked() && pressed.shown.len() > 99);'
breaks 'a page that shows it approves nothing either' $A \
  '.find(|one| one.booked() && !pressed.shown.iter().any(|seen| seen == one.number()));' \
  '.find(|one| one.booked());'
breaks 'a page shown again is sent back again' $A \
  'if pressed.shown.iter().any(|seen| seen == READ_AGAIN) {' \
  'if pressed.shown.len() > 99 {'
breaks 'the page shown again forgets that it was' $P \
  'shown["like_booked"] = Value::from(format!("{booked} {READ_AGAIN}"));' \
  'shown["like_booked"] = Value::from(booked.to_string());'
breaks 'two hundred are named one by one' $A \
  'if times >= MANY {' \
  'if times >= MANY * 99 {'
breaks 'what waits still is lost among the many' $A \
  'told.drain(1..times);' \
  'told.truncate(1);'
breaks 'a file looks for each of its rows' $G \
  'if !ledger_control::imports::is_row_key(key) {' \
  'if !key.is_empty() {'
breaks 'one that waits ends the press' $A \
  '.find(|one| one.booked() && !pressed.shown.iter().any(|seen| seen == one.number()));' \
  '.find(|one| !pressed.shown.iter().any(|seen| seen == one.number()));'
breaks 'the way back is not named' $A \
  'held.with_fact("take_back", back)' \
  'held'
breaks 'the request closes when its page was old' $G \
  'r.id == "approval.not-pending" || r.id == LIKE_ONE_SINCE' \
  'r.id == "approval.not-pending"'
breaks 'the answer to who asks says nothing' $G \
  'Ok(like) => held = alike::with_like_ones(held, &like, its_number),' \
  'Ok(like) => held = alike::with_like_ones(held, &like[..0], its_number),'
breaks 'a key decides what their own agent proposed' $G \
  'if (alone || their_agents) && on_page.is_none() {' \
  'if (alone || their_agents && number.is_empty()) && on_page.is_none() {'
breaks 'the list says nothing' $W \
  'alike::tell(&like, &mut line);' \
  'alike::tell(&like[..0], &mut line);'
breaks 'a request says nothing' $H \
  'crate::alike::tell(&gate.like_ones_of(principal, number).await?, &mut said);' \
  'crate::alike::tell(&gate.like_ones_of(principal, "").await?, &mut said);'
breaks 'the page says nothing' $P \
  'for like in request["like"].as_array().into_iter().flatten() {' \
  'for like in request["unlike"].as_array().into_iter().flatten() {'
breaks 'the form does not carry what the page shows' $P \
  'like = escaped(request["like_booked"].as_str().unwrap_or_default()),' \
  'like = escaped(request["unlike"].as_str().unwrap_or_default()),'
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
