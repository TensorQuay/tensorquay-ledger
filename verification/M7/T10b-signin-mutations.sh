#!/usr/bin/env bash
# The tests of M7's task 10b, part 1, tested: each line below breaks, on purpose, a promise of the approval page's
# sign-in code and its enrolment (design m7-shared-services.md, "Task 10b in detail" and "T10b-1 in detail"; the case
# file's section 8, APR-001 to APR-004). A break of the code's pure part is tested by `ledger-control`'s own tests; a
# break of the database's functions, the gate or the page by the page's tests through the real service
# (crates/ledgerd/tests/approval_page.rs) and the page's own. Every break must make at least one of them fail. The
# files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   CARGO_INCREMENTAL=0 verification/M7/T10b-signin-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=crates/ledger-control/src/signin.rs
M=migrations/0053_sign_in.sql
# control.sign_ins is restated there (M8)
N=migrations/0084_keys.sql
G=crates/ledger-gate/src/lib.rs
A=crates/ledger-gate/src/handlers/access.rs
P=crates/ledgerd/src/page.rs
files="$C $M $N $G $A $P"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_pure() {
  if ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --lib signin:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_page() {
  if ! scripts/capped cargo test -q -p ledgerd --test approval_page --bin ledgerd --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --bin ledgerd page:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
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

# --- the code itself (ledger-control's own tests) -------------------------------------------------------------------
runner=pure
breaks "a code two steps late is taken" $C \
  '        [here.checked_sub(1), Some(here), here.checked_add(1)]' \
  '        [here.checked_sub(2), here.checked_sub(1), Some(here), here.checked_add(1)]'
breaks "a code works twice" $C \
  '            .filter(|step| last_step.is_none_or(|last| *step > last))' \
  '            .filter(|step| last_step.is_none_or(|last| *step >= last))'
breaks "the truncation takes the wrong offset" $C \
  '        let offset = usize::from(hash[hash.len() - 1] & 0x0f);' '        let offset = usize::from(hash[hash.len() - 1] & 0x07);'
breaks "the truncation keeps the sign bit" $C \
  '            hash[offset] & 0x7f,' '            hash[offset],'
breaks "a code is not padded to its digits" $C \
  '        format!("{code:0width$}", width = self.digits as usize)' '        format!("{code}")'
breaks "a code typed with a dash is taken" $C \
  "    let typed: String = code.chars().filter(|c| *c != ' ').collect();" \
  "    let typed: String = code.chars().filter(|c| *c != ' ' && *c != '-').collect();"
breaks "a code of more digits is taken" $C \
  '    (typed.len() == digits as usize && typed.bytes().all(|b| b.is_ascii_digit())).then_some(typed)' \
  '    (typed.len() >= digits as usize && typed.bytes().all(|b| b.is_ascii_digit())).then_some(typed)'
breaks "a key file of two line ends is taken" $C \
  "        let hex = text.strip_suffix('\\n').unwrap_or(text);" '        let hex = text.trim_end();'
breaks "the key's name is the key" $C \
  '        let key_id = Sha512::digest(&bytes)[..8]' '        let key_id = bytes[..8]'
breaks "every seal has the same nonce" $C \
  '        getrandom::fill(&mut nonce).expect("the operating system gives random bytes");' '        nonce.fill(7);'
breaks "a token is kept as its SHA-256" $C \
  '    Sha512::digest(token.as_bytes()).to_vec()' '    Sha256::digest(token.as_bytes()).to_vec()'

# --- the database's functions (the page's tests) --------------------------------------------------------------------
runner=page
breaks "an agent is enrolled" $M \
  "  if who.kind <> 'person' then" "  if who.kind = 'nobody' then"
breaks "a disabled person is enrolled" $M \
  "  if who.status <> 'active' then" "  if false then"
breaks "a link lasts ten days" $M \
  "  expires timestamptz := pg_catalog.clock_timestamp() + interval '24 hours';" \
  "  expires timestamptz := pg_catalog.clock_timestamp() + interval '240 hours';"
breaks "the database opens a link twice" $M \
  "  if l.opened_at is not null then" "  if false then"
breaks "the database opens an expired link" $M \
  "  if l.expires_at <= pg_catalog.clock_timestamp() or l.kind <> 'person' or l.actor_status <> 'active' then" \
  "  if false then"
breaks "an opened link past its 24 hours waits for a code" $M \
  "  elsif l.expires_at <= pg_catalog.clock_timestamp() or l.kind <> 'person' or l.actor_status <> 'active' then" \
  "  elsif false then"
breaks "a second enrolment does not replace the first" $M \
  '     set secret_sealed = excluded.secret_sealed, seal_alg = excluded.seal_alg, key_id = excluded.key_id,' \
  '     set seal_alg = excluded.seal_alg, key_id = excluded.key_id,'
breaks "a confirmed link is not marked used" $M \
  '  update foundation.sign_in_link x set confirmed_event_id = ev where x.business_id = b and x.id = l.id;' '  perform 1;'
breaks "a revocation leaves the enrolment" $M \
  '  delete from foundation.sign_in_code s where s.business_id = b and s.actor_id = who.id;' '  perform 1;'
breaks "a revocation leaves the person's links open" $M \
  '  update foundation.sign_in_link x set expires_at = least(x.expires_at, pg_catalog.clock_timestamp())' \
  '  update foundation.sign_in_link x set expires_at = x.expires_at'
breaks "the list gives the sealed secret" $N \
  "           'actor', a.code, 'hash_alg', s.hash_alg, 'digits', s.digits, 'period', s.period," \
  "           'actor', a.code, 'hash_alg', s.hash_alg, 'secret', s.secret_sealed, 'period', s.period,"
breaks "the service role reads the tables" $M \
  'revoke all on foundation.sign_in_link, foundation.sign_in_code from ledger_app;' \
  'grant select on foundation.sign_in_link, foundation.sign_in_code to ledger_app;'

# --- the gate (the page's tests) ------------------------------------------------------------------------------------
breaks "a link opened and waiting is unknown, not opened" $G \
  '            ("waiting" | "used", _) => return Ok(Enrolment::Opened),' '            ("used", _) => return Ok(Enrolment::Opened),'
breaks "any code confirms" $G \
  '        let Some(step) = totp.check(&secret, now, code, None) else {' '        let Some(step) = Some(totp.step(now)) else {'
breaks "a wrong code is not in the access log as one" $G \
  "            sqlx::query(\"select control.log_access('sign-in-code-failed', \$1)\")" \
  "            sqlx::query(\"select control.log_access('sign-in-failed', \$1)\")"
breaks "a ledger with no key enrols" $A \
  '            if step.page.is_none() {' '            if false {'
breaks "the link shown is not its token" $A \
  '                    format!("{}/approve/enrol/{token}", step.public.unwrap_or_default()),' \
  '                    format!("{}/approve/enrol/{digest}", step.public.unwrap_or_default()),'
breaks "the confirmation's event keeps the step" $A \
  '        json!({"link": inputs["link"]})' '        inputs.clone()'

# --- the page (the page's tests and its own) ------------------------------------------------------------------------
breaks "the page may be framed" $P \
  "            \"default-src 'none'; style-src 'sha256-{}'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'\"," \
  "            \"default-src 'none'; style-src 'sha256-{}'; form-action 'self'; base-uri 'none'\","
breaks "the page is cached" $P \
  '    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));' \
  '    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private"));'
breaks "the page sends its address on" $P \
  '        HeaderValue::from_static("same-origin"),' '        HeaderValue::from_static("origin"),'
breaks "the page lets its type be guessed" $P \
  '        HeaderValue::from_static("nosniff"),' '        HeaderValue::from_static("none"),'
breaks "a name with markup is not escaped" $P \
  "            '<' => \"&lt;\".to_string()," "            '<' => \"<\".to_string(),"
breaks "a form from another site is taken" $P \
  '    origin == "null" || named != host' '    origin == "null"'

restored_ok=yes
runner=pure; run_pure | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
runner=page; run_page | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
