//! JSON-RPC 2.0 as the agents speak it on stdio: what the host reads, whatever the agent's own methods.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What an agent answers a request it can't take with (Codex: a steer once the turn has ended).
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// A request's id: an agent numbers or names its own, and answers ours with the number we gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    Number(i64),
    Text(String),
}

/// One line from the agent: a request (`id` and `method`), a notification (`method`) or an answer to ours (`id`).
#[derive(Debug, Deserialize)]
pub struct Envelope {
    pub id: Option<RequestId>,
    pub method: Option<String>,
    #[serde(default)]
    pub params: Value,
    #[serde(default)]
    pub result: Value,
    pub error: Option<RpcError>,
}

#[derive(Debug, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}
