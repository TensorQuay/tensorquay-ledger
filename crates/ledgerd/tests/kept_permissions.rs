//! What a business decided itself on a permission outlives a pack's upgrade (milestone M8). A small pack of one role's rights, in versions
//! made here; the owner changes them between two of them. Written before the code.

mod support;

use ledger_api::{CommandRequest, Reply};
use ledger_control::Principal;
use ledger_gate::Gate;
use ledger_kernel::Role;
use ledger_kernel::testing::TestDb;
use ledger_services::packs::{Manifest, Outcome, install, upgrade};
use serde_json::{Value, json};
use std::process::Command;

/// The pack, with these rights of the staff: each a command, or a group, and its limit a day.
fn pack(version: &str, rights: &[(&str, u32)]) -> Manifest {
    let text = format!(
        "[pack]\ncode = \"rights\"\nkind = \"domain\"\nversion = \"{version}\"\npublisher = \"TensorQuay\"\n\n{}",
        entries(rights)
    );
    Manifest::parse(&text).unwrap()
}

fn entries(rights: &[(&str, u32)]) -> String {
    rights
        .iter()
        .map(|(what, a_day)| {
            format!(
                "[[permissions]]\nrole = \"staff\"\nresource = \"{}\"\nscope = \"unit\"\nlimits = {{ per_day = \"{a_day}\" }}\n\n",
                named(what)
            )
        })
        .collect()
}

fn named(what: &str) -> String {
    if what.starts_with("group:") {
        what.to_string()
    } else {
        format!("command:{what}")
    }
}

struct Business {
    db: TestDb,
    g: Gate,
    inst: Gate,
}

/// Bugis Shoes with version 1.0: the staff may post 20 journals and 20 holds a day, and void 3.
async fn business() -> Business {
    let db = support::fresh().await;
    let init = Command::new(env!("CARGO_BIN_EXE_ledgerd"))
        .args([
            "init",
            "--business",
            "Bugis Shoes",
            "--time-zone",
            "Asia/Singapore",
        ])
        .env_clear()
        .envs(db.env(Role::Owner))
        .output()
        .unwrap();
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let g = Gate::open(db.app.clone()).await.unwrap();
    let inst = Gate::open_as_installer(db.owner.clone()).await.unwrap();
    let b = Business { db, g, inst };
    let first = pack(
        "1.0",
        &[("journal.post", 20), ("hold.post", 20), ("hold.void", 3)],
    );
    let outcome = install(&b.inst, &first, false, None).await;
    assert!(matches!(outcome, Outcome::Installed { .. }), "{outcome:?}");
    b
}

impl Business {
    async fn owner(&self, command: &str, inputs: Value, key: &str) -> Value {
        let who = Principal {
            actor: "owner".into(),
            kind: "person".into(),
            on_behalf_of: None,
        };
        let request = CommandRequest {
            inputs: inputs.as_object().unwrap().clone(),
            reason: None,
            source: None,
            state_token: None,
        };
        let reply: Reply = self
            .g
            .run_as(&who, command, &request, Some(key), false)
            .await;
        assert!(reply.is_ok(), "{command}: {reply:?}");
        reply.result_value().unwrap().clone()
    }

    async fn takes(&self, command: &str) {
        let inputs = json!({"role": "staff", "resource": named(command), "remove": true});
        self.owner("permission.set", inputs, &format!("takes-{command}"))
            .await;
    }

    async fn sets(&self, command: &str, a_day: u32) {
        self.sets_as(command, a_day, "unit").await;
    }

    async fn sets_as(&self, command: &str, a_day: u32, scope: &str) {
        let inputs = json!({"role": "staff", "resource": named(command), "scope": scope,
                            "limits": {"per_day": a_day.to_string()}});
        self.owner(
            "permission.set",
            inputs,
            &format!("sets-{command}-{a_day}-{scope}"),
        )
        .await;
    }

    /// The staff's limit a day on a command; none when they may not run it.
    async fn may(&self, command: &str) -> Option<String> {
        sqlx::query_scalar(
            "select limits ->> 'per_day' from control.permission where role_code = 'staff' and resource = $1",
        )
        .bind(named(command))
        .fetch_optional(&self.db.owner)
        .await
        .unwrap()
    }

    /// The open questions about a permission that is wider than the pack's, as somebody sees them who sees all of the business.
    async fn asked(&self) -> Vec<String> {
        self.asked_of("all").await
    }

