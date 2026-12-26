#!/usr/bin/env bash
# The tests of M7's task 10a, tested: each line below breaks, on purpose, a promise of the https address (design
# m7-shared-services.md, "Task 10a in detail"; decision 0014): tql's words for a machine that trusts no authority, and
# the proxy the install puts in front of the service. A break of tql is tested by its own tests; a break of the
# install or the proxy's image by the install's own test (scripts/tests/install_test.sh), which installs, checks and
# removes for real. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker up and nothing unstaged in the files it changes (an install test
# takes a few minutes; all of it, about two hours):
#   verification/M7/T10a-tls-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
T=crates/tql/src/main.rs
I=scripts/install
D=deploy/ledger-tls.Dockerfile
files="$T $I $D"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_rust() {
  if ! scripts/capped cargo test -q -p tql --test tql --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p tql --test tql --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_install() {
  if ! scripts/capped cargo build --release --quiet -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/tests/install_test.sh 2>&1 | grep -E '^FAIL '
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

# --- tql: a machine that trusts no authority (tql's own tests) ------------------------------------------------------
runner=rust
breaks "a machine that trusts no authority is told only that the service is not trusted" $T \
  "        rustls::Error::General(text) if text.contains(\"No CA certificates\") => failed(" \
  "        rustls::Error::General(text) if text.contains(\"No CA certificates at all\") => failed("

# --- the proxy's settings (the install's own test) ------------------------------------------------------------------
runner=install
breaks "TLS 1.2 is allowed" $I \
  'protocols tls1.3" "' 'protocols tls1.2 tls1.3" "'
breaks "the classic key exchange is allowed" $I \
  'curves x25519mlkem768" "' 'curves x25519mlkem768 x25519" "'
breaks "the proxy's admin endpoint is on" $I \
  'admin off" "' 'admin localhost:2019" "'
breaks "the proxy redirects plain http, on a port of its own" $I \
  'auto_https disable_redirects"' 'debug"'
breaks "the proxy tries to put its root in the container's trust store" $I \
  'skip_install_trust" "' 'debug" "'
breaks "the proxy saves a copy of its settings" $I \
  'persist_config off" "' 'debug" "'
breaks "the proxy passes requests to another port" $I \
  'reverse_proxy $service:7460"' 'reverse_proxy $service:7461"'
breaks "the proxy's settings are left readable to others" $I \
  '  chmod 600 "$folder/Caddyfile"' '  chmod 644 "$folder/Caddyfile"'

# --- the proxy's container (the install's own test) -----------------------------------------------------------------
breaks "the proxy's port is published on every address" $I \
  '-p "$https_address:$https_port:8443"' '-p "$https_port:8443"'
breaks "the proxy keeps its capabilities" $I \
  '    docker run -d --name "$tls" "${locked[@]}" --read-only' \
  '    docker run -d --name "$tls" --user "$as" --security-opt no-new-privileges --pull never --read-only'
breaks "the proxy may gain privileges" $I \
  '    docker run -d --name "$tls" "${locked[@]}" --read-only' \
  '    docker run -d --name "$tls" --user "$as" --cap-drop ALL --pull never --read-only'
breaks "the proxy's file system is writable" $I \
  '    docker run -d --name "$tls" "${locked[@]}" --read-only --restart' '    docker run -d --name "$tls" "${locked[@]}" --restart'
breaks "the proxy is not restarted" $I \
  '--name "$tls" "${locked[@]}" --read-only --restart unless-stopped --network' '--name "$tls" "${locked[@]}" --read-only --network'
breaks "the authority is kept in the container, not its volume" $I \
  '-v "$tls_volume:/data" -v' '--tmpfs /data -v'
breaks "the proxy is made again on every run" $I \
  "  if [ \"\$(docker inspect -f '{{index .Config.Labels \"ledger.tls\"}}' \"\$tls\" 2>/dev/null)\" != \"\$tls_sign\" ]; then" \
  "  if true; then"
breaks "a stopped proxy is not started" $I \
  "  elif [ \"\$(docker inspect -f '{{.State.Running}}' \"\$tls\")\" != true ]; then" "  elif false; then"
breaks "the authority's root is not copied" $I \
  '    docker cp "$tls:/data/caddy/pki/authorities/local/root.crt" "$folder/tls-root.crt" >/dev/null 2>&1 && break' \
  '    false && break'
breaks "the root is left readable to others" $I \
  '  chmod 600 "$folder/tls-root.crt"' '  chmod 644 "$folder/tls-root.crt"'

# --- the proxy's address and port (the install's own test) ----------------------------------------------------------
breaks "0.0.0.0 is taken" $I \
  '  [ "$https_address" != 0.0.0.0 ] || stop 64' '  true || stop 64'
breaks "an https port in use is taken" $I \
  '    stop 1 "the port $https_port of $https_address is in use' '    say "the port $https_port of $https_address is in use'
breaks "the proxy's own port counts as in use" $I \
  '  if [ "$tls_published" != "$https_address:$https_port" ] &&' '  if true &&'

# --- without --https, and removed (the install's own test) ----------------------------------------------------------
breaks "without --https, the proxy stays" $I \
  'elif docker container inspect "$tls" >/dev/null 2>&1; then' 'elif false; then'
breaks "a removal leaves the proxy" $I \
  '  docker rm -f "$service" "$db" "$service-init" "$tls" >/dev/null 2>&1' '  docker rm -f "$service" "$db" "$service-init" >/dev/null 2>&1'
breaks "a removal deletes the authority" $I \
  '  docker rm -f "$service" "$db" "$service-init" "$tls" >/dev/null 2>&1' \
  '  docker rm -f "$service" "$db" "$service-init" "$tls" >/dev/null 2>&1; docker volume rm "$tls_volume" >/dev/null 2>&1'
breaks "a removal with the record keeps the authority" $I \
  '    docker volume rm "$tls_volume" >/dev/null 2>&1' '    true'

# --- the proxy's image (the install's own test) ---------------------------------------------------------------------
breaks "the image's binary keeps its file capability" $D \
  'RUN cp /usr/bin/caddy /tmp/caddy && mv /tmp/caddy /usr/bin/caddy' 'RUN true'

restored_ok=yes
runner=rust; run_rust | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
runner=install; run_install | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
