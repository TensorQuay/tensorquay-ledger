# The founder's hand check at the end of M3

`m3-access-structure.md`, section 1: "five things to try by hand, with the exact commands and what must come back."
Each one is a promise of M3 that you can see for yourself in a few lines:

| | The promise | What you will see |
|---|---|---|
| 1 | Every request signs in | No credential, or a wrong one: refused, exit 5. The owner's: who you are |
| 2 | A role says what one may do | Staff add a customer, but may not post a journal; nothing is written |
| 3 | An agent never has more than its person | The staff's agent is refused the journal too; its customer is recorded as the agent's, for staff |
| 4 | A grant reaches its unit and what is under it | The Retail manager sees the Bugis shop's documents, not the warehouse's; move the shop and the answer follows |
| 5 | Personal data only to those who may see it, and every such read logged | The accountant sees no name or phone; the manager does, and the log says so |

Everything runs on this machine only, with the development database (`scripts/dev-db`), and takes about fifteen
minutes. It was rehearsed exactly as written on 30 November 2026 (`HAND-CHECK-rehearsal.sh` runs the same lines in
one go; its run is `evidence/HAND-CHECK-rehearsal.green.log`). The answers shown are from that run; ids and times
will differ.

**About credentials.** Each one is shown once, when it is issued, and kept nowhere in the clear. The sheet puts the
owner's in a file only you can read, and the others in shell variables (`$MGR`, `$STAFF`, `$ACCT`, `$AGENT`), so
none of them is ever on the screen. `LEDGER_CREDENTIAL=$STAFF tql ...` runs one command as staff.

## 1. Ready

```
cd tensorquay-ledger
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build
set -a; . .dev/db.env; set +a          # the database settings, into this shell only; nothing is printed
docker exec ledger-dev-db psql -U postgres -qc "create database ledger owner ledger_owner"
target/debug/ledgerd migrate
target/debug/ledgerd init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file .dev/owner.credential
```

`migrate` says `applied 17 migrations (...); the database is at version 17`. `init` says
`created the business Bugis Shoes (time zone Asia/Singapore) and its owner` and
`the owner's credential is in .dev/owner.credential, readable by its owner only`.

Start the service in a second terminal (with the same first two lines and the `set -a` line), and leave it running:

```
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve        # says: listening on 127.0.0.1:7460
```

Back in the first terminal, you are the owner:

```
export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql
```

The shop: two shops' worth of tree, five shoes at Bugis and five at the warehouse, a customer, and four people with
the starter roles. Paste the block; each line answers `{"ok":true}` (the two receipts also give their documents,
`J-000001` and `J-000002`).

```
tql unit add --code RETAIL --name Retail --key s1 | jq -c '{ok}'
tql unit add --code SHOP-BUGIS --name Bugis --under RETAIL --key s2 | jq -c '{ok}'
tql unit add --code WHOLESALE --name Wholesale --key s3 | jq -c '{ok}'
tql account add --code LOC-BUGIS --name "Bugis floor" --kind quantity --unit SHOP-BUGIS --key s4 | jq -c '{ok}'
tql account add --code LOC-WH --name Warehouse --kind quantity --unit WHOLESALE --key s5 | jq -c '{ok}'
tql account add --code BND-SUPPLIERS --name Suppliers --kind boundary --key s6 | jq -c '{ok}'
tql account add --code BND-CUSTOMERS --name Customers --kind boundary --key s7 | jq -c '{ok}'
tql item add --code SHOE --name "Black shoe" --variant sku=SHOE-38-BLK --key s8 | jq -c '{ok}'
tql journal post --kind quantity --key s9 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=5 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5 | jq -c '{ok, document: .result.document}'
tql journal post --kind quantity --key s10 --line account=LOC-WH,sku=SHOE-38-BLK,quantity=5 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-5 | jq -c '{ok, document: .result.document}'
tql party add --code P-ALICE --kind person --name "Alice Tan" --phone "+65 8000 0001" --roles customer --key s11 | jq -c '{ok}'
tql actor add --code mgr --kind person --key s12 | jq -c '{ok}'
tql actor add --code staff --kind person --key s13 | jq -c '{ok}'
tql actor add --code acct --kind person --key s14 | jq -c '{ok}'
tql actor add --code agent-a --kind agent --for staff --key s15 | jq -c '{ok}'
tql role grant --actor mgr --role manager --units RETAIL --key s16 | jq -c '{ok}'
tql role grant --actor staff --role staff --units SHOP-BUGIS --key s17 | jq -c '{ok}'
tql role grant --actor acct --role accountant --key s18 | jq -c '{ok}'
tql role grant --actor agent-a --role assistant-agent --units SHOP-BUGIS --key s19 | jq -c '{ok}'
MGR=$(tql credential issue --actor mgr --key c1 | jq -r .result.credential)
STAFF=$(tql credential issue --actor staff --key c2 | jq -r .result.credential)
ACCT=$(tql credential issue --actor acct --key c3 | jq -r .result.credential)
AGENT=$(tql credential issue --actor agent-a --key c4 | jq -r .result.credential)
```