    async fn asked_of(&self, scope: &str) -> Vec<String> {
        let mut look = self.db.owner.begin().await.unwrap();
        sqlx::query("select set_config('ledger.scope', $1, true)")
            .bind(scope)
            .execute(&mut *look)
            .await
            .unwrap();
        sqlx::query_scalar(
            "select t.sentence from control.task t \
              where t.status = 'open' and t.subject_key like 'pack.wider:%' and control.task_in_reach(t)",
        )
        .fetch_all(&mut *look)
        .await
        .unwrap()
    }

    async fn upgraded(&self, to: &Manifest) -> Vec<String> {
        match upgrade(&self.inst, to, false, None).await {
            Outcome::Upgraded { kept, .. } => kept,
            other => panic!("{other:?}"),
        }
    }
}

fn about<'a>(kept: &'a [String], command: &str) -> &'a str {
    kept.iter()
        .find(|line| line.contains(command))
        .unwrap_or_else(|| panic!("{command}: {kept:?}"))
}

#[tokio::test]
async fn a_right_taken_away_stays_away() {
    let b = business().await;
    b.takes("journal.post").await;
    let kept = b
        .upgraded(&pack(
            "1.1",
            &[("journal.post", 30), ("hold.post", 30), ("hold.void", 3)],
        ))
        .await;
    assert_eq!(b.may("journal.post").await, None, "{kept:?}");
    assert_eq!(
        b.may("hold.post").await.as_deref(),
        Some("30"),
        "nobody touched it"
    );
    let said = about(&kept, "journal.post");
    assert!(
        said.contains("may not") && said.contains("owner decided on"),
        "{said}"
    );
    assert!(said.contains("30 a day"), "what the pack gives: {said}");
    assert_eq!(kept.len(), 1, "{kept:?}");
    // the command it gives is the pack's right
    let command = said.split("tql permission set ").nth(1).unwrap();
    for part in [
        "--role staff",
        "--resource command:journal.post",
        "--scope unit",
        "--limits per_day:30",
    ] {
        assert!(command.contains(part), "{part}: {command}");
    }
}

#[tokio::test]
async fn a_lower_limit_stays() {
    let b = business().await;
    b.sets("hold.post", 5).await;
    let newer = pack(
        "1.1",
        &[("journal.post", 20), ("hold.post", 30), ("hold.void", 3)],
    );
    // a dry run says it, and writes nothing
    let Outcome::Planned(plan) = upgrade(&b.inst, &newer, true, None).await else {
        panic!("no plan")
    };
    about(&plan.kept, "hold.post");
    let kept = b.upgraded(&newer).await;
    assert_eq!(b.may("hold.post").await.as_deref(), Some("5"));
    assert!(!about(&kept, "hold.post").contains("wider"), "{kept:?}");
}

/// The pack takes a right back for safety; the owner had widened it. It stays, comes first, and is a question for the owner until it
/// is answered.
#[tokio::test]
async fn a_wider_right_stays_and_is_asked_about() {
    let b = business().await;
    b.sets("hold.void", 50).await;
    b.takes("journal.post").await;
    let kept = b
        .upgraded(&pack(
            "1.1",
            &[("journal.post", 30), ("hold.post", 20), ("hold.void", 1)],
        ))
        .await;
    assert_eq!(b.may("hold.void").await.as_deref(), Some("50"));
    assert!(
        kept[0].starts_with("still wider than the pack's") && kept[0].contains("hold.void"),
        "{kept:?}"
    );
    let asked = b.asked().await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    for part in [
        "50 a day",
        "hold.void",
        "owner decided on",
        "gives it 1 a day",
        "tql permission set",
        "close this task",
    ] {
        assert!(asked[0].contains(part), "{part}: {asked:?}");
    }
    assert_eq!(
        b.asked_of("unit").await,
        Vec::<String>::new(),
        "who sees one shop only"
    );
    // answered with yes, a later version that says the same doesn't ask again
    let task: String = sqlx::query_scalar(
        "select id::text from control.task where subject_key like 'pack.wider:%'",
    )
    .fetch_one(&b.db.owner)
    .await
    .unwrap();
    b.owner(
        "task.close",
        json!({"task": task, "note": "we need it"}),
        "yes",
    )
    .await;
    b.upgraded(&pack(
        "1.2",
        &[("journal.post", 30), ("hold.post", 21), ("hold.void", 1)],
    ))
    .await;
    assert_eq!(b.asked().await, Vec::<String>::new());
    assert_eq!(b.may("hold.void").await.as_deref(), Some("50"));
}

