//! The contract of TensorQuay Ledger: what a caller sends and what it gets back.
//!
//! This crate holds types only. It depends on nothing else of the workspace, and both the service and the
//! command line are written against it.
//!
//! - A caller sends a [`CommandRequest`].
//! - Every answer is one envelope, a [`Reply`]: a result, a preview, or an error with an [`ErrorBody`].
//! - An [`ErrorCode`] has one exit code, which is what the command line leaves with.
//! - The [`Registry`] says which commands exist and what each takes.
//! - A read that answers with a file gives a [`FileAnswer`]: its bytes and their digest ([`file`]).
//!
//! Fields are only ever added to a reply within a version of the schema, so a reader skips what it does not
//! know. A request is read strictly: a field the service does not know is an error.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub mod file;
pub use file::FileAnswer;

/// The version of the envelope. It rises only when a reader of the old one would be misled.
pub const SCHEMA_VERSION: u32 = 1;

/// The header that carries the key which makes a repeat of a command harmless.
pub const IDEMPOTENCY_HEADER: &str = "Idempotency-Key";

/// Why a command did not go through. Each has one exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Something unexpected, or the service or its database is away. Exit code 1.
    Error,
    /// A rule refused it. Exit code 2.
    Refused,
    /// It waits for someone's approval. Exit code 3.
    NeedsApproval,
    /// The input is not valid. Exit code 4.
    Invalid,
    /// The caller is not permitted. Exit code 5.
    Forbidden,
    /// It collides with something else: a key used with other inputs, a state that has moved on. Exit code 6.
    Conflict,
}

impl ErrorCode {
    /// Every code.
    pub const ALL: [ErrorCode; 6] = [
        ErrorCode::Error,
        ErrorCode::Refused,
        ErrorCode::NeedsApproval,
        ErrorCode::Invalid,
        ErrorCode::Forbidden,
        ErrorCode::Conflict,
    ];

    /// The code as it is written on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::Error => "error",
            ErrorCode::Refused => "refused",
            ErrorCode::NeedsApproval => "needs_approval",
            ErrorCode::Invalid => "invalid",
            ErrorCode::Forbidden => "forbidden",
            ErrorCode::Conflict => "conflict",
        }
    }

    /// The exit code the command line leaves with. Never 0: that is for success alone.
    pub fn exit_code(self) -> u8 {
        match self {
            ErrorCode::Error => 1,
            ErrorCode::Refused => 2,
            ErrorCode::NeedsApproval => 3,
            ErrorCode::Invalid => 4,
            ErrorCode::Forbidden => 5,
            ErrorCode::Conflict => 6,
        }
    }

    /// The code written this way on the wire, if there is one.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|code| code.as_str() == name)
    }
}

/// The rule that refused, and the layer it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleRef {
    pub id: String,
    pub layer: String,
}

/// What went wrong, for a person and for a program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: ErrorCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<RuleRef>,
    /// In plain words.
    pub message: String,
    /// The figures behind the message: what was asked, what there is, which field.
    #[serde(default)]
    pub facts: Map<String, Value>,
    /// Whether the same request may succeed if sent again later.
    #[serde(default)]
    pub retry: bool,
}

impl ErrorBody {
    /// An error with this code and these words.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            rule: None,
            message: message.into(),
            facts: Map::new(),
            retry: false,
        }
    }

    /// The same error, naming the rule that refused.
    pub fn with_rule(mut self, id: &str, layer: &str) -> Self {
        self.rule = Some(RuleRef {
            id: id.to_string(),
            layer: layer.to_string(),
        });
        self
    }

    /// The same error, with one more fact.
    pub fn with_fact(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.facts.insert(name.to_string(), value.into());
        self
    }

    /// The same error, marked as worth trying again later.
    pub fn retry(mut self) -> Self {
        self.retry = true;
        self
    }
}

/// What kind of reply it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyKind {
    /// Done.
    Result,
    /// What would be done. Nothing was written.
    Preview,
    /// Not done.
    Error,
}

/// The one envelope of every reply: `ok`, `type`, `schema_version`, `correlation_id`, and then either a result
/// or an error.
///
/// It can only be made by its three constructors, so its four fields always agree with what it carries.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    kind: ReplyKind,
    correlation_id: String,
    idempotency_key: Option<String>,
    replayed: bool,
    state_token: Option<String>,
    result: Option<Value>,
    warnings: Vec<Value>,
    error: Option<ErrorBody>,
}

/// The envelope as it is written. A success always shows its state token, result and warnings; an error shows
/// its error.
#[derive(Serialize)]
struct Written<'a> {
    ok: bool,
    #[serde(rename = "type")]
    kind: ReplyKind,
    schema_version: u32,
    correlation_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    idempotency_key: Option<&'a str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    replayed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    state_token: Option<Option<&'a str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<&'a Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warnings: Option<&'a [Value]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'a ErrorBody>,
}

