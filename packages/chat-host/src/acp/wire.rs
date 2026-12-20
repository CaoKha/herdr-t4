//! ACP records (`<agent> acp`: JSON-RPC 2.0 on stdio), as the adapter reads and writes them. Fields the chat doesn't
//! use are left out; an update or a content block it doesn't know parses as `Other`.
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub use crate::jsonrpc::{Envelope, INVALID_PARAMS, METHOD_NOT_FOUND, RequestId, RpcError};

const JSONRPC: &str = "2.0";
const PROTOCOL_VERSION: u32 = 1;

// ---------------------------------------------------------------- what the host writes

#[derive(Debug, Serialize)]
pub struct Request<'a> {
    jsonrpc: &'static str,
    id: u64,
    #[serde(flatten)]
    call: Call<'a>,
}

impl<'a> Request<'a> {
    pub fn new(id: u64, call: Call<'a>) -> Self {
        Self { jsonrpc: JSONRPC, id, call }
    }
}

/// A request without an id: the agent doesn't answer it.
#[derive(Debug, Serialize)]
pub struct Notify<'a> {
    jsonrpc: &'static str,
    #[serde(flatten)]
    call: Call<'a>,
}

impl<'a> Notify<'a> {
    pub fn new(call: Call<'a>) -> Self {
        Self { jsonrpc: JSONRPC, call }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "method", content = "params")]
pub enum Call<'a> {
    #[serde(rename = "initialize")]
    Initialize(Initialize),
    #[serde(rename = "session/new", rename_all = "camelCase")]
    New { cwd: &'a Path, mcp_servers: [(); 0] },
    #[serde(rename = "session/load", rename_all = "camelCase")]
    Load { session_id: &'a str, cwd: &'a Path, mcp_servers: [(); 0] },
    #[serde(rename = "session/prompt", rename_all = "camelCase")]
    Prompt { session_id: &'a str, prompt: [Block<'a>; 1] },
    #[serde(rename = "session/cancel", rename_all = "camelCase")]
    Cancel { session_id: &'a str },
    #[serde(rename = "session/set_config_option", rename_all = "camelCase")]
    SetOption { session_id: &'a str, config_id: &'a str, value: &'a str },
    #[serde(rename = "session/set_model", rename_all = "camelCase")]
    SetModel { session_id: &'a str, model_id: &'a str },
    #[serde(rename = "session/set_mode", rename_all = "camelCase")]
    SetMode { session_id: &'a str, mode_id: &'a str },
}

/// The chat reads no files and runs no terminals for the agent: it does both itself.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Initialize {
    protocol_version: u32,
    client_capabilities: ClientCapabilities,
    client_info: ClientInfo,
}

impl Initialize {
    pub fn new(version: &'static str) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            client_capabilities: ClientCapabilities { fs: Fs { read_text_file: false, write_text_file: false }, terminal: false },
            client_info: ClientInfo { name: "herdr-t4-chat", title: "Herdr T4 chat", version },
        }
    }
}

#[derive(Debug, Serialize)]
struct ClientCapabilities {
    fs: Fs,
    terminal: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Fs {
    read_text_file: bool,
    write_text_file: bool,
}

#[derive(Debug, Serialize)]
struct ClientInfo {
    name: &'static str,
    title: &'static str,
    version: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block<'a> {
    Text { text: &'a str },
}

#[derive(Debug, Serialize)]
pub struct Reply<'a, T> {
    jsonrpc: &'static str,
    id: &'a RequestId,
    result: T,
}

impl<'a, T> Reply<'a, T> {
    pub fn new(id: &'a RequestId, result: T) -> Self {
        Self { jsonrpc: JSONRPC, id, result }
    }
}

#[derive(Debug, Serialize)]
pub struct Refusal<'a> {
    jsonrpc: &'static str,
    id: &'a RequestId,
    error: RefusalError,
}

impl<'a> Refusal<'a> {
    pub fn new(id: &'a RequestId, code: i64, message: &'static str) -> Self {
        Self { jsonrpc: JSONRPC, id, error: RefusalError { code, message } }
    }
}

#[derive(Debug, Serialize)]
struct RefusalError {
    code: i64,
    message: &'static str,
}

/// The answer to a permission request.
#[derive(Debug, Serialize)]
pub struct Permitted<'a> {
    pub outcome: Outcome<'a>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome<'a> {
    Selected {
        #[serde(rename = "optionId")]
        option_id: &'a str,
    },
    /// The turn was cancelled: ACP's answer to every request it left open.
    Cancelled,
}

// ---------------------------------------------------------------- what the agent writes