/// A version that has a right no longer: a person's own stays, what nobody touched goes.
#[tokio::test]
async fn a_right_the_pack_has_no_longer() {
    let b = business().await;
    b.sets("hold.void", 2).await;
    let kept = b.upgraded(&pack("1.1", &[("journal.post", 20)])).await;
    assert_eq!(b.may("hold.void").await.as_deref(), Some("2"));
    assert_eq!(b.may("hold.post").await, None);
    assert!(
        kept[0].starts_with("still wider than the pack's"),
        "it has none: {kept:?}"
    );
}

/// Stopped after its first step and run again, the upgrade says the same, and asks once.
#[tokio::test]
async fn an_upgrade_run_again_says_the_same() {
    let b = business().await;
    b.takes("journal.post").await;
    b.sets("hold.void", 50).await;
    let rights = [
        ("journal.post", 30),
        ("hold.post", 30),
        ("hold.void", 9),
        ("event.reverse", 2),
    ];
    let newer = pack("1.1", &rights);
    let Outcome::Planned(plan) = upgrade(&b.inst, &newer, true, None).await else {
        panic!("no plan")
    };
    let stopped = Gate::open_as_installer(b.db.owner.clone()).await.unwrap();
    let ended = tokio::spawn(async move {
        let after: fn(usize) = |step| assert!(step != 1, "stopped here");
        upgrade(&stopped, &pack("1.1", &rights), false, Some(after)).await
    });
    assert!(ended.await.is_err(), "it was to stop after its first step");
    assert_eq!(b.upgraded(&newer).await, plan.kept);
    assert_eq!(b.may("journal.post").await, None);
    assert_eq!(b.may("hold.post").await.as_deref(), Some("30"));
    assert_eq!(b.may("event.reverse").await.as_deref(), Some("2"));
    assert_eq!(b.asked().await.len(), 1);
}

/// The owner changes what stands before the question is answered: the older question gives way to the one that is true.
#[tokio::test]
async fn a_question_that_is_no_longer_true_gives_way() {
    let b = business().await;
    b.sets("hold.void", 50).await;
    b.upgraded(&pack(
        "1.1",
        &[("journal.post", 20), ("hold.post", 20), ("hold.void", 1)],
    ))
    .await;
    assert!(b.asked().await[0].contains("50 a day"));
    b.sets("hold.void", 60).await;
    b.upgraded(&pack(
        "1.2",
        &[("journal.post", 20), ("hold.post", 20), ("hold.void", 2)],
    ))
    .await;
    let asked = b.asked().await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].contains("60 a day") && asked[0].contains("2 a day"),
        "{asked:?}"
    );
}

/// Taken away, and gone from the pack in between: a later version that has it again doesn't give it back.
#[tokio::test]
async fn a_right_the_pack_brings_again_stays_away() {
    let b = business().await;
    b.takes("hold.void").await;
    let kept = b
        .upgraded(&pack("1.1", &[("journal.post", 20), ("hold.post", 20)]))
        .await;
    assert_eq!(
        kept,
        Vec::<String>::new(),
        "neither has it: nothing to tell"
    );
    let kept = b
        .upgraded(&pack(
            "1.2",
            &[("journal.post", 20), ("hold.post", 20), ("hold.void", 9)],
        ))
        .await;
    assert_eq!(b.may("hold.void").await, None);
    about(&kept, "hold.void");
}

/// A company profile that gives the staff these rights.
fn profile(name: &str, rights: &[(&str, u32)]) -> String {
    format!(
        "[profile]\nformat = 1\nname = \"{name}\"\n\n{}",
        entries(rights)
    )
}

impl Business {
    /// The profile applied under the owner's name, as the guided set-up does: what it says it kept.
    async fn applies(&self, name: &str, rights: &[(&str, u32)]) -> Vec<String> {
        let who = Principal {
            actor: "owner".into(),
            kind: "person".into(),
            on_behalf_of: None,
        };
        let inputs = json!({"profile": profile(name, rights)})
            .as_object()
            .unwrap()
            .clone();
        let request = CommandRequest {
            inputs,
            reason: None,
            source: None,
            state_token: None,
        };
        let reply =
            ledger_services::profiles::apply(&self.g, &who, &request, Some(name), false).await;
        assert!(reply.is_ok(), "{name}: {reply:?}");
        serde_json::from_value(reply.result_value().unwrap()["kept"].clone()).unwrap()
    }
}

