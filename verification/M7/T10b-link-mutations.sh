#!/usr/bin/env bash
# The tests of M7's task 10b, part 3, tested: each line below breaks, on purpose, a promise of the approval link, the
# skill and the install (design m7-shared-services.md, "T10b-3 in detail"; the case file's section 8, APR-013 to
# APR-015). A break of the service, the gate or tql is tested by the page's tests through the real service; a break of
# the skill by its own tests; a break of the install by the install's own test, which installs, checks and removes for
# real. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files
# it changes:
#   CARGO_INCREMENTAL=0 verification/M7/T10b-link-mutations.sh
# or only some of its parts (page, skill, install), as the install needs Docker and minutes for each break:
#   PARTS="page skill" verification/M7/T10b-link-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
PARTS="${PARTS:-page skill install}"
for p in $PARTS; do case "$p" in page|skill|install) ;; *) echo "no part is called $p: page, skill, install" >&2; exit 64 ;; esac; done
asked() { [[ " $PARTS " == *" $1 "* ]]; }
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
S=crates/ledgerd/src/serve.rs
G=crates/ledger-gate/src/lib.rs
A=crates/ledger-gate/src/handlers/access.rs
T=crates/tql/src/main.rs
K=agent/ledger/SKILL.md
I=scripts/install
files="$S $G $A $T $K $I"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_page() {
  if ! scripts/capped cargo build -q --tests -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_skill() {
  scripts/capped cargo test -p ledgerd --test agent_skill --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_install() {
  if ! scripts/capped cargo build --release --quiet -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/tests/install_test.sh 2>&1 | grep -E '^FAIL '
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  asked "$runner" || return 0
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

# --- the address and the link (the page's tests) --------------------------------------------------------------------
runner=page
breaks "an address of plain http is taken" $S \
  '    let rest = text.strip_prefix("https://").ok_or_else(refused)?;' \
  '    let rest = text.split_once("://").map_or(text, |(_, rest)| rest);'
breaks "a trailing slash is refused" $S \
  "    let rest = rest.strip_suffix('/').unwrap_or(rest);" '    let rest = rest;'
breaks "a host with a user or a space is taken" $S \
  "            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')" '            .all(|_| true)'
breaks "port 0 or 99999 is taken" $S \
  '            .is_ok_and(|n| n != 0 && n.to_string() == port)' '            .is_ok_and(|_| true) || true'
breaks "the service does not give the gate its address" $S \
  '                Some(public) => gate.with_public_url(public),' '                Some(_) => gate,'
breaks "a held answer carries no link" $G \
  '                held.with_fact("approval_url", format!("{public}/approve/{number}"))' '                { let _ = (public, number); held }'
breaks "a held command sent again carries no link" $G \
  '                        &result["request"],' '                        &Value::Null,'
breaks "an enrolment link is only a path" $A \
  '                    format!("{}/approve/enrol/{token}", step.public.unwrap_or_default()),' \
  '                    format!("{}/approve/enrol/{token}", ""),'
breaks "tql does not show the link" $T \
  '                shown.push_str(&format!("approve at {link}\n"));' '                let _ = link;'

# --- the skill (its own tests) --------------------------------------------------------------------------------------
runner=skill
breaks "the skill does not give the person the link" $K \
  '  When the answer has `approval_url`, give them that link: they decide there.' \
  '  When the answer has a link, give them that link: they decide there.'
breaks "the skill lets the agent open the link and ask for a code" $K \
  "- Never open the approval link yourself, and never ask anyone for a sign-in code: both are the person's alone." \
  "- Leave the approval link to the person: it is theirs alone."

# --- the install (its own test) -------------------------------------------------------------------------------------
runner=install
breaks "the page's key is not made" $I \
  "[ -s \"\$folder/secrets/page\" ] || ( umask 077; head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \\n' > \"\$folder/secrets/page\" )" \
  'true'
breaks "the page's key is made again on every run" $I \
  '[ -s "$folder/secrets/page" ] || ( umask 077;' 'true && ( umask 077;'
breaks "the service is not given the page's key" $I \
  '    -v "$folder/secrets/page:/run/secrets/page:ro" -v "$fonts:/fonts:ro" "${public_env[@]}" \' \
  '    -v "$fonts:/fonts:ro" "${public_env[@]}" \'
breaks "the service is not given its https address" $I \
  '[ -n "$https" ] && public_env=(-e "LEDGER_PUBLIC_URL=https://$https:$https_port")' 'true'
breaks "the service keeps its address after a run without --https" $I \
  "service_sign=\"\$(printf '%s\\n' \"\$image_id\" \"127.0.0.1:\$port\" \"\${public_env[*]}\" page fonts | sha256sum | cut -c1-64)\"" \
  "service_sign=\"\$(printf '%s\\n' \"\$image_id\" \"127.0.0.1:\$port\" page fonts | sha256sum | cut -c1-64)\""
breaks "the owner's enrolment link is made on every run" $I \
  '  if [ ! -e "$folder/owner-enrol.url" ]; then' '  if true; then'
breaks "the owner's enrolment link is printed" $I \
  'say "  the owner'"'"'s enrolment link for the approval page, for 24 hours: $folder/owner-enrol.url"' \
  'say "  the owner'"'"'s enrolment link for the approval page, for 24 hours: $(cat "$folder/owner-enrol.url")"'

restored_ok=yes
asked page && run_page | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
asked skill && run_skill | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
asked install && run_install | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "parts: $PARTS"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
