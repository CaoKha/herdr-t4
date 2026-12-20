//! Runs an agent's program for its adapter: in its own process group, its input written by a task of its own, each
//! line it prints read into the timeline, and ended with every tool it started.
use crate::adapter::{Adapter, Answer, How, Setting, Writes};
use crate::timeline::{Change, ItemId, Timeline};
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep, sleep_until, timeout};

/// How many commands wait for the agent's shell before the host waits too.
pub const COMMANDS_WAITING: usize = 64;
/// The Herdr pane variables the host's terminal has: the agent's own Herdr hooks would report into the host's pane.
const HOST_PANE_ENV: [&str; 3] = ["HERDR_PANE_ID", "HERDR_SOCKET_PATH", "HERDR_ENV"];
const POLL: Duration = Duration::from_millis(200);
/// How long the agent gets to end on its own once its input closes, and again after SIGTERM.
const GRACE: Duration = Duration::from_secs(3);
/// How long a stop gets before the agent is ended instead.
const STOP_GRACE: Duration = Duration::from_secs(8);
/// How long stdout gets to finish once the agent has exited, and stderr to say why once it has ended.
const DRAIN: Duration = Duration::from_secs(1);

/// A client of the host: the chat's records, each serialized once, from the moment it attaches.
pub type Listener = mpsc::UnboundedSender<Arc<str>>;

/// What the shell is asked to do: the agent's commands, and the ends of the run.
#[derive(Debug)]
pub enum Command {
    /// `from`: who sent it, when not the chat (`hc send`).
    Send { text: String, how: How, from: Option<String> },
    /// Takes a queued message back.
    Cancel { id: ItemId },
    Answer { id: ItemId, answer: Answer },
    Stop,
    Set { setting: Setting, value: String },
    /// Ends the agent and answers with the command that opens its terminal UI on the same conversation.
    Handoff(oneshot::Sender<Vec<String>>),
    Close,
    /// A client that shows the chat: it gets the whole of it, then each change.
    Attach(Listener),
}

/// Where the chat goes: the host's clients, its terminal and its registry entry.
pub trait View: Send + 'static {
    /// The timeline changed: `changes` says what, in order.
    fn show(&mut self, timeline: &Timeline, changes: &[Change]);
    /// A client attaches: it gets the whole timeline, then what `show` gets.
    fn attach(&mut self, _listener: Listener, _timeline: &Timeline) {}
    /// After each change: the conversation a new run would continue.
    fn session(&mut self, _session: Option<&str>) {}
}

pub struct Start {
    pub program: PathBuf,
    pub cwd: PathBuf,
    /// A terminal UI that still has the conversation open: the agent starts once it has gone.
    pub after_pid: Option<u32>,
}

