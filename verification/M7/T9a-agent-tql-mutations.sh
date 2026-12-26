#!/usr/bin/env bash
# The tests of M7's task 9a, tested: each line below breaks, on purpose, a promise of `tql` for the agent (design
# m7-shared-services.md, "Task 9a in detail"): https with TLS 1.3 only and the hybrid key exchange first, certificates
# checked against the machine's store, a proxy, the words of a certificate not trusted, and plain http only to this
# machine. Each break is tested by `tql`'s own tests and by the agent's path through a stand-in gateway and the real
# service (crates/ledgerd/tests/agent_path.rs). Every break must make at least one of them fail. The file is restored
# after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the file it changes:
#   verification/M7/T9a-agent-tql-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
T=crates/tql/src/main.rs
files="$T"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1). The agent's path runs the
# built `tql`, so it is built first.
run() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 ||
     ! scripts/capped cargo test -q -p ledgerd --test agent_path --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p tql --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p tql --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test agent_path --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL agent_path::\1/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run)"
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

# --- TLS -------------------------------------------------------------------------------------------------------------
breaks "TLS 1.2 can be agreed" $T \
  "            .filter(|suite| suite.version() == &rustls::version::TLS13)" "            .filter(|_| true)"
breaks "the hybrid key exchange is not offered" $T \
  "        kx_groups: vec![kx_group::X25519MLKEM768, kx_group::X25519]," "        kx_groups: vec![kx_group::X25519],"
breaks "X25519 is not offered to a gateway without the hybrid one" $T \
  "        kx_groups: vec![kx_group::X25519MLKEM768, kx_group::X25519]," "        kx_groups: vec![kx_group::X25519MLKEM768],"
breaks "certificates are not checked" $T \
  "        .root_certs(ureq::tls::RootCerts::PlatformVerifier)" "        .root_certs(ureq::tls::RootCerts::PlatformVerifier).disable_verification(true)"
breaks "a proxy named by the settings is not used" $T \
  "        .tls_config(tls)" "        .tls_config(tls).proxy(None)"
breaks "a certificate not trusted reads as a service that does not answer, worth retrying" $T \
  "        tls_problem(&problem, url).unwrap_or_else(|| {" "        None.unwrap_or_else(|| {"
breaks "an authority's own certificate is not named as such" $T \
  "                other if format!(\"{other:?}\").contains(\"CaUsedAsEndEntity\") => {" "                other if false => {"

# --- plain http only to this machine ---------------------------------------------------------------------------------
breaks "the rule is not asked" $T \
  "    address_allowed(url).map_err(invalid)?;" "    let _ = address_allowed(url);"
breaks "http to any machine is taken" $T \
  "    let this_machine = host == \"localhost\"" "    let this_machine = true || host == \"localhost\""
breaks "a name that starts as localhost is taken" $T \
  "    let this_machine = host == \"localhost\"" "    let this_machine = host.starts_with(\"localhost\")"
breaks "every address of this machine is taken as this machine" $T \
  "            .is_ok_and(|address| address.is_loopback());" "            .is_ok_and(|address| address.is_loopback() || address.is_unspecified());"
breaks "the part before an @ is taken as the host" $T \
  "    if authority.contains('@') {" "    if false {"
breaks "an address without its scheme is taken" $T \
  "    if written.starts_with(\"https://\") {" "    if written.starts_with(\"https://\") || !written.starts_with(\"http://\") {"
breaks "https only to this machine" $T \
  "    if written.starts_with(\"https://\") {" "    if written.starts_with(\"https://localhost\") {"
breaks "the scheme's case matters" $T \
  "    let written = url.to_ascii_lowercase();" "    let written = url.to_string();"

# --- the credential on the agent's path ------------------------------------------------------------------------------
breaks "tql sends no credential" $T \
  "    let authorization = credential.map(|credential| format!(\"Bearer {credential}\"));" "    let authorization: Option<String> = credential.and(None);"

restored_ok=yes
run | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
