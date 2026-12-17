# The founder's hand check at the end of M7

M7's exit test (`m7-shared-services.md`, section 1), as five things to see for yourself:

| | The promise | What you will see |
|---|---|---|
| 1 | A new shop is ready on its first day | One command installs Ledger; the guided set-up makes the company, its shop, its accounts and its opening cash; two files bring in its items and opening stock; its first sale posts |
| 2 | A messy spreadsheet comes in safely | A file with semicolons, stray spaces and a name over two lines reads as the same forty rows as a clean one; a file with duplicates is previewed (the duplicates named, nothing written), applied, and applied again with no change |
| 3 | A pack goes in, up and out cleanly | A pack previewed, installed, installed again (nothing to do), upgraded (only the difference), removed; a trade pack refused when it would loosen the country's rule |
| 4 | Reports and files a person can hand over | A report by month, saved and run; as a one-page PDF and as a CSV; the accountant's file of entries; the customers as a file; a sale's voucher on A4, the same bytes every time |
| 5 | The agent works through its tools only | A manager's agent finds what it may do, posts a S$6,000 journal that a rule holds, and cannot approve it; the owner approves it on the page with a code from an authenticator app; MCP gives the agent the same tools and the same refusal |

Everything runs on this machine, with Docker, on an install of its own (`handcheck`) that you remove at the end. It
takes about thirty minutes. The checks were rehearsed on 14 December 2026; the answers shown are from that run. Times,
dates and ids may differ on your day. `HAND-CHECK-rehearsal.sh` runs the same lines in one go, with a headless browser
in your place on the approval page, and checks that every command line of section 2 is among them; its run is
`evidence/HAND-CHECK-rehearsal.green.log`.

**About credentials.** No credential is shown on the screen. The install keeps the owner's in a file only you can
read; the agent's credential goes straight into a file of the same kind.

**About the approval page.** It needs an authenticator app (any app that reads a QR code for six-digit codes), and a
browser that trusts the install's certificate. The page speaks TLS 1.3 with the hybrid post-quantum key exchange only:
a current Chrome connects; an old `curl` does not (`docs/OPERATING.md`, "https").

## 1. Ready

```
cd tensorquay-ledger
scripts/install --business "Bugis Shoes" --time-zone Asia/Singapore --name handcheck --port 7461 --https localhost
set -a; . ~/.ledger/handcheck/tql.env; set +a      # tql's address and the owner's credential file, into this shell
tql status
H=verification/M7/hand-check                      # the sample answers and files: made-up names and numbers
D=$(TZ=Asia/Singapore date +%F)                   # today, in the business's time zone
```

`scripts/install` builds Ledger and makes three containers: the database, the service and the https proxy. It ends by
saying where Ledger answers: `http://127.0.0.1:7461` on this machine, and `https://localhost:7443`. Run again, it
changes nothing.

For check 5, let your browser trust `~/.ledger/handcheck/tls-root.crt`: import it as an authority (in Chrome:
Settings, Privacy and security, Security, Manage certificates, Authorities, Import).

## 2. The five checks

### 1. A new shop is ready on its first day

```
tql setup --answers $H/setup.toml --dry-run       # the steps, listed; nothing made
tql setup --answers $H/setup.toml                 # the company, the shop BUGIS, the accounts, S$200.00 opening cash
B=$(tql import upload $H/items.csv --kind items | jq -r .result.batch)
tql import map --batch $B --proposed && tql import preview --batch $B && tql import apply --batch $B
B=$(tql import upload $H/opening-stock.csv --kind opening_balances | jq -r .result.batch)
tql import map --batch $B --proposed --fixed effective_at:2026-12-13T00:00:00+08:00
tql import preview --batch $B && tql import apply --batch $B
tql balance list --account LOC-BUGIS              # SHOE-38-BLK 5, SHOE-39-BLK 3
tql journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 \
  --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 --key sale-1-pair
tql journal post --kind money --line account=CASH,amount_minor=5900,currency=SGD \
  --line account=SALES,amount_minor=-5900,currency=SGD --key sale-1-cash
tql balance list --account LOC-BUGIS              # SHOE-38-BLK 4
```

**Seen at the rehearsal:**
- Every line answered with exit 0.
- The items: 2 would be done, then 2 applied. The opening stock: 2 applied.
- At Bugis: 5 and 3 pairs, then 4 and 3 after the sale.
- The pair is journal J-000004, the cash J-000005.
- CASH is 25900 (S$200.00 opening and S$59.00 sold, in cents); SALES is -5900.

The books start on 14 December 2026, as the sample answers say. The opening stock is dated the day before.

