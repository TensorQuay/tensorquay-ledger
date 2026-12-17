//! Tests of the contract types (milestone M1, task 2): the reply envelope (case GAT-026, as types), the error
//! codes and their exit codes (case CLI-014, as types), the request and the registry. Written before the code.

use ledger_api::{
    CommandInfo, CommandRequest, ErrorBody, ErrorCode, IDEMPOTENCY_HEADER, InputKind, InputSpec,
    Registry, Reply, ReplyKind, SCHEMA_VERSION, Source,
};
use serde_json::{Value, json};

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

// ---------------------------------------------------------------- error codes and exit codes

#[test]
fn cli_014_each_error_code_has_its_own_exit_code() {
    let expected = [
        (ErrorCode::Error, "error", 1),
        (ErrorCode::Refused, "refused", 2),
        (ErrorCode::NeedsApproval, "needs_approval", 3),
        (ErrorCode::Invalid, "invalid", 4),
        (ErrorCode::Forbidden, "forbidden", 5),
        (ErrorCode::Conflict, "conflict", 6),
    ];
    assert_eq!(ErrorCode::ALL.len(), expected.len());
    for (code, name, exit) in expected {
        assert!(ErrorCode::ALL.contains(&code));
        assert_eq!(code.as_str(), name);
        assert_eq!(code.exit_code(), exit);
        assert_eq!(ErrorCode::from_name(name), Some(code));
        // on the wire a code is its name
        assert_eq!(serde_json::to_value(code).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<ErrorCode>(json!(name)).unwrap(),
            code
        );
    }
    assert_eq!(ErrorCode::from_name("no_such_code"), None);
    assert!(serde_json::from_value::<ErrorCode>(json!("no_such_code")).is_err());
    // no code leaves with 0: that is for success alone
    assert!(ErrorCode::ALL.iter().all(|code| code.exit_code() != 0));
}

#[test]
fn the_exit_codes_are_those_the_test_cases_state() {
    // the document of the test cases is the statement of the contract; the code must say the same
    let cases = include_str!("../../../docs/design/test-cases/phase-0-foundation.md");
    let line = cases
        .lines()
        .find(|l| l.starts_with("Exit codes:"))
        .expect("the test cases state the exit codes");
    let next = cases
        .lines()
        .skip_while(|l| !l.starts_with("Exit codes:"))
        .nth(1)
        .unwrap();
    let stated = format!("{line} {next}");
    for (code, words) in [
        (ErrorCode::Error, "1 unexpected error"),
        (ErrorCode::Refused, "2 refused by a rule"),
        (ErrorCode::NeedsApproval, "3 waiting for approval"),
        (ErrorCode::Invalid, "4 invalid input"),
        (ErrorCode::Forbidden, "5 not permitted"),
        (ErrorCode::Conflict, "6 conflict"),
    ] {
        assert!(stated.contains(words), "{stated}");
        assert!(words.starts_with(&code.exit_code().to_string()));
    }
    assert!(stated.contains("0 done"));
}

// ---------------------------------------------------------------- the envelope

#[test]
fn gat_026_a_result_has_the_envelope_and_then_its_result() {
    let reply = Reply::result(
        "0193-abc",
        json!({"entries": [{"kind": "quantity", "lines": 2}]}),
    );
    assert!(reply.is_ok());
    assert_eq!(reply.kind(), ReplyKind::Result);
    assert_eq!(reply.exit_code(), 0);
    assert_eq!(
        parsed(&reply.to_json()),
        json!({
            "ok": true,
            "type": "result",
            "schema_version": 1,
            "correlation_id": "0193-abc",
            "state_token": null,
            "result": {"entries": [{"kind": "quantity", "lines": 2}]},
            "warnings": []
        })
    );
    assert_eq!(SCHEMA_VERSION, 1);
}

