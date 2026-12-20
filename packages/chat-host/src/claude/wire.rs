//! Claude Code's stream-json records, as the adapter reads and writes them. Fields the chat doesn't use are left out; a
//! record or variant it doesn't know parses as `Other`. Text that streams is read in place (`Text`).
use crate::text::Text;
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Record<'a> {
    /// `request` stays raw: one the adapter can't read still gets an answer, or Claude waits for ever.
    ControlRequest {
        request_id: String,
        request: Value,
    },
    ControlCancelRequest {
        request_id: String,
    },
    ControlResponse {
        response: Response,
    },
    StreamEvent {
        #[serde(borrow)]
        event: StreamEvent<'a>,
        #[serde(borrow)]
        api_message_id: Text<'a>,
        #[serde(borrow)]
        parent_tool_use_id: Option<Text<'a>>,
    },
    Assistant {
        #[serde(borrow)]
        message: AssistantMessage<'a>,
        #[serde(borrow)]
        parent_tool_use_id: Option<Text<'a>>,
        error: Option<String>,
    },
    User {
        #[serde(default, borrow)]
        message: UserMessage<'a>,
        #[serde(rename = "isReplay", default)]
        is_replay: bool,
        uuid: Option<Uuid>,
    },
    System(System),
    /// `/clear`: a new session, already saved.
    ConversationReset {},
    CommandLifecycle {
        command_uuid: Uuid,
        state: Lifecycle,
    },
    #[serde(rename = "result")]
    Outcome(Outcome),
    RateLimitEvent {
        rate_limit_info: RateLimit,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "subtype", rename_all = "snake_case")]
