//! `ledgerd init`: create the business of a database and its built-in actor, the owner. Once: a database holds one
//! business in M1. It signs in as the owner of the schema, as `migrate` does.
//!
//! With `--credential-file <path>`, it also issues the owner's first credential (M3, task 3), through the gate, as an
//! event, and writes it to that file, readable by its owner only; it never prints it. `ledgerd credential
//! reset-owner --credential-file <path>` issues a new one, for an owner who lost theirs: whoever holds the database
//! owner's settings may.

use ledger_api::CommandRequest;
use ledger_gate::Gate;
use ledger_kernel::{Role, Settings, connect};
use serde_json::json;
use sqlx::Row;
use std::fs::File;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const USAGE: &str = "usage: ledgerd init --business <name> --time-zone <zone, such as Asia/Singapore> \
     [--credential-file <path>]";
const RESET_USAGE: &str =
    "usage: ledgerd credential reset-owner --credential-file <path> [--stolen]";

pub async fn run(arguments: &[&str]) -> ExitCode {
    let (business, zone, credential_file) = match read(arguments) {
        Ok(both) => both,
        Err(problem) => {
            eprintln!("ledgerd: {problem}\n{USAGE}");
            return ExitCode::from(64);
        }
    };
    let settings = match Settings::from_env(Role::Owner) {
        Ok(settings) => settings,
        Err(problem) => {
            eprintln!("ledgerd: {problem}. The business is created as the owner of the schema.");
            return ExitCode::from(78);
        }
    };
    // the file first: a credential is issued only when there is a place for it that nobody else can read
    let file = match credential_file.as_deref().map(new_private_file).transpose() {
        Ok(file) => file,
        Err((code, problem)) => {
            eprintln!("ledgerd: {problem}");
            return ExitCode::from(code);
        }
    };
    let pool = match connect(&settings, 2).await {
        Ok(pool) => pool,
        Err(problem) => {
            eprintln!("ledgerd: {problem}");
            return ExitCode::from(1);
        }
    };
    let mut outcome = create(&pool, &business, &zone).await;
    if let (Ok(()), Some(file)) = (&outcome, file) {
        outcome = issue_owner_credential(
            &pool,
            file,
            "init:owner-credential",
            "the owner's first credential",
        )
        .await
        .map(|_| ());
    }
    pool.close().await;
    match outcome {
        Ok(()) => {
            println!("created the business {business} (time zone {zone}) and its owner");
            if let Some(path) = &credential_file {
                println!("the owner's credential is in {path}, readable by its owner only");
            }
            ExitCode::SUCCESS
        }
        Err((code, problem)) => {
            eprintln!("ledgerd: {problem}");
            ExitCode::from(code)
        }
    }
}

/// `ledgerd credential reset-owner --credential-file <path>`: a new credential for the owner.
pub async fn reset_owner(arguments: &[&str]) -> ExitCode {
    let (path, stolen) = match arguments {
        ["--credential-file", path] if !path.trim().is_empty() => (path.to_string(), false),
        ["--credential-file", path, "--stolen"] if !path.trim().is_empty() => {
            (path.to_string(), true)
        }
        _ => {
            eprintln!("ledgerd: {RESET_USAGE}");
            return ExitCode::from(64);
        }
    };
    let settings = match Settings::from_env(Role::Owner) {
        Ok(settings) => settings,
        Err(problem) => {
            eprintln!(
                "ledgerd: {problem}. A lost owner's credential is replaced as the owner of the schema."
            );
            return ExitCode::from(78);
        }
    };
    let file = match new_private_file(&path) {
        Ok(file) => file,
        Err((code, problem)) => {
            eprintln!("ledgerd: {problem}");
            return ExitCode::from(code);
        }
    };
    let pool = match connect(&settings, 2).await {
        Ok(pool) => pool,
        Err(problem) => {
            eprintln!("ledgerd: {problem}");
            return ExitCode::from(1);
        }
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|t| t.as_nanos())
        .unwrap_or(0);
    let key = format!("reset-owner:{nanos}");
    let outcome = issue_owner_credential(&pool, file, &key, "the owner's credential, reset").await;
    // the new one first, so the owner is never without a credential; then every other the owner holds stops working:
    // the lost one is among them (M7, task 11a: the reset used to leave it working)
    let revoked = match &outcome {
        Ok(kept) => revoke_others(&pool, kept, &key, stolen).await,
        Err(_) => Ok(0),
    };
    pool.close().await;
    if let (Ok(_), Err((code, problem))) = (&outcome, &revoked) {
        eprintln!(
            "ledgerd: a new credential for the owner is in {path}, but {problem}: run the reset again"
        );
        return ExitCode::from(*code);
    }
    match outcome {
        Ok(_) => {
            println!("a new credential for the owner is in {path}, readable by its owner only");
            println!(
                "{} other credentials stop working: {} revoked",
                if stolen { "everybody's" } else { "the owner's" },
                revoked.unwrap_or(0)
            );
            if stolen {
                println!("every enrolment for the approval page is ended: people enrol again");
            }
            ExitCode::SUCCESS
        }
        Err((code, problem)) => {
            let _ = std::fs::remove_file(&path);
            eprintln!("ledgerd: {problem}");
            ExitCode::from(code)
        }
    }
}

