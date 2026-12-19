//! Codex's app-server records (`codex app-server`: JSON-RPC 2.0 on stdio, without the `jsonrpc` field), as the
//! adapter reads and writes them. Fields the chat doesn't use are left out; an item it doesn't know parses as `Other`.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;

pub use crate::jsonrpc::{Envelope, INVALID_REQUEST, METHOD_NOT_FOUND, RequestId, RpcError};

// ---------------------------------------------------------------- what the host writes

#[derive(Debug, Serialize)]
pub struct Request<'a> {
    pub id: u64,
    #[serde(flatten)]
    pub call: Call<'a>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "method", content = "params")]
pub enum Call<'a> {
    #[serde(rename = "initialize")]
    Initialize { #[serde(rename = "clientInfo")] client_info: ClientInfo, capabilities: Capabilities },
    #[serde(rename = "thread/start")]
    ThreadStart { cwd: &'a Path },
    #[serde(rename = "thread/resume", rename_all = "camelCase")]
    ThreadResume { thread_id: &'a str, exclude_turns: bool, cwd: &'a Path },
    #[serde(rename = "thread/turns/list", rename_all = "camelCase")]
    TurnsList { thread_id: &'a str, limit: u32, sort_direction: &'static str, items_view: &'static str },
    #[serde(rename = "model/list")]
    ModelList {},
    #[serde(rename = "skills/list")]
    SkillsList { cwds: [&'a Path; 1] },
    #[serde(rename = "turn/start", rename_all = "camelCase")]
    TurnStart {
        thread_id: &'a str,
        input: Vec<Input<'a>>,
        client_user_message_id: String,
        /// Thinking shows only summed up; once set, it sticks.
        #[serde(skip_serializing_if = "Option::is_none")]
        summary: Option<&'static str>,
    },
    #[serde(rename = "turn/steer", rename_all = "camelCase")]
    TurnSteer { thread_id: &'a str, expected_turn_id: &'a str, input: Vec<Input<'a>>, client_user_message_id: String },
    #[serde(rename = "turn/interrupt", rename_all = "camelCase")]
    TurnInterrupt { thread_id: &'a str, turn_id: &'a str },
    #[serde(rename = "thread/settings/update", rename_all = "camelCase")]
    SettingsUpdate {
        thread_id: &'a str,
        #[serde(flatten)]
        patch: Patch,
    },
}

#[derive(Debug, Serialize)]
pub struct ClientInfo {
    pub name: &'static str,
    pub title: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub experimental_api: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Input<'a> {
    Text { text: Cow<'a, str>, text_elements: [(); 0] },
    /// A skill the message names as `$name`.
    Skill { name: &'a str, path: &'a str },
}

/// A change to the thread's settings, as the next turns take them.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_policy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approvals_reviewer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sandbox_policy: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collaboration_mode: Option<Collaboration>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Collaboration {
    pub mode: &'static str,
    pub settings: CollaborationSettings,
}

/// A mode sets its model and effort; null instructions are the mode's own.
#[derive(Debug, Clone, Serialize)]
pub struct CollaborationSettings {
    pub model: String,
    pub reasoning_effort: Option<String>,
    pub developer_instructions: (),
}

#[derive(Debug, Serialize)]
pub struct Notify {
    pub method: &'static str,
}

/// The answer to one of Codex's requests.
#[derive(Debug, Serialize)]
pub struct Reply<'a, T: Serialize> {
    pub id: &'a RequestId,
    pub result: T,
}

#[derive(Debug, Serialize)]
pub struct Refusal<'a> {
    pub id: &'a RequestId,
    pub error: RefusalError<'a>,
}

#[derive(Debug, Serialize)]
pub struct RefusalError<'a> {
    pub code: i64,
    pub message: &'a str,
}

#[derive(Debug, Serialize)]
pub struct Decided<'a> {
    pub decision: &'a Value,
}

#[derive(Debug, Serialize)]
pub struct Granted<'a> {
    pub permissions: &'a Value,
    pub scope: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Answered<'a> {
    pub answers: BTreeMap<&'a str, Answers<'a>>,
}

