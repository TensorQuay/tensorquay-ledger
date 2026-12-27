#!/usr/bin/env bash
# Who holds a key, and a key that guesses (milestone M8), tested: each line below breaks, on purpose, a promise of it. The
# list shows the keys that work and when they were last used, by the hour; a person takes back their own agent's; a key
# that tries thirty different things that are not there is slowed, it alone, once its secret is verified, and the owner is
# told; a sign-in taken away or replaced ends its open sessions. Every break must
# make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/keys-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="front door" verification/M8/keys-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0084_keys.sql
T=migrations/0099_kept_permissions.sql
V=crates/ledgerd/src/serve.rs
U=crates/ledgerd/src/guesses.rs
G=crates/ledger-gate/src/lib.rs
A=crates/ledger-gate/src/handlers/access.rs
P=crates/ledgerd/src/page.rs
files="$K $T $V $U $G $A $P"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --bin ledgerd --test approval_page --test keys --test shop_from_nothing --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --bin ledgerd --test keys --test approval_page --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test shop_from_nothing a_till_that_repeats 2>&1; } \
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

breaks 'a guess is counted without its secret verified' $V \
  '    let verified = what.is_some() && whose().await.is_some();' \
  '    let verified = what.is_some();'
breaks 'a resting key is told so whatever secret came with it' $V \
  '        && whose().await.is_some()' \
  '        && true'
breaks 'nothing is ever counted' $V \
  '    let verified = what.is_some() && whose().await.is_some();' \
  '    let verified = what.is_some() && whose().await.is_none();'
breaks 'an address that is not there is no guess' $V \
  '    guessed(with_status(StatusCode::NOT_FOUND, reply))' \
  '    with_status(StatusCode::NOT_FOUND, reply)'
breaks 'a method an address does not take is no guess' $V \
  '    guessed(with_status(StatusCode::METHOD_NOT_ALLOWED, reply))' \
  '    with_status(StatusCode::METHOD_NOT_ALLOWED, reply)'
breaks 'a command that is not there is no guess' $V \
  '    if service.gate.registry().command(&name).is_none() {' \
  '    if false {'
breaks 'a read that is not there is no guess' $V \
  '    if service.gate.registry().read(&name).is_none() {' \
  '    if false {'
breaks 'the front door answers anybody' $V \
  '        && matches!(service.gate.key_of(bearer(&headers)).await, Ok(Some(_)))' \
  '        && service.gate.key_of(bearer(&headers)).await.is_ok()'
breaks 'no word of how long to wait' $V \
  '        response.headers_mut().insert(header::RETRY_AFTER, wait);' \
  '        let _ = wait;'
breaks 'a resting key says nothing beside itself' $P \
  '        let Some((left, tries)) = service.guesses.rest(id, std::time::Instant::now()) else {' \
  '        let Some((left, tries)) = service.guesses.rest("", std::time::Instant::now()) else {'
breaks 'the limit is one more' $U \
  '        if tries.seen.len() < MOST {' \
  '        if tries.seen.len() <= MOST {'
breaks 'a rest never ends' $U \
  '            .filter(|(until, _)| *until > now)' \
  '            .filter(|_| true)'
breaks 'a key is used and nobody writes it down' $K \
  '     and c.last_used_hour is distinct from pg_catalog.date_trunc('\''hour'\'', pg_catalog.clock_timestamp())' \
  '     and false'
breaks 'a key that only guesses looks unused' $G \
  '        if verified.is_some() {' \
  '        if verified.is_none() {'
breaks 'a wrong secret is written down as a use' $G \
  '        if verified.is_some() {' \
  '        if verified.is_some() || !secret.is_empty() {'
breaks 'the last use to the second' $K \
  '  update foundation.credential c set last_used_hour = pg_catalog.date_trunc('\''hour'\'', pg_catalog.clock_timestamp())' \
  '  update foundation.credential c set last_used_hour = pg_catalog.date_trunc('\''second'\'', pg_catalog.clock_timestamp()) + interval '\''1 second'\'''