/// What session/new and session/load answer: the session's settings, in either of ACP's two forms.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    /// session/load may leave it out: it's the one asked for.
    pub session_id: Option<String>,
    pub config_options: Option<Vec<ConfigOption>>,
    pub models: Option<Models>,
    pub modes: Option<Modes>,
}

/// A setting the agent offers: its category says what it is (`model`, `mode`, `thought_level`); its id is the agent's own.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigOption {
    pub id: String,
    pub category: Option<String>,
    /// A select's value; another kind of option has another.
    #[serde(default)]
    pub current_value: Value,
    #[serde(default)]
    pub options: Vec<Entry>,
}

/// A select's value, or a group of them.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Entry {
    Value(Choice),
    Group { options: Vec<Choice> },
    Other(IgnoredAny),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Choice {
    pub value: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Models {
    #[serde(default)]
    pub available_models: Vec<ModelInfo>,
    pub current_model_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub model_id: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Modes {
    #[serde(default)]
    pub available_modes: Vec<ModeInfo>,
    pub current_mode_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModeInfo {
    pub id: String,
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompted {
    pub stop_reason: StopReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    EndTurn,
    MaxTokens,
    MaxTurnRequests,
    Refusal,
    Cancelled,
    #[serde(other)]
    Other,
}

/// What session/set_config_option answers: every option, as they now are.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Configured {
    pub config_options: Option<Vec<ConfigOption>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEvent {
    pub session_id: String,
    pub update: Update,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "sessionUpdate", rename_all = "snake_case")]
pub enum Update {
    #[serde(rename = "agent_message_chunk")]
    Message { content: Content },
    #[serde(rename = "agent_thought_chunk")]
    Thought { content: Content },
    ToolCall(ToolUpdate),
    #[serde(rename = "tool_call_update")]
    ToolChange(ToolUpdate),
    #[serde(rename = "usage_update")]
    Usage { used: Option<u64>, size: Option<u64>, cost: Option<Cost> },
    #[serde(rename = "config_option_update", rename_all = "camelCase")]
    Options { config_options: Vec<ConfigOption> },
    #[serde(rename = "current_mode_update", rename_all = "camelCase")]
    Mode { current_mode_id: String },
    #[serde(rename = "session_info_update")]
    Info { title: Option<String> },
    #[serde(rename = "available_commands_update", rename_all = "camelCase")]
    Commands { available_commands: Vec<AvailableCommand> },
    /// The person's own message, which only a load's replay says.
    #[serde(rename = "user_message_chunk")]
    User { content: Content },
    /// Plans, commands…
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct AvailableCommand {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content {
    Text { text: String },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Cost {
    pub amount: f64,
    pub currency: String,
}

/// A tool call, or what changed in it: a later update carries only what it changes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolUpdate {
    pub tool_call_id: String,
    pub title: Option<String>,
    pub kind: Option<String>,
    pub status: Option<ToolStatus>,
    /// omp's and Antigravity's own name for the tool.
    pub name: Option<String>,
    pub raw_input: Option<Value>,
    /// Antigravity's input.
    pub args: Option<Value>,
    pub raw_output: Option<Value>,
    pub content: Option<Vec<ToolContent>>,
    pub locations: Option<Vec<Location>>,
    #[serde(rename = "_meta")]
    pub meta: Option<Value>,
}

impl ToolUpdate {
    /// The call as it now is, `newer` over what was known.
    pub fn merge(&mut self, newer: Self) {
        fn over<T>(old: &mut Option<T>, new: Option<T>) {
            if new.is_some() {
                *old = new;
            }
        }
        over(&mut self.title, newer.title);
        over(&mut self.kind, newer.kind);
        over(&mut self.status, newer.status);
        over(&mut self.name, newer.name);
        over(&mut self.raw_input, newer.raw_input);
        over(&mut self.args, newer.args);
        over(&mut self.raw_output, newer.raw_output);
        over(&mut self.content, newer.content);
        over(&mut self.locations, newer.locations);
        over(&mut self.meta, newer.meta);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToolContent {
    Content { content: Content },
    /// Antigravity's text, outside a content block.
    Text { text: String },
    #[serde(rename_all = "camelCase")]
    Diff { path: String, old_text: Option<String>, new_text: String },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Location {
    pub path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequest {
    pub session_id: String,
    pub tool_call: ToolUpdate,
    #[serde(default)]
    pub options: Vec<PermissionOption>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionOption {
    pub option_id: String,
    pub name: String,
    pub kind: PermissionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionKind {
    AllowOnce,
    AllowAlways,
    RejectOnce,
    RejectAlways,
    #[serde(other)]
    Other,
}
