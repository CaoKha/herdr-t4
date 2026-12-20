//! The shell around Codex's adapter, against tests/fake-codex.sh.
use std::path::PathBuf;
use std::time::Duration;
use t4_chat_host::adapter::{Answer, How};
use t4_chat_host::codex::Codex;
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

async fn until(seen: &mut mpsc::UnboundedReceiver<Timeline>, done: impl Fn(&Timeline) -> bool) -> Timeline {
    loop {
        let tl = timeout(WAIT, seen.recv()).await.expect("in time").expect("the chat runs");
        if done(&tl) {
            return tl;
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_turn_asks_is_answered_and_the_terminal_ui_resumes_its_thread() {
    let dir = std::env::temp_dir().join(format!("t4-chat-host-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("a temp dir");
    let program = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake-codex.sh");
    let (tx, mut seen) = mpsc::unbounded_channel();
    let commands = spawn(Codex::new(dir.clone(), None), Start { program: program.clone(), cwd: dir.clone(), after_pid: None }, Tap(tx));
    commands.send(Command::Send { text: "go".into(), how: How::Send, from: None }).await.expect("running");
    let tl = until(&mut seen, |tl| tl.items().iter().any(|it| matches!(it.body, Body::Ask(_)))).await;
    let ask = tl.items().iter().find(|it| matches!(it.body, Body::Ask(_))).expect("the ask").id;
    commands.send(Command::Answer { id: ask, answer: Answer::Pick(0) }).await.expect("running");
    until(&mut seen, |tl| !tl.busy() && tl.items().iter().any(|it| matches!(&it.body, Body::Text { text, .. } if text == "done"))).await;
    assert_eq!(std::fs::read_to_string(dir.join("answered")).expect("answered"), "{\"id\":0,\"result\":{\"decision\":\"accept\"}}\n");
    let (reply, answer) = oneshot::channel();
    commands.send(Command::Handoff(reply)).await.expect("running");
    assert_eq!(timeout(WAIT, answer).await.expect("in time").expect("an answer"), [program.display().to_string(), "resume".into(), "--no-daemon".into(), "t-9".into()]);
    let _ = std::fs::remove_dir_all(&dir);
}
