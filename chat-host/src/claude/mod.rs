//! Claude Code as an adapter: `claude -p` in stream-json mode.
mod core;
mod tools;
mod wire;

pub use core::Claude;