/// Runs the agent and returns where its commands go. The run ends on Close, or once the host drops the sender.
pub fn spawn<A: Adapter>(adapter: A, start: Start, view: impl View) -> mpsc::Sender<Command> {
    let (commands, rx) = mpsc::channel(COMMANDS_WAITING);
    tokio::spawn(run(adapter, start, rx, view));
    commands
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only asks whether the process (or, for a negative pid, the group) exists.
    // EPERM: it exists, under another user.
    unsafe { libc::kill(pid, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
}

fn signal(pid: i32, signal: i32) {
    // SAFETY: plain kill(2); the callers pass the agent's own group.
    unsafe { libc::kill(pid, signal) };
}

/// The commands that end the run.
enum Last {
    Handoff(oneshot::Sender<Vec<String>>),
    Close,
}

/// How the run ended.
enum Ended {
    /// Its output closed, or a command ended the run.
    Closed,
    /// It exited; something it started may still hold its output open.
    Exited,
    /// A stop didn't stop it in time.
    Unstoppable,
}

struct Chat<A, V> {
    adapter: A,
    tl: Timeline,
    out: Writes,
    view: V,
    program: PathBuf,
    /// Lines for the agent's input, once it runs; dropping it closes the input. Unbounded so the loop never waits on a
    /// full pipe: each line answers one command or one line the agent printed.
    writer: Option<mpsc::UnboundedSender<String>>,
    stop_by: Option<Instant>,
}

impl<A: Adapter, V: View> Chat<A, V> {
    /// Sends what the last call wrote and shows what it changed.
    fn flush(&mut self) {
        for line in self.out.take() {
            if let Some(w) = &self.writer {
                let _ = w.send(line);
            }
        }
        if !self.adapter.stopping() {
            self.stop_by = None;
        }
        let changes = self.tl.take_changes();
        if !changes.is_empty() {
            self.view.show(&self.tl, &changes);
        }
        self.view.session(self.adapter.session());
    }

    /// One line the agent printed, without its newline.
    fn line(&mut self, line: &[u8]) {
        let Ok(line) = std::str::from_utf8(line) else {
            return eprintln!("chat-host: a line from {} isn't UTF-8", A::NAME);
        };
        // The agent may print a warning that isn't a record; one that looks like a record is worth a word.
        if let Err(e) = self.adapter.on_line(line, &mut self.tl, &mut self.out)
            && line.starts_with('{')
        {
            eprintln!("chat-host: a line from {} can't be read: {e}", A::NAME);
        }
        self.flush();
    }

    fn command(&mut self, command: Command) -> Option<Last> {
        let (a, tl, out) = (&mut self.adapter, &mut self.tl, &mut self.out);
        match command {
            Command::Send { text, how, from } => {
                a.send(text, how, from, tl, out);
            }
            Command::Cancel { id } => a.cancel(id, tl, out),
            Command::Answer { id, answer } => a.answer(id, &answer, tl, out),
            Command::Stop => {
                a.stop(tl, out);
                if a.stopping() {
                    self.stop_by.get_or_insert(Instant::now() + STOP_GRACE);
                }
            }
            Command::Set { setting, value } => a.set(setting, value, tl, out),
            Command::Handoff(reply) => return Some(Last::Handoff(reply)),
            Command::Close => return Some(Last::Close),
            Command::Attach(listener) => self.view.attach(listener, &self.tl),
        }
        self.flush();
        None
    }

    fn tui(&self) -> Vec<String> {
        std::iter::once(self.program.display().to_string()).chain(self.adapter.tui_args().into_iter().map(str::to_owned)).collect()
    }

    fn finish(&self, last: Last) {
        if let Last::Handoff(reply) = last {
            let _ = reply.send(self.tui());
        }
    }

    /// The agent is gone: the chat still opens its conversation in the terminal UI until it closes.
    async fn after_exit(mut self, mut commands: mpsc::Receiver<Command>) {
        while let Some(command) = commands.recv().await {
            match command {
                Command::Handoff(reply) => return drop(reply.send(self.tui())),
                Command::Close => return,
                Command::Attach(listener) => self.view.attach(listener, &self.tl),
                Command::Send { .. } | Command::Cancel { .. } | Command::Answer { .. } | Command::Stop | Command::Set { .. } => {}
            }
        }
    }
}

async fn write_lines(mut stdin: ChildStdin, mut lines: mpsc::UnboundedReceiver<String>) {
    while let Some(line) = lines.recv().await {
        if stdin.write_all(line.as_bytes()).await.is_err() {
            return;
        }
    }
}

/// Signals the agent's group until it ends, tools it started included. Its input is closed already.
async fn end(child: &mut Child, group: i32) -> Option<ExitStatus> {
    let mut status = timeout(GRACE, child.wait()).await.ok().and_then(Result::ok);
    if status.is_none() {
        signal(-group, libc::SIGTERM);
        status = timeout(GRACE, child.wait()).await.ok().and_then(Result::ok);
    }
    if status.is_none() {
        signal(-group, libc::SIGKILL);
        status = child.wait().await.ok();
    }
    end_group(group).await;
    status
}

/// Tools the agent started (a background shell) can outlive it in its group.
async fn end_group(group: i32) {
    if !alive(-group) {
        return;
    }
    signal(-group, libc::SIGTERM);
    let by = Instant::now() + GRACE;
    while alive(-group) && Instant::now() < by {
        sleep(POLL).await;
    }
    if alive(-group) {
        signal(-group, libc::SIGKILL);
    }
}

/// Waits for the terminal UI to go, still taking the commands that end the run and the clients that attach. Others
/// wait for the agent.
async fn wait_for<A: Adapter, V: View>(chat: &mut Chat<A, V>, pid: u32, commands: &mut mpsc::Receiver<Command>, held: &mut Vec<Command>) -> Option<Last> {
    let tui = i32::try_from(pid).ok()?;
    chat.tl.waiting(pid);
    chat.flush();
    while alive(tui) {
        tokio::select! {
            () = sleep(POLL) => {}
            next = commands.recv() => match next {
                Some(Command::Handoff(reply)) => return Some(Last::Handoff(reply)),
                Some(Command::Close) | None => return Some(Last::Close),
                Some(Command::Attach(listener)) => chat.view.attach(listener, &chat.tl),
                Some(other) => held.push(other),
            },
        }
    }
    None
}

/// Runs the agent until Close, a hand-off, or the host drops the sender; [`spawn`] runs it as a task.
pub async fn run<A: Adapter, V: View>(adapter: A, start: Start, mut commands: mpsc::Receiver<Command>, view: V) {
    let mut chat = Chat { adapter, tl: Timeline::default(), out: Writes::default(), view, program: start.program, writer: None, stop_by: None };
    let mut held = Vec::new();
    if let Some(pid) = start.after_pid
        && let Some(last) = wait_for(&mut chat, pid, &mut commands, &mut held).await
    {
        return chat.finish(last);
    }
    let mut command = tokio::process::Command::new(&chat.program);
    for var in HOST_PANE_ENV {
        command.env_remove(var);
    }
    // SAFETY: setsid(2) only, between fork and exec. A session of its own: the host's terminal isn't the agent's, so a
    // tool that reads /dev/tty fails instead of stopping the agent's group; its group's id is its pid.
    unsafe {
        command.pre_exec(|| if libc::setsid() == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
    }
    let spawned = command
        .args(chat.adapter.args())
        .envs(A::ENV.iter().copied())
        .env("HERDR_CHAT_HOST", "1")
        .current_dir(&start.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => {
            chat.tl.exit(None, Some(format!("{}: {e}", chat.program.display())));
            chat.flush();
            return chat.after_exit(commands).await;
        }
    };
    let group = child.id().and_then(|p| i32::try_from(p).ok()).expect("a child that just started has a pid");
    // By bytes: a line that isn't UTF-8 is skipped, not taken for the end of the output.
    let mut lines = BufReader::new(child.stdout.take().expect("stdout is piped")).split(b'\n');
    let mut err = BufReader::new(child.stderr.take().expect("stderr is piped")).split(b'\n');
    let (writer, input) = mpsc::unbounded_channel();
    tokio::spawn(write_lines(child.stdin.take().expect("stdin is piped"), input));
    chat.writer = Some(writer);
    chat.tl.ready();
    chat.adapter.initialize(&mut chat.tl, &mut chat.out);
    chat.flush();
    let mut last = None;
    for command in held {
        last = chat.command(command);
        if last.is_some() {
            break;
        }
    }
    let mut last_err: Option<String> = None;
    let mut err_open = true;
    let mut on_err = |line: Vec<u8>| {
        if !line.trim_ascii().is_empty() {
            last_err = Some(String::from_utf8_lossy(&line).into_owned());
        }
    };
    let ended = loop {
        if last.is_some() {
            break Ended::Closed;
        }
        let (stop_by, deadline) = (chat.stop_by, chat.adapter.deadline().map(Instant::from_std));
        tokio::select! {
            line = lines.next_segment() => match line {
                Ok(Some(line)) => chat.line(&line),
                Ok(None) | Err(_) => break Ended::Closed,
            },
            line = err.next_segment(), if err_open => match line {
                Ok(Some(line)) => on_err(line),
                Ok(None) | Err(_) => err_open = false,
            },
            _ = child.wait() => break Ended::Exited,
            () = sleep_until(stop_by.unwrap_or_else(Instant::now)), if stop_by.is_some() => break Ended::Unstoppable,
            () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                chat.adapter.expire(Instant::now().into_std(), &mut chat.tl);
                chat.flush();
            }
            next = commands.recv() => last = next.map_or(Some(Last::Close), |c| chat.command(c)),
        }
    };
    if let Ended::Exited = ended {
        let _ = timeout(DRAIN, async {
            while let Ok(Some(line)) = lines.next_segment().await {
                chat.line(&line);
            }
        })
        .await;
    }
    chat.writer = None;
    let status = end(&mut child, group).await;
    if let Some(last) = last {
        return chat.finish(last);
    }
    if err_open {
        let _ = timeout(DRAIN, async {
            while let Ok(Some(line)) = err.next_segment().await {
                on_err(line);
            }
        })
        .await;
    }
    let code = status.and_then(|s| s.code());
    let why = match ended {
        Ended::Unstoppable => Some(format!("{} didn't stop when asked, so it was ended.", A::NAME)),
        Ended::Closed | Ended::Exited => last_err.filter(|_| code != Some(0)),
    };
    chat.tl.exit(code, why);
    chat.flush();
    chat.after_exit(commands).await;
}
