//! Two requests of one key at the same moment, for a command whose own handler would object to the second (milestone
//! M7, task 3). Written before the code, from `docs/design/m7-shared-services.md`, "Task 3 in detail". Found by two
//! installs of one pack at once (PCK-016): the key was looked for before the business's write lock was held, so the
//! second request could run after the first had committed, and be refused by the handler ("already there") where it
//! should have been answered as the replay it is. M6's task 3 closed this for a journal, whose handler does not object.
//!
//! As these tests use it:
//!   Two requests with one key and the same inputs, sent at once: one is done, the other is its replay. Whatever the
//!   command.

use ledger_api::CommandRequest;
use ledger_gate::Gate;
use ledger_kernel::testing::TestDb;
use serde_json::{Value, json};
use sqlx::Row;
use std::sync::Arc;

fn request(inputs: Value) -> CommandRequest {
    CommandRequest {
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        reason: None,
        source: None,
        state_token: None,
    }
}

async fn gate(db: &TestDb) -> Gate {
    let id: String = sqlx::query(
        "insert into foundation.business (name, time_zone) values ('Bugis Shoes', 'Asia/Singapore') returning id::text",
    )
    .fetch_one(&db.owner)
    .await
    .unwrap()
    .get(0);
    sqlx::query("insert into foundation.actor (business_id, code, kind) values ($1::uuid, 'owner', 'person')")
        .bind(&id)
        .execute(&db.owner)
        .await
        .unwrap();
    Gate::open(db.app.clone()).await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_of_one_key_at_once_are_one_done_and_its_replay_whatever_the_command() {
    let db = TestDb::fresh().await;
    let g = Arc::new(gate(&db).await);
    for n in 0..40 {
        let account = json!({"code": format!("ACC-{n}"), "name": "An account", "kind": "quantity"});
        let key = format!("k-{n}");
        let send = |g: Arc<Gate>, account: Value, key: String| {
            tokio::spawn(async move {
                g.run("account.add", &request(account), Some(&key), false)
                    .await
            })
        };
        let (first, second) = tokio::join!(
            send(g.clone(), account.clone(), key.clone()),
            send(g.clone(), account, key)
        );
        let (first, second) = (first.unwrap(), second.unwrap());
        assert!(
            first.is_ok() && second.is_ok(),
            "pair {n}: {first:?} / {second:?}"
        );
        assert_eq!(
            usize::from(first.is_replayed()) + usize::from(second.is_replayed()),
            1,
            "pair {n}: one is done, the other is its replay"
        );
        assert_eq!(
            first.result_value(),
            second.result_value(),
            "pair {n}: the same answer"
        );
    }
    let events: i64 =
        sqlx::query_scalar("select count(*) from kernel.event where command = 'account.add'")
            .fetch_one(&db.owner)
            .await
            .unwrap();
    assert_eq!(events, 40, "each recorded once");
    db.drop().await;
}
