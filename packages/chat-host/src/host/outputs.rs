//! Each long tool output whole, at `<state>/chats/<chat>.out/<item>.txt`, for a client to open in a terminal. The folder is
//! this host run's: item ids start again with each run, so it starts empty and goes when the host ends.
use super::ChatId;
use crate::timeline::ItemId;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Outputs(PathBuf);

impl Outputs {
    pub fn new(state: &Path, chat: &ChatId) -> io::Result<Self> {
        let dir = state.join("chats").join(format!("{chat}.out"));
        match fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            Ok(()) | Err(_) => {}
        }
        DirBuilder::new().mode(0o700).create(&dir)?;
        Ok(Self(dir))
    }

    pub fn write(&self, id: ItemId, text: &str) -> io::Result<()> {
        OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(self.0.join(format!("{id}.txt")))?.write_all(text.as_bytes())
    }
}

impl Drop for Outputs {
    fn drop(&mut self) {
        // Nothing left to tell: the host is ending.
        let _ = fs::remove_dir_all(&self.0);
    }
}