#[test]
fn a_preview_is_the_reply_of_the_design() {
    // the example of the design, section 11
    let reply = Reply::preview(
        "0193...",
        json!({
            "documents": [{"doc_type": "journal", "number": null}],
            "entries": [{"kind": "quantity", "lines": 2}],
            "balances_after": [{"account": "LOC-SHOP", "variant": "SHOE-38-BLK", "available": "3"}]
        }),
    )
    .with_state_token("st_7f3a...");
    assert_eq!(
        parsed(&reply.to_json()),
        parsed(
            r#"{
              "ok": true,
              "type": "preview",
              "schema_version": 1,
              "correlation_id": "0193...",
              "state_token": "st_7f3a...",
              "result": {
                "documents": [{"doc_type": "journal", "number": null}],
                "entries": [{"kind": "quantity", "lines": 2}],
                "balances_after": [{"account": "LOC-SHOP", "variant": "SHOE-38-BLK", "available": "3"}]
              },
              "warnings": []
            }"#
        )
    );
    assert_eq!(reply.kind(), ReplyKind::Preview);
    assert_eq!(reply.state_token(), Some("st_7f3a..."));
    assert_eq!(reply.exit_code(), 0);
}

#[test]
fn a_refusal_is_the_reply_of_the_design() {
    // the example of the design, section 11
    let reply = Reply::error(
        "0193...",
        ErrorBody::new(
            ErrorCode::Refused,
            "Only 1 of SHOE-38-BLK is available at LOC-SHOP.",
        )
        .with_rule("account.no-negative", "invariant")
        .with_fact("available", "1")
        .with_fact("asked", "2"),
    );
    assert_eq!(
        parsed(&reply.to_json()),
        parsed(
            r#"{
              "ok": false,
              "type": "error",
              "schema_version": 1,
              "correlation_id": "0193...",
              "error": {
                "code": "refused",
                "rule": {"id": "account.no-negative", "layer": "invariant"},
                "message": "Only 1 of SHOE-38-BLK is available at LOC-SHOP.",
                "facts": {"available": "1", "asked": "2"},
                "retry": false
              }
            }"#
        )
    );
    assert!(!reply.is_ok());
    assert_eq!(reply.kind(), ReplyKind::Error);
    assert_eq!(reply.exit_code(), 2);
    assert_eq!(reply.result_value(), None);
    let error = reply.error_body().unwrap();
    assert_eq!(error.code, ErrorCode::Refused);
    assert_eq!(error.rule.as_ref().unwrap().id, "account.no-negative");
}

#[test]
fn an_error_with_no_rule_names_none_and_may_ask_for_a_retry() {
    let invalid = Reply::error(
        "c-1",
        ErrorBody::new(ErrorCode::Invalid, "quantity must be a number")
            .with_fact("field", "lines[0].quantity"),
    );
    let wire = parsed(&invalid.to_json());
    assert_eq!(wire["error"]["code"], "invalid");
    assert!(
        wire["error"].get("rule").is_none(),
        "no rule, so no rule key"
    );
    assert_eq!(wire["error"]["facts"]["field"], "lines[0].quantity");
    assert_eq!(wire["error"]["retry"], false);
    assert_eq!(invalid.exit_code(), 4);

    let away = Reply::error(
        "c-2",
        ErrorBody::new(ErrorCode::Error, "the database does not answer").retry(),
    );
    assert_eq!(parsed(&away.to_json())["error"]["retry"], true);
    assert_eq!(away.exit_code(), 1);
}

#[test]
fn every_error_code_gives_its_exit_code_through_a_reply() {
    for code in ErrorCode::ALL {
        let reply = Reply::error("c", ErrorBody::new(code, "x"));
        assert_eq!(reply.exit_code(), code.exit_code());
    }
}

#[test]
fn a_replayed_result_says_so_and_carries_its_key() {
    let first = Reply::result("c-1", json!({"n": 1})).with_key("shop-tiny-7-00001");
    let wire = parsed(&first.to_json());
    assert_eq!(wire["idempotency_key"], "shop-tiny-7-00001");
    assert!(wire.get("replayed").is_none(), "said only when true");
    assert!(!first.is_replayed());

    let again = first.clone().replayed();
    let wire = parsed(&again.to_json());
    assert_eq!(wire["replayed"], true);
    assert!(again.is_replayed());
    assert_eq!(again.idempotency_key(), Some("shop-tiny-7-00001"));
    assert_eq!(again.exit_code(), 0);
    assert_eq!(again.result_value(), Some(&json!({"n": 1})));
}

