//! `t4-chat-host serve --chat <id> --cwd <dir> --state-dir <dir> --agent agy|claude|codex|devin|omp|pi [--program <path>] [--session <s>]
//! [--after-pid <pid>]`: the chat a pane started.
//! `t4-chat-host run --agent agy|claude|codex|devin|omp|pi [--program <path>] [--hc <path>]`: a sub-agent another agent started with `hc run`
//! (an hc template), a new chat in the folder it runs in, which the person can open as a chat.
//! `t4-chat-host tui-session --agent <a> --terminal <hc get --json> --cwd <dir>`: Continue as chat, the agent's terminal UI
//! in that terminal and the conversation it has open, as `{"pid", "session"}`; why not, on stderr.
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};
use t4_chat_host::host::{self, Agent, Error, Options};
use t4_chat_host::tui::{self, Dirs, Os, Terminal};
use uuid::Uuid;

const USAGE: &str = "usage: t4-chat-host serve --chat <id> --cwd <dir> --state-dir <dir> --agent agy|claude|codex|devin|omp|pi [--program <path>] [--session <s>] [--after-pid <pid>]
       t4-chat-host run --agent agy|claude|codex|devin|omp|pi [--program <path>] [--hc <path>]
       t4-chat-host tui-session --agent agy|claude|codex|devin|omp|pi --terminal <json> --cwd <dir>";

const LABEL_WITHIN: Duration = Duration::from_secs(5);

enum Launch {
    Serve(Options),
    /// A sub-agent's chat, and the `hc` that labels its terminal.
    Subagent(Options, PathBuf),
    /// The terminal as `hc get --json` gives it.
    TuiSession(Agent, String, PathBuf),
}

fn launch(mut args: impl Iterator<Item = String>) -> Option<Launch> {
    match args.next().as_deref() {
        Some("serve") => serve_options(args).map(Launch::Serve),
        Some("run") => subagent(args),
        Some("tui-session") => tui_session(args),
        _ => None,
    }
}

/// A sub-agent's chat: a new id, the app's state (`HERDR_APP_HOME`, else Herdr App's default) and the folder it runs in.
fn subagent(mut args: impl Iterator<Item = String>) -> Option<Launch> {
    let (mut agent, mut program, mut hc) = (None, None, PathBuf::from("hc"));
    while let Some(flag) = args.next() {
        let value = args.next()?;
        match flag.as_str() {
            "--agent" => agent = Some(value.parse::<Agent>().ok()?),
            "--program" => program = Some(PathBuf::from(value)),
            "--hc" => hc = PathBuf::from(value),
            _ => return None,
        }
    }
    let app = std::env::var_os("HERDR_APP_HOME").filter(|h| !h.is_empty()).map(PathBuf::from).or_else(|| std::env::home_dir().map(|h| h.join(".config/herdr-app")))?;
    let chat = format!("c-{}", &Uuid::new_v4().simple().to_string()[..12]).parse().ok()?;
    let o = Options { chat, cwd: std::env::current_dir().ok()?, state: app.join("data/herdr-t4"), agent: agent?, program, session: None, after_pid: None };
    Some(Launch::Subagent(o, hc))
}

fn tui_session(mut args: impl Iterator<Item = String>) -> Option<Launch> {
    let (mut agent, mut terminal, mut cwd) = (None, None, None);
    while let Some(flag) = args.next() {
        let value = args.next()?;
        match flag.as_str() {
            "--agent" => agent = Some(value.parse::<Agent>().ok()?),
            "--terminal" => terminal = Some(value),
            "--cwd" => cwd = Some(PathBuf::from(value)),
            _ => return None,
        }
    }
    Some(Launch::TuiSession(agent?, terminal?, cwd?))
}

fn serve_options(mut args: impl Iterator<Item = String>) -> Option<Options> {
    let (mut chat, mut cwd, mut state, mut agent, mut program, mut session, mut after_pid) = (None, None, None, None, None, None, None);
    while let Some(flag) = args.next() {
        let value = args.next()?;
        match flag.as_str() {
            "--chat" => chat = Some(value.parse().ok()?),
            "--cwd" => cwd = Some(PathBuf::from(value)),
            "--state-dir" => state = Some(PathBuf::from(value)),
            "--agent" => agent = Some(value.parse::<Agent>().ok()?),
            "--program" => program = Some(PathBuf::from(value)),
            "--session" => session = Some(value),
            "--after-pid" => after_pid = Some(value.parse().ok()?),
            _ => return None,
        }
    }
    Some(Options { chat: chat?, cwd: cwd?, state: state?, agent: agent?, program, session, after_pid })
}

/// A sub-agent labels its own terminal, as nothing else knows its chat: the layout opens it as a chat by them, and leaves
/// ending it to its parent. Unlabelled, it still serves its parent.
fn label_self(o: &Options, hc: &Path) {
    let Some(terminal) = std::env::var_os("HC_TERMINAL_ID") else {
        eprintln!("t4-chat-host: not in a Herdr terminal: the layout can't open this chat");
        return;
    };
    let labels = [format!("t4-chat.chat={}", o.chat), "t4-chat.role=subagent".to_owned(), format!("t4-chat.agent={}", o.agent.id())];
    let labelled = Command::new(hc).arg("label").arg(terminal).args(labels).stdout(Stdio::null()).spawn().and_then(|mut child| {
        // A core that doesn't answer mustn't keep the sub-agent from its parent.
        let until = Instant::now() + LABEL_WITHIN;
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(status.success());
            }
            if Instant::now() >= until {
                child.kill()?;
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    if !labelled.is_ok_and(|ok| ok) {
        eprintln!("t4-chat-host: couldn't label this terminal: the layout can't open this chat");
    }
}

fn main() -> ExitCode {
    let o = match launch(std::env::args().skip(1)) {
        Some(Launch::Serve(o)) => o,
        Some(Launch::Subagent(o, hc)) => {
            label_self(&o, &hc);
            o
        }
        Some(Launch::TuiSession(agent, terminal, cwd)) => {
            return match Terminal::try_from(terminal.as_str()).and_then(|t| tui::find(agent, &t, &cwd, &Dirs::from_env(), &Os)) {
                Ok(found) => {
                    println!("{}", serde_json::to_string(&found).expect("a Found serializes"));
                    ExitCode::SUCCESS
                }
                Err(why) => {
                    eprintln!("{why}");
                    ExitCode::FAILURE
                }
            };
        }
        None => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let chat = o.chat.clone();
    let runtime = tokio::runtime::Runtime::new().expect("a runtime starts");
    let served = runtime.block_on(host::serve(o));
    // Reading stdin blocks a thread that waiting for would keep the host alive.
    runtime.shutdown_background();
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(Error::Taken) => {
            eprintln!("t4-chat-host: chat {chat} already has a host: not starting a second one");
            ExitCode::from(3)
        }
        Err(Error::Io(e)) => {
            eprintln!("t4-chat-host: {e}");
            ExitCode::FAILURE
        }
    }
}