#[derive(Debug, Serialize)]
pub struct Answers<'a> {
    pub answers: Vec<&'a str>,
}

// ---------------------------------------------------------------- answers to ours

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub thread: Thread,
    #[serde(flatten)]
    pub settings: Settings,
    /// thread/start and thread/resume name it `sandbox`; thread/settings/updated, `sandboxPolicy`.
    pub sandbox: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct Thread {
    pub id: String,
    pub name: Option<String>,
}

/// A page of a thread's turns. Items stay raw: one this Codex can't read is left out, not the page.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turns {
    pub data: Vec<PastTurn>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PastTurn {
    #[serde(default)]
    pub items: Vec<Value>,
}

#[derive(Debug, Deserialize)]
pub struct Started {
    pub turn: Turn,
}

#[derive(Debug, Deserialize)]
pub struct Skills {
    #[serde(default)]
    pub data: Vec<SkillsEntry>,
}

#[derive(Debug, Deserialize)]
pub struct SkillsEntry {
    #[serde(default)]
    pub skills: Vec<Skill>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    pub name: String,
    pub path: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub description: Option<String>,
    pub short_description: Option<String>,
    pub interface: Option<SkillInterface>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillInterface {
    pub short_description: Option<String>,
}

impl Skill {
    /// Its short description, else its description.
    pub fn summary(&self) -> Option<String> {
        [self.interface.as_ref().and_then(|i| i.short_description.as_ref()), self.short_description.as_ref(), self.description.as_ref()]
            .into_iter()
            .flatten()
            .find(|d| !d.is_empty())
            .cloned()
    }
}

#[derive(Debug, Deserialize)]
pub struct Models {
    #[serde(default)]
    pub data: Vec<ModelEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelEntry {
    pub id: String,
    pub model: Option<String>,
    pub display_name: Option<String>,
    #[serde(default)]
    pub hidden: bool,
}

// ---------------------------------------------------------------- notifications

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnEvent {
    pub thread_id: String,
    pub turn: Turn,
}

#[derive(Debug, Deserialize)]
pub struct Turn {
    pub id: String,
    pub status: Option<TurnStatus>,
    pub error: Option<Message>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TurnStatus {
    Completed,
    Interrupted,
    Failed,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    pub message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemEvent {
    pub thread_id: String,
    pub item: Item,
}

/// A streamed piece of an item's text, or (`delta` empty) a new part of a reasoning summary.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Delta {
    pub thread_id: String,
    pub item_id: String,
    #[serde(default)]
    pub delta: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageEvent {
    pub thread_id: String,
    pub token_usage: TokenUsage,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub last: Tokens,
    pub model_context_window: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub total_tokens: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NameEvent {
    pub thread_id: String,
    pub thread_name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsEvent {
    pub thread_id: String,
    pub thread_settings: Settings,
}

/// The settings a mode is read from. An approval policy that isn't a name is the person's own (granular) one.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub model: Option<String>,
    pub approval_policy: Option<Value>,
    pub approvals_reviewer: Option<String>,
    pub sandbox_policy: Option<Value>,
    pub collaboration_mode: Option<Mode>,
    /// thread/start and thread/resume name it `reasoningEffort`.
    #[serde(alias = "reasoningEffort")]
    pub effort: Option<String>,
    pub summary: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct Mode {
    pub mode: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    pub request_id: RequestId,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorEvent {
    pub thread_id: Option<String>,
    pub error: ErrorInfo,
    #[serde(default)]
    pub will_retry: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorInfo {
    pub message: String,
    pub additional_details: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WarningEvent {
    pub thread_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rerouted {
    pub thread_id: String,
    pub from_model: String,
    pub to_model: String,
}

// ---------------------------------------------------------------- Codex's requests

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandApproval {
    pub item_id: String,
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub reason: Option<String>,
    pub available_decisions: Option<Vec<Value>>,
    pub network_approval_context: Option<Network>,
}

#[derive(Debug, Deserialize)]
pub struct Network {
    pub host: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileApproval {
    pub item_id: String,
    pub reason: Option<String>,
    pub grant_root: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PermissionsApproval {
    pub reason: Option<String>,
    #[serde(default)]
    pub permissions: Value,
}

#[derive(Debug, Deserialize)]
pub struct UserInput {
    #[serde(default)]
    pub questions: Vec<QuestionIn>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionIn {
    pub id: String,
    pub header: Option<String>,
    pub question: String,
    #[serde(default)]
    pub is_other: bool,
    #[serde(default)]
    pub options: Option<Vec<OptionIn>>,
}

#[derive(Debug, Deserialize)]
pub struct OptionIn {
    pub label: String,
    pub description: Option<String>,
}

// ---------------------------------------------------------------- items

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Item {
    #[serde(rename_all = "camelCase")]
    UserMessage { id: String, client_id: Option<String>, #[serde(default)] content: Vec<UserContent> },
    AgentMessage { id: String, #[serde(default)] text: String },
    Reasoning { id: String, #[serde(default)] summary: Vec<String>, #[serde(default)] content: Vec<String> },
    Plan { id: String, #[serde(default)] text: String },
    ContextCompaction { id: String },
    CommandExecution(Command),
    FileChange(FileChange),
    McpToolCall(McpCall),
    DynamicToolCall(DynamicCall),
    WebSearch(WebSearch),
    ImageView(ImageView),
    CollabAgentToolCall(AgentCall),
    #[serde(other)]
    Other,
}

impl Item {
    /// Codex's id for it, which its deltas, approvals and completion name.
    pub fn id(&self) -> Option<&str> {
        Some(match self {
            Self::UserMessage { id, .. } | Self::AgentMessage { id, .. } | Self::Reasoning { id, .. } | Self::Plan { id, .. } | Self::ContextCompaction { id } => id,
            Self::CommandExecution(Command { id, .. })
            | Self::FileChange(FileChange { id, .. })
            | Self::McpToolCall(McpCall { id, .. })
            | Self::DynamicToolCall(DynamicCall { id, .. })
            | Self::WebSearch(WebSearch { id, .. })
            | Self::ImageView(ImageView { id, .. })
            | Self::CollabAgentToolCall(AgentCall { id, .. }) => id,
            Self::Other => return None,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum UserContent {
    Text { text: String },
    /// A skill the message names as `$name`.
    Skill { name: String },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    InProgress,
    Completed,
    Failed,
    Declined,
    Interrupted,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub id: String,
    pub command: String,
    pub cwd: Option<String>,
    pub status: Option<Status>,
    pub aggregated_output: Option<String>,
    pub exit_code: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct FileChange {
    pub id: String,
    #[serde(default)]
    pub changes: Vec<Value>,
    pub status: Option<Status>,
}

#[derive(Debug, Deserialize)]
pub struct McpCall {
    pub id: String,
    pub server: String,
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
    pub result: Option<McpResult>,
    pub error: Option<Message>,
    pub status: Option<Status>,
}

#[derive(Debug, Deserialize)]
pub struct McpResult {
    #[serde(default)]
    pub content: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicCall {
    pub id: String,
    pub tool: String,
    #[serde(default)]
    pub arguments: Value,
    #[serde(default)]
    pub content_items: Vec<Value>,
    pub success: Option<bool>,
    pub status: Option<Status>,
}

#[derive(Debug, Deserialize)]
pub struct WebSearch {
    pub id: String,
    #[serde(default)]
    pub query: String,
    pub status: Option<Status>,
}

#[derive(Debug, Deserialize)]
pub struct ImageView {
    pub id: String,
    pub path: String,
    pub status: Option<Status>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCall {
    pub id: String,
    pub tool: String,
    pub prompt: Option<String>,
    #[serde(default)]
    pub receiver_thread_ids: Vec<String>,
    #[serde(default)]
    pub agents_states: BTreeMap<String, AgentStatus>,
    pub status: Option<Status>,
}

#[derive(Debug, Deserialize)]
pub struct AgentStatus {
    pub status: Option<String>,
    pub message: Option<String>,
}
