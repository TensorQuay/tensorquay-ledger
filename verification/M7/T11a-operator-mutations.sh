#!/usr/bin/env bash
# The tests of M7's task 11a, tested: each line below breaks, on purpose, a promise of the operator's commands on an
# install (design m7-shared-services.md, "Task 11a in detail"; cases OPC-001 to 009). A break of scripts/ledgerd is
# tested by its own test (scripts/tests/ledgerd_test.sh), which installs, runs the commands and removes for real; a
# break of `ledgerd credential reset-owner` by the crate's test of it (crates/ledgerd/tests/init.rs).
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up and nothing unstaged in the files
# it changes (about twenty minutes):
#   verification/M7/T11a-operator-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
L=scripts/ledgerd
I=crates/ledgerd/src/init.rs
N=scripts/install
files="$L $I $N"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_rust() {
  if ! scripts/capped cargo test -q -p ledgerd --test init --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test init --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_operator() {
  if ! scripts/capped cargo build --release --quiet -p ledgerd -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/tests/ledgerd_test.sh 2>&1 | grep -E '^FAIL '
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

# --- a lost owner's credential (the crate's test) -------------------------------------------------------------------
runner=rust
breaks "the lost credential keeps working" $I \
  "        Ok(kept) => revoke_others(&pool, kept, &key, stolen).await," "        Ok(kept) if kept.is_empty() => revoke_others(&pool, kept, &key, stolen).await, Ok(_) => Ok(0),"
breaks "the new credential is revoked with the others" $I \
  "            and replace(c.id::text, '-', '') <> replace(\$1, '-', '') order by c.created_at\"," \
  "            and \$1 is not null order by c.created_at\","

# --- the script (its own test, against a throwaway install) ---------------------------------------------------------
runner=operator
breaks "the pack file is named by this machine's path" $L \
  '    args[$i]="$inside"' '    args[$i]="$path"'
breaks "the owner's password is given as a value" $L \
  '  run+=(-e LEDGER_DB_OWNER_PASSWORD_FILE=/run/secrets/owner -v "$folder/secrets/owner:/run/secrets/owner:ro")' \
  '  run+=(-e LEDGER_DB_OWNER_PASSWORD="$(cat "$folder/secrets/owner")")'
breaks "the file system is writable" $L \
  ' --pull never --read-only' ' --pull never'
breaks "the container is left behind" $L \
  'run=(docker run --rm --user' 'run=(docker run --user'
breaks "a job is given the owner's password" $L \
  'if [ "$1" = job ]; then' 'if false; then'
breaks "serve is let through" $L \
  '  migrate | init | serve)' '  migrate | init)'
breaks "the new credential is printed" $L \
  '    chmod 600 "$fresh/owner.credential"' '    cat "$fresh/owner.credential"; chmod 600 "$fresh/owner.credential"'
breaks "the caller's own credential file is taken" $L \
  '  { [ ${#args[@]} -eq 2 ] || {' '  { true || {'
breaks "a pack file that is not there is sent" $L \
  '    [ -f "$file" ] || { echo' '    true || { echo'
breaks "a name that is not an install's name is taken" $L \
  'case "$name" in *[!a-z0-9-]* | "" | -*)' 'case "$name" in "" | -*)'
breaks "the image is taken by the name it was started by" $L \
  "image=\"\$(docker inspect -f '{{.Image}}'" "image=\"\$(docker inspect -f '{{.Config.Image}}'"
breaks "the install's schema is made by whatever has the name" $N \
  '"${as_owner[@]}" "$image_id" migrate' '"${as_owner[@]}" "$image" migrate'
breaks "the service is started by the name" $N \
  '    "$image_id" serve >/dev/null' '    "$image" serve >/dev/null'
breaks "the service's image has no name of the install's own" $N \
  'docker tag "$image_id" "$own_image" ||' 'true ||'
breaks "an image that is gone is run all the same" $L \
  'docker image inspect "$image" >/dev/null 2>&1 ||' 'true ||'
breaks "an install without the font for Tamil" $N \
  '      /usr/share/fonts/truetype/noto/NotoSansTamil-Regular.ttf; do' \
  '      /nowhere/NotoSansTamil-Regular.ttf; do'

restored_ok=yes
runner=rust; run_rust | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
runner=operator; run_operator | grep -qE '^(FAIL |NOBUILD|error: could not compile)' && restored_ok=no
if [ "$restored_ok" = no ]; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
