//! Pi's RPC records (`pi --mode rpc`), as the adapter reads and writes them. Fields the chat doesn't use are left out; a
//! record or variant it doesn't know parses as `Other`. Text that streams is read in place (`Text`).
use crate::text::Text;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Record<'a> {
    Response(Response),
    AgentStart {},
    AgentSettled {
        #[serde(default)]
        aborted: bool,
    },
    MessageStart {
        #[serde(borrow)]
        message: Message<'a>,
    },
    MessageUpdate {
        #[serde(rename = "assistantMessageEvent", borrow)]
        event: AssistantEvent<'a>,
    },
    MessageEnd {
        #[serde(borrow)]
        message: Message<'a>,
    },
    ToolExecutionStart {
        #[serde(rename = "toolCallId")]
        id: String,
        #[serde(rename = "toolName")]
        name: String,
        #[serde(default)]
        args: Value,
    },
    ToolExecutionEnd {
        #[serde(rename = "toolCallId", borrow)]
        id: Text<'a>,
        #[serde(default, borrow)]
        result: ToolResult<'a>,
        #[serde(rename = "isError", default)]
        is_error: bool,
    },
    CompactionStart {},
    CompactionEnd {
        result: Option<IgnoredAny>,
        #[serde(default)]
        aborted: bool,
        #[serde(rename = "errorMessage")]
        error: Option<String>,
    },
    AutoRetryStart {
        attempt: Option<u64>,
        #[serde(rename = "maxAttempts")]
        max_attempts: Option<u64>,
        #[serde(rename = "errorMessage")]
        error: Option<String>,
    },
    AutoRetryEnd {},
    ExtensionError {
        #[serde(rename = "extensionPath")]
        extension: Option<String>,
        error: Option<String>,
    },
    ExtensionUiRequest(UiRequest),
    SessionInfoChanged {
        name: Option<String>,
    },
    ThinkingLevelChanged {
        level: String,
    },
    #[serde(other)]
    Other,
}

/// The answer to one of the host's commands, by its id.
#[derive(Debug, Deserialize)]
pub struct Response {
    pub id: Option<String>,
    pub success: bool,
    #[serde(default)]
    pub data: Value,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub model: Option<ModelInfo>,
    pub thinking_level: Option<String>,
    pub session_file: Option<String>,
    pub session_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: Option<String>,
    pub provider: String,
}

impl ModelInfo {
    /// The model as the chat names it: `provider/id`, since two providers can serve the same id.
    pub fn key(&self) -> String {
        format!("{}/{}", self.provider, self.id)
    }
}

#[derive(Debug, Deserialize)]
pub struct Models {
    #[serde(default)]
    pub models: Vec<ModelInfo>,
}

#[derive(Debug, Deserialize)]
pub struct Commands {
    #[serde(default)]
    pub commands: Vec<CommandInfo>,
}

