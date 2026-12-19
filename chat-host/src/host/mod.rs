//! The host process of one chat: its agent, its clients, its Herdr terminal and its registry entry.
mod outputs;
mod protocol;
mod registry;
mod server;
mod terminal;

use crate::acp::{self, Acp, Agy, Defaults, Devin, Omp};
use crate::adapter::{Adapter, How};
use crate::claude::{self, Claude};
use crate::codex::Codex;
use crate::pi::Pi;
use crate::shell::{self, COMMANDS_WAITING, Command, Listener, Start, View};
use crate::timeline::{Change, Timeline};
use outputs::Outputs;
use registry::{Entry, Live, Registry};
use serde::Serialize;
use server::Door;
use std::fmt;
use std::io::{self, Stdout, Write};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use terminal::{Input, Key, Terminal, envelope};
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::mpsc;
use tokio::time::timeout;
use uuid::Uuid;

/// How long the clients get to receive the last records once the chat ends.
const CLIENTS_DRAIN: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Agy,
    Claude,
    Codex,
    Devin,
    Omp,
    Pi,
}

#[derive(Debug)]
pub struct UnknownAgent;

impl FromStr for Agent {
    type Err = UnknownAgent;
    fn from_str(id: &str) -> Result<Self, Self::Err> {
        match id {
            "agy" => Ok(Self::Agy),
            "claude" => Ok(Self::Claude),
            "codex" => Ok(Self::Codex),
            "devin" => Ok(Self::Devin),
            "omp" => Ok(Self::Omp),
            "pi" => Ok(Self::Pi),
            _ => Err(UnknownAgent),
        }
    }
}

impl Agent {
    /// The id Herdr knows the agent by, which is also its program's name.
    pub fn id(self) -> &'static str {
        match self {
            Self::Agy => "agy",
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Devin => "devin",
            Self::Omp => "omp",
            Self::Pi => "pi",
        }
    }
}

/// A chat's id: letters, digits, `-` and `_`, so it names files in the state folder and nothing outside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct ChatId(String);

#[derive(Debug)]
pub struct BadChatId;

impl FromStr for ChatId {
    type Err = BadChatId;
    fn from_str(id: &str) -> Result<Self, Self::Err> {
        let fits = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if fits { Ok(Self(id.to_owned())) } else { Err(BadChatId) }
    }
}

impl fmt::Display for ChatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug)]
pub struct Options {
    pub chat: ChatId,
    pub cwd: PathBuf,
    /// Where the registry and the chat's lock live.
    pub state: PathBuf,
    pub agent: Agent,
    /// The agent's program; its id on PATH by default.
    pub program: Option<PathBuf>,
    /// The conversation to continue.
    pub session: Option<String>,
    /// A terminal UI with the conversation open: the agent starts once it closes.
    pub after_pid: Option<u32>,
}

#[derive(Debug)]
pub enum Error {
    /// Another host runs the chat.
    Taken,
    Io(io::Error),
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// The clients, the terminal, the registry entry and the long outputs, each kept as the chat changes.
struct HostView {
    clients: Vec<Listener>,
    terminal: Terminal<Stdout>,
    registry: Registry,
    outputs: Outputs,
}

impl HostView {
    fn send(&mut self, record: String) {
        let record: Arc<str> = record.into();
        self.clients.retain(|c| c.send(Arc::clone(&record)).is_ok());
    }
}

impl View for HostView {
    fn show(&mut self, tl: &Timeline, changes: &[Change]) {
        if !self.clients.is_empty() {
            for record in protocol::records(tl, changes) {
                self.send(record);
            }
        }
        self.terminal.show(tl, changes);
        for change in changes {
            if let Change::Output(id, full) = change {
                // A file that couldn't be written: the client's terminal says it's missing.
                let _ = self.outputs.write(*id, full);
            }
        }
    }

    fn attach(&mut self, listener: Listener, tl: &Timeline) {
        if listener.send(protocol::snapshot(tl).into()).is_ok() {
            self.clients.push(listener);
        }
    }

    fn session(&mut self, session: Option<&str>) {
        self.registry.set_session(session);
    }
}

/// The terminal in raw mode with bracketed paste, put back as it was when the host ends.
struct Raw(libc::termios);

impl Raw {
    fn enter() -> Option<Self> {
        // SAFETY: isatty, tcgetattr and tcsetattr on stdin with a termios they fill.
        let was = unsafe {
            if libc::isatty(libc::STDIN_FILENO) != 1 {
                return None;
            }
            let mut was: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(libc::STDIN_FILENO, &mut was) != 0 {
                return None;
            }
            let mut raw = was;
            libc::cfmakeraw(&mut raw);
            // Output as before: a diagnostic's newline still starts its line.
            raw.c_oflag = was.c_oflag;
            if libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw) != 0 {
                return None;
            }
            was
        };
        let mut out = io::stdout();
        let _ = out.write_all(b"\x1b[?2004h").and_then(|()| out.flush());
        Some(Self(was))
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let mut out = io::stdout();
        let _ = out.write_all(b"\x1b[?2004l").and_then(|()| out.flush());
        // SAFETY: tcsetattr with the termios tcgetattr filled.
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.0) };
    }
}