/// A profile is sent under the owner's name and is no decision of theirs: the pack takes its right back for safety.
#[tokio::test]
async fn a_profile_s_word_is_no_decision() {
    let b = business().await;
    b.applies("set-up", &[("event.reverse", 50)]).await;
    let first = pack(
        "1.1",
        &[
            ("journal.post", 20),
            ("hold.post", 20),
            ("hold.void", 3),
            ("event.reverse", 5),
        ],
    );
    let kept = b.upgraded(&first).await;
    assert_eq!(b.may("event.reverse").await.as_deref(), Some("5"));
    assert_eq!(kept, Vec::<String>::new(), "nobody decided anything");
}

/// A right the owner took away stays away when another profile names it, and the answer says so.
#[tokio::test]
async fn another_profile_does_not_give_it_back() {
    let b = business().await;
    b.takes("journal.post").await;
    let kept = b.applies("other", &[("journal.post", 7)]).await;
    assert_eq!(b.may("journal.post").await, None);
    assert!(
        about(&kept, "journal.post").contains("owner decided on"),
        "{kept:?}"
    );
}

/// The owner takes a whole group away; the next version has single commands of it instead. What was taken away as a whole doesn't
/// come back in parts, and each part has its command.
#[tokio::test]
async fn a_group_taken_away_does_not_come_back_in_parts() {
    let b = business().await;
    b.upgraded(&pack("1.1", &[("group:journal", 20)])).await;
    b.takes("group:journal").await;
    let kept = b
        .upgraded(&pack("1.2", &[("hold.post", 30), ("hold.void", 9)]))
        .await;
    for command in ["hold.post", "hold.void"] {
        assert_eq!(b.may(command).await, None, "{command}: {kept:?}");
        let said = about(&kept, &format!("--resource command:{command}"));
        assert!(
            said.starts_with("staff may not use the group journal, as owner decided on"),
            "{said}"
        );
    }
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!(b.asked().await, Vec::<String>::new(), "nothing is wider");
}

/// The owner narrows a whole group: single commands beside it would widen it again. One the group gives already needs no word.
#[tokio::test]
async fn a_group_made_narrower_is_not_widened_by_its_parts() {
    let b = business().await;
    b.upgraded(&pack("1.1", &[("group:journal", 20)])).await;
    b.sets("group:journal", 5).await;
    let kept = b
        .upgraded(&pack(
            "1.2",
            &[("group:journal", 20), ("hold.post", 30), ("hold.void", 2)],
        ))
        .await;
    assert_eq!(b.may("hold.post").await, None, "{kept:?}");
    assert_eq!(b.may("group:journal").await.as_deref(), Some("5"));
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        kept[0].contains("5 a day") && kept[0].contains("would let staff run hold.post 30 a day"),
        "{kept:?}"
    );
}

/// A right the owner changed stands as it is when a profile names it with another limit, and the answer says so.
#[tokio::test]
async fn a_profile_leaves_what_stands() {
    let b = business().await;
    b.sets("hold.post", 5).await;
    let kept = b.applies("other", &[("hold.post", 7)]).await;
    assert_eq!(b.may("hold.post").await.as_deref(), Some("5"));
    assert!(
        about(&kept, "hold.post").contains("there already, kept"),
        "{kept:?}"
    );
}

