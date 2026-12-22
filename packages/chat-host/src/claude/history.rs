//! A Claude Code session's transcript, which a chat that resumes the session shows first: `--resume` replays nothing.
use crate::text::Text;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Session `id`'s transcript, of folder `cwd`: in that folder's project folder (every character but a letter or digit
/// becomes `-`), else in any, as a long folder name is cut and hashed. None until the session's first message.
pub fn transcript(config: &Path, cwd: &Path, id: &str) -> Option<PathBuf> {
    let name = format!("{id}.jsonl");
    let folder = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_owned());
    let project: String = folder.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let projects = config.join("projects");
    Some(projects.join(project).join(&name))
        .filter(|p| p.exists())
        .or_else(|| std::fs::read_dir(&projects).ok()?.flatten().map(|d| d.path().join(&name)).find(|p| p.exists()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link<'a> {
    #[serde(rename = "type")]
    kind: String,
    uuid: Option<String>,
    parent_uuid: Option<String>,
    logical_parent_uuid: Option<String>,
    #[serde(default)]
    is_sidechain: bool,
    #[serde(borrow)]
    message: Option<Message<'a>>,
}

#[derive(Deserialize)]
struct Message<'a> {
    #[serde(borrow)]
    id: Option<Text<'a>>,
}

impl Link<'_> {
    /// The API message an `assistant` record is a part of: each of its blocks has a record.
    fn api_message(&self) -> Option<&str> {
        self.message.as_ref().filter(|_| self.kind == "assistant")?.id.as_deref()
    }
}

/// The lines of the transcript's active branch, oldest first: back from its last message along `parentUuid`, and through
/// a compaction along `logicalParentUuid`. A sub-agent's (`isSidechain`) aren't on it. Parallel calls make the transcript
/// a tree, so the calls and results that walk misses are taken by their API message.
pub(crate) fn branch(text: &str) -> Vec<&str> {
    let records: Vec<(Link, &str)> =
        text.lines().filter_map(|line| Some((serde_json::from_str::<Link>(line).ok()?, line))).filter(|(link, _)| !link.is_sidechain).collect();
    let by_uuid: HashMap<&str, usize> = records.iter().enumerate().filter_map(|(i, (link, _))| Some((link.uuid.as_deref()?, i))).collect();
    let find = |uuid: Option<&str>| by_uuid.get(uuid?).copied();
    let mut on_chain = vec![false; records.len()];
    let mut messages = HashSet::new();
    let mut at = records.iter().rposition(|(link, _)| link.uuid.is_some() && matches!(link.kind.as_str(), "user" | "assistant" | "system" | "attachment"));
    while let Some(i) = at.filter(|&i| !std::mem::replace(&mut on_chain[i], true)) {
        let link = &records[i].0;
        messages.extend(link.api_message());
        at = find(link.parent_uuid.as_deref().or(link.logical_parent_uuid.as_deref()));
    }
    let missed = |link: &Link, line: &str| {
        let of_result = || records[find(link.parent_uuid.as_deref()).filter(|_| link.kind == "user" && has_result(line))?].0.api_message();
        link.api_message().or_else(of_result).is_some_and(|message| messages.contains(message))
    };
    records.iter().zip(&on_chain).filter(|((link, line), on)| **on || missed(link, line)).map(|((_, line), _)| *line).collect()
}

fn has_result(line: &str) -> bool {
    serde_json::from_str::<Value>(line).is_ok_and(|rec| rec["message"]["content"].as_array().is_some_and(|blocks| blocks.iter().any(is_result)))
}

fn is_result(block: &Value) -> bool {
    block["type"] == "tool_result"
}

/// What the person typed, from a `user` record, or the `attachment` that a message sent while Claude works is saved as:
/// not a tool's result, a meta record, a compaction's summary, a local command's output, an interruption, or what another
/// agent or a background task says; a command as `/name args`, but not `/clear`, which starts a transcript.
pub(crate) fn prompt(rec: &Value) -> Option<String> {
    let flag = |k: &str| rec[k].as_bool().unwrap_or(false);
    let attachment = &rec["attachment"];
    let (content, origin) = if rec["type"] == "user" && !flag("isMeta") && !flag("isCompactSummary") {
        (&rec["message"]["content"], &rec["origin"])
    } else if attachment["type"] == "queued_command" && attachment["commandMode"] == "prompt" {
        (&attachment["prompt"], &attachment["origin"])
    } else {
        return None;
    };
    // The chat's own messages and an older CLI's have no origin.
    if !origin.is_null() && origin["kind"] != "human" {
        return None;
    }
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) if !blocks.iter().any(is_result) => {
            let text = blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n");
            if text.trim().is_empty() && blocks.iter().any(|b| b["type"] == "image") { "[image]".to_owned() } else { text }
        }
        _ => return None,
    };
    let text = text.trim();
    // A skill's run has its `<command-message>` first.
    if let Some(rest) = text.split_once("<command-name>").filter(|(before, _)| before.is_empty() || before.starts_with("<command-message>")).map(|(_, r)| r) {
        let (name, rest) = rest.split_once("</command-name>")?;
        let name = name.trim().trim_start_matches('/');
        let args = rest.split_once("<command-args>").and_then(|(_, a)| a.split_once("</command-args>")).map_or("", |(a, _)| a.trim());
        return (name != "clear").then(|| if args.is_empty() { format!("/{name}") } else { format!("/{name} {args}") });
    }
    let skipped = ["<local-command-stdout>", "<local-command-stderr>", "<local-command-caveat>", "[Request interrupted by user"];
    (!text.is_empty() && !skipped.iter().any(|p| text.starts_with(p))).then(|| text.to_owned())
}