pub enum Request {
    CanUseTool(ToolRequest),
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct ToolRequest {
    pub tool_name: String,
    pub input: Value,
    pub tool_use_id: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub permission_suggestions: Vec<Suggestion>,
    #[serde(default)]
    pub suppress_always_allow_rule: bool,
}

/// A permission change Claude suggests, kept whole to send back as "Always allow".
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Suggestion {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Suggestion {
    /// Rules and folders: what "Always allow" keeps.
    pub fn is_always(&self) -> bool {
        matches!(self.kind.as_str(), "addRules" | "addDirectories")
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "subtype", rename_all = "snake_case")]
pub enum Response {
    Success {
        request_id: String,
        #[serde(default)]
        response: Value,
    },
    Error {
        request_id: String,
        error: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
pub struct Initialized {
    #[serde(default)]
    pub models: Vec<ModelInfo>,
    /// Its slash commands and skills.
    #[serde(default)]
    pub commands: Vec<CommandInfo>,
    pub current_permission_mode: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CommandInfo {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModelInfo {
    pub value: String,
    #[serde(rename = "displayName")]
    pub display_name: Option<String>,
    /// The model the value stands for, as `init` names it.
    #[serde(rename = "resolvedModel")]
    pub resolved_model: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Cancelled {
    pub cancelled: bool,
}

/// The modes the chat offers. Claude may report others (`bypassPermissions`), which show by their id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionMode {
    Default,
    AcceptEdits,
    Plan,
    /// Claude decides per tool call.
    Auto,
}

impl PermissionMode {
    pub const ALL: [Self; 4] = [Self::Default, Self::AcceptEdits, Self::Plan, Self::Auto];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::AcceptEdits => "acceptEdits",
            Self::Plan => "plan",
            Self::Auto => "auto",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Ask before edits",
            Self::AcceptEdits => "Accept edits",
            Self::Plan => "Plan",
            Self::Auto => "Auto",
        }
    }
}

#[derive(Debug)]
pub struct UnknownMode;

impl FromStr for PermissionMode {
    type Err = UnknownMode;

    fn from_str(s: &str) -> Result<Self, UnknownMode> {
        Self::ALL.into_iter().find(|m| m.id() == s).ok_or(UnknownMode)
    }
}

impl Serialize for PermissionMode {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent<'a> {
    MessageStart {
        message: StreamMessage,
    },
    ContentBlockStart {
        index: u64,
        content_block: BlockStart,
    },
    ContentBlockDelta {
        index: u64,
        #[serde(borrow)]
        delta: Delta<'a>,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct StreamMessage {
    #[serde(default)]
    pub usage: ApiUsage,
}

#[derive(Debug, Default, Deserialize)]
pub struct ApiUsage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub cache_read_input_tokens: u64,
    #[serde(default)]
    pub cache_creation_input_tokens: u64,
}

impl ApiUsage {
    /// What the context holds: the prompt, cached or not.
    pub fn context(&self) -> u64 {
        self.input_tokens + self.cache_read_input_tokens + self.cache_creation_input_tokens
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlockStart {
    Text,
    Thinking,
    ToolUse { id: String, name: String },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Delta<'a> {
    #[serde(rename = "text_delta")]
    Text {
        #[serde(borrow)]
        text: Text<'a>,
    },
    #[serde(rename = "thinking_delta")]
    Thinking {
        #[serde(borrow)]
        thinking: Text<'a>,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct AssistantMessage<'a> {
    #[serde(borrow)]
    pub id: Text<'a>,
    #[serde(default, borrow)]
    pub content: Vec<Content<'a>>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content<'a> {
    Text {
        #[serde(borrow)]
        text: Text<'a>,
    },
    Thinking {
        #[serde(borrow)]
        thinking: Text<'a>,
    },
    ToolUse {
        id: String,
        name: String,
        #[serde(default)]
        input: Value,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Default, Deserialize)]
pub struct UserMessage<'a> {
    #[serde(default, borrow)]
    pub content: UserContent<'a>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum UserContent<'a> {
    /// The person's own text: the host already has it. Only a string matches, so a tool result's array doesn't.
    #[serde(borrow)]
    Text(#[expect(dead_code, reason = "read only to tell it from a tool result")] Text<'a>),
    #[serde(borrow)]
    Blocks(Vec<UserBlock<'a>>),
}

impl Default for UserContent<'_> {
    fn default() -> Self {
        Self::Blocks(Vec::new())
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UserBlock<'a> {
    ToolResult {
        #[serde(borrow)]
        tool_use_id: Text<'a>,
        #[serde(default, borrow)]
        content: ToolOutput<'a>,
        #[serde(default)]
        is_error: bool,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ToolOutput<'a> {
    #[serde(borrow)]
    Text(Text<'a>),
    #[serde(borrow)]
    Parts(Vec<Part<'a>>),
}

impl Default for ToolOutput<'_> {
    fn default() -> Self {
        Self::Parts(Vec::new())
    }
}

impl ToolOutput<'_> {
    pub fn text(&self) -> Cow<'_, str> {
        match self {
            Self::Text(t) => Cow::Borrowed(t),
            Self::Parts(parts) => Cow::Owned(parts.iter().filter_map(|p| p.text.as_deref()).collect::<Vec<_>>().join("\n")),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Part<'a> {
    #[serde(borrow)]
    pub text: Option<Text<'a>>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "subtype", rename_all = "snake_case")]
pub enum System {
    Init {
        session_id: Option<String>,
        model: Option<String>,
        #[serde(rename = "permissionMode")]
        permission_mode: Option<String>,
    },
    SessionStateChanged {
        state: SessionState,
    },
    Status {
        status: Option<Status>,
        compact_result: Option<CompactResult>,
        compact_error: Option<String>,
        #[serde(rename = "permissionMode")]
        permission_mode: Option<String>,
    },
    CompactBoundary,
    ApiRetry {
        attempt: Option<u64>,
        max_retries: Option<u64>,
        error: Option<String>,
        error_status: Option<u64>,
    },
    SessionTitleChanged {
        title: Option<String>,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Compacting,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompactResult {
    Success,
    #[serde(other)]
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    Idle,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    Cancelled,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Outcome {
    #[serde(default)]
    pub is_error: bool,
    pub result: Option<String>,
    #[serde(default)]
    pub errors: Vec<String>,
    pub total_cost_usd: Option<f64>,
    #[serde(rename = "modelUsage", default)]
    pub model_usage: HashMap<String, ModelUsage>,
}

#[derive(Debug, Deserialize)]
pub struct ModelUsage {
    #[serde(rename = "contextWindow")]
    pub context_window: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct RateLimit {
    pub status: Option<LimitStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitStatus {
    Rejected,
    #[serde(other)]
    Other,
}

/// A record the host writes to Claude, borrowing what it sends.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Out<'a> {
    User {
        message: OutMessage<'a>,
        /// Always null: the message is the person's, not a sub-agent's.
        parent_tool_use_id: (),
        uuid: Uuid,
        priority: Priority,
    },
    ControlRequest {
        request_id: &'a str,
        request: OutRequest<'a>,
    },
    ControlResponse {
        response: OutResponse<'a>,
    },
}

#[derive(Debug, Serialize)]
pub struct OutMessage<'a> {
    pub role: &'static str,
    pub content: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    /// At the next point the run can take it.
    Next,
    /// Once the run ends.
    Later,
}

#[derive(Debug, Serialize)]
#[serde(tag = "subtype", rename_all = "snake_case")]
pub enum OutRequest<'a> {
    Initialize,
    Interrupt { cancel_queued: bool },
    SetModel { model: &'a str },
    SetPermissionMode { mode: PermissionMode },
    CancelAsyncMessage { message_uuid: Uuid },
}

#[derive(Debug, Serialize)]
#[serde(tag = "subtype", rename_all = "snake_case")]
pub enum OutResponse<'a> {
    Success { request_id: &'a str, response: Decision<'a> },
    Error { request_id: &'a str, error: &'a str },
}

/// The answer to a can_use_tool request.
#[derive(Debug, Serialize)]
#[serde(tag = "behavior", rename_all = "snake_case")]
pub enum Decision<'a> {
    Allow {
        #[serde(rename = "updatedInput")]
        updated_input: Input<'a>,
        #[serde(rename = "toolUseID", skip_serializing_if = "Option::is_none")]
        tool_use_id: Option<&'a str>,
        #[serde(rename = "updatedPermissions", skip_serializing_if = "<[_]>::is_empty")]
        updated_permissions: &'a [PermissionUpdate],
    },
    Deny {
        message: Cow<'a, str>,
        #[serde(rename = "toolUseID", skip_serializing_if = "Option::is_none")]
        tool_use_id: Option<&'a str>,
    },
}

/// The tool's input as Claude gets it back.
#[derive(Debug)]
pub enum Input<'a> {
    Same(&'a Value),
    /// AskUserQuestion's, with the person's answer to each question, by its text.
    Answered { input: &'a Map<String, Value>, answers: BTreeMap<&'a str, String> },
}

impl Serialize for Input<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Same(input) => input.serialize(s),
            Self::Answered { input, answers } => {
                let mut map = s.serialize_map(None)?;
                for (k, v) in input.iter().filter(|(k, _)| *k != "answers") {
                    map.serialize_entry(k, v)?;
                }
                map.serialize_entry("answers", answers)?;
                map.end()
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum PermissionUpdate {
    Suggested(Suggestion),
    SetMode(SetMode),
}

/// Leaves plan mode for `mode` for the rest of the session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetMode {
    #[serde(rename = "type")]
    kind: &'static str,
    mode: PermissionMode,
    destination: &'static str,
}

impl SetMode {
    pub const fn session(mode: PermissionMode) -> Self {
        Self { kind: "setMode", mode, destination: "session" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn streamed_text_is_read_in_place_unless_it_had_escapes() {
        let delta = |text: &str| json!({ "type": "stream_event", "api_message_id": "m1", "event": { "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": text } } }).to_string();
        for (line, borrowed, want) in [(delta("plain"), true, "plain"), (delta("a \"quote\""), false, "a \"quote\"")] {
            let Record::StreamEvent { event: StreamEvent::ContentBlockDelta { delta: Delta::Text { text }, .. }, .. } = serde_json::from_str(&line).expect("a record") else {
                panic!("a text delta")
            };
            assert_eq!((matches!(text.0, Cow::Borrowed(_)), &*text), (borrowed, want));
        }
    }
}
