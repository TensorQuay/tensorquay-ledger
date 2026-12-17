# The founder's checkpoint at the end of M1

`DEV-PLAN.md`, section 6: "One command by hand through `tql`: preview, commit, the event, a refusal", and one
decision: **whether to make the repository public now or at M6.**

Everything below runs on this machine only. It needs the development database (`scripts/dev-db`) and takes about ten
minutes. It was rehearsed exactly as written on 28 November 2026; the answers shown are from that run (ids and times
will differ).

## 1. Ready

```
cd tensorquay-ledger
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build
set -a; . .dev/db.env; set +a          # the database settings, into this shell only; nothing is printed
docker exec ledger-dev-db psql -U postgres -qc "create database ledger owner ledger_owner"
target/debug/ledgerd migrate
target/debug/ledgerd init --business "Bugis Shoes" --time-zone Asia/Singapore
```

`migrate` says `applied 3 migrations (0001 foundation, 0002 kernel, 0003 kernel functions); the database is at version 3`;
`init` says `created the business Bugis Shoes (time zone Asia/Singapore) and its owner`.

Start the service in a second terminal (with the same three first lines and the `set -a` line), and leave it running:

```
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve        # says: listening on 127.0.0.1:7460
```

Back in the first terminal:

```
export LEDGER_URL=http://127.0.0.1:7460
alias tql=target/debug/tql
tql account add --code LOC-BUGIS --name "Bugis shop floor" --kind quantity
tql account add --code BND-CUSTOMERS --name "Customers" --kind boundary
tql account add --code BND-SUPPLIERS --name "Suppliers" --kind boundary
tql item add --code SHOE --name "Black shoe" --variant sku=SHOE-38-BLK
tql journal post --kind quantity --key receive-1 \
    --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=5 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5
```

Five shoes are now on the shop floor. Each command answers with one JSON envelope and `"ok":true`.

## 2. The four things to try

**Preview.** A sale of two, as a dry run:

```
tql journal post --kind quantity --dry-run \
    --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2
tql balance list --account LOC-BUGIS
```

The first answers `"type":"preview"` with LOC-BUGIS at `3.0000`. The second still shows `5.0000`: the preview wrote
nothing.

**Commit.** The same sale, for real, with a key and a reason:

```
tql journal post --kind quantity --key sale-1 --reason "walk-in sale" \
    --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2
```

`"type":"result"`, `"idempotency_key":"sale-1"`, LOC-BUGIS at `3.0000`, exit code 0 (`echo $?`).

**The event.** What the record keeps:

```
docker exec ledger-dev-db psql -U postgres -d ledger -c \
  "select seq, command, idempotency_key, reason, left(encode(hash, 'hex'), 16) as hash from kernel.event order by seq"
```

Six events, numbered 1 to 6 without a gap; the last is `journal.post | sale-1 | walk-in sale`. Each hash covers the
one before it.

**A refusal.** Selling six when three are left:

```
tql journal post --kind quantity --key sale-2 \
    --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-6 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=6
echo $?
```

Exit code 2, and the reason in words and as facts:
`"rule":{"id":"account.no-negative","layer":"kernel"}`, `"message":"LOC-BUGIS has 3.0000 of SHOE-38-BLK available; the entry takes 6.0000"` (the wording since M2, task 4: with holds, what counts is what is available),
`"facts":{"available":"3.0000","asked":"6.0000",...}`. Nothing was written.

**And one more, if there is time:** the commit again with the same key `sale-1` answers `"replayed":true` with the
first result, and writes nothing; `tql state hash` still says `"seq":6`.

## 3. Tidy up

Stop the service with Ctrl+C (it says `ledgerd: stopped`), then:

```
docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
```

## 4. The decision: public now, or at M6?

**Decided, 30 November 2026: at M6.** The founder agreed with the recommendation below. The repository stays private
until the foundation exit, and opening it then is confirmed with the founder first.

The repository is private on GitHub (`TensorQuay/tensorquay-ledger`). The plan asks whether to open it now or at M6
(the foundation exit).

| | Public now | Public at M6 |
|---|---|---|
| For | People and agents can see the method (test first, every claim with evidence) from the start; early feedback; the open-source story begins | The foundation is whole: both worlds run end to end, the bypass tests pass; a first visitor sees something that works for a business, not a skeleton |
| Against | Three commands, one built-in actor, no authentication: easy to misjudge as the product. The design will still change, and changes in the open draw questions | Later: less time for others to find it before there is something to show |
| Ready for it | The history has been scanned for secrets and private information since M0 (`scripts/scan-secrets --publish-check`), and each push checks it again; every commit carries the project's identity; the licence and notice are in place | The same |

**Recommendation: at M6.** The walking skeleton proves the method, not the product; a first impression of three
commands would undersell it. Nothing in the repository stops it opening now if you prefer.