/// The envelope as it is read: every field optional, so that what is missing can be named.
#[derive(Deserialize)]
struct Read {
    ok: Option<bool>,
    #[serde(rename = "type")]
    kind: Option<Value>,
    schema_version: Option<Value>,
    correlation_id: Option<String>,
    idempotency_key: Option<String>,
    #[serde(default)]
    replayed: bool,
    state_token: Option<String>,
    result: Option<Value>,
    #[serde(default)]
    warnings: Vec<Value>,
    error: Option<ErrorBody>,
}

impl Reply {
    fn new(kind: ReplyKind, correlation_id: &str) -> Self {
        Self {
            kind,
            correlation_id: correlation_id.to_string(),
            idempotency_key: None,
            replayed: false,
            state_token: None,
            result: None,
            warnings: Vec::new(),
            error: None,
        }
    }

    /// Done, with this result.
    pub fn result(correlation_id: &str, result: Value) -> Self {
        let mut reply = Self::new(ReplyKind::Result, correlation_id);
        reply.result = Some(result);
        reply
    }

    /// What would be done, with this result. Nothing was written.
    pub fn preview(correlation_id: &str, result: Value) -> Self {
        let mut reply = Self::new(ReplyKind::Preview, correlation_id);
        reply.result = Some(result);
        reply
    }

    /// Not done, for this reason.
    pub fn error(correlation_id: &str, error: ErrorBody) -> Self {
        let mut reply = Self::new(ReplyKind::Error, correlation_id);
        reply.error = Some(error);
        reply
    }

    /// The same reply, naming the key of the request.
    pub fn with_key(mut self, key: &str) -> Self {
        self.idempotency_key = Some(key.to_string());
        self
    }

    /// The same reply, marked as the stored answer to a request already seen.
    pub fn replayed(mut self) -> Self {
        self.replayed = true;
        self
    }

    /// The same reply, with the token of the state it was computed from.
    pub fn with_state_token(mut self, token: &str) -> Self {
        self.state_token = Some(token.to_string());
        self
    }

    /// The same reply, with one more warning.
    pub fn with_warning(mut self, warning: Value) -> Self {
        self.warnings.push(warning);
        self
    }

    /// Whether the command went through, or would.
    pub fn is_ok(&self) -> bool {
        self.kind != ReplyKind::Error
    }

    /// What kind of reply it is.
    pub fn kind(&self) -> ReplyKind {
        self.kind
    }

    /// The id that ties this reply to the service's own log.
    pub fn correlation_id(&self) -> &str {
        &self.correlation_id
    }

    /// The key of the request, if it had one.
    pub fn idempotency_key(&self) -> Option<&str> {
        self.idempotency_key.as_deref()
    }

    /// Whether this is the stored answer to a request already seen.
    pub fn is_replayed(&self) -> bool {
        self.replayed
    }

    /// The token of the state the reply was computed from, if it has one.
    pub fn state_token(&self) -> Option<&str> {
        self.state_token.as_deref()
    }

    /// The result of a success.
    pub fn result_value(&self) -> Option<&Value> {
        self.result.as_ref()
    }

    /// The warnings of a success.
    pub fn warnings(&self) -> &[Value] {
        &self.warnings
    }

    /// The result of a success, for the gate to leave out what its reader may not read.
    pub fn result_mut(&mut self) -> Option<&mut Value> {
        self.result.as_mut()
    }

    /// The warnings of a success, for the same.
    pub fn warnings_mut(&mut self) -> &mut [Value] {
        &mut self.warnings
    }

    /// The error of a failure, for the same.
    pub fn error_mut(&mut self) -> Option<&mut ErrorBody> {
        self.error.as_mut()
    }

    /// The error of a failure.
    pub fn error_body(&self) -> Option<&ErrorBody> {
        self.error.as_ref()
    }

    /// The exit code the command line leaves with: 0 for a success, the code's own for an error.
    pub fn exit_code(&self) -> u8 {
        self.error
            .as_ref()
            .map_or(0, |error| error.code.exit_code())
    }

    /// The reply as JSON.
    pub fn to_json(&self) -> String {
        let ok = self.is_ok();
        let written = Written {
            ok,
            kind: self.kind,
            schema_version: SCHEMA_VERSION,
            correlation_id: &self.correlation_id,
            idempotency_key: self.idempotency_key.as_deref(),
            replayed: self.replayed,
            state_token: ok.then_some(self.state_token.as_deref()),
            result: self.result.as_ref(),
            warnings: ok.then_some(self.warnings.as_slice()),
            error: self.error.as_ref(),
        };
        // a reply holds only strings, numbers, lists and records, which always serialise
        serde_json::to_string(&written).unwrap_or_default()
    }