/// The other way round: a version gives a whole group, and with it the command the owner took away and the one they let the staff only propose. The
/// group is given, as the staff need it; what it brings back is said first, and asked about. Once the group is gone, so is the question.
#[tokio::test]
async fn a_group_that_brings_a_command_back_is_told() {
    let b = business().await;
    b.takes("hold.void").await;
    let proposed = json!({"role": "staff", "resource": "command:hold.post", "scope": "unit", "propose": true, "limits": {"per_day": "20"}});
    b.owner("permission.set", proposed, "proposed").await;
    let rights = [
        ("journal.post", 20),
        ("hold.post", 20),
        ("group:journal", 20),
    ];
    let kept = b.upgraded(&pack("1.1", &rights)).await;
    let said = &kept[0];
    for part in [
        "the pack gives staff the whole group journal 20 a day",
        "hold.void, which owner took away on",
        "hold.post, which owner set to 20 a day, at their units, as a proposal only",
        "No command can be taken out of a group",
        "--resource group:journal --remove true",
    ] {
        assert!(said.contains(part), "{part}: {kept:?}");
    }
    let asked = b.asked().await;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(
        asked[0].contains("hold.void") && asked[0].contains("close this task"),
        "{asked:?}"
    );
    // a version that changes something else: the question stands, and isn't asked twice
    let mut more = rights.to_vec();
    more.push(("event.reverse", 1));
    b.upgraded(&pack("1.2", &more)).await;
    assert_eq!(b.asked().await, asked);
    b.takes("group:journal").await;
    more[3] = ("event.reverse", 2);
    b.upgraded(&pack("1.3", &more)).await;
    assert_eq!(b.asked().await, Vec::<String>::new());
}

/// A version drops a command and gives its whole group instead. The owner had given it a lower limit: that holds beside the group, and is
/// said, with no question. Nothing comes back.
#[tokio::test]
async fn a_command_swapped_for_its_group_is_asked_about_once() {
    let b = business().await;
    b.sets("hold.void", 2).await;
    let swapped = [
        ("journal.post", 20),
        ("hold.post", 20),
        ("group:journal", 20),
    ];
    let kept = b.upgraded(&pack("1.1", &swapped)).await;
    assert_eq!(b.may("hold.void").await.as_deref(), Some("2"));
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        kept[0].starts_with("staff may run hold.void 2 a day")
            && kept[0].contains("The pack gives it by the whole group journal, 20 a day"),
        "{kept:?}"
    );
    assert_eq!(b.asked().await, Vec::<String>::new());
}

/// The same with a command the owner had raised: the group gives less, so the question is about the owner's, and says what the pack gives.
#[tokio::test]
async fn a_raised_command_swapped_for_its_group_is_asked_about_once() {
    let b = business().await;
    b.sets("hold.void", 50).await;
    let swapped = [
        ("journal.post", 20),
        ("hold.post", 20),
        ("group:journal", 20),
    ];
    let kept = b.upgraded(&pack("1.1", &swapped)).await;
    assert_eq!(b.may("hold.void").await.as_deref(), Some("50"));
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        kept[0].contains("The pack gives it by the whole group journal, 20 a day"),
        "{kept:?}"
    );
    assert_eq!(b.asked().await.len(), 1);
}

/// The owner had raised a command that a version now gives by its group only. The command the upgrade names to take the pack's is not
/// refused for the group: what the owner had given goes, and what the group gives stays.
#[tokio::test]
async fn the_way_to_the_pack_s_is_open_beside_a_group() {
    let b = business().await;
    b.sets("hold.post", 50).await;
    let kept = b
        .upgraded(&pack("1.1", &[("journal.post", 20), ("group:journal", 20)]))
        .await;
    assert!(
        about(&kept, "hold.post 50 a day")
            .ends_with("--role staff --resource command:hold.post --remove true"),
        "{kept:?}"
    );
    assert_eq!(b.may("hold.post").await.as_deref(), Some("50"));
    b.takes("hold.post").await;
    assert_eq!(b.may("hold.post").await, None);
    assert_eq!(b.may("group:journal").await.as_deref(), Some("20"));
}

/// A stop after the group was given: the upgrade run again still says what the group brought back.
#[tokio::test]
async fn a_group_given_before_a_stop_is_told_after_it() {
    let b = business().await;
    b.takes("hold.void").await;
    let rights = [
        ("group:journal", 20),
        ("journal.post", 20),
        ("hold.post", 30),
    ];
    let stopped = Gate::open_as_installer(b.db.owner.clone()).await.unwrap();
    let ended = tokio::spawn(async move {
        let after: fn(usize) = |step| assert!(step != 1, "stopped here");
        upgrade(&stopped, &pack("1.1", &rights), false, Some(after)).await
    });
    assert!(ended.await.is_err(), "it was to stop after its first step");
    assert_eq!(
        b.may("group:journal").await.as_deref(),
        Some("20"),
        "its first step"
    );
    let kept = b.upgraded(&pack("1.1", &rights)).await;
    assert!(
        kept[0].contains("hold.void, which owner took away on"),
        "{kept:?}"
    );
    assert_eq!(b.asked().await.len(), 1);
}

