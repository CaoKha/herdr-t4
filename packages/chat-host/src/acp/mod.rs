//! The Agent Client Protocol, which Antigravity, omp and Devin speak.
mod core;
mod refs;
mod tools;
mod wire;

pub use core::{Acp, Agy, Defaults, Devin, Omp, Profile};

use serde_json::Value;
use std::path::PathBuf;

/// Antigravity's own default model and mode, from its settings: `agy acp` doesn't apply them itself.
pub fn agy_defaults() -> Defaults {
    let path = std::env::var_os("AGY_SETTINGS_PATH")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".gemini/antigravity-cli/settings.json")));
    let settings: Value = path.and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let given = |key: &str| settings.get(key)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    Defaults { model: given("model"), mode: given("agentMode") }
}
