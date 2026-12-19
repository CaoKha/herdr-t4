//! A live run against the real `claude`: `cargo run --example claude -- <folder> <prompt>`. Prints what the chat would
//! show and allows every permission it's asked for.
use std::io::Write;
use t4_chat_host::adapter::{Answer, Command, How, Setting};
use t4_chat_host::claude::Claude;
use t4_chat_host::shell::{Start, View, spawn};
use t4_chat_host::timeline::{Ask, Body, Change, ItemId, Status, Timeline};
use tokio::sync::mpsc;

enum Seen {
    Permission(ItemId),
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
                    if let Body::Ask(Ask::Permission { .. }) = item.body {
                        let _ = self.0.send(Seen::Permission(id));
                    }
                }
                Change::Status => {
                    println!("\n{:?}", tl.status());
                    if matches!(tl.status(), Status::Idle | Status::Exited(_)) {
                        let _ = self.0.send(Seen::Ended);
                    }
                }
                Change::Remove(_) | Change::Clear | Change::Queue | Change::State => {}
            }
        }
    }
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(cwd), Some(prompt)) = (args.next(), args.next()) else {
        eprintln!("usage: claude <folder> <prompt>");
        std::process::exit(2);
    };
    let (tx, mut seen) = mpsc::unbounded_channel();
    let commands = spawn(Claude::new(None), Start { program: "claude".into(), cwd: cwd.into(), after_pid: None }, Print(tx));
    commands.send(Command::Set { setting: Setting::Model, value: "haiku".into() }).await.expect("running");
    commands.send(Command::Send { text: prompt, how: How::Send, from: None }).await.expect("running");
    while let Some(s) = seen.recv().await {
        match s {
            Seen::Permission(id) => commands.send(Command::Answer { id, answer: Answer::Pick(0) }).await.expect("running"),
            Seen::Ended => break,
        }
    }
    let _ = commands.send(Command::Close).await;
}
