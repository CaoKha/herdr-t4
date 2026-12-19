//! A Pi tool call as the chat names it: a one-line title and the file it reads or changes, made absolute against the
//! folder Pi runs in.
use crate::timeline::{Call, Known};
use serde_json::Value;
use std::path::{Path, PathBuf};

const EDITS: [&str; 2] = ["edit", "write"];

/// A field that is a string with something in it. An extension's tool can take anything: it shows by its name then.
fn field<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)?.as_str().filter(|s| !s.is_empty())
}

/// As Pi resolves a tool's path: a leading `@` dropped, `~` the home folder, the rest against `cwd`.
fn resolve(cwd: &Path, path: &str) -> PathBuf {
    let path = path.strip_prefix('@').unwrap_or(path);
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    match path.strip_prefix('~') {
        Some("") => home().unwrap_or_else(|| cwd.join(path)),
        Some(rest) if rest.starts_with('/') => home().map_or_else(|| cwd.join(path), |h| h.join(&rest[1..])),
        Some(_) | None => cwd.join(path),
    }
}

pub fn call(cwd: &Path, name: String, args: Value) -> Call {
    let path = field(&args, "path");
    let title = path.or_else(|| field(&args, "command").or_else(|| field(&args, "pattern")).and_then(|t| t.lines().next())).map(str::to_owned);
    let paths: Vec<String> = path.map(|p| resolve(cwd, p).to_string_lossy().into_owned()).into_iter().collect();
    let edits = !paths.is_empty() && EDITS.contains(&name.as_str());
    Call::Known(Known { name, title, paths, edits, input: args })
}
