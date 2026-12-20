//! Codex as an adapter: `codex app-server`, JSON-RPC over stdio.
mod core;
mod tools;
mod wire;

pub use core::Codex;
