#!/usr/bin/env bash
# Tests of scripts/break-again and of the word it gives scripts/capped (BLD-027): a break is run again by the tests that saw
# it last time, and by every test before it is called missed. Nothing is built here.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"
# A commit hands its own repository and index to its hooks: the scratch repository below must not write into them (BLD-028).
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT

# A scratch repository, and a `cargo` of its own that builds nothing: a test fails when its word is broken in the source,
# and only those whose names hold a word behind `--` are run. What it was called with is kept.
r="$tmp/again"; mkdir -p "$r/scripts" "$r/bin" "$r/crates/a/src" "$r/crates/b/tests" "$r/verification/M1/evidence"
cp "$root/scripts/capped" "$root/scripts/break-again" "$r/scripts/"
printf 'one\ntwo\nthree\nfour\n' > "$r/crates/a/src/lib.rs"
printf 'fn sees_one() {}\nfn sees_one_too() {}\nfn sees_two_now() {}\nfn sees_three() {}\nfn blind() {}\n' > "$r/crates/b/tests/t.rs"
cat > "$r/bin/cargo" <<'EOF'
#!/usr/bin/env bash
echo "$*" >> "$CALLS"
[ "$1" = test ] || exit 0
[ -z "${SLOW:-}" ] || sleep 20
all=yes; names=(); for word in "$@"; do [ "$all" = no ] && names+=("$word"); [ "$word" = -- ] && all=no; done
for pair in sees_one:one sees_one_too:one sees_two_now:two sees_three:three blind:nothing; do
  test="${pair%%:*}"; asked=$all; for name in "${names[@]}"; do [[ "$test" == *"$name"* ]] && asked=yes; done
  [ "$asked" = yes ] || continue
  if grep -q "^broken ${pair##*:}$" crates/a/src/lib.rs; then echo "test $test ... FAILED"; else echo "test $test ... ok"; fi
