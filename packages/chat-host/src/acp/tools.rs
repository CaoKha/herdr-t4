//! An ACP tool call as the chat names it. ACP describes a call by its kind, a title and the files it touches; each
//! agent adds its own name for the tool and its own input's keys (Antigravity's are PascalCase).
use super::wire::{Content, ToolContent, ToolStatus, ToolUpdate};
use crate::timeline::Known;
use serde_json::Value;
use std::path::Path;

const COMMAND: [&str; 3] = ["command", "CommandLine", "cmd"];
const PATH: [&str; 6] = ["path", "file_path", "filePath", "Path", "TargetFile", "AbsolutePath"];
const QUERY: [&str; 6] = ["query", "pattern", "Query", "Pattern", "url", "Url"];
const EDIT_KINDS: [&str; 3] = ["edit", "delete", "move"];
/// A word in a tool's name that says it changes files (`replace_file_content`, `ast_edit`).
const EDIT_WORDS: [&str; 4] = ["edit", "write", "patch", "replace"];

/// The first of `keys` that is a string with something in it.
fn field<'a>(input: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| input.get(k)?.as_str().filter(|s| !s.is_empty()))
}

/// `meta`: the `_meta` key with the agent's own name for the tool, where it has one.
pub fn call(u: &ToolUpdate, meta: Option<&str>, cwd: &Path) -> Known {
    let own = meta.and_then(|key| u.meta.as_ref()?.get(key)?.as_str());
    let name = own.or(u.name.as_deref()).or(u.kind.as_deref()).unwrap_or("tool").to_owned();
    let input = u.raw_input.clone().or_else(|| u.args.clone()).unwrap_or(Value::Null);
    let command = field(&input, &COMMAND).and_then(|c| c.lines().next());
    let path = field(&input, &PATH);
    let title = command.or_else(|| u.title.as_deref().filter(|t| !t.is_empty() && *t != name)).or(path).or_else(|| field(&input, &QUERY)).map(str::to_owned);
    let located = u.locations.iter().flatten().map(|l| l.path.as_str());
    let diffed = u.content.iter().flatten().filter_map(|c| if let ToolContent::Diff { path, .. } = c { Some(path.as_str()) } else { None });
    let mut paths: Vec<String> = Vec::new();
    for p in located.chain(diffed).chain(path) {
        let p = cwd.join(p).to_string_lossy().into_owned();
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    let lower = name.to_lowercase();
    let edits = u.kind.as_deref().is_some_and(|k| EDIT_KINDS.contains(&k))
        || u.content.iter().flatten().any(|c| matches!(c, ToolContent::Diff { .. }))
        || lower.split(['_', '-']).any(|w| EDIT_WORDS.contains(&w));
    Known { name, title, paths, edits, input }
}

/// Once the call has ended: whether it worked, and its output.
pub fn outcome(u: &ToolUpdate) -> Option<(bool, String)> {
    let ok = match u.status? {
        ToolStatus::Completed => exit_code(u).is_none_or(|c| c == 0),
        ToolStatus::Failed => false,
        ToolStatus::Pending | ToolStatus::InProgress | ToolStatus::Other => return None,
    };
    Some((ok, output(u)))
}

/// A shell's exit code: in its raw output, or as the terminal extension's `_meta.terminal_exit` (Devin).
fn exit_code(u: &ToolUpdate) -> Option<i64> {
    let raw = u.raw_output.as_ref().and_then(|o| o.get("exit_code").or_else(|| o.get("exitCode")));
    let meta = u.meta.as_ref().and_then(|m| m.pointer("/terminal_exit/exit_code"));
    raw.or(meta)?.as_i64()
}

fn output(u: &ToolUpdate) -> String {
    let parts: Vec<String> = u
        .content
        .iter()
        .flatten()
        .filter_map(|c| match c {
            ToolContent::Content { content: Content::Text { text } } | ToolContent::Text { text } => Some(text.clone()),
            ToolContent::Diff { path, old_text, new_text } => Some(diff(path, old_text.as_deref().unwrap_or(""), new_text)),
            ToolContent::Content { content: Content::Other } | ToolContent::Other => None,
        })
        .collect();
    if !parts.is_empty() {
        return parts.join("\n");
    }
    match &u.raw_output {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(o) => match ["output", "content", "error"].iter().find_map(|k| o.get(k)?.as_str()) {
            Some(s) => s.to_owned(),
            None => serde_json::to_string_pretty(o).unwrap_or_default(),
        },
    }
}

fn diff(path: &str, old: &str, new: &str) -> String {
    let mut out = format!("--- {path}\n+++ {path}");
    for line in old.lines() {
        out.push_str("\n-");
        out.push_str(line);
    }
    for line in new.lines() {
        out.push_str("\n+");
        out.push_str(line);
    }
    out
}
