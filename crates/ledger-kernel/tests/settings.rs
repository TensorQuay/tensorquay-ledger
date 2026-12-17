//! Tests of how the kernel reads its settings (milestone M1, task 3). No database is needed. Written before the
//! code.
//!
//! The values here are made up for the tests, and the word that stands for a password is put together when the
//! test runs, so that this file holds nothing that looks like a secret.

use ledger_kernel::{Role, Settings};
use std::collections::BTreeMap;

fn made_up() -> BTreeMap<String, String> {
    let word = |role: &str| format!("made-up-{role}-word");
    [
        ("LEDGER_DB_HOST", String::from("127.0.0.1")),
        ("LEDGER_DB_PORT", String::from("55432")),
        ("LEDGER_DB_NAME", String::from("books")),
        ("LEDGER_DB_OWNER_USER", String::from("ledger_owner")),
        ("LEDGER_DB_OWNER_PASSWORD", word("owner")),
        ("LEDGER_DB_APP_USER", String::from("ledger_app")),
        ("LEDGER_DB_APP_PASSWORD", word("app")),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect()
}

fn read(role: Role, values: &BTreeMap<String, String>) -> Result<Settings, String> {
    Settings::from_lookup(role, |name| values.get(name).cloned())
}

#[test]
fn each_role_reads_its_own_name_and_the_shared_address() {
    let values = made_up();
    let app = read(Role::App, &values).unwrap();
    assert_eq!(app.describe(), "ledger_app@127.0.0.1:55432/books");
    let owner = read(Role::Owner, &values).unwrap();
    assert_eq!(owner.describe(), "ledger_owner@127.0.0.1:55432/books");
    assert_eq!(
        owner.clone().with_database("other").describe(),
        "ledger_owner@127.0.0.1:55432/other"
    );
}

#[test]
fn the_name_of_the_database_has_a_default_and_nothing_else_has() {
    let mut values = made_up();
    values.remove("LEDGER_DB_NAME");
    assert_eq!(
        read(Role::App, &values).unwrap().describe(),
        "ledger_app@127.0.0.1:55432/ledger"
    );
    for missing in [
        "LEDGER_DB_HOST",
        "LEDGER_DB_PORT",
        "LEDGER_DB_APP_USER",
        "LEDGER_DB_APP_PASSWORD",
    ] {
        let mut values = made_up();
        values.remove(missing);
        let error = read(Role::App, &values).unwrap_err();
        assert!(error.contains(missing), "{missing}: {error}");
    }
    // the owner's settings are not needed to run as the service
    let mut values = made_up();
    values.remove("LEDGER_DB_OWNER_USER");
    values.remove("LEDGER_DB_OWNER_PASSWORD");
    assert!(read(Role::App, &values).is_ok());
    assert!(read(Role::Owner, &values).is_err());
}

#[test]
fn a_port_that_is_not_a_port_is_refused_by_name() {
    for bad in ["", "abc", "70000", "-1", "0"] {
        let mut values = made_up();
        values.insert(String::from("LEDGER_DB_PORT"), bad.to_string());
        let error = read(Role::App, &values).unwrap_err();
        assert!(error.contains("LEDGER_DB_PORT"), "{bad:?}: {error}");
    }
}

#[test]
fn a_password_is_never_shown() {
    let values = made_up();
    for role in [Role::App, Role::Owner] {
        let settings = read(role, &values).unwrap();
        let secret = match role {
            Role::App => &values["LEDGER_DB_APP_PASSWORD"],
            _ => &values["LEDGER_DB_OWNER_PASSWORD"],
        };
        for shown in [
            format!("{settings:?}"),
            format!("{settings:#?}"),
            settings.describe(),
        ] {
            assert!(!shown.contains(secret.as_str()), "{shown}");
        }
        assert!(format!("{settings:?}").contains("hidden"));
    }
    // and an error about a missing value does not show the values that are there
    let mut partial = made_up();
    partial.remove("LEDGER_DB_HOST");
    let error = read(Role::App, &partial).unwrap_err();
    assert!(
        !error.contains(&values["LEDGER_DB_APP_PASSWORD"]),
        "{error}"
    );
}

// A password given as a file (M7, task 7c): a container is given the path, so the password is not in its settings,
// which anyone who may inspect the container can read.

/// A file of the test's own, holding `text`.
fn password_file(test: &str, text: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("ledger-settings-{test}-{}", std::process::id()));
    std::fs::write(&path, text).unwrap();
    path
}

fn by_file(values: &BTreeMap<String, String>, path: &std::path::Path) -> BTreeMap<String, String> {
    let mut values = values.clone();
    values.remove("LEDGER_DB_APP_PASSWORD");
    values.insert(
        String::from("LEDGER_DB_APP_PASSWORD_FILE"),
        path.display().to_string(),
    );
    values
}

#[test]
fn a_password_may_be_given_as_a_file() {
    let values = made_up();
    let from_value = read(Role::App, &values).unwrap();
    for (test, text) in [
        ("plain", "made-up-app-word"),
        ("newline", "made-up-app-word\n"),
        ("crlf", "made-up-app-word\r\n"),
    ] {
        let path = password_file(test, text);
        let from_file = read(Role::App, &by_file(&values, &path));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(from_file, Ok(from_value.clone()), "{test}");
    }
}

#[test]
fn a_password_given_both_ways_is_refused() {
    let path = password_file("both", "made-up-app-word\n");
    let mut values = by_file(&made_up(), &path);
    values.insert(
        String::from("LEDGER_DB_APP_PASSWORD"),
        String::from("made-up-app-word"),
    );
    let error = read(Role::App, &values).unwrap_err();
    std::fs::remove_file(&path).unwrap();
    assert!(
        error.contains("LEDGER_DB_APP_PASSWORD")
            && error.contains("LEDGER_DB_APP_PASSWORD_FILE")
            && error.contains("one"),
        "{error}"
    );
}

#[test]
fn a_password_file_that_cannot_be_used_is_refused_by_name_and_never_shown() {
    let values = made_up();
    let missing = std::env::temp_dir().join(format!("ledger-settings-none-{}", std::process::id()));
    let error = read(Role::App, &by_file(&values, &missing)).unwrap_err();
    assert!(error.contains("LEDGER_DB_APP_PASSWORD_FILE"), "{error}");
    assert!(
        error.contains(&missing.display().to_string()),
        "names the path: {error}"
    );
    for (test, text) in [
        ("empty", ""),
        ("blank", "\n"),
        ("two-lines", "made-up-app-word\nmade-up-second-word\n"),
    ] {
        let path = password_file(test, text);
        let error = read(Role::App, &by_file(&values, &path)).unwrap_err();
        std::fs::remove_file(&path).unwrap();
        assert!(
            error.contains("LEDGER_DB_APP_PASSWORD_FILE"),
            "{test}: {error}"
        );
        assert!(
            !error.contains("made-up"),
            "{test}: the file's text is not shown: {error}"
        );
    }
}

#[test]
fn a_missing_password_names_both_ways_to_give_it() {
    let mut values = made_up();
    values.remove("LEDGER_DB_OWNER_PASSWORD");
    let error = read(Role::Owner, &values).unwrap_err();
    assert!(
        error.contains("LEDGER_DB_OWNER_PASSWORD")
            && error.contains("LEDGER_DB_OWNER_PASSWORD_FILE"),
        "{error}"
    );
}