#[test]
fn a_warning_rides_on_a_success() {
    let reply = Reply::result("c", json!({}))
        .with_warning(json!({"rule": "sample.warn", "message": "look again"}));
    assert_eq!(
        parsed(&reply.to_json())["warnings"],
        json!([{"rule": "sample.warn", "message": "look again"}])
    );
    assert_eq!(reply.warnings().len(), 1);
    assert_eq!(reply.exit_code(), 0);
}

#[test]
fn a_reply_comes_back_from_its_text_unchanged() {
    for reply in [
        Reply::result("c-1", json!({"a": [1, 2]}))
            .with_key("k")
            .replayed(),
        Reply::preview("c-2", json!({"b": "x"})).with_state_token("st_1"),
        Reply::error(
            "c-3",
            ErrorBody::new(ErrorCode::Conflict, "the key was used with other inputs")
                .with_fact("key", "k"),
        )
        .with_key("k"),
    ] {
        let back = Reply::from_json(&reply.to_json()).unwrap();
        assert_eq!(back, reply);
    }
}

#[test]
fn a_reply_that_breaks_the_envelope_is_refused() {
    let good = json!({
        "ok": true, "type": "result", "schema_version": 1, "correlation_id": "c",
        "state_token": null, "result": {}, "warnings": []
    });
    assert!(Reply::from_json(&good.to_string()).is_ok());
    let broken = |change: &dyn Fn(&mut Value)| {
        let mut value = good.clone();
        change(&mut value);
        Reply::from_json(&value.to_string()).unwrap_err()
    };
    // each of the four fields of the envelope is required
    for field in ["ok", "type", "schema_version", "correlation_id"] {
        let error = broken(&|v| {
            v.as_object_mut().unwrap().remove(field);
        });
        assert!(error.contains(field), "{field}: {error}");
    }
    assert!(broken(&|v| v["correlation_id"] = json!("")).contains("correlation_id"));
    assert!(broken(&|v| v["type"] = json!("surprise")).contains("type"));
    // a newer version of the envelope is not guessed at
    assert!(broken(&|v| v["schema_version"] = json!(2)).contains("schema_version"));
    // ok and type must agree, and a success has a result, an error an error
    assert!(broken(&|v| v["ok"] = json!(false)).contains("ok"));
    assert!(broken(&|v| v["type"] = json!("error")).contains("ok"));
    let error = broken(&|v| {
        v.as_object_mut().unwrap().remove("result");
    });
    assert!(error.contains("result"), "{error}");
    let no_error =
        json!({"ok": false, "type": "error", "schema_version": 1, "correlation_id": "c"});
    assert!(
        Reply::from_json(&no_error.to_string())
            .unwrap_err()
            .contains("error")
    );
    let both = json!({
        "ok": true, "type": "result", "schema_version": 1, "correlation_id": "c", "result": {},
        "error": {"code": "refused", "message": "x"}
    });
    assert!(Reply::from_json(&both.to_string()).is_err());
    assert!(Reply::from_json("not json").is_err());
    assert!(Reply::from_json("[]").is_err());
}

#[test]
fn a_field_added_later_does_not_break_an_older_reader() {
    // fields are only added within a version: a reader skips what it does not know
    let newer = json!({
        "ok": true, "type": "result", "schema_version": 1, "correlation_id": "c",
        "state_token": null, "result": {"n": 1}, "warnings": [], "something_new": {"x": 1}
    });
    let reply = Reply::from_json(&newer.to_string()).unwrap();
    assert_eq!(reply.result_value(), Some(&json!({"n": 1})));
    let error = json!({
        "ok": false, "type": "error", "schema_version": 1, "correlation_id": "c",
        "error": {"code": "refused", "message": "no", "new_detail": 7}
    });
    assert_eq!(Reply::from_json(&error.to_string()).unwrap().exit_code(), 2);
}

// ---------------------------------------------------------------- the request

