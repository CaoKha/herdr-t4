//! A Codex tool item as the chat names it: a one-line title and the files it changes, and once it ended, whether it
//! went well and what it printed.
use super::wire::{AgentCall, Command, Item, Status};
use crate::timeline::{Call, Known};
use serde_json::{Value, json};
use std::borrow::Cow;

const SHELLS: [&str; 4] = ["sh", "bash", "zsh", "fish"];

/// The script a `<shell> -lc '<script>'` command runs, which Codex wraps every command in; any other command as it is.
pub fn unwrap_shell(command: &str) -> Cow<'_, str> {
    let Some((shell, rest)) = command.split_once(' ') else { return command.into() };
    if !SHELLS.contains(&shell.rsplit('/').next().unwrap_or(shell)) {
        return command.into();
    }
    let Some(script) = rest.strip_prefix("-lc ").or_else(|| rest.strip_prefix("-c ")).map(str::trim_end) else { return command.into() };
    if let Some(inner) = script.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return inner.replace(r"'\''", "'").into();
    }
    script.strip_prefix('"').and_then(|s| s.strip_suffix('"')).map_or(command.into(), Cow::Borrowed)
}

fn first_line(text: &str) -> Option<String> {
    text.lines().find(|l| !l.trim().is_empty()).map(str::to_owned)
}

fn agent_title(call: &AgentCall) -> String {
    match (call.tool.as_str(), call.prompt.as_deref().and_then(first_line)) {
        ("spawnAgent", Some(prompt)) => prompt,
        ("spawnAgent", None) => "Start an agent".to_owned(),
        ("wait", _) => "Wait for agents".to_owned(),
        ("sendInput", _) => "Message an agent".to_owned(),
        ("closeAgent", _) => "Close an agent".to_owned(),
        (other, _) => other.to_owned(),
    }
}

/// The item's call, or None when it isn't a tool.
pub fn call(item: &Item) -> Option<Call> {
    let known = |name: &str, title: Option<String>, paths: Vec<String>, edits: bool, input: Value| {
        Call::Known(Known { name: name.to_owned(), title, paths, edits, input })
    };
    Some(match item {
        Item::CommandExecution(Command { command, cwd, .. }) => {
            let script = unwrap_shell(command);
            known("shell", first_line(&script), Vec::new(), false, json!({ "command": script, "cwd": cwd }))
        }
        Item::FileChange(c) => {
            let paths: Vec<String> = c.changes.iter().filter_map(|c| c["path"].as_str()).map(str::to_owned).collect();
            let title = match paths.as_slice() {
                [] => None,
                [one] => Some(one.clone()),
                [first, rest @ ..] => Some(format!("{first} and {} more", rest.len())),
            };
            known("apply_patch", title, paths, true, json!({ "changes": c.changes }))
        }
        Item::McpToolCall(c) => known("mcp", Some(format!("{} · {}", c.server, c.tool)), Vec::new(), false, c.arguments.clone()),
        Item::DynamicToolCall(c) => known(&c.tool, None, Vec::new(), false, c.arguments.clone()),
        Item::WebSearch(s) => known("web_search", first_line(&s.query), Vec::new(), false, json!({ "query": s.query })),
        Item::ImageView(v) => known("view_image", Some(v.path.clone()), vec![v.path.clone()], false, json!({ "path": v.path })),
        Item::CollabAgentToolCall(a) => known("agent", Some(agent_title(a)), Vec::new(), false, json!({ "tool": a.tool, "prompt": a.prompt })),
        Item::UserMessage { .. } | Item::AgentMessage { .. } | Item::Reasoning { .. } | Item::Plan { .. } | Item::ContextCompaction { .. } | Item::Other => {
            return None;
        }
    })
}

fn went_well(status: Option<Status>) -> bool {
    !matches!(status, Some(Status::Failed | Status::Declined | Status::Interrupted))
}

fn texts<'a>(blocks: &'a [Value], kind: &str) -> impl Iterator<Item = &'a str> {
    blocks.iter().filter(move |b| b["type"] == kind).filter_map(|b| b["text"].as_str())
}

/// How the ended tool went, and what it printed.
pub fn outcome(item: &Item) -> (bool, String) {
    match item {
        Item::CommandExecution(c) => (went_well(c.status) && c.exit_code.is_none_or(|code| code == 0), c.aggregated_output.clone().unwrap_or_default()),
        Item::FileChange(c) => {
            let output = match c.status {
                Some(Status::Failed) => "The patch didn't apply.",
                Some(Status::Declined) => "Declined.",
                Some(Status::InProgress | Status::Completed | Status::Interrupted | Status::Other) | None => "",
            };
            (went_well(c.status), output.to_owned())
        }
        Item::McpToolCall(c) => {
            let content = c.result.as_ref().map_or(&[][..], |r| &r.content);
            let output: Vec<&str> = texts(content, "text").chain(c.error.as_ref().map(|e| e.message.as_str())).collect();
            (went_well(c.status) && c.error.is_none(), output.join("\n"))
        }
        Item::DynamicToolCall(c) => (went_well(c.status) && c.success != Some(false), texts(&c.content_items, "inputText").collect::<Vec<_>>().join("\n")),
        Item::WebSearch(s) => (went_well(s.status), String::new()),
        Item::ImageView(v) => (went_well(v.status), String::new()),
        Item::CollabAgentToolCall(a) => {
            let errored = a.agents_states.values().any(|s| s.status.as_deref() == Some("errored"));
            let said: Vec<&str> = a.agents_states.values().filter_map(|s| s.message.as_deref()).collect();
            (went_well(a.status) && !errored, said.join("\n\n"))
        }
        Item::UserMessage { .. } | Item::AgentMessage { .. } | Item::Reasoning { .. } | Item::Plan { .. } | Item::ContextCompaction { .. } | Item::Other => {
            (true, String::new())
        }
    }
}
