//! A shop from nothing to its first sale, by the ways a person would go (milestone M8). The guided set-up and the shop's
//! packs were each tested by themselves, and refused each other in both orders: the same accounts are in both. Here they
//! are used together, through `tql` and `ledgerd pack`, up to a sale with its tax. Written before the code.
#![cfg(all(
    feature = "mod-stock",
    feature = "mod-sales",
    feature = "mod-customers"
))]

use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

mod support;
use support::Service;

const ANSWERS: &str = r#"
[setup]
format = 1
currency = "SGD"
first_day = "2026-12-14"
money = ["CASH", "BANK"]
roles = ["manager", "staff"]

[[locations]]
code = "BUGIS"
name = "Bugis shop"

[opening_cash]
CASH = "200.00"
BANK = "1000.00"
"#;

struct Shop {
    db: TestDb,
    service: Service,
    folder: PathBuf,
}

/// The newest version of a pack of the repository.
fn pack(folder: &str, code: &str) -> String {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packs")
        .join(folder);
    let mut files: Vec<PathBuf> = std::fs::read_dir(here)
        .unwrap()
        .map(|file| file.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("{code}-1."))
        })
        .collect();
    files.sort();
    files
        .pop()
        .unwrap_or_else(|| panic!("no pack {code}"))
        .display()
        .to_string()
}

fn packs() -> [String; 5] {
    [
        pack("reference", "ref-stock-country"),
        pack("reference", "ref-sales-country"),
        pack("domain", "stock"),
        pack("domain", "sales"),
        pack("domain", "customers"),
    ]
}

/// `ledgerd` as the owner of the database runs it: its exit code and what it said.
fn ledgerd(db: &TestDb, arguments: &[&str]) -> (i32, Value, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(arguments)
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
        said,
    )
}

async fn shop(name: &str) -> Shop {
    let db = support::fresh().await;
    let (code, _, said) = ledgerd(
        &db,
        &["init", "--business", name, "--time-zone", "Asia/Singapore"],
    );
    assert_eq!(code, 0, "{said}");
    let mut service = Service::start(&db);
    service.credential = db.credential("owner").await;
    let folder = std::env::temp_dir().join(format!(
        "ledger-shop-{}-{}",
        std::process::id(),
        service.url.replace(['/', ':'], "")
    ));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("answers.toml"), ANSWERS).unwrap();
    Shop {
        db,
        service,
        folder,
    }
}

fn tql(s: &Shop, line: &str) -> (i32, Value) {
    tql_with(s, &s.service.credential, line)
}

/// The same, signed in as whoever holds this credential.
fn tql_with(s: &Shop, credential: &str, line: &str) -> (i32, Value) {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
    assert!(
        program.exists(),
        "tql is not built: run the whole check first"
    );
    let out = Command::new(program)
        .args(line.split_whitespace())
        .args(["--output", "json"])
        .current_dir(&s.folder)
        .env_clear()
        .env("LEDGER_URL", &s.service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    let reply = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| json!({"said": String::from_utf8_lossy(&out.stderr)}));
    (out.status.code().unwrap_or(-1), reply)
}

fn ok(s: &Shop, line: &str) -> Value {
    let (code, reply) = tql(s, line);
    assert_eq!(code, 0, "{line}: {reply}");
    reply["result"].clone()
}

fn install(s: &Shop) -> Vec<Value> {
    packs()
        .iter()
        .map(|path| {
            let (code, reply, said) = ledgerd(&s.db, &["pack", "install", path]);
            assert_eq!(code, 0, "{path}: {said}");
            reply
        })
        .collect()
}

async fn events(s: &Shop) -> i64 {
    sqlx::query_scalar("select count(*) from kernel.event")
        .fetch_one(&s.db.owner)
        .await
        .unwrap()
}

/// Every balance in money, by account, in cents.
fn money(s: &Shop) -> Value {
    let mut all = serde_json::Map::new();
    for row in ok(s, "balance list")["balances"].as_array().unwrap() {
        if row["currency"].is_string() && row["amount_minor"] != 0 {
            all.insert(
                row["account"].as_str().unwrap().into(),
                row["amount_minor"].clone(),
            );
        }
    }
    Value::Object(all)
}

/// Ten pairs in at 26.00, one sold for 109.00 with 9% in it, in cash.
fn first_sale(s: &Shop) {
    for (n, line) in [
        "setting set --code tax.rounding --value line",
        "item add --code SHOE --name Shoe --variant sku=SHOE-38",
        "party add --code P-SUPPLY --kind organisation --name Supply --roles supplier",
        "stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=SHOE-38,quantity=10,unit_cost=26.00",
        "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR \
         --payment method=cash,amount=109.00",
    ]
    .iter()
    .enumerate()
    {
        ok(s, &format!("{line} --key first-{n}"));
    }
}

/// What the books say then, worked out by hand: 200.00 and 1,000.00 opened, 260.00 of goods in, one pair out at its cost.
fn by_hand() -> Value {
    json!({"CASH": 20000 + 10900, "BANK": 100000, "OPENING": -120000, "SALES": -10000, "GST-OUTPUT": -900,
           "INVENTORY": 26000 - 2600, "RECEIVED-NOT-BILLED": -26000, "COGS": 2600})
}

/// The guided set-up first, the packs after it, the same answers once more: a sale.
#[tokio::test]
async fn set_up_then_packs_then_a_sale() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    let installed = install(&s);
    let kept = installed[1]["kept"].to_string();
    assert!(
        kept.contains(
            "account CASH: there already, kept; it may not go below zero, where this one may"
        ),
        "{kept}"
    );
    assert!(
        kept.contains("account SALES: there already, kept\""),
        "the same says no more: {kept}"
    );
    assert!(
        installed[3]["next"]
            .to_string()
            .contains("tql setup --answers"),
        "{}",
        installed[3]
    );
    let again = ok(&s, "setup --answers answers.toml");
    assert!(
        again["profile"]["made"].as_i64().unwrap() > 0,
        "the settings: {again}"
    );
    assert_eq!(again["openings"][0]["replayed"], true, "{again}");
    first_sale(&s);
    assert_eq!(money(&s), by_hand());
    // and once more: nothing at all
    let before = events(&s).await;
    let third = ok(&s, "setup --answers answers.toml");
    assert_eq!(third["profile"]["made"], 0, "{third}");
    assert_eq!(events(&s).await, before);
}

/// The packs first: the set-up finds their accounts, and its places are locations at once.
#[tokio::test]
async fn packs_then_set_up_then_a_sale() {
    let s = shop("Bugis Shoes").await;
    install(&s);
    let plan = ok(&s, "setup --answers answers.toml --dry-run");
    let next = plan["next"].to_string();
    assert!(
        next.contains("tax.rounding") && next.contains("tql stock open"),
        "{next}"
    );
    assert!(
        !next.contains("opening_balances"),
        "goods with a cost do not come by a journal: {next}"
    );
    let done = ok(&s, "setup --answers answers.toml");
    let kept = done["profile"]["kept"].to_string();
    assert!(
        kept.contains(
            "account CASH: there already, kept; it may go below zero, where this one may not"
        ),
        "{kept}"
    );
    // its place is a location from the start, not an account that counts for one
    let said: i64 = sqlx::query_scalar(
        "select count(*) from mod_stock.location l join kernel.account a on a.id = l.account_id \
          where a.code = 'LOC-BUGIS' and l.kind = 'shop'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(said, 1);
    first_sale(&s);
    assert_eq!(money(&s), by_hand());
}

/// An account that was there is no pack's: the pack goes, and it stays with what it holds.
#[tokio::test]
async fn a_kept_account_is_nobody_s() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    let country = pack("reference", "ref-sales-country");
    let (code, _, said) = ledgerd(&s.db, &["pack", "install", &country]);
    assert_eq!(code, 0, "{said}");
    let owned = "select count(*) from control.pack_object where object_kind = 'account' and object_code in ('CASH', 'SALES')";
    let owned: i64 = sqlx::query_scalar(owned)
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(owned, 0);
    let (code, _, said) = ledgerd(&s.db, &["pack", "remove", "ref-sales-country"]);
    assert_eq!(code, 0, "{said}");
    assert_eq!(money(&s)["CASH"], 20000);
}