    /// Read a reply. An envelope that lacks one of its four fields, or whose fields disagree with what it
    /// carries, is refused, and the message names the field.
    pub fn from_json(text: &str) -> Result<Self, String> {
        let read: Read = serde_json::from_str(text).map_err(|e| format!("not a reply: {e}"))?;
        let ok = read.ok.ok_or("a reply has the field ok")?;
        let kind = read.kind.ok_or("a reply has the field type")?;
        let kind: ReplyKind = serde_json::from_value(kind.clone())
            .map_err(|_| format!("the type of a reply is result, preview or error, not {kind}"))?;
        let version = read
            .schema_version
            .ok_or("a reply has the field schema_version")?;
        if version != SCHEMA_VERSION {
            return Err(format!(
                "this reader knows schema_version {SCHEMA_VERSION}, and the reply says {version}"
            ));
        }
        let correlation_id = read
            .correlation_id
            .filter(|id| !id.is_empty())
            .ok_or("a reply has the field correlation_id, and it is not empty")?;
        if ok != (kind != ReplyKind::Error) {
            return Err(format!(
                "ok is {ok}, which does not go with the type of the reply"
            ));
        }
        if ok {
            if read.error.is_some() {
                return Err(String::from("a success carries no error"));
            }
            if read.result.is_none() {
                return Err(String::from("a success carries a result"));
            }
        } else {
            if read.error.is_none() {
                return Err(String::from("a reply that is not ok carries an error"));
            }
            if read.result.is_some() {
                return Err(String::from("an error carries no result"));
            }
        }
        Ok(Self {
            kind,
            correlation_id,
            idempotency_key: read.idempotency_key,
            replayed: read.replayed,
            state_token: read.state_token,
            result: read.result,
            warnings: read.warnings,
            error: read.error,
        })
    }
}

/// Where a request came from: a chat message, a file, a till.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub kind: String,
    #[serde(rename = "ref")]
    pub reference: String,
}

/// What a caller sends with a command. Read strictly: a field that is not known is an error.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandRequest {
    /// The inputs of the command, by name.
    pub inputs: Map<String, Value>,
    /// Why, in the caller's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// The token of the preview this commit follows, if it follows one.
    #[serde(default)]
    pub state_token: Option<String>,
}

/// The kind of an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    /// Free text.
    Text,
    /// The code of a record: an account, an item, a variant.
    Code,
    /// A decimal number, written as a string.
    Decimal,
    /// A whole number.
    Integer,
    /// A moment, with its offset.
    Time,
    /// A day, such as 2026-12-01: the business's own calendar day.
    Date,
    /// One of a few words.
    Choice,
    /// Yes or no.
    Flag,
    /// A list of codes, such as the roles of a party. On the wire a JSON array of strings.
    Codes,
    /// Named texts, such as the attributes of a variant (size, colour). On the wire a JSON object of strings.
    Pairs,
    /// A list of records, each with fields of its own.
    Records,
    /// A list of texts, such as the values of a file's row: any text, an empty one too. On the wire a JSON array of
    /// strings (M7, task 6a).
    Texts,
}

/// One input of a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputSpec {
    pub name: String,
    pub kind: InputKind,
    pub required: bool,
    pub summary: String,
    /// The words allowed, for a choice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The fields of each record, for a list of records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<InputSpec>,
    /// A field of the business's own dictionary, not of the command (M5, task 4).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub custom: bool,
}

impl InputSpec {
    /// An input of this name and kind.
    pub fn new(name: &str, kind: InputKind, required: bool, summary: &str) -> Self {
        Self {
            name: name.to_string(),
            kind,
            required,
            summary: summary.to_string(),
            choices: Vec::new(),
            fields: Vec::new(),
            custom: false,
        }
    }

    /// The same input, with the words it may take.
    pub fn choices(mut self, words: &[&str]) -> Self {
        self.choices = words.iter().map(|word| word.to_string()).collect();
        self
    }

    /// The same input, with the fields of each of its records.
    pub fn fields(mut self, fields: Vec<InputSpec>) -> Self {
        self.fields = fields;
        self
    }
}

/// A command or a read, as the registry describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInfo {
    /// Two words joined by a dot: `journal.post`.
    pub name: String,
    pub summary: String,
    pub inputs: Vec<InputSpec>,
}

/// What the service can do: its commands, which change the record, and its reads, which do not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    /// It changes whenever a command or an input does.
    pub version: String,
    pub commands: Vec<CommandInfo>,
    #[serde(default)]
    pub reads: Vec<CommandInfo>,
}

impl Registry {
    /// The command of this name, if there is one.
    pub fn command(&self, name: &str) -> Option<&CommandInfo> {
        self.commands.iter().find(|command| command.name == name)
    }

    /// The read of this name, if there is one.
    pub fn read(&self, name: &str) -> Option<&CommandInfo> {
        self.reads.iter().find(|read| read.name == name)
    }
}
