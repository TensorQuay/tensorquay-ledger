//! M8 T6a. A domain pack can preview its own sections before pack.begin. That preview
//! gives no other caller leave to write a channel or a contact reason.

#![cfg(feature = "mod-customers")]

use ledger_api::{CommandRequest, Source};
use ledger_gate::{Gate, Principal, module::Modules};
use ledger_kernel::{Role, testing::TestDb};
use serde_json::{Value, json};
use std::{process::Command, sync::Arc};

mod support;

const PACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packs/domain/customers-1.1.toml"
);

fn ledgerd(db: &TestDb, args: &[&str], expected: i32) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args(args)
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    let words = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.status.code(), Some(expected), "{words}");
    words
}

async fn shop() -> TestDb {
    let db = support::fresh().await;
    ledgerd(
        &db,
        &["init", "--business", "Example Shop", "--time-zone", "UTC"],
        0,
    );
    db
}

#[tokio::test]
async fn only_the_installer_can_preview_its_own_sections_before_pack_begin() {
    let db = shop().await;
    let modules = Arc::new(Modules::new(vec![Box::new(ledger_mod_customers::Customers)]).unwrap());
    let service = Gate::open(db.app.clone())
        .await
        .unwrap()
        .with_modules(modules.clone());
    let installer = Gate::open_as_installer(db.owner.clone())
        .await
        .unwrap()
        .with_modules(modules);
    let actor = Principal::built_in("installer");
    for (command, inputs) in [
        ("channel.define", json!({"code":"email","phone":false})),
        (
            "contactreason.define",
            json!({"code":"order_ready","service":true}),
        ),
    ] {
        let mut request = CommandRequest {
            inputs: inputs.as_object().unwrap().clone(),
            reason: None,
            source: Some(Source {
                kind: "pack".into(),
                reference: "customers@1.0".into(),
            }),
            state_token: None,
        };
        let denied = service.run(command, &request, Some(command), false).await;
        assert_eq!(denied.exit_code(), 5, "{denied:?}");
        assert_eq!(
            denied.error_body().unwrap().rule.as_ref().unwrap().id,
            "installer.only"
        );
        let preview = installer
            .run_as(&actor, command, &request, None, true)
            .await;
        assert!(preview.is_ok(), "{preview:?}");
        let write = installer
            .run_as(&actor, command, &request, Some(command), false)
            .await;
        assert_eq!(
            write.error_body().unwrap().rule.as_ref().unwrap().id,
            "module.not-installed"
        );
        request.source.as_mut().unwrap().reference = "another@1.0".into();
        let foreign = installer
            .run_as(&actor, command, &request, None, true)
            .await;
        assert_eq!(
            foreign.error_body().unwrap().rule.as_ref().unwrap().id,
            "module.not-installed"
        );
    }
}

#[tokio::test]
async fn the_customers_pack_can_be_previewed_installed_and_removed_before_use() {
    let db = shop().await;
    let text = ledgerd(&db, &["pack", "install", PACK, "--dry-run"], 0);
    let plan: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    let steps = plan["steps"].as_array().unwrap();
    for (name, count) in [
        ("channel.define", 5),
        ("contactreason.define", 2),
        ("setting.define", 1),
    ] {
        assert_eq!(
            steps.iter().filter(|step| step["command"] == name).count(),
            count,
            "{plan}"
        );
    }
    let before: i64 = sqlx::query_scalar("select count(*) from control.pack_object")
        .fetch_one(&db.owner)
        .await
        .unwrap();
    assert_eq!(before, 0);
    ledgerd(&db, &["pack", "install", PACK], 0);
    ledgerd(&db, &["pack", "install", PACK], 0);
    let owned: i64 = sqlx::query_scalar("select count(*) from control.pack_object where pack_code='customers' and object_kind in ('channel','contact_reason') and retired_event_id is null")
        .fetch_one(&db.owner).await.unwrap();
    assert_eq!(owned, 7);
    let defaults: (Option<String>,bool) = sqlx::query_as(
        "select default_value, from_a_date from control.setting_def where code='customers.registry_valid_days'",
    ).fetch_one(&db.owner).await.unwrap();
    assert_eq!(defaults, (None, false));
    ledgerd(&db, &["pack", "remove", "customers"], 0);
    let again = ledgerd(&db, &["pack", "install", PACK], 4);
    assert!(
        again.contains("a removed pack is not installed again"),
        "{again}"
    );
}
