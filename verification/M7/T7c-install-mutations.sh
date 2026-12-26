#!/usr/bin/env bash
# The tests of M7's task 7c, tested: each line below breaks, on purpose, a promise of the install (design
# m7-shared-services.md, "Task 7c in detail"): the listen rule's form for a container, a password given as a file, and
# the install itself. A break of the Rust code is tested by the crates' tests; a break of the install, its image or the
# backup by the install's own test (scripts/tests/install_test.sh), which installs, checks and removes for real.
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up and nothing unstaged in the files
# it changes (an install test takes a few minutes; all of it, about an hour):
#   verification/M7/T7c-install-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
S=crates/ledgerd/src/serve.rs
K=crates/ledger-kernel/src/lib.rs
I=scripts/install
B=scripts/backup
D=deploy/ledgerd.Dockerfile
files="$S $K $I $B $D"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_rust() {
  if ! scripts/capped cargo test -q -p ledgerd --bin ledgerd --test serve --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-kernel --test settings --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --bin ledgerd tests:: --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test serve --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-kernel --test settings --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

# --- the listen rule's form for a container (the crates' tests) -----------------------------------------------------
runner=rust
breaks "the container form is taken on a machine" $S \
  "        if !in_container {" "        if false {"
breaks "Docker's file does not say a container" $S \
  "    root.join(\".dockerenv\").exists() || root.join(\"run/.containerenv\").exists()" "    root.join(\"run/.containerenv\").exists()"
breaks "Podman's file does not say a container" $S \
  "    root.join(\".dockerenv\").exists() || root.join(\"run/.containerenv\").exists()" "    root.join(\".dockerenv\").exists()"
breaks "port 0 is taken" $S \
  "            Ok(port) if port != 0 && port.to_string() == written => port," "            Ok(port) if port.to_string() == written => port,"
breaks "a port written loosely is taken" $S \
  "            Ok(port) if port != 0 && port.to_string() == written => port," "            Ok(port) if port != 0 => port,"
breaks "the container form listens on the container's loopback only" $S \
  "        return Ok(SocketAddr::from(([0, 0, 0, 0], port)));" "        return Ok(SocketAddr::from(([127, 0, 0, 1], port)));"

# --- a password given as a file (the crates' tests) -----------------------------------------------------------------
breaks "the file is not read" $K \
  "    let file = lookup(&file_name).filter(|value| !value.is_empty());" "    let file: Option<String> = None;"
breaks "a password given both ways is taken" $K \
  "        (Some(_), Some(_)) => Err(format!(" "        (Some(value), Some(_)) => Ok(value), #[allow(unreachable_patterns)] (Some(_), Some(_)) => Err(format!("
breaks "the line's end is kept" $K \
  "                .strip_suffix('\n')" "                .strip_suffix('\u{0}')"
breaks "a Windows line's end is kept" $K \
  "                .map(|text| text.strip_suffix('\r').unwrap_or(text))" "                .map(|text| text)"
breaks "a file of two lines is taken" $K \
  "            if line.is_empty() || line.contains(['\n', '\r']) {" "            if line.is_empty() {"
breaks "an empty file is taken" $K \
  "            if line.is_empty() || line.contains(['\n', '\r']) {" "            if line.contains(['\n', '\r']) {"
breaks "a missing password names one way only" $K \
  "            \"the setting {name} is missing (or {file_name}, a file that holds it)\"" "            \"the setting {name} is missing\""

# --- the install, its image and the backup (the install's own test) -------------------------------------------------
runner=install
breaks "the service says nothing of where its port is published" $S \
  "            \"ledgerd: listening on every address of its container, port {}: it is reached only as far as the \\" "            \"ledgerd: listening on every address of its container, port {}: it is reached as the \\"
breaks "the image listens on its loopback" $D \
  "ENV LEDGER_LISTEN=container:7460" "ENV LEDGER_LISTEN=127.0.0.1:7460"
breaks "the service's port is published on every address" $I \
  "    -p \"127.0.0.1:\$port:7460\" --env-file" "    -p \"\$port:7460\" --env-file"
breaks "the database gets a port on the machine" $I \
  "    docker run -d --name \"\$db\" --network \"\$network\" --restart unless-stopped --pull never --shm-size 256m \\" "    docker run -d --name \"\$db\" --network \"\$network\" --restart unless-stopped --pull never --shm-size 256m -p 127.0.0.1::5432 \\"
breaks "the database is not restarted" $I \
  "    docker run -d --name \"\$db\" --network \"\$network\" --restart unless-stopped --pull never --shm-size 256m \\" "    docker run -d --name \"\$db\" --network \"\$network\" --pull never --shm-size 256m \\"
breaks "the service is not restarted" $I \
  "  docker run -d --name \"\$service\" \"\${locked[@]}\" --read-only --restart unless-stopped --network \"\$network\" \\" "  docker run -d --name \"\$service\" \"\${locked[@]}\" --read-only --network \"\$network\" \\"
breaks "the service's file system is writable" $I \
  "  docker run -d --name \"\$service\" \"\${locked[@]}\" --read-only --restart unless-stopped --network \"\$network\" \\" "  docker run -d --name \"\$service\" \"\${locked[@]}\" --restart unless-stopped --network \"\$network\" \\"
breaks "the containers keep their capabilities" $I \
  "locked=(--user \"\$as\" --cap-drop ALL --security-opt no-new-privileges --pull never)" "locked=(--user \"\$as\" --security-opt no-new-privileges --pull never)"
breaks "the containers may gain privileges" $I \
  "locked=(--user \"\$as\" --cap-drop ALL --security-opt no-new-privileges --pull never)" "locked=(--user \"\$as\" --cap-drop ALL --pull never)"
breaks "the containers are started with a pull" $I \
  "locked=(--user \"\$as\" --cap-drop ALL --security-opt no-new-privileges --pull never)" "locked=(--user \"\$as\" --cap-drop ALL --security-opt no-new-privileges --pull always)"
breaks "the containers run as the image's own user" $I \
  "locked=(--user \"\$as\" --cap-drop ALL --security-opt no-new-privileges --pull never)" "locked=(--cap-drop ALL --security-opt no-new-privileges --pull never)"
breaks "the service's password is in its settings" $I \
  "-e LEDGER_DB_APP_PASSWORD_FILE=/run/secrets/app \\" "-e LEDGER_DB_APP_PASSWORD=\"\$(secret app)\" \\"
breaks "the administrator's password is in the database's settings" $I \
  "      -e POSTGRES_PASSWORD_FILE=/run/secrets/admin \"\$pg_image\"" "      -e POSTGRES_PASSWORD=\"\$(secret admin)\" \"\$pg_image\""
breaks "a password is printed" $I \
  "say \"  its settings, passwords and the owner's credential: \$folder\"" "say \"  its settings, passwords and the owner's credential: \$folder \$(secret app)\""
breaks "the folder made loose stays loose" $I \
  "chmod 700 \"\$folder\" \"\$folder/secrets\"   # also" "chmod 755 \"\$folder\" \"\$folder/secrets\"   # also"
breaks "the settings and passwords made loose stay loose" $I \
  "chmod 600 \"\$folder/ledger.env\" \"\$folder\"/secrets/*" "chmod 644 \"\$folder/ledger.env\" \"\$folder\"/secrets/*"
breaks "the credential made loose stays loose" $I \
  "chmod 600 \"\$folder/owner.credential\"   # also" "chmod 644 \"\$folder/owner.credential\"   # also"
breaks "init is run on every install" $I \
  "if [ \"\$has_business\" = 0 ]; then" "if true; then"
breaks "a business without its credential file goes on" $I \
  "  [ -s \"\$folder/owner.credential\" ] || stop 1" "  true || stop 1"
breaks "the service is made again on every run" $I \
  "if [ \"\$current\" != \"\$service_sign\" ] || [ \"\$published\" != \"127.0.0.1:\$port\" ]; then" "if true; then"
breaks "a removal deletes the record" $I \
  "    docker volume rm \"\$volume\" >/dev/null 2>&1" "    true"
breaks "a removal with the record leaves the folder" $I \
  "    [ -d \"\$folder\" ] && rm -rf -- \"\$folder\"" "    true"
breaks "a backup by name reads the development database" $B \
  "  container=\"ledger-\$2-db\"" "  container=\"ledger-dev-db\""

restored_ok=yes
runner=rust; run_rust | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
runner=install; run_install | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
