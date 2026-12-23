#!/usr/bin/env bash
# Tests of scripts/check-test-dates (case BLD-022): no test names a day still to come without saying why. Run by
# scripts/tests/tools_test.sh; it needs no database and builds nothing.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
expect_refused() { # name, words the tool must say, command...
  local name="$1" why="$2" out
  if out="$("${@:3}" 2>&1)"; then no "$name (it was accepted)"; return; fi
  if echo "$out" | grep -qE "$why"; then ok "$name"; else no "$name (it failed for another reason: $(echo "$out" | tail -1))"; fi
}
expect_accepted() { local out; if out="$("${@:2}" 2>&1)"; then ok "$1"; else no "$1 ($(echo "$out" | tail -1))"; fi; }
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT

# a test that writes next July and means "later" fails for everybody in July: a dozen did, found by moving the clock (M8)
dates="$root/scripts/check-test-dates"
dated() { # crate, the line, the line above it: a workspace of that test file and a clean one
  local w; w="$(mktemp -d "$tmp/dated-XXXXXX")"; mkdir -p "$w/crates/$1/tests/support"
  printf '%s\n' "fn a() {}" "${3-}" "$2" "fn b() {}" > "$w/crates/$1/tests/support/mod.rs"
  mkdir -p "$w/crates/ledger-api/tests"; echo "fn c() {}" > "$w/crates/ledger-api/tests/c.rs"; echo "$w"
}
on_24_december() { "$dates" --today 2026-12-24 "$(dated "$@")"; }
expect_accepted "BLD-022 the tests as they are name no day still to come without saying why" "$dates"
expect_refused "BLD-022 a day still to come is named, with its file and line" "ledger-gate/tests/support/mod.rs:3: 2026-12-25" on_24_december ledger-gate '  let day = "2026-12-25T10:00:00+08:00";'
expect_refused "BLD-022 a month still to come too" "mod.rs:3: 2027-07" on_24_december ledgerd '  ask("period", "2027-07");'
expect_refused "BLD-022 every one on the line" "2027-01-01, 2027-06-30" on_24_december ledgerd '  ask("2027-01-01..2027-06-30");'
expect_refused "BLD-022 the last year before 2080 too" "2079-12-31" on_24_december ledgerd '  let day = "2079-12-31";'
expect_accepted "BLD-022 today, a day that is past and the month that is running are accepted" on_24_december ledgerd '  ask("2026-12-24", "2020-02-29", "2026-12");'
expect_accepted "BLD-022 a year that means later is accepted" on_24_december ledgerd '  ask("2083-07-01", "2084-02-29", "2080-01-01");'
expect_accepted "BLD-022 a line that says why is accepted" on_24_december ledgerd '  let day = "2027-07-01"; // later than today: the world is of 2027'
expect_accepted "BLD-022 so is one under a line that says why" on_24_december ledgerd '  let day = "2027-07-01";' '  // later than today: the world is of 2027'
expect_refused "BLD-022 a line that gives no reason is not" "2027-07-01" on_24_december ledgerd '  let day = "2027-07-01"; // later than today:'
expect_accepted "BLD-022 an identifier with such digits is no day" on_24_december ledgerd '  let id = "0192-2027-07-01", key = "p2027-07";'
expect_accepted "BLD-022 a crate that reads no clock is free" on_24_december ledger-expr '  let day = "2027-07-01";'
expect_refused "BLD-022 a folder without tests is not called good" "nothing was checked" "$dates" "$(mkdir -p "$tmp/none/crates" && echo "$tmp/none")"

echo "test dates: $pass passed, $fail failed"
[ $fail -eq 0 ]
