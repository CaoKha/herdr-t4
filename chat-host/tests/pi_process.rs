//! The shell around Pi's adapter, against tests/fake-pi.sh.
use std::path::PathBuf;
use std::time::Duration;
use t4_chat_host::adapter::How;
use t4_chat_host::pi::Pi;
use t4_chat_host::shell::{Command, Start, View, spawn};
use t4_chat_host::timeline::{Body, Change, Timeline};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(10);

struct Tap(mpsc::UnboundedSender<Timeline>);

impl View for Tap {
    fn show(&mut self, tl: &Timeline, _: &[Change]) {
        let _ = self.0.send(tl.clone());
    }
}

fn asking(tl: &Timeline) -> bool {
    tl.items().iter().any(|it| matches!(it.body, Body::Ask(_)))
}

#[tokio::test(flavor = "current_thread")]
async fn a_dialog_closes_when_pi_stops_waiting_and_the_terminal_ui_opens_the_session() {
    let dir = std::env::temp_dir().join(format!("t4-chat-host-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("a temp dir");
    let program = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake-pi.sh");
    let (tx, mut seen) = mpsc::unbounded_channel();
    let commands = spawn(Pi::new(dir.clone(), None), Start { program: program.clone(), cwd: dir.clone(), after_pid: None }, Tap(tx));
    commands.send(Command::Send { text: "ask".into(), how: How::Send, from: None }).await.expect("running");
    let mut asked = false;
    loop {
        let tl = timeout(WAIT, seen.recv()).await.expect("the dialog closes in time").expect("the chat runs");
        asked |= asking(&tl);
        if asked && !asking(&tl) {
            break;
        }
    }
    assert!(!dir.join("answered").exists(), "Pi answers itself: the chat says nothing");
    let (reply, answer) = oneshot::channel();
    commands.send(Command::Handoff(reply)).await.expect("running");
    assert_eq!(timeout(WAIT, answer).await.expect("in time").expect("an answer"), [program.display().to_string(), "--session".into(), "/s/1.jsonl".into()]);
    let _ = std::fs::remove_dir_all(&dir);
}