/// `own` limits what somebody reads, not where a command runs: a command set to it is wider than one at the role's units.
#[tokio::test]
async fn a_command_on_ones_own_runs_everywhere() {
    let b = business().await;
    b.sets_as("hold.post", 20, "own").await;
    let kept = b
        .upgraded(&pack(
            "1.1",
            &[("journal.post", 20), ("hold.post", 30), ("hold.void", 3)],
        ))
        .await;
    assert!(
        kept[0].starts_with("still wider than the pack's") && kept[0].contains("everywhere"),
        "{kept:?}"
    );
    assert_eq!(b.asked().await.len(), 1);
}

/// Everything taken away from a role doesn't come back as one group of it.
#[tokio::test]
async fn everything_taken_away_does_not_come_back_as_a_group() {
    let b = business().await;
    b.takes("group:*").await;
    let kept = b
        .upgraded(&pack(
            "1.1",
            &[
                ("journal.post", 20),
                ("hold.post", 20),
                ("hold.void", 3),
                ("group:journal", 20),
            ],
        ))
        .await;
    assert_eq!(b.may("group:journal").await, None, "{kept:?}");
    assert!(
        about(&kept, "group:journal")
            .starts_with("staff may not use everything, as owner decided on"),
        "{kept:?}"
    );
}

/// The pack says 1, then 2, then 1 again, and nobody answered: the question is asked about what is so now. Only a person's answer ends
/// it, or the permission itself: the pack's taken, the question closes.
#[tokio::test]
async fn only_a_person_s_answer_ends_a_question() {
    let b = business().await;
    b.sets("hold.void", 50).await;
    for (version, a_day) in [("1.1", 1), ("1.2", 2), ("1.3", 1)] {
        b.upgraded(&pack(
            version,
            &[
                ("journal.post", 20),
                ("hold.post", 20),
                ("hold.void", a_day),
            ],
        ))
        .await;
        let asked = b.asked().await;
        assert_eq!(asked.len(), 1, "{version}: {asked:?}");
        assert!(
            asked[0].contains(&format!("gives it {a_day} a day")),
            "{version}: {asked:?}"
        );
    }
    // unchanged in this version, and wider still
    b.upgraded(&pack(
        "1.4",
        &[("journal.post", 20), ("hold.post", 21), ("hold.void", 1)],
    ))
    .await;
    assert_eq!(b.asked().await.len(), 1);
    b.sets("hold.void", 1).await;
    b.upgraded(&pack(
        "1.5",
        &[("journal.post", 20), ("hold.post", 22), ("hold.void", 1)],
    ))
    .await;
    assert_eq!(b.asked().await, Vec::<String>::new());
}

/// An agent asked and a person approved: the person decided.
#[tokio::test]
async fn what_a_person_approved_they_decided() {
    let b = business().await;
    for (command, inputs, key) in [
        (
            "actor.add",
            json!({"code": "helper", "kind": "agent", "for": "owner"}),
            "a1",
        ),
        (
            "role.add",
            json!({"code": "sets-rights", "name": "Sets rights", "for_kind": "agent"}),
            "a2",
        ),
        (
            "permission.set",
            json!({"role": "sets-rights", "resource": "command:permission.set", "propose": true}),
            "a3",
        ),
        (
            "role.grant",
            json!({"actor": "helper", "role": "sets-rights"}),
            "a4",
        ),
    ] {
        b.owner(command, inputs, key).await;
    }
    let who = Principal {
        actor: "helper".into(),
        kind: "agent".into(),
        on_behalf_of: Some("owner".into()),
    };
    let inputs = json!({"role": "staff", "resource": "command:hold.void", "remove": true});
    let request = CommandRequest {
        inputs: inputs.as_object().unwrap().clone(),
        reason: None,
        source: None,
        state_token: None,
    };
    let held =
        b.g.run_as(&who, "permission.set", &request, Some("a5"), false)
            .await;
    let id = held.error_body().unwrap().facts["request"].clone();
    b.owner("approval.approve", json!({"request": id}), "a6")
        .await;
    assert_eq!(b.may("hold.void").await, None);
    let kept = b
        .upgraded(&pack(
            "1.1",
            &[("journal.post", 20), ("hold.post", 20), ("hold.void", 9)],
        ))
        .await;
    assert!(
        about(&kept, "hold.void").contains("as owner decided on"),
        "{kept:?}"
    );
}