### 2. A messy spreadsheet comes in safely

The messy file has semicolons, stray spaces, tabs, blank lines, a name over two lines, and quotes. The second file is
the same forty customers: rows 11, 22 and 33 repeat the codes of rows 1, 2 and 3, and rows 39 and 40 carry the codes of
two customers already held.

```
M=$(tql import upload $H/parties-messy.csv --kind parties | jq -r .result.batch)   # 40 rows, 6 columns
tql import map --batch $M --proposed --fixed roles:customer   # its own headers map alone; "Grade" stays out
tql import preview --batch $M --dry-run                        # would be done: 40
tql import cancel --batch $M                                   # it holds the same codes as the next file
tql party add --code C-9001 --kind person --name "Held Already" --roles customer --key held-C-9001
tql party add --code C-9002 --kind person --name "Held Already" --roles customer --key held-C-9002
B=$(tql import upload $H/parties-dups.csv --kind parties | jq -r .result.batch)
tql import map --batch $B --proposed --fixed roles:customer
tql import preview --batch $B --dry-run           # the counts below; nothing marked
tql import preview --batch $B                     # would be done 35; duplicates of rows 3; duplicates of records 2
tql import apply --batch $B                       # applied 35, skipped 5
B2=$(tql import upload $H/parties-dups.csv --kind parties | jq -r .result.batch)
tql import map --batch $B2 --proposed --fixed roles:customer
tql import preview --batch $B2 && tql import apply --batch $B2   # done before: 35; skipped: 5; no new event
tql record get --type party --code C-9001         # still "Held Already", version 1
tql record get --type party --code C-0004         # "Kallang Cycles", version 1: nothing rewritten
```

**Seen at the rehearsal:** every line answered with exit 0, with the counts written beside it. The duplicates are named
row by row: 11 of 1, 22 of 2, 33 of 3; 39 and 40 of the two customers already held.

### 3. A pack goes in, up and out cleanly

A pack is a file of fields, rules and permissions for a trade or a country. `scripts/ledgerd` runs Ledger's own
commands on the install.

```
P=packs/reference
scripts/ledgerd --name handcheck pack install $P/ref-domain-1.0.toml --dry-run   # the plan, 11 steps; nothing written
scripts/ledgerd --name handcheck pack install $P/ref-domain-1.0.toml             # 11 made, each an event
scripts/ledgerd --name handcheck pack install $P/ref-domain-1.0.toml             # "already installed: nothing to do"
scripts/ledgerd --name handcheck pack upgrade $P/ref-domain-1.1.toml --dry-run   # only the difference: 3 steps
scripts/ledgerd --name handcheck pack upgrade $P/ref-domain-1.1.toml             # 3 made
scripts/ledgerd --name handcheck pack install $P/ref-country-1.0.toml            # 1 made: a journal over S$5,000 needs approval
scripts/ledgerd --name handcheck pack install $P/ref-trade-loose-1.0.toml        # REFUSED, exit 4; nothing written
scripts/ledgerd --name handcheck pack install $P/ref-trade-1.0.toml              # 1 made: its own rule, tighter
scripts/ledgerd --name handcheck pack remove ref-trade                           # its rule retired; the rest kept
scripts/ledgerd --name handcheck pack list                                       # country 1.0 and domain 1.1
tql status                                                                        # the same packs, with no restart
```

**The refusal, in its own words:** "rule [ref.country.journal.limit]: the code ref.country.journal.limit belongs to a
rule of the country layer: a rule of the trade layer cannot take its place".

### 4. Reports and files a person can hand over

```
tql report query --measures amount_total,line_count --group-by account --period $(TZ=Asia/Singapore date +%Y-%m)
tql report save --code cash-by-month --measures amount_in --group-by month --where "account = CASH"
tql report run --code cash-by-month
tql report render cash-by-month --format pdf --file cash.pdf
tql report render cash-by-month --format csv --file cash.csv
tql export entries --from $D --to $D --file entries.csv
tql export records party --file parties.csv
tql entry list --from $D --to $D
tql document render J-000005 --file sale.pdf
tql document render J-000005 --file sale2.pdf
sha512sum sale.pdf sale2.pdf
```

