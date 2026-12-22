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
roles = ["manager", "cashier"]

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
        .env("LEDGER_CREDENTIAL", &s.service.credential)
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

/// What the owner changed since stays: the set-up applied once more, for what a pack adds, takes back nothing.
#[tokio::test]
async fn the_set_up_applied_again_keeps_what_the_owner_changed() {
    let s = shop("Bugis Shoes").await;
    ok(&s, "setup --answers answers.toml");
    ok(
        &s,
        "permission set --role cashier --resource group:journal --scope unit --key p1",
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
        "select scope_kind from control.permission where role_code = 'cashier' and resource = 'group:journal'",
    )
    .fetch_one(&s.db.owner)
    .await
    .unwrap();
    assert_eq!(scope, "unit");
}
