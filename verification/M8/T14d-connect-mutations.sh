#!/usr/bin/env bash
# "Connect my agent" (M8, task T14d; decision 0019, point 8), tested: each line below breaks, on purpose, a promise of
# the connect page or of `credential.connect` (cases CON-001 to CON-003). Every break must make at least one of the
# three connect tests of crates/ledgerd/tests/approval_page.rs fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes
# (about five minutes):
#   verification/M8/T14d-connect-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
H=crates/ledger-gate/src/handlers/access.rs
G=crates/ledger-gate/src/lib.rs
P=crates/ledgerd/src/page.rs
files="$H $G $P"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_rust() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast -- \
    a_person_makes_a_key_for_their_own_agent_shown_once only_a_person_makes_a_key_and_only_for_their_own_agent \
    a_connect_sign_in_serves_the_connect_page_only 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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
breaks "an agent makes a key (the asker's kind is not looked at)" $H \
  '            if kind != "person" {' '            if kind == "nobody" {'
breaks "a person makes a key for any agent, another person's too" $H \
  '                Some(agent) if mine.iter().any(|own| own == agent) => agent.to_string(),' \
  '                Some(agent) => agent.to_string(),'
breaks "the key is made for the person, not for their agent" $H \
  '                json!({"actor": agent, "label": label, "secret": random}),' \
  '                json!({"actor": who, "label": label, "secret": random}),'
breaks "the page takes another session's form token" $G \
  '            Some(session) if session.form_ok => session,' '            Some(session) => session,'
breaks "every press sends the same key, so the second makes no new key" $G \
  '        let key = format!("connect-{}-{once}", session.id);' \
  '        let key = String::from("connect");'
breaks "a connect sign-in opens a request's page" $P \
  '        .sign_in_on_page(actor.trim(), &code, CONNECT)' '        .sign_in_on_page(actor.trim(), &code, "APR-000001")'
breaks "a request's session opens the connect page" $P \
  '        Some(token) => match service.gate.page_session(&token, CONNECT, None).await {' \
  '        Some(token) => match service.gate.page_session(&token, "APR-000001", None).await {'
breaks "the connect cookie goes to every path of the ledger" $P \
  '"ledger_page={token}; Path=/connect; HttpOnly; Secure; SameSite=Strict; Max-Age=600"' \
  '"ledger_page={token}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=600"'
breaks "a key form from another site is taken" $P \
  '    let (false, Some(form)) = (from_elsewhere(&headers), form) else {' \
  '    let (_, Some(form)) = (from_elsewhere(&headers), form) else {'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
