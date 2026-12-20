//! A Claude Code session's transcript, which a chat that resumes the session shows first: `--resume` replays nothing.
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
struct Link {
    #[serde(rename = "type")]
    kind: String,
    uuid: Option<String>,
    parent_uuid: Option<String>,
    logical_parent_uuid: Option<String>,
    #[serde(default)]
    is_sidechain: bool,
}

/// The lines of the transcript's active branch, oldest first: back from its last message along `parentUuid`, and through
/// a compaction along `logicalParentUuid`. A sub-agent's (`isSidechain`) aren't on it.
pub(crate) fn branch(text: &str) -> Vec<&str> {
    let mut by_uuid = HashMap::new();
    let mut leaf = None;
    for line in text.lines() {
        let Ok(link) = serde_json::from_str::<Link>(line) else { continue };
        let Some(uuid) = link.uuid.clone().filter(|_| !link.is_sidechain) else { continue };
        if matches!(link.kind.as_str(), "user" | "assistant" | "system" | "attachment") {
            leaf = Some(uuid.clone());
        }
        by_uuid.insert(uuid, (link, line));
    }
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut at = leaf;
    while let Some(uuid) = at.filter(|u| seen.insert(u.clone())) {
        let Some((link, line)) = by_uuid.get(&uuid) else { break };
        chain.push(*line);
        at = link.parent_uuid.clone().or_else(|| link.logical_parent_uuid.clone());
    }
    chain.reverse();
    chain
}

/// What the person typed, from a `user` record: not a tool's result, a meta record, a compaction's summary, a local
/// command's output or an interruption; a command as `/name args`, but not `/clear`, which starts a transcript.
pub(crate) fn prompt(rec: &Value) -> Option<String> {
    let flag = |k: &str| rec[k].as_bool().unwrap_or(false);
    if rec["type"] != "user" || flag("isMeta") || flag("isCompactSummary") {
        return None;
    }
    let text = match &rec["message"]["content"] {
        Value::String(s) => s.clone(),
        Value::Array(blocks) if !blocks.iter().any(|b| b["type"] == "tool_result") => {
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