#[test]
fn a_request_is_the_request_of_the_design() {
    // the example of the design, section 11
    let text = r#"{
      "inputs": {
        "kind": "quantity",
        "effective_at": "2026-12-01T10:15:00+08:00",
        "unit": "SHOP-BUGIS",
        "lines": [
          {"account": "LOC-SHOP", "variant": "SHOE-38-BLK", "quantity": "-2", "dims": {"channel": "shop"}},
          {"account": "BND-CUSTOMERS", "variant": "SHOE-38-BLK", "quantity": "2"}
        ]
      },
      "reason": "walk-in sale",
      "source": {"kind": "chat", "ref": "msg-8841"},
      "state_token": null
    }"#;
    let request: CommandRequest = serde_json::from_str(text).unwrap();
    assert_eq!(request.inputs["kind"], "quantity");
    assert_eq!(request.inputs["lines"][0]["quantity"], "-2");
    assert_eq!(request.reason.as_deref(), Some("walk-in sale"));
    assert_eq!(
        request.source,
        Some(Source {
            kind: String::from("chat"),
            reference: String::from("msg-8841")
        })
    );
    assert_eq!(request.state_token, None);
    assert_eq!(serde_json::to_value(&request).unwrap(), parsed(text));
}

#[test]
fn a_request_needs_only_its_inputs_and_refuses_what_it_does_not_know() {
    let least: CommandRequest = serde_json::from_str(r#"{"inputs": {"code": "CASH"}}"#).unwrap();
    assert_eq!(least.reason, None);
    assert_eq!(least.source, None);
    assert_eq!(
        serde_json::to_value(&least).unwrap(),
        json!({"inputs": {"code": "CASH"}, "state_token": null})
    );
    // a misspelt field is an error, not something silently dropped
    assert!(serde_json::from_str::<CommandRequest>(r#"{"inputs": {}, "reson": "typo"}"#).is_err());
    // inputs are a record of names and values
    assert!(serde_json::from_str::<CommandRequest>(r#"{"inputs": [1, 2]}"#).is_err());
    assert!(serde_json::from_str::<CommandRequest>(r#"{"reason": "no inputs"}"#).is_err());
    assert_eq!(IDEMPOTENCY_HEADER, "Idempotency-Key");
}

// ---------------------------------------------------------------- the registry

#[test]
fn the_registry_describes_a_command_and_its_inputs() {
    let line = vec![
        InputSpec::new("account", InputKind::Code, true, "The account"),
        InputSpec::new("variant", InputKind::Code, false, "The thing counted"),
        InputSpec::new(
            "quantity",
            InputKind::Decimal,
            false,
            "How many; negative is out",
        ),
    ];
    let command = CommandInfo {
        name: String::from("journal.post"),
        summary: String::from("Post a journal"),
        inputs: vec![
            InputSpec::new("kind", InputKind::Choice, true, "What moves")
                .choices(&["quantity", "money"]),
            InputSpec::new("effective_at", InputKind::Time, true, "When it happened"),
            InputSpec::new("lines", InputKind::Records, true, "What moves where").fields(line),
        ],
    };
    let registry = Registry {
        version: String::from("r1"),
        commands: vec![command.clone()],
        reads: Vec::new(),
    };
    let wire = serde_json::to_value(&registry).unwrap();
    assert_eq!(wire["version"], "r1");
    assert_eq!(wire["commands"][0]["name"], "journal.post");
    assert_eq!(
        wire["commands"][0]["inputs"][0],
        json!({"name": "kind", "kind": "choice", "required": true, "summary": "What moves", "choices": ["quantity", "money"]})
    );
    assert_eq!(
        wire["commands"][0]["inputs"][1],
        json!({"name": "effective_at", "kind": "time", "required": true, "summary": "When it happened"})
    );
    assert_eq!(wire["commands"][0]["inputs"][2]["kind"], "records");
    assert_eq!(
        wire["commands"][0]["inputs"][2]["fields"][2]["kind"],
        "decimal"
    );
    // and back
    let back: Registry = serde_json::from_value(wire).unwrap();
    assert_eq!(back, registry);
    assert_eq!(back.command("journal.post"), Some(&command));
    assert_eq!(back.command("nonsense.do"), None);
    // every kind has a name on the wire
    for (kind, name) in [
        (InputKind::Text, "text"),
        (InputKind::Code, "code"),
        (InputKind::Decimal, "decimal"),
        (InputKind::Integer, "integer"),
        (InputKind::Time, "time"),
        (InputKind::Date, "date"),
        (InputKind::Choice, "choice"),
        (InputKind::Flag, "flag"),
        (InputKind::Records, "records"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(name));
    }
}
