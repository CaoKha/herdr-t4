pub mod input;
pub mod kitty;
pub mod render;
pub mod runtime;
pub mod session;
pub mod state;
pub mod term;
pub mod tools;

#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
