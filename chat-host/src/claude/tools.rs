//! A Claude Code tool call as the chat names it: a one-line title and the file it reads or changes.
use crate::timeline::{Call, Known};
use serde_json::Value;

const EDITS: [&str; 4] = ["Write", "Edit", "MultiEdit", "NotebookEdit"];
const PATHS: [&str; 2] = ["file_path", "notebook_path"];
/// The input fields a title comes from, in the order they're tried.
const TITLES: [&str; 6] = ["description", "command", "pattern", "query", "url", "prompt"];

/// A field that is a string with something in it; any other field is no use to a title.
fn field<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key)?.as_str().filter(|s| !s.is_empty())
}

fn path(input: &Value) -> Option<&str> {
    PATHS.into_iter().find_map(|k| field(input, k))
}

/// The file the call is about, else the first line of what it says it does.
pub fn title(input: &Value) -> Option<&str> {
    path(input).or_else(|| TITLES.into_iter().find_map(|k| field(input, k)).and_then(|t| t.lines().next()))
}

pub fn call(name: String, input: Value) -> Call {
    let title = title(&input).map(str::to_owned);
    let paths: Vec<String> = path(&input).map(str::to_owned).into_iter().collect();
    let edits = !paths.is_empty() && EDITS.contains(&name.as_str());
    Call::Known(Known { name, title, paths, edits, input })
}