done
EOF
cat > "$r/verification/M1/T1-mutations.sh" <<'EOF'
#!/usr/bin/env bash
set -u
F=crates/a/src/lib.rs
restore() { git checkout -q -- $F; }
trap restore EXIT
run_tests() {
  if ! scripts/capped cargo build -q --tests >/dev/null 2>&1; then echo NOBUILD; return; fi
  scripts/capped cargo test --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p'
}
missed=0; caught=0
breaks() {
  local what="$1" src="$2" from="$3" to="$4" out failed
  sed -i "s/^$from$/$to/" "$src"
  out="$(run_tests)"
  restore
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}
breaks 'the first isn'\''t kept' $F 'one' 'broken one'
breaks "the second's test was renamed" $F 'two' 'broken two'
breaks 'the third is seen by another' $F 'three' 'broken three'
breaks 'the fourth is seen by nobody' $F 'four' 'broken four'
if run_tests | grep -q '^FAIL '; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
EOF
record() { # name, the hour, then for each break its words and the test that saw it
  local file="$r/verification/M1/evidence/$1.red.log"
  printf '# evidence: %s (red)\n# command: verification/M1/T1-mutations.sh\n# when: 2026-01-01T%s:00:00Z\n# ----\n' "$1" "$2" > "$file"
  shift 2
  while [ $# -gt 1 ]; do printf 'CAUGHT   %s: 1 test(s) fail\n           %s\n' "$1" "$2" >> "$file"; shift 2; done
}
record older 03 "the first isn't kept" blind
record newer 04 "the first isn't kept" sees_one_too "the second's test was renamed" sees_two "the third is seen by another" blind \
  "the fourth is seen by nobody" sees_one
chmod +x "$r/bin/cargo"; ( cd "$r" && git init -q . && git add -A )
again() { ( cd "$r" && : > "$tmp/calls" && CALLS="$tmp/calls" PATH="$r/bin:$PATH" scripts/break-again verification/M1/T1-mutations.sh "$@" 2>&1; echo "exit $?" ); }
holds() { # name, what was said, what must stand in it, whole lines
  local name="$1" said="$2" line; shift 2
  for line in "$@"; do grep -qxF -- "$line" <<<"$said" || { no "$name (not said: $line; but: $(tail -3 <<<"$said" | tr '\n' '|'))"; return; }; done; ok "$name"
}
holds "a break is caught by the test of the newest record, and no other is asked" "$(again 'first')" \
  "CAUGHT   the first isn't kept: 1 test(s) fail (asked the tests of last time)" "           sees_one_too" "exit 1" \
  "breaks: 1 caught (1 by the tests of last time, 0 by every test), 0 missed or not run"
if [ "$(sort -u "$tmp/calls")" = "$(printf 'build -q --tests\ntest --no-fail-fast -- sees_one_too')" ]; then
  ok "the build is the script's own, and the last look asks the same test"
else no "the build is the script's own, and the last look asks the same test ($(sort -u "$tmp/calls" | tr '\n' '|'))"; fi
holds "a break whose test was renamed is asked of every test" "$(again 'second')" \
  "CAUGHT   the second's test was renamed: 1 test(s) fail (asked every test)" "           sees_two_now" "exit 1"
holds "a break its test sees no more is asked of every test" "$(again 'third')" \
  "again    the third is seen by another: with every test" \
  "CAUGHT   the third is seen by another: 1 test(s) fail (asked every test)" "           sees_three" "exit 1"
holds "a break that nobody sees is missed" "$(again)" "MISSED   the fourth is seen by nobody: no test fails" "exit 2" \
  "breaks: 3 caught (1 by the tests of last time, 2 by every test), 1 missed or not run"
holds "no break holds the words" "$(again 'fifth')" "no break of verification/M1/T1-mutations.sh holds fifth" "exit 64"
if [ -z "$(cd "$r" && git diff --name-only)" ]; then ok "the sources are as they were"; else no "the sources are as they were"; fi
( cd "$r" && CALLS="$tmp/calls" SLOW=1 PATH="$r/bin:$PATH" exec scripts/break-again verification/M1/T1-mutations.sh first ) >/dev/null 2>&1 & slow=$!
for _ in $(seq 1 100); do grep -q '^broken one$' "$r/crates/a/src/lib.rs" && break; sleep 0.1; done
broken="$(cd "$r" && git diff --name-only)"; kill -TERM $slow; wait $slow; code=$?
if [ -n "$broken" ] && [ $code = 143 ] && [ -z "$(cd "$r" && git diff --name-only)" ]; then ok "stopped half-way, it leaves no break behind"
else no "stopped half-way, it leaves no break behind (broken: $broken, exit $code)"; fi
# stopped twice, by somebody who presses the keys again: the second must not hit the script while it puts its file back
sed 's/^restore() {/restore() { sleep 1;/' "$r/verification/M1/T1-mutations.sh" > "$r/verification/M1/T3-mutations.sh"; ( cd "$r" && git add -A )
( cd "$r" && CALLS="$tmp/calls" SLOW=1 PATH="$r/bin:$PATH" exec scripts/break-again verification/M1/T3-mutations.sh first ) >/dev/null 2>&1 & slow=$!
for _ in $(seq 1 100); do grep -q '^broken one$' "$r/crates/a/src/lib.rs" && break; sleep 0.1; done
broken="$(cd "$r" && git diff --name-only)"; kill -TERM $slow; sleep 0.3; kill -TERM $slow; sleep 0.2; kill -INT $slow; wait $slow; code=$?
if [ -n "$broken" ] && [ $code = 143 ] && [ -z "$(cd "$r" && git diff --name-only)" ]; then ok "stopped three times, it leaves no break behind"
else no "stopped three times, it leaves no break behind (broken: $broken, exit $code)"; fi
( cd "$r" && git checkout -q -- crates )
# two breaks of the same words, and one whose words a loop makes
other() { ( cd "$r" && git add -A && : > "$tmp/calls" && CALLS="$tmp/calls" PATH="$r/bin:$PATH" scripts/break-again "$@" 2>&1; echo "exit $?" ); }
sed "s/^breaks 'the fourth is seen by nobody'/breaks 'the third is seen by another'/" "$r/verification/M1/T1-mutations.sh" > "$r/verification/M1/T4-mutations.sh"
holds "two breaks of the same words are refused, not mixed up" "$(other verification/M1/T4-mutations.sh)" "exit 64" \
  "verification/M1/T4-mutations.sh calls two breaks the same: the third is seen by another. Give each its own words"
[ ! -s "$tmp/calls" ] && ok "and nothing is run then" || no "and nothing is run then"
sed "s/^breaks 'the fourth is seen by nobody' /for n in four; do breaks \"\$n is seen by nobody\" /; /for n in four/s/$/; done/" "$r/verification/M1/T1-mutations.sh" > "$r/verification/M1/T5-mutations.sh"
holds "a break whose words a loop makes is said, and is not caught" "$(other verification/M1/T5-mutations.sh)" "exit 2" \
  "NOT RUN  four is seen by nobody (its words aren't in the script as they stand: a loop or a variable makes them)" \
  "breaks: 3 caught (0 by the tests of last time, 3 by every test), 1 missed or not run"
said="$(other verification/M1/T5-mutations.sh first)"
if grep -q 'four' <<<"$said" || ! grep -qx 'exit 1' <<<"$said"; then no "nor said when other words were asked for ($said)"; else ok "nor said when other words were asked for"; fi
rm "$r/verification/M1/T3-mutations.sh" "$r/verification/M1/T4-mutations.sh" "$r/verification/M1/T5-mutations.sh"
# a script and a record of the first milestones: "CAUGHT" without a number, and no word of when or of what script
sed 's/echo "CAUGHT   $what: .* test(s) fail";/echo "CAUGHT   $what";/; s/isn'"'\\\\''"'t kept/goes/' "$r/verification/M1/T1-mutations.sh" > "$r/verification/M1/T2-mutations.sh"
printf 'CAUGHT   the first goes\n           sees_one\n' > "$r/verification/M1/evidence/T2-mutations.log"; ( cd "$r" && git add -A )
holds "a script and a record of the early kind" \
  "$(cd "$r" && CALLS="$tmp/calls" PATH="$r/bin:$PATH" scripts/break-again verification/M1/T2-mutations.sh first 2>&1; echo "exit $?")" \
  "CAUGHT   the first goes (asked the tests of last time)" "           sees_one" "exit 1"
sed -i 's/^one$/broken one/' "$r/crates/a/src/lib.rs"; ( cd "$r" && git add -A )
holds "tests that fail on the sources as they are, are said" "$(again 'first')" "exit 3" \
  "NOT RESTORED: the tests fail on the code as it is"

echo "tests of break-again: $pass passed, $fail failed"
[ $fail -eq 0 ]
