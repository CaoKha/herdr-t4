//! `t4-chat-host serve --chat <id> --cwd <dir> --state-dir <dir> --agent claude|pi [--program <path>] [--session <s>]
//! [--after-pid <pid>]`
use std::path::PathBuf;
use std::process::ExitCode;
use t4_chat_host::host::{self, Agent, Error, Options};

const USAGE: &str = "usage: t4-chat-host serve --chat <id> --cwd <dir> --state-dir <dir> --agent claude|pi [--program <path>] [--session <s>] [--after-pid <pid>]";

fn options(mut args: impl Iterator<Item = String>) -> Option<Options> {
    if args.next().as_deref() != Some("serve") {
        return None;
    }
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

fn main() -> ExitCode {
    let Some(o) = options(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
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
