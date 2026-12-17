# The founder's hand check at the end of M6

`m6-foundation-exit.md`, section 1: "tamper with a balance, run the job, and see the task; kill the service mid-run and
see the run finish; restore last night's backup and verify it; read the budgets." Each is a promise of M6 that you can
see for yourself:

| | The promise | What you will see |
|---|---|---|
| 1 | A crash loses nothing and doubles nothing | Two weeks of a shop sent with `tql apply`; the service stopped mid-run (82 of 108 recorded); the same file sent again finishes. The 82 answer as replays, nothing errs, the chain verifies, and every balance equals its entries |
| 2 | Last night's backup comes back whole | A backup restored into a new database server: its chain verifies over every event, and the nightly reconciliation finds nothing |
| 3 | Changing the database behind Ledger's back is found | A balance changed by the administrator: the nightly reconciliation raises a task naming it. An event changed: the nightly verification names it |
| 4 | It is fast enough for a busy shop | The budgets, measured on a capped machine with 20,000 variants and a year of sales |

Everything runs on this machine only, with the development database (`scripts/dev-db`), and takes about fifteen
minutes. It was rehearsed exactly as written on 5 December 2026 (`HAND-CHECK-rehearsal.sh` runs the same lines in one
go and checks that every command line of section 2 is among them; its run is `evidence/HAND-CHECK-rehearsal.green.log`).
The answers shown are from that run; ids, times and counts of a stop mid-run may differ.

**About credentials.** The owner's credential is shown once, by `init`, into a file only you can read
(`.dev/owner.credential`), and never on the screen.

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

Start the service in a second terminal (with the same first two lines and the `set -a` line), and leave it running:

```
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve
```

## 2. The four checks

In the first terminal:

```
export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql
```

### 1. A crash loses nothing and doubles nothing

Two weeks of the simulated shop, as a file of `tql` commands (108 lines: its set-up, then every sale, receipt and
transfer, a few of them refused or held on purpose):

```
target/debug/ledger-sim tql-file --profile shop-tiny --days 14 > .dev/two-weeks.tql
tql apply -f .dev/two-weeks.tql | jq -c '.result.counts'
```

**While it runs, press Ctrl-C in the second terminal.** The service stops mid-run, and the rest of the file errs.
Start the service again with the same line, then send the same file again:

```
tql apply -f .dev/two-weeks.tql | jq -c '.result.counts'
tql audit verify | jq -c '.result | {ok, events}'
target/debug/ledgerd job run reconcile | jq -c '{status, outcome}'
```

```text
{"conflict":0,"done":82,"error":23,"forbidden":0,"invalid":0,"needs_approval":1,"refused":2,"replayed":0}
{"conflict":0,"done":21,"error":0,"forbidden":0,"invalid":0,"needs_approval":1,"refused":4,"replayed":82}
{"ok":true,"events":105}
{"status":"done","outcome":{"count":0}}
```

The first run stopped when the service did: 82 lines recorded, the rest erred. The second run:
- recorded the rest (21);
- answered the 82 already recorded as replays, recording nothing twice;
- erred nowhere.

The refusals and the one held for approval are the file's planted cases (a sale of more than the shop holds; a
journal above the approval limit). Those of the first run are answered again from the record: the two refused as
refused, the held one as held. The chain
verifies over every event, and the reconciliation finds every balance equal to its entries.

### 2. Last night's backup comes back whole

```
scripts/backup .dev/hand-check.dump
scripts/restore .dev/hand-check.dump ledger-hand-check
(set -a; . .dev/ledger-hand-check.env; set +a; target/debug/ledgerd job run verify | jq -c '{status, ok: .outcome.ok, events: .outcome.events}')
(set -a; . .dev/ledger-hand-check.env; set +a; target/debug/ledgerd job run reconcile | jq -c '{status, outcome}')
scripts/restore --remove ledger-hand-check
```

```text
backup: ledger to .dev/hand-check.dump (518846 bytes), its SHA-256 in .dev/hand-check.dump.sha256
restore: .dev/hand-check.dump restored into ledger on ledger-hand-check (127.0.0.1:25262)
restore: the settings are in .dev/ledger-hand-check.env
{"status":"done","ok":true,"events":105}
{"status":"done","outcome":{"count":0}}
restore: ledger-hand-check removed
```

The backup is checked against its SHA-256, then restored into a new PostgreSQL server with an empty data folder: the
stand-in for a new machine. There, the chain verifies over every event, and every balance equals its entries. The last
line removes that server.

### 3. Changing the database behind Ledger's back is found

The administrator of the database, with every check switched off, adds one shoe to a balance:

```
docker exec ledger-dev-db psql -U postgres -d ledger -qc "set session_replication_role = replica; update kernel.balance set quantity_posted = quantity_posted + 1 where account_id = (select id from kernel.account where code = 'LOC-BUGIS') and variant_id = (select id from kernel.item_variant where sku = 'SHOE-38-BLK')"
target/debug/ledgerd job run reconcile | jq -c '{status, outcome}'
tql task list | jq -c '.result.tasks[] | {kind, sentence}'
```

Then changes the inputs of an event in the past:

```
docker exec ledger-dev-db psql -U postgres -d ledger -qc "set session_replication_role = replica; update kernel.event set inputs = inputs || '{\"note\": \"changed\"}' where seq = 20"
target/debug/ledgerd job run verify | jq -c '{status, ok: .outcome.ok, at: .outcome.at, problem: .outcome.problem}'
tql status get | jq -c '.result.last_verification | {ok, at_event, problem}'
tql task list | jq -c '.result.tasks[] | {kind, sentence}'
```

```text
{"status":"done","outcome":{"count":1,"opened":1}}
{"kind":"reconcile","sentence":"The posted balance of LOC-BUGIS in SHOE-38-BLK says 1, but its entries add up to 0. A person finds out why."}
{"status":"done","ok":false,"at":20,"problem":"event 20 is not what was recorded: its hash does not match"}
{"ok":false,"at_event":20,"problem":"event 20 is not what was recorded: its hash does not match"}
{"kind":"reconcile","sentence":"The posted balance of LOC-BUGIS in SHOE-38-BLK says 1, but its entries add up to 0. A person finds out why."}
{"kind":"chain","sentence":"The chain of history breaks: event 20 is not what was recorded: its hash does not match. A person finds out why."}
```

The reconciliation finds the balance that no longer equals its entries and raises a task naming it. The verification
finds the changed event and names it; the status says so, and a task is raised. Ledger cannot stop someone with the
database's administrator password; it makes what they did visible the same night.

### 4. It is fast enough for a busy shop

```
sed -n '/^## The figures/,/^## What limits/p' verification/M6/T8-budgets.md
```

Every budget is met: a sale in 14 ms (300 ms allowed), 193 commands a second (50 needed), a read as of a date in 7 ms,
a year of 209,366 events verified in under a second (2 minutes allowed), the service in 12 MB. To measure again on this
machine (about twenty minutes, capped so the machine stays cool): `scripts/bench --year`.

## 3. Tidy up

Stop the service (Ctrl-C in its terminal), then:

```
docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
rm -f .dev/owner.credential .dev/two-weeks.tql .dev/hand-check.dump .dev/hand-check.dump.sha256
```