/// What is there and is another thing stops a pack, a profile and the set-up before their first step, every one named.
#[tokio::test]
async fn a_different_account_stops_it_before_the_first_step() {
    let s = shop("Bugis Shoes").await;
    ok(
        &s,
        "account add --code SALES --name Sales --kind quantity --key a1",
    );
    ok(
        &s,
        "account add --code CASH --name Cash --kind money --currency USD --key a2",
    );
    let before = events(&s).await;
    let country = pack("reference", "ref-sales-country");
    for arguments in [
        &["pack", "install", &country][..],
        &["pack", "install", &country, "--dry-run"],
    ] {
        let (code, _, said) = ledgerd(&s.db, arguments);
        assert_ne!(code, 0);
        assert!(
            said.contains("SALES") && said.contains("its kind is quantity, not money"),
            "{said}"
        );
        assert!(
            said.contains("CASH") && said.contains("its currency is USD, not SGD"),
            "{said}"
        );
    }
    for line in [
        "setup --answers answers.toml",
        "setup --answers answers.toml --dry-run",
    ] {
        let (code, reply) = tql(&s, line);
        let message = reply["error"]["message"].as_str().unwrap_or_default();
        assert_eq!(code, 2, "{reply}");
        assert!(
            message.starts_with("nothing was made")
                && message.contains("SALES")
                && message.contains("CASH"),
            "{message}"
        );
    }
    assert_eq!(events(&s).await, before, "nothing was made");
}

/// The first shop's set-up makes a second: exported, applied where the same packs are, exported again: the same.
#[tokio::test]
async fn the_first_shop_s_profile_makes_a_second() {
    let first = shop("Bugis Shoes").await;
    install(&first);
    ok(&first, "setup --answers answers.toml");
    ok(
        &first,
        "location add --code LOC-BACK --name Backroom --kind stockroom --unit BUGIS --key l1",
    );
    ok(
        &first,
        "location add --code LOC-TRANSIT --name Transit --kind in-transit --key l2",
    );
    let file = first.folder.join("first.toml").display().to_string();
    ok(&first, &format!("profile export --file {file}"));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("[[stock.locations]]") && !text.contains("kind = \"quantity\""),
        "{text}"
    );
    let second = shop("Bugis Shoes Orchard").await;
    install(&second);
    ok(&second, &format!("profile apply {file}"));
    let of = |s: &Shop| {
        let mut profile = ok(s, "profile export")["profile"].clone();
        profile.as_object_mut().unwrap().remove("profile");
        profile
    };
    assert_eq!(of(&second), of(&first));
    let kinds: Vec<(String, String)> = sqlx::query_as(
        "select a.code, l.kind from mod_stock.location l join kernel.account a on a.id = l.account_id order by 1",
    )
    .fetch_all(&second.db.owner)
    .await
    .unwrap();
    let kinds: Vec<(&str, &str)> = kinds
        .iter()
        .map(|(code, kind)| (code.as_str(), kind.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("LOC-BACK", "stockroom"),
            ("LOC-BUGIS", "shop"),
            ("LOC-TRANSIT", "in-transit")
        ]
    );
}

/// A file exported before locations had their own section has their kinds among its accounts: it can be applied now.
#[tokio::test]
async fn a_file_of_before_is_read() {
    let s = shop("Bugis Shoes").await;
    install(&s);
    let file = s.folder.join("before.toml");
    std::fs::write(
        &file,
        "[profile]\nname = \"Before\"\nformat = 1\n\n[[accounts]]\ncode = \"LOC-BACK\"\nname = \"Backroom\"\nkind = \"stockroom\"\n",
    )
    .unwrap();
    ok(&s, &format!("profile apply {}", file.display()));
    let kind: String = sqlx::query_scalar("select kind from mod_stock.location")
        .fetch_one(&s.db.owner)
        .await
        .unwrap();
    assert_eq!(kind, "stockroom");
}

/// A shelf of the set-up is a shop when the stock pack comes; a stockroom says so. None becomes the in-transit location,
/// nor that one another.
#[tokio::test]
async fn a_stockroom_says_so() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    install(&s);
    let set = ok(
        &s,
        "location set --location LOC-BUGIS --kind stockroom --key k1",
    );
    assert_eq!(
        (&set["kind"], &set["back_orders"]),
        (&json!("stockroom"), &json!(false)),
        "{set}"
    );
    ok(
        &s,
        "location add --code LOC-TRANSIT --name Transit --kind in-transit --key k2",
    );
    let (code, reply) = tql(
        &s,
        "location set --location LOC-TRANSIT --kind shop --key k3",
    );
    assert_eq!(
        (code, reply["error"]["rule"]["id"].as_str()),
        (2, Some("location.in-transit")),
        "{reply}"
    );
    let (code, reply) = tql(
        &s,
        "location set --location LOC-BUGIS --kind in-transit --key k4",
    );
    assert_eq!(code, 4, "{reply}");
    let (code, reply) = tql(&s, "location set --location LOC-BUGIS --key k5");
    assert_eq!(code, 4, "{reply}");
}

/// The next steps name every setting that the packs ask for and nobody has given, whatever the packs, and none that the
/// answers settle.
#[tokio::test]
async fn the_next_steps_name_what_the_packs_still_ask() {
    let s = shop("Bugis Shoes").await;
    install(&s);
    let before = ok(&s, "setup --answers answers.toml")["next"].to_string();
    for code in [
        "tax.rounding",
        "sales.receivable_account",
        "sales.method.card",
        "tax.registration_no",
    ] {
        assert!(
            before.contains(&format!("tql setting set --code {code} --value")),
            "{code}: {before}"
        );
    }
    assert!(
        before.contains("Tax is rounded per line or per document: tql setting set"),
        "its label: {before}"
    );
    assert!(
        !before.contains("--code sales.method.cash")
            && !before.contains("--code stock.inventory_account"),
        "{before}"
    );
    ok(&s, "setting set --code tax.rounding --value line --key r1");
    let after = ok(&s, "setup --answers answers.toml --dry-run")["next"].to_string();
    assert!(!after.contains("tax.rounding"), "{after}");
}

/// However many packs a business has, the set-up applied once more has a key that fits.
#[tokio::test]
async fn keys_have_a_length() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    for n in 0..14 {
        let path = s.folder.join(format!("small-{n}.toml"));
        std::fs::write(
            &path,
            format!("[pack]\ncode = \"a-small-country-pack-{n}\"\nkind = \"country\"\nversion = \"1.0\"\npublisher = \"Test\"\n"),
        )
        .unwrap();
        let (code, _, said) = ledgerd(&s.db, &["pack", "install", &path.display().to_string()]);
        assert_eq!(code, 0, "{said}");
    }
    install(&s);
    ok(&s, "setup --answers answers.toml");
}

/// A key that is too long, sent by a person: the answer says so, with the limit, and not only that the event is not well formed.
#[tokio::test]
async fn a_key_too_long_is_said() {
    let s = shop("Bugis Shoes").await;
    let (code, reply) = tql(
        &s,
        &format!(
            "account add --code X --name X --kind quantity --key {}",
            "k".repeat(201)
        ),
    );
    let error = &reply["error"];
    assert_eq!(
        (
            code,
            &error["code"],
            error["retry"].as_bool().unwrap_or(false)
        ),
        (4, &json!("invalid"), false),
        "{reply}"
    );
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("at most 200 characters, and this one has 201"),
        "{reply}"
    );
    ok(
        &s,
        &format!(
            "account add --code X --name X --kind quantity --key {}",
            "k".repeat(200)
        ),
    );
}

/// An account that was kept, and that the pack's next version changes, is kept again and is still nobody's.
#[tokio::test]
async fn a_kept_account_is_kept_by_an_upgrade_too() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    let country = pack("reference", "ref-sales-country");
    let (code, _, said) = ledgerd(&s.db, &["pack", "install", &country]);
    assert_eq!(code, 0, "{said}");
    let text = std::fs::read_to_string(&country).unwrap();
    let (at, _) = text.match_indices("code = \"CASH\"").next().unwrap();
    let (head, cash) = text.split_at(at);
    let newer = format!(
        "{head}{}",
        cash.replacen("name = \"", "name = \"The till: ", 1)
    )
    .replacen("version = \"1.0\"", "version = \"1.9\"", 1);
    assert!(
        newer.contains("version = \"1.9\"") && newer.contains("The till: "),
        "the newer pack is another"
    );
    let path = s.folder.join("newer.toml");
    std::fs::write(&path, newer).unwrap();
    let (code, reply, said) = ledgerd(&s.db, &["pack", "upgrade", &path.display().to_string()]);
    assert_eq!(code, 0, "{said}");
    assert!(
        reply["kept"]
            .to_string()
            .contains("account CASH: there already, kept"),
        "{said}"
    );
    let (name, owned): (String, i64) = sqlx::query_as(
        "select a.name, (select count(*) from control.pack_object o where o.object_kind = 'account' and o.object_code = 'CASH') \
           from kernel.account a where a.code = 'CASH'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!((name.as_str(), owned), ("CASH", 0));
}