The keys (`--key s1` and so on) make a pasted line safe to paste again: the second time it replays the first answer
and writes nothing.

## 2. The five things to try

`echo "exit ${PIPESTATUS[0]}"` after a line prints the exit code of `tql` itself (not of `jq`, which only shortens
the answer): 0 done, 5 not permitted.

**1. Every request signs in.** No credential at all, then something that is not one, then the owner's:

```
env -u LEDGER_CREDENTIAL_FILE target/debug/tql balance list | jq -c '{ok, error: .error.message}'; echo "exit ${PIPESTATUS[0]}"
LEDGER_CREDENTIAL=not-a-credential tql balance list | jq -c '{ok, error: .error.message}'; echo "exit ${PIPESTATUS[0]}"
tql actor me | jq -c '.result | {actor, kind, roles: [.grants[].role]}'
```

`{"ok":false,"error":"not permitted"}` and `exit 5`, twice, with the same words: a refusal never says why, so it
tells a guesser nothing. Then `{"actor":"owner","kind":"person","roles":["owner"]}`. (Both refusals are logged; you
will see them in check 5.)

**2. Staff may add a customer, but not post a journal.**

```
LEDGER_CREDENTIAL=$STAFF tql party add --code P-BOB --kind person --name "Bob Lim" --roles customer --key staff-1 | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
tql state hash | jq -c '.result | {seq}'
LEDGER_CREDENTIAL=$STAFF tql journal post --kind quantity --key staff-2 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 | jq -c '{ok, code: .error.code, rule: .error.rule.id}'; echo "exit ${PIPESTATUS[0]}"
tql state hash | jq -c '.result | {seq}'
```

`{"ok":true}`, `exit 0`; `{"seq":25}`; then `{"ok":false,"code":"forbidden","rule":"access.not-permitted"}`,
`exit 5`; and `{"seq":25}` again: the refusal wrote nothing.

**3. An agent never has more than its person.** `agent-a` works for staff. It holds the role "assistant agent", but
whatever its own role allows, it may do only what staff may too:

```
LEDGER_CREDENTIAL=$AGENT tql journal post --kind quantity --key agent-1 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 | jq -c '{ok, rule: .error.rule.id}'; echo "exit ${PIPESTATUS[0]}"
LEDGER_CREDENTIAL=$AGENT tql party add --code P-CARA --kind person --name "Cara Ng" --roles customer --key agent-2 | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
docker exec ledger-dev-db psql -U postgres -d ledger -c "select e.seq, e.command, a.code as actor, p.code as on_behalf_of from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id left join foundation.actor p on p.business_id = e.business_id and p.id = e.on_behalf_of order by e.seq desc limit 2"
```

`{"ok":false,"rule":"access.not-permitted"}`, `exit 5`; `{"ok":true}`, `exit 0`; and the record names both:

```
 seq |  command  |  actor  | on_behalf_of
-----+-----------+---------+--------------
  26 | party.add | agent-a | staff
  25 | party.add | staff   |
```

**4. A grant reaches its unit and everything under it, as the tree is now.** The manager holds "manager" at RETAIL.
Bugis is under RETAIL; the warehouse is not:

```
LEDGER_CREDENTIAL=$MGR tql document get --number J-000001 | jq -c '.result | {found}'
LEDGER_CREDENTIAL=$MGR tql document get --number J-000002 | jq -c '.result | {found}'
LEDGER_CREDENTIAL=$MGR tql balance list | jq -c '[.result.balances[].account] | unique'
tql unit move --unit SHOP-BUGIS --under WHOLESALE --key move-1 | jq -c '{ok}'
LEDGER_CREDENTIAL=$MGR tql document get --number J-000001 | jq -c '.result | {found}'
tql unit move --unit SHOP-BUGIS --under RETAIL --key move-2 | jq -c '{ok}'
```

`{"found":true}` for Bugis's receipt; `{"found":false}` for the warehouse's: to the manager it does not exist. The
balances are `["BND-SUPPLIERS","LOC-BUGIS"]`: no warehouse. Then the owner moves the Bugis shop under Wholesale, and
the manager's next read of the same receipt is `{"found":false}`: nothing was re-granted, the grant follows the tree
as it is now. The last line moves the shop back.

**5. Personal data only to those who may see it, and every such read logged.**

```
LEDGER_CREDENTIAL=$ACCT tql record get --type party --code P-ALICE | jq -c '.result.record | {code, name, phone}'
LEDGER_CREDENTIAL=$MGR tql record get --type party --code P-ALICE | jq -c '.result.record | {code, name, phone}'
docker exec ledger-dev-db psql -U postgres -d ledger -c "select l.seq, a.code as actor, l.what, l.subject, l.field_classes from control.access_log l left join foundation.actor a on a.business_id = l.business_id and a.id = l.actor_id order by l.seq"
```

The accountant: `{"code":"P-ALICE","name":null,"phone":null}`: the record, without the person. The manager:
`{"code":"P-ALICE","name":"Alice Tan","phone":"+65 8000 0001"}`. And the log:

```
 seq | actor |      what      |          subject          | field_classes
-----+-------+----------------+---------------------------+---------------
   1 |       | sign-in-failed | no credential, or not one |
   2 |       | sign-in-failed | no credential, or not one |
   3 | mgr   | read-personal  | party P-ALICE             | personal
```

The two refusals of check 1, and the manager's read with what was read; the accountant's read showed no personal
field, so it is not there. Nobody can change or delete a row of this log, the owner included.

**And one more, if there is time: a limit.** The owner limits the manager's journals to SGD 2,000.00 each:

```
tql account add --code CASH --name Cash --kind money --currency SGD --allow-negative true --key m1 | jq -c '{ok}'
tql account add --code SALES --name Sales --kind money --currency SGD --allow-negative true --key m2 | jq -c '{ok}'
tql permission set --role manager --resource group:journal --scope unit --limits "amount_minor:200000;currency:SGD;per_day:10" --key m3 | jq -c '{ok}'
LEDGER_CREDENTIAL=$MGR tql journal post --kind money --unit SHOP-BUGIS --key big-1 --line account=CASH,amount_minor=200001,currency=SGD --line account=SALES,amount_minor=-200001,currency=SGD | jq -c '{ok, rule: .error.rule.id, message: .error.message}'; echo "exit ${PIPESTATUS[0]}"
LEDGER_CREDENTIAL=$MGR tql journal post --kind money --unit SHOP-BUGIS --key big-2 --line account=CASH,amount_minor=200000,currency=SGD --line account=SALES,amount_minor=-200000,currency=SGD | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
```

One cent over: `{"ok":false,"rule":"access.limit-amount","message":"over the limit of mgr: 200001 SGD minor units, where the most is 200000"}`,
`exit 5`. Exactly the limit: `{"ok":true}`, `exit 0`.

## 3. Tidy up

Stop the service with Ctrl+C (it says `ledgerd: stopped`), then:

```
docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
rm .dev/owner.credential
```

## If something differs

Tell me the check's number and what came back. The rehearsal of this sheet found one fault before you saw it: check 1
answered exit 1, "the service did not give its registry (403)", instead of exit 5. The service had refused rightly and
nothing was written, but `tql` misread the refusal. It is fixed and tested (`fix-tql-sign-in.md`).

The decision from M1's checkpoint is made: **the repository opens at M6**, not before (the founder, 30 November 2026;
`../M1/CHECKPOINT.md`, section 4).