#[derive(Debug, Deserialize)]
pub struct CommandInfo {
    pub name: String,
    pub description: Option<String>,
    pub source: CommandSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandSource {
    /// Runs at once, even during a run: it is never a message.
    Extension,
    /// Expanded into the message Pi takes.
    Skill,
    Prompt,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Levels {
    #[serde(default)]
    pub levels: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub cost: Option<f64>,
    pub context_usage: Option<ContextUsage>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextUsage {
    pub tokens: Option<u64>,
    pub context_window: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct Prompted {
    pub disposition: Disposition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Started,
    Queued,
    /// An extension command took it: no run, no echo.
    Handled,
    #[serde(other)]
    Other,
}

/// What clear_queue took out, in Pi's order.
#[derive(Debug, Deserialize)]
pub struct Cleared {
    #[serde(default)]
    pub steering: Vec<String>,
    #[serde(rename = "followUp", default)]
    pub follow_up: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "role", rename_all = "camelCase")]
pub enum Message<'a> {
    User {
        #[serde(default, borrow)]
        content: Content<'a>,
    },
    Assistant {
        #[serde(rename = "stopReason")]
        stop_reason: Option<StopReason>,
        #[serde(rename = "errorMessage")]
        error: Option<String>,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopReason {
    Error,
    Aborted,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Content<'a> {
    #[serde(borrow)]
    Text(Text<'a>),
    #[serde(borrow)]
    Blocks(Vec<Block<'a>>),
}

impl Default for Content<'_> {
    fn default() -> Self {
        Self::Blocks(Vec::new())
    }
}

impl Content<'_> {
    pub fn text(&self) -> Cow<'_, str> {
        match self {
            Self::Text(t) => Cow::Borrowed(t),
            Self::Blocks(blocks) => Cow::Owned(blocks.iter().filter_map(|b| b.text.as_deref()).collect::<Vec<_>>().join("\n")),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Block<'a> {
    #[serde(borrow)]
    pub text: Option<Text<'a>>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ToolResult<'a> {
    #[serde(default, borrow)]
    pub content: Content<'a>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AssistantEvent<'a> {
    TextDelta {
        #[serde(rename = "contentIndex")]
        index: u64,
        #[serde(borrow)]
        delta: Text<'a>,
    },
    TextEnd {
        #[serde(rename = "contentIndex")]
        index: u64,
        #[serde(borrow)]
        content: Text<'a>,
    },
    ThinkingDelta {
        #[serde(rename = "contentIndex")]
        index: u64,
        #[serde(borrow)]
        delta: Text<'a>,
    },
    ThinkingEnd {
        #[serde(rename = "contentIndex")]
        index: u64,
        #[serde(borrow)]
        content: Text<'a>,
    },
    ToolcallStart {
        id: String,
        #[serde(rename = "toolName")]
        name: String,
    },
    ToolcallEnd {
        #[serde(rename = "toolCall")]
        call: ToolCall,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

/// `get_messages`' answer. Each message stays raw: one this Pi's chat can't read is left out, not the history.
#[derive(Debug, Deserialize)]
pub struct Messages {
    pub messages: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "role", rename_all = "camelCase")]
pub enum Past {
    User {
        #[serde(default)]
        content: Value,
    },
    Assistant {
        #[serde(default)]
        content: Vec<PastBlock>,
    },
    #[serde(rename_all = "camelCase")]
    ToolResult {
        tool_call_id: String,
        #[serde(default)]
        content: Value,
        #[serde(default)]
        is_error: bool,
    },
    /// A `!command` the person ran.
    #[serde(rename_all = "camelCase")]
    BashExecution {
        command: String,
        #[serde(default)]
        output: String,
        exit_code: Option<i64>,
        #[serde(default)]
        cancelled: bool,
    },
    CompactionSummary {},
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PastBlock {
    Text { text: String },
    Thinking { thinking: String },
    ToolCall(ToolCall),
    #[serde(other)]
    Other,
}

/// A message as the person typed it: Pi keeps each leading `/skill:name` expanded to the skill's block.
pub fn typed(text: &str) -> String {
    let mut skills = Vec::new();
    let mut rest = text;
    while let Some(name) = rest.strip_prefix("<skill name=\"").and_then(|r| r.split_once('"')).map(|(name, _)| name)
        && let Some((_, after)) = rest.split_once("</skill>")
    {
        skills.push(format!("/skill:{name}"));
        rest = after.trim_start();
    }
    if skills.is_empty() {
        return text.to_owned();
    }
    if !rest.is_empty() {
        skills.push(rest.to_owned());
    }
    skills.join(" ")
}

/// A message's text: a string, or its text blocks.
pub fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// An extension's request: a dialog that waits for an answer, or a note that doesn't. Read in two steps, so one whose
/// fields the chat can't read still gets an answer by its id.
#[derive(Debug, Deserialize)]
pub struct UiRequest {
    pub id: String,
    #[serde(flatten)]
    pub call: serde_json::Map<String, Value>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "method", rename_all = "camelCase")]
pub enum UiCall {
    Select {
        title: String,
        #[serde(default)]
        options: Vec<String>,
        /// Milliseconds after which Pi stops waiting.
        timeout: Option<f64>,
    },
    Confirm {
        title: String,
        message: Option<String>,
        timeout: Option<f64>,
    },
    Input {
        title: String,
        placeholder: Option<String>,
        timeout: Option<f64>,
    },
    Editor {
        title: String,
        prefill: Option<String>,
    },
    Notify {
        message: String,
        #[serde(rename = "notifyType")]
        level: Option<NotifyLevel>,
    },
    /// The terminal UI's own furniture: the chat has none of it.
    SetTitle {},
    SetStatus {},
    SetWidget {},
    #[serde(rename = "set_editor_text")]
    SetEditorText {},
    /// A method this Pi has and the chat doesn't know: it may wait for an answer.
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotifyLevel {
    Info,
    Warning,
    Error,
}

/// A command the host writes to Pi, borrowing what it sends.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Out<'a> {
    Prompt {
        id: &'a str,
        message: &'a str,
        /// Always set: Pi ignores it when idle, and refuses a prompt without it while it works.
        #[serde(rename = "streamingBehavior")]
        streaming: Streaming,
    },
    Abort {
        id: &'a str,
    },
    ClearQueue {
        id: &'a str,
    },
    GetState {
        id: &'a str,
    },
    GetCommands {
        id: &'a str,
    },
    GetAvailableModels {
        id: &'a str,
    },
    GetAvailableThinkingLevels {
        id: &'a str,
    },
    GetSessionStats {
        id: &'a str,
    },
    GetMessages {
        id: &'a str,
    },
    SetModel {
        id: &'a str,
        provider: &'a str,
        #[serde(rename = "modelId")]
        model: &'a str,
    },
    SetThinkingLevel {
        id: &'a str,
        level: &'a str,
    },
    ExtensionUiResponse {
        id: &'a str,
        #[serde(flatten)]
        reply: UiReply<'a>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Streaming {
    Steer,
    FollowUp,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum UiReply<'a> {
    Value { value: &'a str },
    Confirmed { confirmed: bool },
    Cancelled { cancelled: bool },
}