/// What `hc send` pastes goes to the agent; Escape or Ctrl-C stops it.
async fn read_input(commands: mpsc::Sender<Command>) {
    let mut stdin = tokio::io::stdin();
    let (mut input, mut buf) = (Input::default(), [0; 4096]);
    while let Ok(n @ 1..) = stdin.read(&mut buf).await {
        for key in input.feed(&buf[..n], n == buf.len()) {
            let command = match key {
                Key::Submit(text) => {
                    let (text, from) = envelope(&text);
                    Command::Send { text, how: How::Send, from }
                }
                Key::Stop => Command::Stop,
            };
            if commands.send(command).await.is_err() {
                return;
            }
        }
    }
}

/// The terminal closing or the host being asked to end ends the chat.
async fn close_on_signal([mut term, mut hup, mut int]: [Signal; 3], commands: mpsc::Sender<Command>) {
    tokio::select! {
        _ = term.recv() => {}
        _ = hup.recv() => {}
        _ = int.recv() => {}
    }
    let _ = commands.send(Command::Close).await;
}

/// Runs the chat until it's closed or handed off.
pub async fn serve(o: Options) -> Result<(), Error> {
    // Caught from the start: the registry entry and the terminal's mode are put back however the host is asked to end.
    let signals = [signal(SignalKind::terminate())?, signal(SignalKind::hangup())?, signal(SignalKind::interrupt())?];
    let _claim = registry::claim(&o.state, &o.chat)?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let entry = Entry {
        v: protocol::VERSION,
        chat: o.chat.clone(),
        agent: o.agent.id(),
        cwd: o.cwd.clone(),
        session: o.session.clone(),
        terminal: std::env::var("HC_TERMINAL_ID").ok(),
        started_at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis()),
        live: Some(Live { pid: std::process::id(), exe: std::env::current_exe().and_then(std::fs::canonicalize).ok(), port: listener.local_addr()?.port(), token: token.clone() }),
    };
    let registry = Registry::new(&o.state, entry);
    registry.write()?;
    let outputs = Outputs::new(&o.state, &o.chat)?;

    let (commands, rx) = mpsc::channel(COMMANDS_WAITING);
    let (alive, mut gone) = mpsc::channel::<()>(1);
    let name = match o.agent {
        Agent::Agy => Acp::<Agy>::NAME,
        Agent::Claude => Claude::NAME,
        Agent::Codex => Codex::NAME,
        Agent::Devin => Acp::<Devin>::NAME,
        Agent::Omp => Acp::<Omp>::NAME,
        Agent::Pi => Pi::NAME,
    };
    let door = Door { token: token.into(), chat: o.chat.to_string().into(), agent: name, commands: commands.clone(), alive };
    let accepting = tokio::spawn(server::accept(listener, door));
    let raw = Raw::enter();
    let reading = tokio::spawn(read_input(commands.clone()));
    tokio::spawn(close_on_signal(signals, commands));

    let view = HostView { clients: Vec::new(), terminal: Terminal::new(io::stdout(), o.agent.id(), name), registry, outputs };
    let start = Start { program: o.program.unwrap_or_else(|| o.agent.id().into()), cwd: o.cwd.clone(), after_pid: o.after_pid };
    match o.agent {
        Agent::Agy => shell::run(Acp::<Agy>::new(o.cwd, o.session, acp::agy_defaults()), start, rx, view).await,
        Agent::Claude => {
            let history = o.session.as_deref().and_then(|id| claude::history::transcript(&crate::tui::Dirs::from_env().claude, &o.cwd, id));
            let claude = Claude::new(o.session);
            shell::run(match history { Some(f) => claude.with_history(f), None => claude }, start, rx, view).await
        }
        Agent::Codex => shell::run(Codex::new(o.cwd, o.session), start, rx, view).await,
        Agent::Devin => shell::run(Acp::<Devin>::new(o.cwd, o.session, Defaults::default()), start, rx, view).await,
        Agent::Omp => shell::run(Acp::<Omp>::new(o.cwd, o.session, Defaults::default()), start, rx, view).await,
        Agent::Pi => shell::run(Pi::new(o.cwd, o.session), start, rx, view).await,
    }
    accepting.abort();
    reading.abort();
    drop(raw);
    let _ = timeout(CLIENTS_DRAIN, gone.recv()).await;
    Ok(())
}
