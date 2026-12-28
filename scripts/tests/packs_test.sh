#!/usr/bin/env bash
# Tests of scripts/check-packs (BLD-030): a pack's file that is in main never changes and never goes. Nothing is built here.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"
# A commit hands its own repository and index to its hooks: the scratch repository below must not write into them (BLD-028).
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX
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

shop="$tmp/packs"; mkdir -p "$shop/scripts" "$shop/packs/domain" "$shop/packs/reference"
cp "$root/scripts/check-packs" "$shop/scripts/"
echo 'version = "1.0"' > "$shop/packs/domain/stock-1.0.toml"; echo 'version = "1.0"' > "$shop/packs/reference/ref-stock-1.0.toml"
packs_git() { git -C "$shop" -c user.name=T -c user.email=t@example.com -c core.hooksPath=/dev/null "$@"; }
packs_checked() { (cd "$shop" && scripts/check-packs); }
git init -q -b main "$shop"; packs_git add .; packs_git commit -qm "in main"
packs_git update-ref refs/remotes/public/main HEAD
expect_accepted "BLD-030 packs as they are in main pass" packs_checked
packs_git checkout -qb work
echo 'version = "1.1"' > "$shop/packs/domain/stock-1.1.toml"; packs_git add .; packs_git commit -qm "a new version"
echo '# a word more' >> "$shop/packs/domain/stock-1.1.toml"; echo '# a word more' >> "$shop/packs/reference/ref-stock-1.0.toml"
expect_accepted "BLD-030 a version not in main yet may change, and a pack for tests" packs_checked
echo '# a word more' >> "$shop/packs/domain/stock-1.0.toml"
expect_refused "BLD-030 a pack in main has changed" "packs/domain/stock-1.0.toml is in main and has changed: .* new version" packs_checked
packs_git commit -qam "changed"
expect_refused "BLD-030 and is refused once it is committed too" "stock-1.0.toml is in main and has changed" packs_checked
rm "$shop/packs/domain/stock-1.0.toml"
expect_refused "BLD-030 a pack in main is gone" "stock-1.0.toml is in main and is gone" packs_checked
packs_git checkout -q -- packs
packs_git update-ref refs/remotes/old/main main; packs_git update-ref refs/remotes/public/main HEAD
echo '# a word more' >> "$shop/packs/domain/stock-1.1.toml"
expect_refused "BLD-030 the newest main counts, not an old one beside it" "stock-1.1.toml is in main and has changed" packs_checked
packs_git update-ref -d refs/remotes/public/main; packs_git update-ref -d refs/remotes/old/main; packs_git branch -qD main
expect_refused "BLD-030 where no main is known it says so" "fetch main" packs_checked

echo "tests of check-packs: $pass passed, $fail failed"
[ $fail -eq 0 ]