/// A new file that only its owner may read or write; never one that is there already.
fn new_private_file(path: &str) -> Result<File, (u8, String)> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|problem| (73, format!("the credential cannot be written to {path}: {problem}; name a file that does not exist yet")))
}

/// Issue the owner a credential through the gate (an event of the owner) and write it to the file.
/// The owner's new credential, issued through the gate as an event and written to its file; its id is the answer.
async fn issue_owner_credential(
    pool: &sqlx::PgPool,
    mut file: File,
    key: &str,
    label: &str,
) -> Result<String, (u8, String)> {
    let gate = Gate::open(pool.clone())
        .await
        .and_then(crate::modules::wire)
        .map_err(|problem| (1, problem))?;
    let request = CommandRequest {
        inputs: json!({"actor": "owner", "label": label})
            .as_object()
            .cloned()
            .unwrap_or_default(),
        reason: Some(label.to_string()),
        source: None,
        state_token: None,
    };
    let reply = gate
        .run("credential.issue", &request, Some(key), false)
        .await;
    let credential = reply
        .result_value()
        .and_then(|result| result["credential"].as_str())
        .ok_or_else(|| {
            (
                1,
                format!("the owner's credential was not issued: {}", reply.to_json()),
            )
        })?;
    let id = reply
        .result_value()
        .and_then(|result| result["credential_id"].as_str())
        .unwrap_or_default()
        .to_string();
    writeln!(file, "{credential}").map_err(|problem| {
        (
            1,
            format!("the credential was issued but not written: {problem}"),
        )
    })?;
    Ok(id)
}

/// Every credential of the owner that still works, but `kept`, revoked through the gate, one event each; how many. After a
/// theft everybody's, and every enrolment for the approval page ends, with the sign-ins open on it (M8).
async fn revoke_others(
    pool: &sqlx::PgPool,
    kept: &str,
    key: &str,
    everybody: bool,
) -> Result<usize, (u8, String)> {
    let others: Vec<String> = sqlx::query_scalar(
        "select c.id::text from foundation.credential c join foundation.actor a \
            on a.business_id = c.business_id and a.id = c.actor_id \
          where (a.code = 'owner' or $2) and c.revoked_at is null \
            and (c.expires_at is null or c.expires_at > clock_timestamp()) \
            and replace(c.id::text, '-', '') <> replace($1, '-', '') order by c.created_at",
    )
    .bind(kept)
    .bind(everybody)
    .fetch_all(pool)
    .await
    .map_err(|problem| {
        (
            1,
            format!("the other credentials could not be read ({problem})"),
        )
    })?;
    let gate = Gate::open(pool.clone())
        .await
        .and_then(crate::modules::wire)
        .map_err(|problem| (1, problem))?;
    for id in &others {
        let request = CommandRequest {
            inputs: json!({"credential": id})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            reason: Some(
                if everybody {
                    "keys may be in other hands: every one stops working"
                } else {
                    "the owner's credential, reset: the earlier ones stop working"
                }
                .to_string(),
            ),
            source: None,
            state_token: None,
        };
        let reply = gate
            .run(
                "credential.revoke",
                &request,
                Some(&format!("{key}:revoke:{id}")),
                false,
            )
            .await;
        if !reply.is_ok() {
            return Err((
                1,
                format!("the credential {id} was not revoked: {}", reply.to_json()),
            ));
        }
    }
    if everybody {
        end_every_enrolment(pool, &gate, key).await?;
    }
    Ok(others.len())
}