breaks 'a key is taken back by anybody' $K \
  '     and pg_catalog.current_setting('\''ledger.actor_id'\'', true) in (a.id::text, a.principal_id::text);' \
  '     and true;'
breaks 'the list of one person gives everybody'\''s keys' $K \
  '     and ($1 is null or pg_catalog.lower($1) in (a.code, p.code))' \
  '     and true'
breaks 'a name in large letters finds no key' $K \
  '     and ($1 is null or pg_catalog.lower($1) in (a.code, p.code))' \
  '     and ($1 is null or $1 in (a.code, p.code))'
breaks 'who manages one shop reads everybody'\''s keys' $K \
  '          or pg_catalog.current_setting('\''ledger.actor_id'\'', true) in (a.id::text, a.principal_id::text))' \
  '          or true)'
breaks 'who manages one shop reads who is enrolled everywhere' $K \
  '          or pg_catalog.current_setting('\''ledger.actor_id'\'', true) = a.id::text)' \
  '          or true)'
breaks 'a revoked sign-in leaves its sessions open' $K \
  'create trigger an_ended_enrolment_ends_its_sessions after delete on foundation.sign_in_code' \
  'create trigger an_ended_enrolment_ends_its_sessions after insert on foundation.sign_in_code'
breaks 'a new phone leaves the old one'\''s sessions open' $K \
  'create trigger a_new_enrolment_ends_the_old_sessions after update of link_id on foundation.sign_in_code' \
  'create trigger a_new_enrolment_ends_the_old_sessions after delete on foundation.sign_in_code'
breaks 'everybody'\''s sessions end with one person'\''s' $K \
  '   where p.business_id = old.business_id and p.actor_id = old.actor_id and p.expires_at > pg_catalog.clock_timestamp();' \
  '   where p.business_id = old.business_id and p.expires_at > pg_catalog.clock_timestamp();'
breaks 'a shop'\''s staff read the task about a key' $T \
  '  select ((t.subject ->> '\''credential'\'' is null and ' \
  '  select ((true and '
breaks 'an agent takes keys back' $A \
  '            if !person {' \
  '            if false {'
breaks 'revoked keys stand in the list' $G \
  '            .filter(|row| ended || row["works"] == json!(true))' \
  '            .filter(|row| ended || !row.is_null())'
breaks 'the page takes a key back without its form' $G \
  '        if !its_own {' \
  '        if false {'
breaks 'the same guess again counts again' $U \
  '        let what = self.digest.hash_one(what);' \
  '        let what = self.digest.hash_one((what, now));'
breaks 'what a read is asked makes it another guess' $V \
  '    let asked = format!("{} {}", request.method(), request.uri().path());' \
  '    let asked = format!("{} {}", request.method(), request.uri());'
breaks 'two methods of one address are one guess' $V \
  '    let asked = format!("{} {}", request.method(), request.uri().path());' \
  '    let asked = request.uri().path().to_string();'
breaks 'every tool is the same guess' $V \
  '        tool: Some(format!("tool {tool}")),' \
  '        tool: Some(tool.chars().take(0).collect()),'
breaks 'large letters make another key' $V \
  '        .map(|(id, _)| id.to_ascii_lowercase())' \
  '        .map(|(id, _)| id.to_string())'
breaks 'two dates of a key that nobody can tell apart on a phone' $P \
  '<td data-name=\"Made\">{made}</td><td data-name=\"Last used\">{used}</td>' \
  '<td>{made}</td><td>{used}</td>'
breaks 'a key'\''s last use by another clock than the shop'\''s' $G \
  "'used_at', to_char((k.key ->> 'last_used_hour')::timestamptz at time zone b.time_zone," \
  "'used_at', to_char((k.key ->> 'last_used_hour')::timestamptz at time zone 'UTC',"

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
