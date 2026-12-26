#!/usr/bin/env bash
# The tests of M7's task 10b, part 2, tested: each line below breaks, on purpose, a promise of the approval page's
# sign-in, session and decision (design m7-shared-services.md, "T10b-2 in detail"; the case file's section 8, APR-005 to
# APR-012). Every break must make at least one of the page's tests fail (crates/ledgerd/tests/approval_page.rs, through
# the real service, and the page's own). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   CARGO_INCREMENTAL=0 verification/M7/T10b-page-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=migrations/0054_page_session.sql
G=crates/ledger-gate/src/lib.rs
P=crates/ledgerd/src/page.rs
files="$M $G $P"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_page() {
  if ! scripts/capped cargo test -q -p ledgerd --test approval_page --bin ledgerd --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --bin ledgerd page:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

# --- the database: codes, the lock, sessions ------------------------------------------------------------------------
breaks "fifty wrong codes lock, not five" $M \
  "  if counted >= 5 then" "  if counted >= 50 then"
breaks "a lock that ends at once" $M \
  "    update foundation.sign_in_code s set locked_until = now_at + interval '15 minutes'" \
  "    update foundation.sign_in_code s set locked_until = now_at"
breaks "the wrong codes are never counted past one" $M \
  "  if c.first_failure_at is null or c.first_failure_at <= now_at - interval '15 minutes' then" "  if true then"
breaks "the database takes a step already used" $M \
  "  if step is not null and step > c.last_step then" "  if step is not null and step >= c.last_step then"
breaks "the database takes a right step while locked out" $M \
  "  if c.locked_until > now_at then" "  if false then"
breaks "a locked-out person's secret is given out" $M \
  "  elsif c.locked_until > pg_catalog.clock_timestamp() then" "  elsif false then"
breaks "a session lasts ten hours" $M \
  "  values (b, actor, request, token, form, pg_catalog.clock_timestamp() + interval '10 minutes')" \
  "  values (b, actor, request, token, form, pg_catalog.clock_timestamp() + interval '10 hours')"
breaks "a session serves every request" $M \
  "   where p.business_id = foundation.current_business() and p.token_digest = session_token and p.request = asked" \
  "   where p.business_id = foundation.current_business() and p.token_digest = session_token"
breaks "a session past its time still serves" $M \
  "     and p.expires_at > pg_catalog.clock_timestamp() and a.status = 'active'" "     and a.status = 'active'"
breaks "any form token is taken" $M \
  "  select p.id, a.code, form_token is not null and p.form_digest = form_token, p.decision" \
  "  select p.id, a.code, true, p.decision"
breaks "another decision is taken as the same" $M \
  "  return case when was = made then 'same' else 'other' end;" "  return 'same';"
breaks "a session's decision is not kept" $M \
  "    update foundation.page_session p set decision = made, decided_at = pg_catalog.clock_timestamp()" \
  "    update foundation.page_session p set decided_at = p.decided_at"
breaks "the service role reads the sessions" $M \
  "revoke all on foundation.page_session from ledger_app;" "grant select on foundation.page_session to ledger_app;"

# --- the gate -------------------------------------------------------------------------------------------------------
breaks "anyone signed in sees the request" $G \
  '            .is_some_and(|approvers| approvers.iter().any(|who| who == actor))' '            .is_some_and(|_| true)'
breaks "a form not the session's own decides" $G \
  '        if !session.form_ok {' '        if false {'
breaks "a wrong code opens a session" $G \
  '        if outcome != "ok" {' '        if outcome == "locked" {'
breaks "a second press asks the gate again" $G \
  '            if asked["decided_by"] == json!(session.principal.actor)' '            if false'
breaks "a sealed secret opens for anyone's row" $G \
  '        format!("{}/{actor}", self.business).into_bytes()' '        format!("{}/", self.business).into_bytes()'

# --- the page -------------------------------------------------------------------------------------------------------
breaks "the session's cookie can be read by a script" $P \
  'ledger_page={token}; Path=/approve/{request}; HttpOnly; Secure; SameSite=Strict; Max-Age=600' \
  'ledger_page={token}; Path=/approve/{request}; Secure; SameSite=Strict; Max-Age=600'
breaks "the form carries the session's token, not its form token" $P \
  '            form = page_form_of(token),' '            form = token,'

restored_ok=yes
run_page | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
