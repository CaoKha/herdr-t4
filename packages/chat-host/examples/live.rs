//! A live run against a real agent: `cargo run --example live -- claude|pi <folder> <prompt>`. Prints what the chat
//! would show, allows every permission, takes a dialog's first option and closes an input.
use std::io::Write;
use t4_chat_host::adapter::{Adapter, Answer, How, Setting};
use t4_chat_host::claude::Claude;
use t4_chat_host::pi::Pi;
use t4_chat_host::shell::{Command, Start, View, spawn};
use t4_chat_host::timeline::{Ask, Body, Change, ItemId, Status, Timeline};
use tokio::sync::mpsc;

enum Seen {
    Ask(ItemId, Answer),
    Ended,
}

struct Print(mpsc::UnboundedSender<Seen>);

impl View for Print {
    fn show(&mut self, tl: &Timeline, changes: &[Change]) {
        for change in changes {
            match *change {
                Change::Append { id, from } => {
                    if let Some(Body::Text { text, .. }) = tl.item(id).map(|it| &it.body) {
                        print!("{}", &text[from..]);
                        let _ = std::io::stdout().flush();
                    }
                }
                Change::Put(id) => {
                    let Some(item) = tl.item(id) else { continue };
                    println!("\n{:?}", item.body);
                    let answer = match &item.body {
                        Body::Ask(Ask::Permission { .. } | Ask::Choose { .. }) => Answer::Pick(0),
                        Body::Ask(Ask::Question { .. } | Ask::Input { .. }) => Answer::Dismiss,
                        Body::User { .. } | Body::Text { .. } | Body::Tool(_) | Body::Notice { .. } => continue,
                    };
                    let _ = self.0.send(Seen::Ask(id, answer));
                }
                Change::Status => {
                    println!("\n{:?}", tl.status());
                    if matches!(tl.status(), Status::Idle | Status::Exited(_)) {
                        let _ = self.0.send(Seen::Ended);
                    }
                }
                Change::Remove(_) | Change::Clear | Change::Queue | Change::State | Change::Output(..) => {}
            }
        }
    }
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(agent), Some(cwd), Some(prompt)) = (args.next(), args.next(), args.next()) else {
        eprintln!("usage: live claude|pi <folder> <prompt>");
        std::process::exit(2);
    };
    match agent.as_str() {
        "claude" => run(Claude::new(None), "claude", Some("haiku"), cwd, prompt).await,
        "pi" => run(Pi::new(cwd.clone().into(), None), "pi", None, cwd, prompt).await,
        other => eprintln!("no agent {other}"),
    }
}

/// `model`: a cheap one, where the agent's names are known.
async fn run(adapter: impl Adapter, program: &str, model: Option<&str>, cwd: String, prompt: String) {
    let (tx, mut seen) = mpsc::unbounded_channel();
    let commands = spawn(adapter, Start { program: program.into(), cwd: cwd.into(), after_pid: None }, Print(tx));
    if let Some(model) = model {
        commands.send(Command::Set { setting: Setting::Model, value: model.into() }).await.expect("running");
    }
    commands.send(Command::Send { text: prompt, how: How::Send, from: None }).await.expect("running");
    while let Some(s) = seen.recv().await {
        match s {
            Seen::Ask(id, answer) => commands.send(Command::Answer { id, answer }).await.expect("running"),
            Seen::Ended => break,
        }
    }
    let _ = commands.send(Command::Close).await;
}
