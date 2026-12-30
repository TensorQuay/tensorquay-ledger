#!/usr/bin/env bash
# Tests of scripts/check-broken-sql (BLD-032): PostgreSQL takes every broken text of a break on a migration. Nothing is built here; it
# needs the development database.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"
# a commit hands its own repository and index to its hooks: what is made below must not write into them (BLD-028)
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
export LEDGER_DEV_DB_NAME="${LEDGER_DEV_DB_NAME:-ledger-dev-db}"
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
shop="$tmp/shop"; mkdir -p "$shop/migrations" "$shop/crates/ledger-mod-stock/migrations" "$shop/verification/M1"; git init -q "$shop"
cat > "$shop/migrations/0001_first.sql" <<'END'
create schema shop;
create table shop.sale (id bigint primary key, total bigint not null);
create function shop.half(total bigint) returns bigint language plpgsql as $$
begin
  return greatest(total / 2, 0);
end;
$$;
END
echo "create view shop.versions as select max(version) as newest from public._sqlx_migrations;" > "$shop/migrations/0002_second.sql"
echo "create table shop.shelf (sale bigint references shop.sale (id), units bigint);" > "$shop/crates/ledger-mod-stock/migrations/0001_stock.sql"
list() { # name, then for each break its file, the text as it is and the text broken
  local name="$1" n=0; shift
  { echo 'F=migrations/0001_first.sql'; echo 'V=migrations/0002_second.sql'; echo 'S=crates/ledger-mod-stock/migrations/0001_stock.sql'
    echo 'breaks() { # description, file, the text as it is, the text broken'; echo '  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}"'; echo '}'
    while [ $# -ge 3 ]; do n=$((n + 1)); printf "breaks 'number %s' %s \\\\\n  '%s' \\\\\n  '%s'" "$n" "$1" "$2" "$3"; shift 3
      if [ "${1-}" = and ]; then printf " \\\\\n  '%s' '%s'" "$2" "$3"; shift 3; fi; echo; done; } > "$shop/verification/M1/$name-mutations.sh"
}
look() { (cd "$shop" && "$root/scripts/check-broken-sql" "verification/M1/$1-mutations.sh" 2>&1); }
says() { # what is proved, the list, the exit code, what its output holds
  local out code; out="$(look "$2")"; code=$?
  if [ "$code" = "$3" ] && grep -qE -- "$4" <<<"$out"; then ok "$1"; else no "$1 (exit $code: $(tail -2 <<<"$out" | tr '\n' ' '))"; fi
}

# another run of the same check may be at work on this server: a database that somebody uses is not one that was left
databases() { docker exec "$LEDGER_DEV_DB_NAME" psql -U postgres -Atc "select datname from pg_database d where datname like 'ledger\\_texts\\_%' and not exists (select from pg_stat_activity a where a.datname = d.datname) order by 1"; }
before="$(databases)"

list good '$F' 'total / 2' 'total / 3'
says "BLD-032 a broken text that PostgreSQL takes is accepted" good 0 '^broken SQL: 1 texts, PostgreSQL takes each$'
list bracket '$F' 'greatest(total / 2, 0)' 'total / 2, 0)'
says "BLD-032 one that it refuses is named, with its list, its break and why" bracket 1 "^verification/M1/bracket-mutations.sh: 'number 1': PostgreSQL refuses its broken text in migrations/0001_first.sql, .*syntax error|mismatched parentheses"
list among '$F' 'total / 2' 'total / 3' '$F' 'begin' 'begin begin' '$F' 'total / 2' 'total / 4'
says "BLD-032 only that one of three" among 1 '3 texts, 1 refused'
list open '$F' 'primary key' "primary key default length('\"'\"'open)" '$F' 'total / 2' 'total / 3'
says "BLD-032 a quote left open ends with its own text" open 1 '2 texts, 1 refused'
list two '$F' 'total / 2' 'total / 3' and 'returns bigint' 'returns bigit'
says "BLD-032 a break of two places is read with both" two 1 "type \"bigit\" does not exist"
list kept '$F' 'create schema shop;' 'create schema shop; create table shop.more ();' '$F' 'create schema shop;' 'create schema shop; create table shop.more (a int);'
says "BLD-032 what a broken text makes is taken back" kept 0 '2 texts, PostgreSQL takes each'
list later '$V' 'as newest' 'as newest, count(*) as sales'
says "BLD-032 a later migration is tried after those before it" later 0 '1 texts, PostgreSQL takes each'
list early '$F' 'create schema shop;' 'create schema shop; create view shop.early as select * from shop.versions;'
says "BLD-032 and an earlier one before those after it" early 1 'relation "shop.versions" does not exist'
list module '$S' 'units bigint' 'units bigint not nul'
says "BLD-032 a module's migrations are read too" module 1 'crates/ledger-mod-stock/migrations/0001_stock.sql'
list gone '$F' 'no such text' 'another'
says "BLD-032 a text that isn't there is the anchors' to name" gone 0 '^broken SQL: 0 texts'
echo 'create table shop.sale ();' > "$shop/migrations/0003_wrong.sql"
says "BLD-032 a migration that is itself refused is said, and nothing passes" good 1 'migrations/0003_wrong.sql itself is refused'
rm "$shop/migrations/0003_wrong.sql"
if out="$(cd "$shop" && LEDGER_DEV_DB_NAME=no-such-server-of-ours "$root/scripts/check-broken-sql" verification/M1/good-mutations.sh 2>&1)"; then no "BLD-032 without a database it fails"
elif grep -q 'scripts/dev-db up' <<<"$out"; then ok "BLD-032 without a database it fails, and says how to get one"; else no "BLD-032 without a database it fails (it says: $(head -1 <<<"$out"))"; fi
left="$(comm -13 <(echo "$before") <(databases))"
if [ -z "$left" ]; then ok "BLD-032 it leaves no database behind"; else no "BLD-032 it leaves no database behind"; fi
for one in $left; do docker exec "$LEDGER_DEV_DB_NAME" dropdb -U postgres --if-exists "$one"; done
echo "$pass passed, $fail failed"
[ "$fail" = 0 ]
