//! The shell around Claude's adapter, against tests/fake-claude.sh.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;
use t4_chat_host::adapter::How;
use t4_chat_host::claude::Claude;
use t4_chat_host::shell::{Command, Start, View, spawn};
use t4_chat_host::timeline::{Body, Change, Exited, Model, Status, Timeline};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(10);

/// The timeline each time it changed.
struct Tap(mpsc::UnboundedSender<Timeline>);

impl View for Tap {
    fn show(&mut self, tl: &Timeline, _: &[Change]) {
        let _ = self.0.send(tl.clone());
    }
}

struct Run {
    commands: mpsc::Sender<Command>,
    seen: mpsc::UnboundedReceiver<Timeline>,
    dir: PathBuf,
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fake() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake-claude.sh")
}

fn start_in(program: PathBuf, session: Option<&str>, after_pid: Option<u32>) -> Run {
    let dir = std::env::temp_dir().join(format!("t4-chat-host-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("a temp dir");
    let (tx, seen) = mpsc::unbounded_channel();
    let commands = spawn(Claude::new(session.map(Into::into)), Start { program, cwd: dir.clone(), after_pid }, Tap(tx));
    Run { commands, seen, dir }
}

fn start(session: Option<&str>, after_pid: Option<u32>) -> Run {
    start_in(fake(), session, after_pid)
}

impl Run {
    async fn until(&mut self, done: impl Fn(&Timeline) -> bool) -> Timeline {
        loop {
            let tl = timeout(WAIT, self.seen.recv()).await.expect("in time").expect("the chat runs");
            if done(&tl) {
                return tl;
            }
        }
    }

    /// Claude answered the initialize: it started, and wrote its argv first.
    async fn started(&mut self) {
        self.until(|tl| !tl.state().models.is_empty()).await;
    }

    /// The turn that showed the person's message ended.
    async fn turn(&mut self) -> Timeline {
        self.until(|tl| *tl.status() == Status::Idle && tl.items().iter().any(|it| matches!(it.body, Body::User { .. }))).await
    }

    async fn exited(&mut self) -> Exited {
        let tl = self.until(|tl| matches!(tl.status(), Status::Exited(_))).await;
        let Status::Exited(e) = tl.status() else { unreachable!("waited for it") };
        e.clone()
    }

    /// The chat ended: its view went.
    async fn ended(&mut self) {
        while timeout(WAIT, self.seen.recv()).await.expect("it ends in time").is_some() {}
    }

    async fn send(&self, text: &str) {
        self.commands.send(Command::Send { text: text.into(), how: How::Send, from: Some("orchestrator".into()) }).await.expect("running");
    }

    async fn handoff(&self) -> Vec<String> {
        let (tx, rx) = oneshot::channel();
        self.commands.send(Command::Handoff(tx)).await.expect("running");
        timeout(WAIT, rx).await.expect("in time").expect("an answer")
    }

    fn pid(&self, file: &str) -> i32 {
        std::fs::read_to_string(self.dir.join(file)).expect("the fake wrote it").trim().parse().expect("a pid")
    }

    fn session(&self) -> String {
        let args = std::fs::read_to_string(self.dir.join("argv")).expect("the fake wrote its argv");
        args.lines().skip_while(|l| *l != "--session-id" && *l != "--resume").nth(1).expect("the session's id").to_owned()
    }
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

#[tokio::test(flavor = "current_thread")]
async fn a_message_shows_with_its_sender_and_the_reply() {
    let mut run = start(None, None);
    run.send("hi").await;
    let tl = run.turn().await;
    assert_eq!(tl.state().models, [Model { id: "opus".into(), name: Some("Opus".into()) }]);
    let bodies: Vec<&Body> = tl.items().iter().map(|it| &it.body).collect();
    assert!(matches!(bodies[..], [Body::User { text, from: Some(f) }, Body::Text { text: reply, .. }] if text == "hi" && f == "orchestrator" && reply == "ok"), "{bodies:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_crash_says_its_code_and_last_stderr_line_and_the_chat_still_hands_off() {
    let mut run = start(None, None);
    run.send("crash").await;
    assert_eq!(run.exited().await, Exited { code: Some(3), why: Some("boom: out of luck".into()) });
    assert_eq!(run.handoff().await, [fake().display().to_string(), "--resume".into(), run.session()], "the message was taken before the crash");
}

#[tokio::test(flavor = "current_thread")]
async fn a_missing_command_is_an_exit_that_says_so() {
    let mut run = start_in("/nonexistent/claude".into(), None, None);
    let e = run.exited().await;
    assert!(e.code.is_none() && e.why.is_some_and(|w| w.contains("/nonexistent/claude")));
}

#[tokio::test(flavor = "current_thread")]
async fn handoff_starts_a_new_chats_session_by_id_and_resumes_it_after_a_turn() {
    let mut run = start(None, None);
    run.started().await;
    assert_eq!(run.handoff().await, [fake().display().to_string(), "--session-id".into(), run.session()]);
    assert!(!alive(run.pid("pid")), "Claude is gone before the terminal UI opens its session");

    let mut run = start(None, None);
    run.send("hi").await;
    run.turn().await;
    assert_eq!(run.handoff().await, [fake().display().to_string(), "--resume".into(), run.session()]);
}

#[tokio::test(flavor = "current_thread")]
async fn a_continued_chat_waits_for_the_terminal_ui_to_go_then_resumes() {
    let mut tui = std::process::Command::new("sleep").arg("0.5").spawn().expect("sleep runs");
    let pid = tui.id();
    let gone = Arc::new(AtomicBool::new(false));
    let flag = gone.clone();
    std::thread::spawn(move || {
        let _ = tui.wait();
        flag.store(true, Relaxed);
    });
    let mut run = start(Some("s-42"), Some(pid));
    run.send("hi").await;
    let tl = run.turn().await;
    assert!(gone.load(Relaxed), "Claude started only once the terminal UI had ended");
    assert!(matches!(&tl.items()[0].body, Body::User { text, .. } if text == "hi"), "a message sent while waiting goes once it starts");
    let args = std::fs::read_to_string(run.dir.join("argv")).expect("argv");
    assert!(args.contains("--resume\ns-42"), "{args}");
}

#[tokio::test(flavor = "current_thread")]
async fn close_while_waiting_for_the_terminal_ui_ends_the_chat() {
    let mut run = start(Some("s-42"), Some(std::process::id()));
    run.commands.send(Command::Close).await.expect("waiting");
    run.ended().await;
    assert!(!run.dir.join("argv").exists(), "Claude never started");
}

#[tokio::test(flavor = "current_thread")]
async fn close_ends_the_tools_claude_left_running() {
    let mut run = start(None, None);
    run.send("orphan").await;
    run.turn().await;
    let orphan = run.pid("orphan");
    assert!(alive(orphan));
    run.commands.send(Command::Close).await.expect("running");
    run.ended().await;
    assert!(!alive(orphan), "the background sleep went with Claude");
}

#[tokio::test(flavor = "current_thread")]
async fn an_exit_shows_though_a_tool_holds_claudes_output_open_and_the_tool_goes() {
    let mut run = start(None, None);
    run.send("detach").await;
    assert_eq!(run.exited().await.code, Some(5));
    assert!(!alive(run.pid("orphan")));
}

#[tokio::test(flavor = "current_thread")]
async fn a_line_that_isnt_utf8_is_skipped_on_either_output() {
    let mut run = start(None, None);
    run.send("garbled").await;
    let tl = run.turn().await;
    assert!(tl.items().iter().any(|it| matches!(&it.body, Body::Text { text, .. } if text == "ok")), "Claude still runs and its stderr is still read");
}