fn read(arguments: &[&str]) -> Result<(String, String, Option<String>), String> {
    let (mut business, mut zone, mut credential_file) = (None, None, None);
    let mut words = arguments.iter();
    while let Some(word) = words.next() {
        let slot = match *word {
            "--business" => &mut business,
            "--time-zone" => &mut zone,
            "--credential-file" => &mut credential_file,
            other => return Err(format!("{other} is not a word of ledgerd init")),
        };
        let value = words.next().ok_or(format!("{word} needs a value"))?.trim();
        if value.is_empty() {
            return Err(format!("{word} needs a value"));
        }
        *slot = Some(value.to_string());
    }
    Ok((
        business.ok_or("--business is required: the name of the business")?,
        zone.ok_or("--time-zone is required: the business's own clock")?,
        credential_file,
    ))
}

async fn create(pool: &sqlx::PgPool, business: &str, zone: &str) -> Result<(), (u8, String)> {
    let failed = |problem: sqlx::Error| (1, format!("the business was not created: {problem}"));
    let known: bool =
        sqlx::query("select exists (select 1 from pg_catalog.pg_timezone_names where name = $1)")
            .bind(zone)
            .fetch_one(pool)
            .await
            .map_err(failed)?
            .get(0);
    if !known {
        return Err((
            64,
            format!("the time zone {zone} is not known; write one such as Asia/Singapore"),
        ));
    }
    let mut tx = pool.begin().await.map_err(failed)?;
    // one business: two inits at once must not both see none
    sqlx::query("lock table foundation.business in share row exclusive mode")
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    let there: Option<String> = sqlx::query("select name from foundation.business limit 1")
        .fetch_optional(&mut *tx)
        .await
        .map_err(failed)?
        .map(|row| row.get(0));
    if let Some(there) = there {
        return Err((
            1,
            format!("this database already has its business, {there}; M1 serves one"),
        ));
    }
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ($1, $2) returning id::text",
    )
    .bind(business)
    .bind(zone)
    .fetch_one(&mut *tx)
    .await
    .map_err(failed)?
    .get(0);
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(failed)?;
    tx.commit().await.map_err(failed)?;
    Ok(())
}

/// Who is enrolled or has a link waiting, each ended through the gate; and the sign-ins open on the page, which would live
/// for their ten minutes yet.
async fn end_every_enrolment(
    pool: &sqlx::PgPool,
    gate: &Gate,
    key: &str,
) -> Result<(), (u8, String)> {
    let unread =
        |problem: sqlx::Error| (1, format!("the enrolments could not be ended ({problem})"));
    let people: Vec<String> = sqlx::query_scalar(
        "select a.code from foundation.actor a \
          where exists (select 1 from foundation.sign_in_code s where s.business_id = a.business_id and s.actor_id = a.id) \
             or exists (select 1 from foundation.sign_in_link l where l.business_id = a.business_id and l.actor_id = a.id \
                          and l.confirmed_event_id is null and l.expires_at > clock_timestamp()) \
          order by a.code",
    )
    .fetch_all(pool)
    .await
    .map_err(unread)?;
    for person in &people {
        let request = CommandRequest {
            inputs: json!({"actor": person})
                .as_object()
                .cloned()
                .unwrap_or_default(),
            reason: Some("keys may be in other hands: everybody enrols again".to_string()),
            source: None,
            state_token: None,
        };
        let reply = gate
            .run(
                "signin.revoke",
                &request,
                Some(&format!("{key}:enrolment:{person}")),
                false,
            )
            .await;
        if !reply.is_ok() {
            return Err((
                1,
                format!(
                    "the enrolment of {person} was not ended: {}",
                    reply.to_json()
                ),
            ));
        }
    }
    sqlx::query("update foundation.page_session set expires_at = clock_timestamp() where expires_at > clock_timestamp()")
        .execute(pool)
        .await
        .map_err(unread)?;
    Ok(())
}