/// Whoever the set-up says to put at the till can sell, and can do nothing else with money (M8). It said `cashier` until
/// 25 December 2026, a role of its own from before there were sales: it couldn't sell, could take the drawer's money by a
/// journal that names its shop, and read the balance of every account that belongs to no shop, wages too.
#[tokio::test]
async fn who_the_set_up_puts_at_the_till_sells_and_touches_no_journal() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    install(&s);
    let again = ok(&s, "setup --answers answers.toml");
    first_sale(&s);
    // by the set-up's own words: the role it names, at the place it names
    let next = again["next"].to_string();
    let words = "tql role grant --actor <code> --role staff --units BUGIS";
    assert!(next.contains(words), "{next}");
    assert!(
        next.contains("Somebody who sells at BUGIS: tql actor add"),
        "the pack of sales is there: {next}"
    );
    ok(&s, "actor add --code mei --kind person --key mei-1");
    ok(
        &s,
        "role grant --actor mei --role staff --units BUGIS --key mei-2",
    );
    ok(
        &s,
        "account add --code WAGES --name Wages --kind money --currency SGD --allow-negative true --key mei-3",
    );
    let mei = s.db.credential("mei").await;
    let as_mei = |line: &str| tql_with(&s, &mei, line);
    let (code, sold) = as_mei(
        "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR \
         --payment method=cash,amount=109.00 --key mei-4",
    );
    assert_eq!(code, 0, "{sold}");
    let before = money(&s);
    for line in [
        "journal post --kind money --unit BUGIS --line account=SALES,currency=SGD,amount_minor=10900 \
         --line account=CASH,currency=SGD,amount_minor=-10900 --key mei-5",
        "journal post --kind money --line account=WAGES,currency=SGD,amount_minor=10900 \
         --line account=CASH,currency=SGD,amount_minor=-10900 --key mei-6",
        "balance list",
        "balance list --account WAGES",
        "entry list --from 2026-01-01 --to 2099-12-31",
    ] {
        let (code, said) = as_mei(line);
        assert_eq!(code, 5, "{line}: {said}");
    }
    assert_eq!(money(&s), before, "not a cent moved");
}

/// A business set up before that holds the role `cashier`, made for it then: the same answers applied again leave it and its
/// people as they are, open no money twice, and make no such role where there is none.
#[tokio::test]
async fn a_role_of_before_stays_and_none_is_made() {
    let s = shop("Bugis Shoes").await;
    ok(
        &s,
        "role add --code cashier --name Cashier --for-kind person --key r1",
    );
    ok(
        &s,
        "permission set --role cashier --resource group:journal --scope location --key r2",
    );
    let old = ANSWERS.replace("\"staff\"", "\"cashier\"");
    std::fs::write(s.folder.join("old.toml"), old).unwrap();
    let first = ok(&s, "setup --answers old.toml");
    let opened = money(&s);
    let again = ok(&s, "setup --answers answers.toml");
    assert_eq!(first["digest"], again["digest"]);
    assert_eq!(again["openings"][0]["replayed"], true, "{again}");
    assert_eq!(money(&s), opened);
    let kept: Vec<(String, String)> = sqlx::query_as(
        "select r.code, p.scope_kind from control.role r join control.permission p on p.role_code = r.code \
          where r.code = 'cashier' and p.resource = 'group:journal'",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(kept, [("cashier".to_string(), "location".to_string())]);
    let other = shop("Orchard Bags").await;
    ok(&other, "setup --answers answers.toml");
    let made: i64 = sqlx::query_scalar("select count(*) from control.role where code = 'cashier'")
        .fetch_one(&other.db.owner)
        .await
        .unwrap();
    assert_eq!(made, 0);
}

/// The set-up of before applied its profile, a role of its own in it, under the key `setup:<digest>:profile`. Applied again after
/// an upgrade the same answers make another profile: under that key they would be refused, as a key used for something else, and
/// the owner could not set up what a pack added.
#[tokio::test]
async fn answers_applied_by_the_version_before_are_applied_again() {
    let s = shop("Bugis Shoes").await;
    let planned = ok(&s, "setup --answers answers.toml --dry-run");
    let digest = &planned["digest"].as_str().unwrap()[..32];
    std::fs::write(
        s.folder.join("before.toml"),
        "[profile]\nformat = 1\nname = \"Bugis Shoes\"\n\n[[units]]\ncode = \"BUGIS\"\nname = \"Bugis shop\"\nunder = \"ROOT\"\n\n\
         [[roles]]\ncode = \"cashier\"\nname = \"Cashier\"\nfor_kind = \"person\"\n\n\
         [[permissions]]\nrole = \"cashier\"\nresource = \"group:journal\"\nscope = \"location\"\n",
    )
    .unwrap();
    ok(
        &s,
        &format!("profile apply before.toml --key setup:{digest}:profile"),
    );
    let done = ok(&s, "setup --answers answers.toml");
    assert!(done["profile"]["made"].as_i64().unwrap() > 0, "{done}");
    assert_eq!(
        money(&s),
        json!({"CASH": 20000, "BANK": 100000, "OPENING": -120000})
    );
}

/// What the owner changed since stays: the set-up applied once more, for what a pack adds, takes back nothing.
#[tokio::test]
async fn the_set_up_applied_again_keeps_what_the_owner_changed() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    ok(
        &s,
        "permission set --role staff --resource group:journal-read --scope unit --key p1",
    );
    install(&s);
    ok(
        &s,
        "account add --code TILL-2 --name Till --kind money --currency SGD --key t1",
    );
    ok(
        &s,
        "setting set --code sales.method.cash --value TILL-2 --key s1",
    );
    let again = ok(&s, "setup --answers answers.toml");
    let kept = again["profile"]["kept"].to_string();
    assert!(
        kept.contains("sales.method.cash: there already, kept; its value stays TILL-2, not CASH"),
        "{kept}"
    );
    let scope: String = sqlx::query_scalar(
        "select scope_kind from control.permission where role_code = 'staff' and resource = 'group:journal-read'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(scope, "unit");
}

/// Goods counted onto the shelves before the shop had its packs stand there without a cost. Opening them gives the cost of
/// what is there: nothing moves, the quantity must be the shelf's own, and every location that holds some is in the command.
#[tokio::test]
async fn goods_counted_before_the_packs_get_their_cost() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    ok(
        &s,
        "account add --code LOC-BACK --name Back --kind quantity --unit BUGIS --key a1",
    );
    ok(
        &s,
        "item add --code SHOE --name Shoe --variant sku=SHOE-38 --key i1",
    );
    for (location, quantity) in [("LOC-BUGIS", 10), ("LOC-BACK", 4)] {
        ok(
            &s,
            &format!(
                "journal post --kind quantity --line account={location},sku=SHOE-38,quantity={quantity} \
                 --line account=BND-OPENING,sku=SHOE-38,quantity=-{quantity} --key j-{location}"
            ),
        );
    }
    install(&s);
    ok(&s, "setup --answers answers.toml");
    let open = |lines: &str, key: &str| tql(&s, &format!("stock open {lines} --key {key}"));
    let line = |location: &str, quantity: i64, cost: &str| {
        format!("--line location={location},sku=SHOE-38,quantity={quantity},unit_cost={cost}")
    };
    let before = events(&s).await;
    let (code, reply) = open(
        &format!(
            "{} {}",
            line("LOC-BUGIS", 9, "26.00"),
            line("LOC-BACK", 4, "26.00")
        ),
        "o1",
    );
    assert_eq!(
        (code, reply["error"]["rule"]["id"].as_str()),
        (2, Some("stock.open-other-quantity")),
        "{reply}"
    );
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("holds 10 of SHOE-38") && message.contains("9 was given"),
        "{message}"
    );
    let (code, reply) = open(&line("LOC-BUGIS", 10, "26.00"), "o2");
    assert_eq!(
        (code, reply["error"]["rule"]["id"].as_str()),
        (2, Some("stock.open-elsewhere")),
        "{reply}"
    );
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("LOC-BACK"),
        "{reply}"
    );
    assert_eq!(events(&s).await, before);
    let (code, reply) = open(
        &format!(
            "{} {}",
            line("LOC-BUGIS", 10, "26.00"),
            line("LOC-BACK", 4, "26.00")
        ),
        "o3",
    );
    assert_eq!(code, 0, "{reply}");
    assert_eq!(reply["result"]["lines"][0]["was_there"], true, "{reply}");
    let held: Vec<(String, String)> = sqlx::query_as(
        "select a.code, trim_scale(b.quantity_posted)::text from kernel.balance b join kernel.account a on a.id = b.account_id \
          where a.kind = 'quantity' order by 1",
    )
    .fetch_all(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(
        held,
        [
            ("LOC-BACK".into(), "4".into()),
            ("LOC-BUGIS".into(), "10".into())
        ],
        "nothing moved"
    );
    assert_eq!(money(&s)["INVENTORY"], 14 * 2600);
    // and it is sold at that cost
    ok(&s, "setting set --code tax.rounding --value line --key t1");
    ok(
        &s,
        "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR \
         --payment method=cash,amount=109.00 --key s1",
    );
    let books = money(&s);
    assert_eq!(
        (&books["COGS"], &books["INVENTORY"]),
        (&json!(2600), &json!(13 * 2600)),
        "{books}"
    );
    // once: the cost is there now
    let (_, reply) = open(
        &format!(
            "{} {}",
            line("LOC-BUGIS", 9, "26.00"),
            line("LOC-BACK", 4, "26.00")
        ),
        "o4",
    );
    assert_eq!(
        reply["error"]["rule"]["id"], "stock.open-after-movements",
        "{reply}"
    );
}

