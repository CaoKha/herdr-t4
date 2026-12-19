//! A chat's one host and how clients find it: a lock the host holds while it runs, and `<state>/chats/<chat>.json`.
use super::{ChatId, Error};
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const PRIVATE: u32 = 0o600;

/// The chat's lock, held until the host exits. The kernel lets it go however the host ends, a crash included.
#[derive(Debug)]
pub struct Claim(#[expect(dead_code, reason = "held only to keep the lock")] File);

pub fn claim(state: &Path, chat: &ChatId) -> Result<Claim, Error> {
    let chats = state.join("chats");
    fs::create_dir_all(&chats)?;
    let file = OpenOptions::new().create(true).truncate(false).write(true).mode(PRIVATE).open(chats.join(format!("{chat}.lock")))?;
    // SAFETY: flock(2) on a descriptor `file` owns.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Claim(file));
    }
    let e = io::Error::last_os_error();
    Err(if e.raw_os_error() == Some(libc::EWOULDBLOCK) { Error::Taken } else { Error::Io(e) })
}

/// Where the host is, while it runs.
#[derive(Debug, Clone, Serialize)]
pub struct Live {
    pub pid: u32,
    /// The binary: an update keeps its build while the host runs.
    pub exe: Option<PathBuf>,
    pub port: u16,
    pub token: String,
}

#[derive(Debug, Serialize)]
pub struct Entry {
    pub v: u32,
    pub chat: ChatId,
    pub agent: &'static str,
    pub cwd: PathBuf,
    /// The conversation a new host continues.
    pub session: Option<String>,
    /// The Herdr terminal the host runs in.
    pub terminal: Option<String>,
    /// Milliseconds since the epoch.
    pub started_at: u128,
    /// None: the host has ended.
    #[serde(flatten)]
    pub live: Option<Live>,
}

/// The chat's entry, written whole each time, readable only by the person.
#[derive(Debug)]
pub struct Registry {
    path: PathBuf,
    entry: Entry,
}

impl Registry {
    pub fn new(state: &Path, entry: Entry) -> Self {
        Self { path: state.join("chats").join(format!("{}.json", entry.chat)), entry }
    }

    /// Written to a file beside it, then renamed over it: a reader never sees half of it.
    pub fn write(&self) -> io::Result<()> {
        let json = serde_json::to_vec(&self.entry).expect("an entry is plain JSON");
        let next = self.path.with_extension("json.next");
        let mut file = OpenOptions::new().create(true).truncate(true).write(true).mode(PRIVATE).open(&next)?;
        file.write_all(&json)?;
        file.sync_all()?;
        fs::rename(&next, &self.path)
    }

    pub fn set_session(&mut self, session: Option<&str>) {
        if self.entry.session.as_deref() == session {
            return;
        }
        self.entry.session = session.map(str::to_owned);
        if let Err(e) = self.write() {
            eprintln!("t4-chat-host: the registry can't be written: {e}");
        }
    }
}

/// The host ended: clients find no host, and the conversation to continue.
impl Drop for Registry {
    fn drop(&mut self) {
        self.entry.live = None;
        if let Err(e) = self.write() {
            eprintln!("t4-chat-host: the registry can't be written: {e}");
        }
    }
}