**Seen at the rehearsal:**
- **The query:** CASH 25900, SALES -5900, OPENING -20000.
- **The saved report:** the month, SGD 25900.
- **`cash.pdf`:** one A4 page saying "SGD 259.00", with its time in +08:00.
- **`cash.csv`:** the same row, "2026-12,SGD,259.00".
- **`entries.csv`, the accountant's file:** the sale's two lines, CASH debit 59.00 and SALES credit 59.00.
- **`parties.csv`:** 37 customers (check 2's 35 and the two held), with import's column names. A phone starting "+"
  is written behind an apostrophe, so a spreadsheet does not read it as a formula.
- **`entry list`:** J-000005 for the sale.
- **The voucher:** its lines, accounts and totals on A4. Both renders have the same digest.

### 5. The agent works through its tools only

A request that a rule holds is decided by another person: not the one who asked, and not the person an agent asks for.
So the agent here is Mei's, a manager's, and the owner decides.

```
tql actor add --code mei --kind person --key p1
tql role grant --actor mei --role manager --units ROOT --key p2
tql actor add --code mei-agent --kind agent --for mei --key a1
tql role grant --actor mei-agent --role back-office-agent --units ROOT --key a2
(umask 077; tql credential issue --actor mei-agent --label "Hand check" --key a3 \
  | jq -r .result.credential > ~/.ledger/handcheck/mei-agent.credential)
export LEDGER_CREDENTIAL_FILE=~/.ledger/handcheck/mei-agent.credential           # from here on, as the agent
tql actor me                                      # mei-agent, for mei: back-office-agent on ROOT
tql business describe                             # what there is, what it may do, what it may not read
tql describe journal post                         # the inputs, with examples
tql journal post --kind money --line account=CASH,amount_minor=600000,currency=SGD \
  --line account=SALES,amount_minor=-600000,currency=SGD --key big-1 --dry-run   # exit 3: it would be held
tql journal post --kind money --line account=CASH,amount_minor=600000,currency=SGD \
  --line account=SALES,amount_minor=-600000,currency=SGD --key big-1             # exit 3: APR-000001 and its link
tql approval approve --request APR-000001         # exit 5: an agent cannot approve
```

The held answer names the rule, the request, the people who may decide it (`approvers: ["owner"]`) and the link:
`https://localhost:7443/approve/APR-000001`.

**Now as the owner, in the browser:**
1. Open the link in `~/.ledger/handcheck/owner-enrol.url`. It works once, for 24 hours.
2. Scan the QR code with the authenticator app, and type the app's first code. The page says "owner is enrolled".
3. Open the request's link and sign in as `owner` with the app's next code.
4. Read the request in plain words: the lines, the rule that held it, "Proposed by mei-agent, for mei".
5. Press Approve. The page says "APR-000001 is approved, and its command is recorded".

```
set -a; . ~/.ledger/handcheck/tql.env; set +a     # the owner again
tql approval get --request APR-000001             # committed: proposed_by mei-agent, on_behalf_of mei, decided_by owner
tql entry list --from $D --to $D                  # the journal posted: CASH 600000, SALES -600000
```

**MCP: the same tools, the same rules.** On this machine, on the direct port:

```
(umask 077; printf 'Authorization: Bearer %s\n' "$(cat ~/.ledger/handcheck/mei-agent.credential)" > .dev/mcp.header)
curl -s -H @.dev/mcp.header -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' http://127.0.0.1:7461/mcp | jq '.result.tools | length'
curl -s -H @.dev/mcp.header -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"approval_approve","arguments":{"request":"APR-000001"}}}' \
  http://127.0.0.1:7461/mcp | jq '.result.isError'
rm .dev/mcp.header
```

**Seen at the rehearsal:**
- `tools/list` gave 108 tools.
- `approval_approve` answered `true`: forbidden, as with `tql`.

The scored runs of real models through these tools are task 9e's, reported separately.

## 3. Tidy up

```
unset LEDGER_CREDENTIAL_FILE
rm -f cash.pdf cash.csv entries.csv parties.csv sale.pdf sale2.pdf
scripts/install --remove handcheck --delete-the-record     # the three containers, the record and the folder
```

Remove the `handcheck` entry from the authenticator app, and the imported certificate from the browser.

## What the rehearsal found

The rehearsal on 14 December 2026 found three things, all now dealt with:

- **The approval page refused every real browser's forms.** It answered `Referrer-Policy: no-referrer`, so a browser
  sent the page's own forms with `Origin: null`, which the page refuses as another site's. Fixed before this sheet:
  `verification/M7/fix-page-origin.md` (PR #134).
- **A business of one person cannot decide what a rule holds.** The owner's own agent's request was held with
  `approvers: []`: the owner is the agent's person, and no one else may decide. That is decision 0007, by design. So
  check 5 uses a second person. Whether one-person businesses need another way is in M7's summary.
- **The https proxy refuses older clients.** `curl` and Node.js on OpenSSL 3.0, as Ubuntu 24.04 ships them, cannot
  connect. `docs/OPERATING.md` now names the clients seen to work and those refused.