/// A wrong cost given to goods that were there is not taken back by event.reverse. What an owner does instead, before any of
/// them is sold: write them off, receive them at the right cost, and one journal that clears the three accounts between.
#[tokio::test]
async fn a_wrong_opening_cost_is_put_right() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    ok(
        &s,
        "item add --code SHOE --name Shoe --variant sku=SHOE-38 --key i1",
    );
    ok(
        &s,
        "journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38,quantity=10 \
         --line account=BND-OPENING,sku=SHOE-38,quantity=-10 --key j1",
    );
    install(&s);
    ok(
        &s,
        "party add --code P-SUPPLY --kind organisation --name Supply --roles supplier --key p1",
    );
    // 62.00 for 26.00
    ok(
        &s,
        "stock open --line location=LOC-BUGIS,sku=SHOE-38,quantity=10,unit_cost=62.00 --key o1",
    );
    let words = refused(
        &s,
        "event reverse --event o1 --reason wrong --key x1",
        "stock.open-not-reversed",
    );
    assert!(
        words.contains("--reason lost") && words.contains("operator notes"),
        "{words}"
    );
    ok(
        &s,
        "stock adjust --location LOC-BUGIS --reason lost --line sku=SHOE-38,quantity=10 --key a1",
    );
    ok(
        &s,
        "stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=SHOE-38,quantity=10,unit_cost=26.00 --key r1",
    );
    ok(
        &s,
        "journal post --kind money --line account=RECEIVED-NOT-BILLED,amount_minor=26000,currency=SGD,party=P-SUPPLY \
         --line account=STOCK-LOSSES,amount_minor=-62000,currency=SGD --line account=OPENING,amount_minor=36000,currency=SGD \
         --key j2",
    );
    assert_eq!(
        money(&s),
        json!({"CASH": 20000, "BANK": 100000, "INVENTORY": 26000, "OPENING": -120000 - 26000}),
        "as if it had been opened at 26.00"
    );
}

// ---------------------------------------------------------------- goods that stand without a cost

/// Ten pairs counted onto the shelf before the packs, which stand there without a cost, in a shop that sells.
async fn shop_that_counted_first() -> Shop {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    for (n, line) in [
        "item add --code SHOE --name Shoe --variant sku=SHOE-38 --variant sku=SHOE-39",
        "journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38,quantity=10 \
         --line account=BND-OPENING,sku=SHOE-38,quantity=-10",
    ]
    .iter()
    .enumerate()
    {
        ok(&s, &format!("{line} --key n-{n}"));
    }
    install(&s);
    ok(&s, "setup --answers answers.toml");
    ok(&s, "setting set --code tax.rounding --value line --key n-t");
    ok(
        &s,
        "party add --code P-SUPPLY --kind organisation --name Supply --roles supplier --key n-p",
    );
    s
}

const SOLD: &str = "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR \
                    --payment method=cash,amount=109.00";

fn refused(s: &Shop, line: &str, rule: &str) -> String {
    let (code, reply) = tql(s, line);
    assert_eq!(
        (code, reply["error"]["rule"]["id"].as_str()),
        (2, Some(rule)),
        "{line}: {reply}"
    );
    reply["error"]["message"].as_str().unwrap().to_string()
}

async fn on_shelf(s: &Shop, sku: &str) -> String {
    sqlx::query_scalar(
        "select trim_scale(coalesce(sum(b.quantity_posted), 0))::text from kernel.balance b \
           join kernel.account a on a.id = b.account_id join kernel.item_variant v on v.id = b.variant_id \
          where a.kind = 'quantity' and v.sku = $1",
    )
    .bind(sku)
    .fetch_one(&s.db.owner)
    .await
    .unwrap()
}

