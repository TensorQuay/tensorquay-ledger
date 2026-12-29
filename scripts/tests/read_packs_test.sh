#!/usr/bin/env bash
# Tests of scripts/check-break-anchors (BLD-031): a break on a pack changes a version that its tests read. Nothing is built here.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"
# a commit hands its own repository and index to its hooks: what is made below must not write into them (BLD-028)
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
shop="$tmp/shop"; mkdir -p "$shop/packs/domain" "$shop/crates/ledgerd/tests" "$shop/verification/M1"; git init -q "$shop"
for version in 1.2 1.5 1.10; do echo 'limit = 20 # a sale' > "$shop/packs/domain/sales-$version.toml"; done
# a test program for each way to name a pack
echo 'const SALES: &str = "domain/sales-1.5.toml";' > "$shop/crates/ledgerd/tests/newer.rs"
echo 'const SALES: &str = "domain/sales-1.10.toml";' > "$shop/crates/ledgerd/tests/tenth.rs"
echo 'const BOTH: [&str; 2] = ["domain/sales-1.2.toml", "domain/sales-1.5.toml"];' > "$shop/crates/ledgerd/tests/both.rs"
echo 'fn newest_of(_: &str) {}' > "$shop/crates/ledgerd/tests/newest.rs"
echo 'const OTHER: &str = "domain/online-sales-1.5.toml";' > "$shop/crates/ledgerd/tests/other.rs"
echo 'const SALES: &str = "1.5";' > "$shop/crates/ledgerd/tests/constant.rs"
list() { # name, version of the pack it breaks, the test programs it runs
  local runs="" program; for program in $3; do runs="$runs --test $program"; done
  cat > "$shop/verification/M1/$1-mutations.sh" <<END
P=packs/domain/sales-$2.toml
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd$runs --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd$runs --no-fail-fast 2>&1
}
breaks() { # description, file, the text as it is, the text broken
  local what="\$1" src="\$2" from="\$3" to="\$4" out
  out="\$(run_tests)"
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"\$out"; then echo "NOT RUN  \$what (the broken code does not build)"; missed=\$((missed+1)); return; fi
}
breaks 'the limit' \$P \\
  'limit = 20 # a sale' \\
  'limit = 25 # a sale'
END
}
look() { (cd "$shop" && "$root/scripts/check-break-anchors" "verification/M1/$1-mutations.sh" 2>&1); }
refused() { local out; if out="$(look "$2")"; then no "$1 (it was accepted)"; elif grep -qE "$3" <<<"$out"; then ok "$1"; else no "$1 (it failed for another reason: $(tail -1 <<<"$out"))"; fi; }
accepted() { local out; if out="$(look "$2")"; then ok "$1"; else no "$1 ($(head -1 <<<"$out"))"; fi; }

list old 1.2 newer; refused "BLD-031 a break on an older version than its tests read is named" old "'the limit': its tests read version 1.5 of the pack, not packs/domain/sales-1.2.toml"
list old-ten 1.5 tenth; refused "BLD-031 version 1.10 is newer than 1.5" old-ten "its tests read version 1.10 of the pack"
list old-two 1.2 "newest newer"; refused "BLD-031 so it is when one of two programs names none" old-two "its tests read version 1.5 of the pack"
list same 1.5 newer; accepted "BLD-031 a break on the version its tests read is accepted" same
list one-of-two 1.2 both; accepted "BLD-031 and one on an older version that they read too" one-of-two
list ahead 1.10 newer; accepted "BLD-031 and one on a newer version than they name: a test may take the newest" ahead
list unnamed 1.2 newest; accepted "BLD-031 tests that name no version are not judged" unnamed
list another 1.2 other; accepted "BLD-031 a pack whose name only ends alike is another" another
list by-constant 1.2 constant; refused "BLD-031 a version in a constant of the pack's name is read too" by-constant "its tests read version 1.5 of the pack"
list constant-same 1.5 constant; accepted "BLD-031 and the same version there is accepted" constant-same
# the walk: it ends on the newest version, and its list names no test program
walk() { list "$1" "$2" ""; sed -i 's|^  if ! scripts/capped.*|  if ! scripts/capped cargo build -q -p ledgerd >/dev/null 2>\&1; then echo "NOBUILD"; return; fi|; s|^  scripts/capped cargo test.*|  scripts/end-to-end --draft 2>\&1|' "$shop/verification/M1/$1-mutations.sh"; }
walk walk-old 1.5; refused "BLD-031 a list of the walk breaks the newest version" walk-old "its tests read version 1.10 of the pack"
walk walk-new 1.10; accepted "BLD-031 and is accepted with that" walk-new
echo "$pass passed, $fail failed"
[ "$fail" = 0 ]