fn nightly(s: &Shop, kind: &str) -> Value {
    let (code, reply, said) = {
        let out = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
            .args(["job", "run", kind])
            .env_clear()
            .envs(s.db.env(Role::App))
            .output()
            .unwrap();
        (
            out.status.code(),
            serde_json::from_slice::<Value>(&out.stdout).unwrap_or(Value::Null),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    assert_eq!(code, Some(0), "{kind}: {reply} {said}");
    reply["outcome"].clone()
}

/// Goods without a cost are sold: no sale stops at the counter, and the reply says that no cost is booked. A cost beside
/// them is refused, as it would be spread over all of them for good. Red on main: the sale stops with an error of the
/// database, and the receipt makes 13.00 of 26.00.
#[tokio::test]
async fn goods_without_a_cost_are_sold_and_take_none_beside_them() {
    let s = shop_that_counted_first().await;
    let receive = "stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=SHOE-38,quantity=10,unit_cost=26.00";
    let words = refused(&s, &format!("{receive} --key r1"), "stock.no-cost-yet");
    assert!(
        words.contains("at LOC-BUGIS")
            && words.contains("tql stock open --line location=LOC-BUGIS,sku=SHOE-38"),
        "{words}"
    );
    let (code, reply) = tql(&s, &format!("{SOLD} --key s1"));
    assert_eq!(code, 0, "{reply}");
    let warned = reply["warnings"].to_string();
    assert!(
        warned.contains("SHOE-38 has no cost yet") && warned.contains("tql stock open"),
        "{reply}"
    );
    let books = money(&s);
    assert!(
        books["COGS"].is_null() && books["INVENTORY"].is_null(),
        "{books}"
    );
    assert_eq!(
        (&books["SALES"], on_shelf(&s, "SHOE-38").await),
        (&json!(-10000), "9".into())
    );
    // what the service may ask the kernel: SKUs, of those it names, and nothing of where they are or how many
    let mut asked = s.db.app.begin().await.unwrap();
    sqlx::query(
        "select set_config('ledger.business_id', (select id::text from foundation.business), true)",
    )
    .execute(&mut *asked)
    .await
    .unwrap();
    let answer: Vec<String> =
        sqlx::query_scalar("select kernel.never_costed(array['shoe-38', 'NO-SUCH'])")
            .fetch_one(&mut *asked)
            .await
            .unwrap();
    assert_eq!(answer, ["SHOE-38"]);
    asked.rollback().await.unwrap();
    // sold out, nothing stands without a cost: what comes in then has its own
    ok(
        &s,
        "stock adjust --location LOC-BUGIS --reason lost --line sku=SHOE-38,quantity=9 --key l1",
    );
    ok(&s, &format!("{receive} --key r2"));
    let (_, reply) = tql(&s, &format!("{SOLD} --key s2"));
    assert!(
        reply["warnings"].as_array().is_none_or(Vec::is_empty),
        "{reply}"
    );
    assert_eq!(money(&s)["COGS"], 2600);
}

/// Every way such goods move, and the way back: after it the books and the shelf are as they were, and the nightly check
/// finds no difference.
#[tokio::test]
async fn what_moves_at_no_cost_can_be_taken_back() {
    let s = shop_that_counted_first().await;
    ok(
        &s,
        "party add --code P-ANA --kind person --name Ana --roles customer --key p-ana",
    );
    ok(
        &s,
        "location add --code LOC-BACK --name Stockroom --kind stockroom --key loc-back",
    );
    ok(
        &s,
        "setting set --code sales.receivable_account --value RECEIVABLE --key owed",
    );
    let before = (money(&s), on_shelf(&s, "SHOE-38").await);
    let line = "--line sku=SHOE-38,quantity=1";
    for (n, (there, back)) in [
        (SOLD.to_string(), "event reverse --event there-0 --reason wrong".to_string()),
        (SOLD.to_string(), format!("refund record --of there-1 {line} --restock true --payment method=cash,amount=109.00")),
        (
            "invoice issue --location LOC-BUGIS --party P-ANA --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR".into(),
            "invoice void --invoice @ --reason wrong".into(),
        ),
        (
            format!("stock move --from LOC-BUGIS --to LOC-BACK {line}"),
            format!("stock move --from LOC-BACK --to LOC-BUGIS {line}"),
        ),
        (
            format!("stock adjust --location LOC-BUGIS --reason lost {line}"),
            format!("stock adjust --location LOC-BUGIS --reason found {line}"),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let done = ok(&s, &format!("{there} --key there-{n}"));
        let number = done["document"].as_str().unwrap_or_default();
        ok(&s, &format!("{} --key back-{n}", back.replace('@', number)));
        assert_eq!((money(&s), on_shelf(&s, "SHOE-38").await), before, "{there}: {back}");
        assert_eq!(nightly(&s, "reconcile")["count"], 0, "{there}: {back}");
    }
    // an exchange: one comes back at nothing, another goes at nothing
    ok(&s, &format!("{SOLD} --key s9"));
    let between = money(&s);
    ok(
        &s,
        "exchange record --of s9 --return sku=SHOE-38,quantity=1 --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR \
         --payment method=cash,amount=0.00 --key x9",
    );
    assert_eq!(
        (money(&s), on_shelf(&s, "SHOE-38").await),
        (between, "9".into())
    );
    // a count's surplus is posted: units at nothing beside units at nothing
    let count = ok(&s, "stockcount open --location LOC-BUGIS --key c1")["count"]
        .as_str()
        .unwrap()
        .to_string();
    ok(
        &s,
        &format!("stockcount record --count {count} --line sku=SHOE-38,counted=11 --key c2"),
    );
    ok(&s, &format!("stockcount post --count {count} --key c3"));
    assert_eq!(on_shelf(&s, "SHOE-38").await, "11");
    assert_eq!(nightly(&s, "reconcile")["count"], 0);
    // the accountant's file and the document itself take a line of nothing (a sale has no template to draw it by yet)
    ok(&s, "export entries --from 2026-01-01 --to 2099-01-01");
    let number: String = sqlx::query_scalar(
        "select number from kernel.document where doc_type = 'sale' order by number limit 1",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    ok(&s, &format!("document get --number {number}"));
}

/// The shop learns of it: a task for what was sold, one list at night, both closed by the opening, whose answer says what is
/// missing. What was sold at nothing cannot come back at nothing among goods that have a cost.
#[tokio::test]
async fn goods_without_a_cost_are_asked_for_and_then_given_one() {
    let s = shop_that_counted_first().await;
    for n in 0..3 {
        ok(&s, &format!("{SOLD} --key s{n}"));
    }
    let open = |s: &Shop| -> Vec<String> {
        let mut all: Vec<String> = ok(s, "task list")["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|task| task["status"] == "open")
            .map(|task| task["sentence"].as_str().unwrap().to_string())
            .collect();
        all.sort();
        all
    };
    nightly(&s, "stock.no-cost");
    nightly(&s, "stock.no-cost");
    let one = open(&s);
    assert_eq!(one.len(), 1, "one, however many were sold: {one:?}");
    assert!(
        one[0].starts_with("SHOE-38 was sold at no cost, 3 so far"),
        "{one:?}"
    );
    nightly(&s, "stock.reorder-night");
    nightly(&s, "stock.reorder-night");
    let two = open(&s);
    assert_eq!(two.len(), 2, "{two:?}");
    assert!(
        two[0].starts_with("On hand without a cost: SHOE-38."),
        "{two:?}"
    );
    let seen = ok(&s, "stock uncosted");
    assert_eq!(
        (
            &seen["rows"][0]["sku"],
            &seen["rows"][0]["on_hand"],
            &seen["rows"][0]["sold_at_no_cost"]
        ),
        (&json!("SHOE-38"), &json!("7.0000"), &json!("3.0000")),
        "{seen}"
    );
    // who may open stock and not read costs is told that a cost is missing, and not which
    for line in [
        "role add --code opener --name Opener --key op-1",
        "permission set --role opener --resource group:stock-admin --scope all --key op-2",
        "actor add --code ola --kind person --key op-3",
        "role grant --actor ola --role opener --units ROOT --key op-4",
    ] {
        ok(&s, line);
    }
    let gate = ledger_gate::Gate::open(s.db.app.clone())
        .await
        .unwrap()
        .with_modules(std::sync::Arc::new(support::all_modules()));
    let ola = ledger_gate::Principal {
        actor: "ola".into(),
        kind: "person".into(),
        on_behalf_of: None,
    };
    let asked: ledger_api::CommandRequest = serde_json::from_value(json!({"inputs": {"lines": [
        {"location": "LOC-BUGIS", "sku": "SHOE-38", "quantity": "7", "unit_cost": "26.00"}]}}))
    .unwrap();
    let told = gate.run_as(&ola, "stock.open", &asked, None, true).await;
    assert!(told.is_ok(), "{told:?}");
    let said = told.to_json();
    assert!(
        said.contains("3 of SHOE-38 were sold before at no cost"),
        "{said}"
    );
    for figure in ["7800", "78.00", "18200", "missing_minor", "without"] {
        assert!(!said.contains(figure), "{figure}: {said}");
    }
    let (code, reply) = tql(
        &s,
        "stock open --line location=LOC-BUGIS,sku=SHOE-38,quantity=7,unit_cost=26.00 --key o1",
    );
    assert_eq!(code, 0, "{reply}");
    assert_eq!(
        reply["result"]["sold_at_no_cost"][0]["missing_minor"],
        3 * 2600,
        "{reply}"
    );
    assert!(
        reply["warnings"]
            .to_string()
            .contains("3 of SHOE-38 were sold before at no cost: 78.00"),
        "{reply}"
    );
    assert_eq!(open(&s), Vec::<String>::new());
    let books = money(&s);
    assert_eq!(
        (&books["INVENTORY"], books["COGS"].is_null()),
        (&json!(7 * 2600), true),
        "not posted by itself: {books}"
    );
    // the journal of the operator notes: cost of goods as if they had had their cost, the opening balance whole
    ok(
        &s,
        "journal post --kind money --line account=COGS,amount_minor=7800,currency=SGD \
         --line account=OPENING,amount_minor=-7800,currency=SGD --key cost",
    );
    let books = money(&s);
    assert_eq!(
        (&books["COGS"], &books["INVENTORY"], &books["OPENING"]),
        (&json!(7800), &json!(7 * 2600), &json!(-120_000 - 10 * 2600)),
        "{books}"
    );
    let back =
        "refund record --of s0 --line sku=SHOE-38,quantity=1 --payment method=cash,amount=109.00";
    let words = refused(
        &s,
        &format!("{back} --restock true --key b1"),
        "refund.restock-no-cost",
    );
    assert!(
        words.contains("restock false") && words.contains("--reason found"),
        "{words}"
    );
    ok(&s, &format!("{back} --restock false --key b2"));
    ok(
        &s,
        "stock adjust --location LOC-BUGIS --reason found --line sku=SHOE-38,quantity=1 --key b3",
    );
    assert_eq!(money(&s)["INVENTORY"], 8 * 2600);
    assert_eq!(nightly(&s, "reconcile")["count"], 0);
}

/// A cost that rounds to nothing stops no sale either: 0.4 of what costs a cent. Red on main, for goods that have a cost.
#[tokio::test]
async fn a_cost_that_rounds_to_nothing_stops_no_sale() {
    let s = shop("Bugis Beads").await;
    ok(&s, "setup --answers answers.toml");
    install(&s);
    ok(&s, "setup --answers answers.toml");
    for (n, line) in [
        "setting set --code tax.rounding --value line",
        "item add --code BEAD --name Bead --variant sku=BEAD-G",
        "party add --code P-SUPPLY --kind organisation --name Supply --roles supplier",
        "stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=BEAD-G,quantity=1000,unit_cost=0.01",
    ]
    .iter()
    .enumerate()
    {
        ok(&s, &format!("{line} --key b-{n}"));
    }
    let (code, reply) = tql(
        &s,
        "sale record --location LOC-BUGIS --line sku=BEAD-G,quantity=0.4,unit_price=5.00,tax_code=SR \
         --payment method=cash,amount=2.00 --key s1",
    );
    assert_eq!(code, 0, "{reply}");
    assert!(
        reply["warnings"].as_array().is_none_or(Vec::is_empty),
        "it has a cost: {reply}"
    );
    ok(
        &s,
        "refund record --of s1 --line sku=BEAD-G,quantity=0.4 --restock true --payment method=cash,amount=2.00 --key r1",
    );
    assert_eq!(
        (&money(&s)["INVENTORY"], on_shelf(&s, "BEAD-G").await),
        (&json!(1000), "1000".into())
    );
    assert_eq!(nightly(&s, "reconcile")["count"], 0);
}

/// A second shop made from the first one's profile has its settings, and sells with its tax once it has given what is its
/// own. The file names those, and holds the value of none.
#[tokio::test]
async fn a_second_shop_made_from_a_profile_sells() {
    let first = shop("Bugis Shoes").await;
    install(&first);
    let fashion = pack("trade", "fashion-retail");
    let (code, _, said) = ledgerd(&first.db, &["pack", "install", &fashion]);
    assert_eq!(code, 0, "{said}");
    ok(&first, "setup --answers answers.toml");
    let today: String =
        sqlx::query_scalar("select (now() at time zone 'Asia/Singapore')::date::text")
            .fetch_one(&first.db.owner)
            .await
            .unwrap();
    ok(
        &first,
        "location add --code LOC-WAY --name Way --kind in-transit --key l1",
    );
    for (n, line) in [
        "setting set --code tax.rounding --value line".to_string(),
        "setting set --code sales.invoice_terms_days --value 45".to_string(),
        "setting set --code stock.transit_location --value LOC-WAY".to_string(),
        "setting set --code tax.registration_no --value M9-7654321-X".to_string(),
        format!("setting set --code sales.exchange_window_days --value 21 --valid-from {today}"),
    ]
    .iter()
    .enumerate()
    {
        ok(&first, &format!("{line} --key s{n}"));
    }
    let file = first.folder.join("first.toml").display().to_string();
    let exported = ok(&first, &format!("profile export --file {file}"));
    let left: Vec<&str> = exported["left_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|left| left["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        left,
        ["sales.exchange_window_days", "tax.registration_no"],
        "{exported}"
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        !text.contains("M9-7654321-X") && !exported.to_string().contains("M9-7654321-X"),
        "{text}"
    );
    assert!(
        text.contains("tax.registration_no") && text.contains("[[setting_values]]"),
        "{text}"
    );

    let second = shop("Bugis Shoes Orchard").await;
    install(&second);
    let (code, _, said) = ledgerd(&second.db, &["pack", "install", &fashion]);
    assert_eq!(code, 0, "{said}");
    let planned = ok(&second, &format!("profile apply {file} --dry-run"));
    let applied = ok(&second, &format!("profile apply {file}"));
    assert_eq!(planned["next"], applied["next"]);
    let next = applied["next"].to_string();
    let label: String = sqlx::query_scalar(
        "select label from control.setting_def where code = 'tax.registration_no'",
    )
    .fetch_one(&second.db.owner)
    .await
    .unwrap();
    assert!(
        next.contains(&format!("{label}: give this business's own"))
            && next.contains("--code tax.registration_no")
            && next.contains("--code sales.exchange_window_days"),
        "{next}"
    );
    for (code, value) in [
        ("sales.invoice_terms_days", "45"),
        ("stock.transit_location", "LOC-WAY"),
        ("sales.method.cash", "CASH"),
    ] {
        assert_eq!(
            ok(&second, &format!("setting get --code {code}"))["value"],
            value
        );
    }
    // what is its own, given: no longer asked for
    ok(
        &second,
        "setting set --code tax.registration_no --value M9-1234567-A --key n1",
    );
    let again = ok(&second, &format!("profile apply {file}"));
    assert!(
        !again["next"].to_string().contains("tax.registration_no"),
        "{again}"
    );
    for (n, line) in [
        "item add --code SHOE --name Shoe --variant sku=SHOE-38",
        "party add --code P-SUPPLY --kind organisation --name Supply --roles supplier",
        "stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=SHOE-38,quantity=10,unit_cost=26.00",
        "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=109.00,tax_code=SR \
         --payment method=cash,amount=109.00",
    ]
    .iter()
    .enumerate()
    {
        ok(&second, &format!("{line} --key b{n}"));
    }
    let books = money(&second);
    assert_eq!(
        (&books["CASH"], &books["SALES"], &books["GST-OUTPUT"]),
        (&json!(10900), &json!(-10000), &json!(-900)),
        "{books}"
    );
}

/// Every shape a setting may have is decided on: only these go along by themselves. A new one stays out until somebody says.
#[tokio::test]
async fn only_settings_that_say_nothing_of_a_business_go_along() {
    let s = shop("Bugis Shoes").await;
    ok(
        &s,
        "account add --code TILL --name Till --kind money --currency SGD --key a1",
    );
    ok(
        &s,
        "account add --code SHELF --name Shelf --kind quantity --key a2",
    );
    let shapes = [
        ("a.account", "account:money", "TILL", None, true),
        ("a.location", "location", "SHELF", None, true),
        ("a.choice", "choice:x|y", "x", None, true),
        ("a.flag", "flag", "true", None, true),
        ("a.amount", "amount", "14", None, true),
        ("a.day", "date", "2026-12-01", None, true),
        ("a.text", "text", "SECRET-1", None, false),
        ("a.said_text", "text", "OPEN-1", Some(true), true),
        ("a.said_flag", "flag", "true", Some(false), false),
    ];
    for (code, shape, value, says, _) in shapes {
        sqlx::query(
            "insert into control.setting_def (business_id, code, label, shape, in_profile) \
             select id, $1, $1, $2, $3 from foundation.business",
        )
        .bind(code)
        .bind(shape)
        .bind(says)
        .execute(&s.db.owner)
        .await
        .unwrap();
        ok(
            &s,
            &format!("setting set --code {code} --value {value} --key {code}"),
        );
    }
    let exported = ok(&s, "profile export");
    let along: Vec<&str> = exported["profile"]["setting_values"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["code"].as_str().unwrap())
        .collect();
    let mut wanted: Vec<&str> = shapes
        .iter()
        .filter(|(.., goes)| *goes)
        .map(|(code, ..)| *code)
        .collect();
    wanted.sort_unstable();
    assert_eq!(along, wanted);
    assert!(!exported.to_string().contains("SECRET-1"), "{exported}");
}

// ---------------------------------------------------------------- a limit on an amount

/// `tql` as somebody else than the owner.
fn tql_as(s: &Shop, credential: &str, line: &str) -> (i32, Value) {
    let program = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
    let out = Command::new(program)
        .args(line.split_whitespace())
        .args(["--output", "json"])
        .current_dir(&s.folder)
        .env_clear()
        .env("LEDGER_URL", &s.service.url)
        .env("LEDGER_CREDENTIAL", credential)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        serde_json::from_slice(&out.stdout).unwrap_or(Value::Null),
    )
}

/// A shop that sells, with fifty pairs at 26.00, a customer, and kim, whose role may do `resource` up to 100.00.
async fn shop_with_a_limit() -> (Shop, String) {
    let s = shop("Bugis Shoes").await;
    install(&s);
    ok(&s, "setup --answers answers.toml");
    for (n, line) in [
        "setting set --code tax.rounding --value line",
        "item add --code SHOE --name Shoe --variant sku=SHOE-38 --variant sku=SHOE-39",
        "party add --code P-SUPPLY --kind organisation --name Supply --roles supplier",
        "party add --code P-ANA --kind person --name Ana --roles customer",
        "stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=SHOE-38,quantity=50,unit_cost=26.00",
        "role add --code till --name Till",
        "permission set --role till --resource group:journal-read",
        "actor add --code kim --kind person",
        "role grant --actor kim --role till",
    ]
    .iter()
    .enumerate()
    {
        ok(&s, &format!("{line} --key lim-{n}"));
    }
    let kim = s.db.credential("kim").await;
    (s, kim)
}

/// Every command of a shop that moves money, one cent over the limit and at it: over is refused and writes nothing. Red on
/// main: each is done.
#[tokio::test]
async fn a_limit_on_an_amount_holds_for_every_command_of_a_shop() {
    let (s, kim) = shop_with_a_limit().await;
    let sold =
        |price: &str| format!("--line sku=SHOE-38,quantity=1,unit_price={price},tax_code=SR");
    let sale = |price: &str, key: &str| {
        format!(
            "sale record --location LOC-BUGIS {} --payment method=cash,amount={price} --key {key}",
            sold(price)
        )
    };
    // what the others are of, by the owner
    ok(&s, &sale("300.00", "big"));
    ok(&s, &sale("100.00", "small"));
    ok(&s, &sale("90.00", "cheap"));
    let invoice = |price: &str, key: &str| {
        format!(
            "invoice issue --location LOC-BUGIS --party P-ANA {} --key {key}",
            sold(price)
        )
    };
    ok(
        &s,
        "setting set --code sales.receivable_account --value RECEIVABLE --key s-owed",
    );
    let owed = ok(&s, &invoice("300.00", "owed"))["document"]
        .as_str()
        .unwrap()
        .to_string();
    let commands: Vec<(&str, String, String)> = vec![
        ("sale.record", sale("100.01", "a1"), sale("100.00", "a2")),
        ("invoice.issue", invoice("100.01", "b1"), invoice("100.00", "b2")),
        (
            "quote.create",
            format!("quote create --location LOC-BUGIS {} --valid-until 2099-01-01 --key c1", sold("100.01")),
            format!("quote create --location LOC-BUGIS {} --valid-until 2099-01-01 --key c2", sold("100.00")),
        ),
        (
            "refund.record",
            "refund record --of big --line sku=SHOE-38,quantity=1 --restock true --payment method=cash,amount=300.00 --key d1".into(),
            "refund record --of small --line sku=SHOE-38,quantity=1 --restock true --payment method=cash,amount=100.00 --key d2".into(),
        ),
        (
            "payment.record",
            format!("payment record --invoice {owed} --method cash --amount 100.01 --key e1"),
            format!("payment record --invoice {owed} --method cash --amount 100.00 --key e2"),
        ),
        (
            "stock.receive",
            "stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=SHOE-39,quantity=1,unit_cost=100.01 --key f1".into(),
            "stock receive --location LOC-BUGIS --supplier P-SUPPLY --line sku=SHOE-39,quantity=1,unit_cost=100.00 --key f2".into(),
        ),
        (
            "stock.adjust",
            "stock adjust --location LOC-BUGIS --reason lost --line sku=SHOE-38,quantity=4 --key g1".into(),
            "stock adjust --location LOC-BUGIS --reason lost --line sku=SHOE-38,quantity=3 --key g2".into(),
        ),
        (
            "exchange.record",
            "exchange record --of big --return sku=SHOE-38,quantity=1 --line sku=SHOE-38,quantity=1,unit_price=300.00,tax_code=SR \
             --payment method=cash,amount=0.00 --key x1"
                .into(),
            "exchange record --of cheap --return sku=SHOE-38,quantity=1 --line sku=SHOE-38,quantity=1,unit_price=90.00,tax_code=SR \
             --payment method=cash,amount=0.00 --key x2"
                .into(),
        ),
        ("event.reverse", "event reverse --event big --reason wrong --key h1".into(), "event reverse --event a2 --reason wrong --key h2".into()),
    ];
    for (n, (command, over, within)) in commands.iter().enumerate() {
        let set = ok(
            &s,
            &format!(
                "permission set --role till --resource command:{command} --limits amount_minor:10000;currency:SGD --key set-{n}"
            ),
        );
        assert_eq!(set["amount_limit_on"], json!([command]), "{set}");
        let before = events(&s).await;
        let (code, reply) = tql_as(&s, &kim, over);
        assert_eq!(
            (code, reply["error"]["rule"]["id"].as_str()),
            (5, Some("access.limit-amount")),
            "{over}: {reply}"
        );
        assert_eq!(events(&s).await, before, "{command}: nothing written");
        // an event reversed writes both sides of a sale: the limit is on what is written
        if *command != "event.reverse" {
            let (code, reply) = tql_as(&s, &kim, within);
            assert_eq!(code, 0, "{within}: {reply}");
        }
    }
    // a dry run is refused as the command is
    let (code, _) = tql_as(
        &s,
        &kim,
        &format!("{} --dry-run", sale("100.01", "z").replace(" --key z", "")),
    );
    assert_eq!(code, 5);
}

/// A rule's bound on an amount is one too: red on main, where it is taken for a sale and holds none.
#[tokio::test]
async fn a_rule_s_bound_on_an_amount_holds_for_a_sale() {
    let (s, _) = shop_with_a_limit().await;
    let set = ok(
        &s,
        "rule set --code cap --applies-to group:sales --effect refuse --fact amount_minor --currency SGD --over 10000 --key r1",
    );
    let on = set["amount_bound_on"].to_string();
    assert!(
        on.contains("sale.record") && !on.contains("party.add"),
        "{set}"
    );
    let sale = |price: &str, key: &str| {
        format!(
            "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price={price},tax_code=SR \
             --payment method=cash,amount={price} --key {key}"
        )
    };
    let (code, reply) = tql(
        &s,
        "rule set --code none --applies-to command:party.add --effect refuse --fact amount_minor --currency SGD --over 1 --key r0",
    );
    assert_eq!(code, 4, "{reply}");
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("party.add moves no money"),
        "{reply}"
    );
    refused(&s, &sale("100.01", "s1"), "cap");
    ok(&s, &sale("100.00", "s2"));
}

/// The one who approves has a limit too: what was held for its amount is not approved past their own.
#[tokio::test]
async fn an_approver_s_limit_holds_for_a_held_sale() {
    let (s, kim) = shop_with_a_limit().await;
    for (n, line) in [
        "rule set --code big --applies-to command:sale.record --effect approval --condition payments.sum(p,p.amount)>50.00 --roles till",
        "role add --code floor --name Floor",
        "actor add --code lee --kind person",
        "role grant --actor lee --role floor",
        "permission set --role till --resource command:sale.record",
        "permission set --role floor --resource command:sale.record --limits amount_minor:10000;currency:SGD",
        "permission set --role floor --resource group:approval",
    ]
    .iter()
    .enumerate()
    {
        ok(&s, &format!("{line} --key ap-{n}"));
    }
    let lee = s.db.credential("lee").await;
    let ask = |price: &str, key: &str| {
        let (code, reply) = tql_as(
            &s,
            &kim,
            &format!(
                "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price={price},tax_code=SR \
                 --payment method=cash,amount={price} --key {key}"
            ),
        );
        assert_eq!(code, 3, "{reply}");
        reply["error"]["facts"]["request"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (large, small) = (ask("100.01", "k1"), ask("100.00", "k2"));
    let (code, reply) = tql_as(
        &s,
        &lee,
        &format!("approval approve --request {large} --key y1"),
    );
    assert_eq!(code, 5, "{reply}");
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("over the limit of lee"),
        "{reply}"
    );
    assert_eq!(
        ok(&s, &format!("approval get --request {large}"))["status"],
        "pending"
    );
    let (code, reply) = tql_as(
        &s,
        &lee,
        &format!("approval approve --request {small} --key y2"),
    );
    assert_eq!(code, 0, "{reply}");
}

/// A limit where nothing moves is refused: whoever sets it would believe they are protected. On a group it says for which
/// commands it holds.
#[tokio::test]
async fn a_limit_on_an_amount_is_refused_where_nothing_moves() {
    let (s, _) = shop_with_a_limit().await;
    for (n, resource) in [
        "command:party.add",
        "command:stock.move",
        "group:master-data",
        "read:balance.list",
    ]
    .iter()
    .enumerate()
    {
        let (code, reply) = tql(
            &s,
            &format!(
                "permission set --role till --resource {resource} --limits amount_minor:10000;currency:SGD --key n{n}"
            ),
        );
        assert_eq!(code, 4, "{resource}: {reply}");
        let words = reply["error"]["message"].as_str().unwrap();
        assert!(
            words.contains("moves no money") && words.contains("per_day"),
            "{words}"
        );
    }
    let set = ok(
        &s,
        "permission set --role till --resource group:sales --limits amount_minor:10000;currency:SGD --key g1",
    );
    let on = set["amount_limit_on"].to_string();
    assert!(
        on.contains("sale.record") && on.contains("refund.record") && !on.contains("payout.record"),
        "{on}"
    );
    // taken away, or of another kind, it is nobody's business what moves
    ok(
        &s,
        "permission set --role till --resource command:party.add --limits per_day:5 --key g2",
    );
    ok(
        &s,
        "permission set --role till --resource command:party.add --remove true --key g3",
    );
}

/// Every command with an input that is money says what it moves, or stands here with why it moves none: a new one is decided
/// on before anybody sets a limit on it.
#[test]
fn every_command_with_money_in_it_says_what_it_moves() {
    const NONE: [(&str, &str); 1] = [(
        "taxreturn.define",
        "small is a part of the form of a return: under it other words are said, and nothing is booked",
    )];
    fn has_money(inputs: &[ledger_api::InputSpec]) -> bool {
        inputs.iter().any(|input| {
            input.name == "amount_minor"
                || (input.kind == ledger_api::InputKind::Decimal
                    && ledger_gate::said::MONEY.contains(&input.name.as_str()))
                || has_money(&input.fields)
        })
    }
    let modules = support::all_modules();
    let catalogue = modules.catalogue();
    let mut unsaid = Vec::new();
    for command in &support::registry().commands {
        let moves = catalogue.command(&command.name).unwrap().moves()
            != ledger_gate::module::Moves::Nothing;
        let excused = NONE.iter().any(|(name, _)| *name == command.name);
        if has_money(&command.inputs) && moves == excused {
            unsaid.push(command.name.clone());
        }
    }
    assert_eq!(unsaid, Vec::<String>::new());
}

/// A pack whose setting a profile had set can go: the value is taken back, as the refusal says. And a profile of then has no such
/// value, and names none.
#[tokio::test]
async fn a_pack_goes_once_its_settings_are_taken_back() {
    let s = shop("Bugis Shoes").await;
    let customers = pack("domain", "customers");
    let (code, _, said) = ledgerd(&s.db, &["pack", "install", &customers]);
    assert_eq!(code, 0, "{said}");
    let file = s.folder.join("one.toml").display().to_string();
    ok(
        &s,
        "setting set --code customers.registry_valid_days --value 21 --key s1",
    );
    let exported = ok(&s, &format!("profile export --file {file}"));
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("customers.registry_valid_days"),
        "{exported}"
    );
    let (code, _, said) = ledgerd(&s.db, &["pack", "remove", "customers"]);
    assert_eq!(code, 4, "{said}");
    assert!(
        said.contains("tql setting unset --code customers.registry_valid_days"),
        "{said}"
    );
    ok(
        &s,
        "setting unset --code customers.registry_valid_days --key u1",
    );
    let exported = ok(&s, "profile export");
    assert!(
        !exported
            .to_string()
            .contains("customers.registry_valid_days"),
        "{exported}"
    );
    let (code, _, said) = ledgerd(&s.db, &["pack", "remove", "customers"]);
    assert_eq!(code, 0, "{said}");
}

/// The examples of docs/ARCHITECTURE.md are commands that run, on a shop with the packs. They are read from the document.
#[tokio::test]
async fn the_examples_of_the_architecture_run() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    install(&s);
    ok(&s, "setup --answers answers.toml");
    first_sale(&s);
    let (code, _, said) = ledgerd(
        &s.db,
        &["pack", "install", &pack("trade", "fashion-retail")],
    );
    assert_eq!(code, 0, "{said}");
    let post = "journal post --kind money --line account=CASH,amount_minor=100,currency=SGD \
                --line account=SALES,amount_minor=-100,currency=SGD --key wrong";
    ok(&s, post);
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/ARCHITECTURE.md"),
    )
    .unwrap();
    let block = text
        .split("```")
        .find(|block| block.contains("tql sale record"))
        .expect("the examples");
    let lines: Vec<&str> = block
        .lines()
        .filter(|line| line.starts_with("tql "))
        .collect();
    assert_eq!(lines.len(), 6, "{lines:?}");
    for line in lines {
        let line = line
            .split(" # ")
            .next()
            .unwrap()
            .replace("<its key>", "wrong");
        // what stands in quotes is one argument, as a shell takes it
        let arguments: Vec<String> = line
            .split('"')
            .enumerate()
            .flat_map(|(n, part)| match n % 2 {
                0 => part.split_whitespace().map(String::from).collect(),
                _ => vec![part.to_string()],
            })
            .skip(1)
            .collect();
        let program = PathBuf::from(env!("CARGO_BIN_EXE_ledgerd")).with_file_name("tql");
        let out = Command::new(program)
            .args(&arguments)
            .current_dir(&s.folder)
            .env_clear()
            .env("LEDGER_URL", &s.service.url)
            .env("LEDGER_CREDENTIAL", &s.service.credential)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{line}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// A back-office agent keeps the books, so a journal of its can pay money out past the limits on refunds. That is said in the
/// notes, with the one rule that asks a person first. The rule is read from the notes here: if it is wrong there, this fails.
#[tokio::test]
async fn an_agent_s_journal_pays_out_until_the_rule_of_the_notes_is_set() {
    let (s, _) = shop_with_a_limit().await;
    let notes = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/OPERATING.md"),
    )
    .unwrap();
    let lines: Vec<&str> = notes
        .lines()
        .filter_map(|line| line.trim().strip_prefix("tql "))
        .filter(|line| line.contains("--code agent-cash-out"))
        .collect();
    assert_eq!(lines.len(), 1, "the notes give the rule once");
    for (n, line) in [
        "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=2000.00,tax_code=SR --payment method=cash,amount=2000.00",
        "actor add --code office --kind agent --for owner",
        "role grant --actor office --role back-office-agent --units ROOT",
    ]
    .iter()
    .enumerate()
    {
        ok(&s, &format!("{line} --key out-{n}"));
    }
    let agent = s.db.credential("office").await;
    let pays = |minor: i64, key: &str| {
        format!(
            "journal post --kind money --line account=CASH,amount_minor=-{minor},currency=SGD \
             --line account=SALES,amount_minor={minor},currency=SGD --key {key}"
        )
    };
    let (code, reply) = tql_as(&s, &agent, &pays(50000, "j1"));
    assert_eq!(code, 0, "what is, without the rule: {reply}");
    ok(&s, lines[0]);
    let (code, reply) = tql_as(&s, &agent, &pays(50000, "j2"));
    assert_eq!(
        (code, reply["error"]["rule"]["id"].as_str()),
        (3, Some("agent-cash-out")),
        "{reply}"
    );
    let (code, reply) = tql_as(&s, &agent, &pays(15001, "j3"));
    assert_eq!(code, 3, "one cent over: {reply}");
    let (code, reply) = tql_as(&s, &agent, &pays(15000, "j4"));
    assert_eq!(code, 0, "at the bound: {reply}");
    ok(&s, &pays(50000, "j5")); // the owner's own is not the agent's
}

// ---------------------------------------------------------------- a till with a fault is no guesser

/// One read the till may not use, asked five hundred times: refused each time, and the till goes on selling. Who guesses
/// tries one thing after another; who repeats one thing has a fault.
#[tokio::test]
async fn a_till_that_repeats_a_forbidden_read_goes_on_selling() {
    use std::io::{Read, Write};
    let (s, kim) = shop_with_a_limit().await;
    ok(
        &s,
        "permission set --role till --resource group:sales --key sells",
    );
    let address = s.service.url.trim_start_matches("http://");
    for n in 0..500 {
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        // what it asks about differs; the read is the same
        let request = format!(
            "GET /v1/reads/event.list?limit={} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\
             Authorization: Bearer {kim}\r\n\r\n",
            1 + n % 50
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 403"), "{n}: {answer}");
    }
    let (code, reply) = tql_as(
        &s,
        &kim,
        "sale record --location LOC-BUGIS --line sku=SHOE-38,quantity=1,unit_price=50.00,tax_code=SR \
         --payment method=cash,amount=50.00 --key after",
    );
    assert_eq!(code, 0, "{reply}");
}
