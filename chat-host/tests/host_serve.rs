//! The host binary against tests/fake-claude.sh: its registry, its clients over the WebSocket and its terminal.
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{WebSocketStream, client_async};

const WAIT: Duration = Duration::from_secs(10);
const WINDOW: usize = 4;

/// A folder of its own, removed after the test.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("t4-chat-host-serve-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("a temp dir");
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn serve(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_t4-chat-host"));
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake-claude.sh");
    c.args(["serve", "--chat", "c-1", "--agent", "claude"]).arg("--cwd").arg(dir).arg("--state-dir").arg(dir.join("state")).arg("--program").arg(fake);
    c.env_remove("HC_TERMINAL_ID").env("HERDR_PANE_ID", "p-host").env("HERDR_SOCKET_PATH", "/s").env("HERDR_ENV", "1");
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    c
}

fn entry(dir: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(dir.join("state/chats/c-1.json")).ok()?).ok()
}

/// The host, once its registry says where it listens.
async fn start(dir: &Path) -> (Child, Value) {
    let child = serve(dir).spawn().expect("the host starts");
    let entry = timeout(WAIT, async {
        loop {
            if let Some(e) = entry(dir).filter(|e| e["port"].is_u64()) {
                return e;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("a registry entry in time");
    (child, entry)
}

struct Client(WebSocketStream<TcpStream>);

impl Client {
    async fn connect(entry: &Value, token: &str) -> Self {
        let port = entry["port"].as_u64().expect("a port");
        let stream = TcpStream::connect(("127.0.0.1", u16::try_from(port).expect("a port"))).await.expect("it listens");
        let (ws, _) = client_async(format!("ws://127.0.0.1:{port}/"), stream).await.expect("a handshake");
        let mut client = Self(ws);
        client.send(json!({ "t": "hello", "token": token })).await;
        client
    }

    async fn send(&mut self, record: Value) {
        self.0.send(Message::text(record.to_string())).await.expect("sent");
    }

    /// One message's records, or None once the host closed the connection.
    async fn message(&mut self) -> Option<Vec<Value>> {
        loop {
            match timeout(WAIT, self.0.next()).await.expect("a message in time") {
                Some(Ok(Message::Text(text))) => return Some(text.lines().map(|l| serde_json::from_str(l).expect("JSON")).collect()),
                Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_) | Message::Frame(_))) => {}
                Some(Ok(Message::Close(_)) | Err(_)) | None => return None,
            }
        }
    }

    /// Records, each message acknowledged, until one matches.
    async fn until(&mut self, done: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut seen = Vec::new();
        loop {
            let records = self.message().await.expect("the host still sends");
            self.send(json!({ "t": "ack" })).await;
            let found = records.iter().any(&done);
            seen.extend(records);
            if found {
                return seen;
            }
        }
    }
}

fn phase(record: &Value, phase: &str) -> bool {
    record["t"] == "status" && record["status"]["phase"] == phase
}

impl Client {
    /// A turn's records, from its start to its end: one message can hold both.
    async fn turn(&mut self) -> Vec<Value> {
        let mut seen = self.until(|r| phase(r, "busy")).await;
        let start = seen.iter().position(|r| phase(r, "busy")).expect("a start");
        if !seen[start..].iter().any(|r| phase(r, "idle")) {
            seen.extend(self.until(|r| phase(r, "idle")).await);
        }
        seen
    }
}

#[tokio::test]
async fn a_client_gets_the_chat_drives_the_agent_and_hands_it_off() {
    let dir = Dir::new();
    let (mut host, entry) = start(&dir.0).await;
    assert_eq!((entry["agent"].as_str(), entry["session"].is_null()), (Some("claude"), true));
    assert_eq!(entry["exe"].as_str().map(PathBuf::from), std::fs::canonicalize(env!("CARGO_BIN_EXE_t4-chat-host")).ok());
    let mut client = Client::connect(&entry, entry["token"].as_str().expect("a token")).await;
    let first = client.until(|r| r["t"] == "snapshot").await;
    assert_eq!(first[0], json!({ "t": "welcome", "v": 1, "chat": "c-1", "agent": "Claude Code" }));

    client.send(json!({ "t": "send", "text": "hi", "how": "send" })).await;
    let turn = client.turn().await;
    let put = |kind: &str| turn.iter().find(|r| r["t"] == "put" && r["item"]["kind"] == kind).map(|r| r["item"]["text"].clone());
    assert_eq!((put("user"), put("text")), (Some(json!("hi")), Some(json!("ok"))), "{turn:?}");
    // The agent has a session of its own, and none of the host pane's Herdr variables: its hooks don't report there.
    let read = |f: &str| std::fs::read_to_string(dir.0.join(f)).expect("the fake wrote it");
    assert_eq!(read("sid").trim(), read("pid").trim());
    let env = read("env");
    assert!(env.lines().any(|l| l == "HERDR_CHAT_HOST=1") && !env.contains("HERDR_PANE_ID") && !env.contains("HERDR_SOCKET_PATH"), "{env}");

    let session = timeout(WAIT, async {
        loop {
            if let Some(s) = entry_of(&dir.0)["session"].as_str().map(str::to_owned) {
                return s;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the conversation saved, in the registry");
    client.send(json!({ "t": "handoff" })).await;
    let handoff = client.until(|r| r["t"] == "handoff").await;
    let argv = &handoff.last().expect("a record")["argv"];
    assert_eq!(argv.as_array().map(|a| &a[1..]), Some(&[json!("--resume"), json!(session)][..]));
    assert_eq!(timeout(WAIT, host.wait()).await.expect("it exits").expect("a status").code(), Some(0));
    let ended = entry_of(&dir.0);
    assert_eq!((ended["pid"].is_null(), ended["exe"].is_null(), ended["port"].is_null(), ended["session"].as_str()), (true, true, true, Some(session.as_str())));
}

#[tokio::test]
async fn a_long_output_is_whole_in_the_hosts_file_until_it_ends() {
    let dir = Dir::new();
    // A host that was killed left its run's outputs: the next one's ids start again.
    let stale = dir.0.join("state/chats/c-1.out/1.txt");
    std::fs::create_dir_all(stale.parent().expect("a folder")).expect("the old run's folder");
    std::fs::write(&stale, "old").expect("an old output");
    let (mut host, entry) = start(&dir.0).await;
    assert!(!stale.exists(), "a new run starts with no outputs");
    let mut client = Client::connect(&entry, entry["token"].as_str().expect("a token")).await;
    client.until(|r| r["t"] == "snapshot").await;
    client.send(json!({ "t": "send", "text": "long", "how": "send" })).await;
    let turn = client.turn().await;
    let tool = turn.iter().rev().find(|r| r["t"] == "put" && r["item"]["kind"] == "tool").map(|r| &r["item"]).expect("a tool");
    assert_eq!((tool["lines"].as_u64(), tool.get("full")), (Some(30), None), "{tool}");
    let file = dir.0.join(format!("state/chats/c-1.out/{}.txt", tool["id"]));
    let whole: Vec<String> = (1..=30).map(|i| i.to_string()).collect();
    assert_eq!(std::fs::read_to_string(&file).expect("the whole output"), whole.join("\n"));
    client.send(json!({ "t": "close" })).await;
    assert_eq!(timeout(WAIT, host.wait()).await.expect("it exits").expect("a status").code(), Some(0));
    assert!(!dir.0.join("state/chats/c-1.out").exists(), "the run's outputs go with it");
}

fn entry_of(dir: &Path) -> Value {
    entry(dir).expect("an entry")
}

#[tokio::test]
async fn a_client_that_doesnt_acknowledge_gets_a_window_of_messages_then_the_rest_in_one() {
    let dir = Dir::new();
    let (_host, entry) = start(&dir.0).await;
    let token = entry["token"].as_str().expect("a token");
    let mut slow = Client::connect(&entry, token).await;
    let mut other = Client::connect(&entry, token).await;
    other.until(|r| r["t"] == "snapshot").await;
    other.send(json!({ "t": "send", "text": "flood", "how": "send" })).await;
    // The other client sees the turn end: by then all the slow one hasn't been sent waits for it.
    other.turn().await;
    // A busy host puts several records in one message, so the turn may fit in the window.
    let ended = |seen: &[Vec<Value>]| seen.iter().flatten().any(|r| phase(r, "idle"));
    let mut seen = Vec::new();
    while seen.len() < WINDOW && !ended(&seen) {
        seen.push(slow.message().await.expect("a message"));
    }
    if !ended(&seen) {
        slow.send(json!({ "t": "ack" })).await;
        let rest = slow.message().await.expect("the rest");
        assert!(rest.len() > 1 && rest.iter().any(|r| phase(r, "idle")), "{seen:?} then {rest:?}");
    }
}

#[tokio::test]
async fn a_hand_off_after_the_agent_exited_ends_the_host() {
    let dir = Dir::new();
    let (mut host, entry) = start(&dir.0).await;
    let mut client = Client::connect(&entry, entry["token"].as_str().expect("a token")).await;
    client.until(|r| r["t"] == "snapshot").await;
    client.send(json!({ "t": "send", "text": "crash", "how": "send" })).await;
    client.until(|r| phase(r, "exited")).await;
    client.send(json!({ "t": "handoff" })).await;
    client.until(|r| r["t"] == "handoff").await;
    assert_eq!(timeout(WAIT, host.wait()).await.expect("it exits").expect("a status").code(), Some(0));
    assert!(entry_of(&dir.0)["port"].is_null());
}

#[tokio::test]
async fn a_wrong_token_a_web_page_and_a_second_host_are_refused() {
    let dir = Dir::new();
    let (_host, entry) = start(&dir.0).await;
    let mut wrong = Client::connect(&entry, "nope").await;
    assert_eq!(wrong.message().await, None);

    let port = entry["port"].as_u64().expect("a port");
    let mut request = format!("ws://127.0.0.1:{port}/").into_client_request().expect("a request");
    request.headers_mut().insert("origin", "https://example.com".parse().expect("a header"));
    let stream = TcpStream::connect(("127.0.0.1", u16::try_from(port).expect("a port"))).await.expect("it listens");
    assert!(client_async(request, stream).await.is_err());

    let second = serve(&dir.0).output().await.expect("it runs");
    assert_eq!(second.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&second.stderr).contains("already has a host"));
}

#[tokio::test]
async fn hc_send_reaches_the_agent_and_the_terminal_shows_status_and_transcript() {
    let dir = Dir::new();
    let (mut host, entry) = start(&dir.0).await;
    let mut client = Client::connect(&entry, entry["token"].as_str().expect("a token")).await;
    client.until(|r| r["t"] == "snapshot").await;
    let mut stdin = host.stdin.take().expect("stdin");
    stdin.write_all(b"\x1b[200~<hc from=\"t7 review\">look</hc>\x1b[201~\r").await.expect("written");
    let turn = client.until(|r| r["t"] == "put" && r["item"]["kind"] == "text").await;
    assert!(turn.iter().any(|r| r["item"]["kind"] == "user" && r["item"]["from"] == "t7 review" && r["item"]["text"] == "look"), "{turn:?}");
    // The text and the turn's end can come in one message.
    if !turn.iter().any(|r| phase(r, "idle")) {
        client.until(|r| phase(r, "idle")).await;
    }
    client.send(json!({ "t": "close" })).await;
    assert_eq!(timeout(WAIT, host.wait()).await.expect("it exits").expect("a status").code(), Some(0));
    let mut out = String::new();
    host.stdout.take().expect("stdout").read_to_string(&mut out).await.expect("read");
    for part in ["\x1b]7501;state=working:app=claude\x1b\\", "\x1b]7501;state=done:app=claude\x1b\\", "> [t7 review] look\r\n", "ok\r\n", "\x1b]0;look\x07"] {
        assert!(out.contains(part), "{part:?} in {out:?}");
    }
}

#[tokio::test]
async fn a_sub_agent_makes_its_own_chat_in_its_folder_and_labels_its_terminal() {
    let dir = Dir::new();
    let hc = dir.0.join("hc");
    std::fs::write(&hc, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$(dirname \"$0\")/labelled\"\n").expect("a fake hc");
    std::fs::set_permissions(&hc, std::os::unix::fs::PermissionsExt::from_mode(0o755)).expect("an executable hc");
    let fake = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fake-claude.sh");
    let mut host = Command::new(env!("CARGO_BIN_EXE_t4-chat-host"))
        .args(["run", "--agent", "claude"])
        .arg("--program")
        .arg(fake)
        .arg("--hc")
        .arg(&hc)
        .current_dir(&dir.0)
        .env("HERDR_APP_HOME", dir.0.join("app"))
        .env("HC_TERMINAL_ID", "t9")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("the host starts");
    let chats = dir.0.join("app/data/herdr-t4/chats");
    let (chat, entry) = timeout(WAIT, async {
        loop {
            let found = std::fs::read_dir(&chats).into_iter().flatten().flatten().find_map(|f| {
                let chat = f.path().file_name()?.to_str()?.strip_suffix(".json")?.to_owned();
                let entry: Value = serde_json::from_slice(&std::fs::read(f.path()).ok()?).ok()?;
                entry["port"].is_u64().then_some((chat, entry))
            });
            if let Some(found) = found {
                return found;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("a registry entry in time");
    let labelled = std::fs::read_to_string(dir.0.join("labelled")).expect("it labelled its terminal");
    assert_eq!(labelled.lines().collect::<Vec<_>>(), ["label", "t9", &format!("t4-chat.chat={chat}"), "t4-chat.role=subagent", "t4-chat.agent=claude"]);
    let mut client = Client::connect(&entry, entry["token"].as_str().expect("a token")).await;
    client.until(|r| r["t"] == "snapshot").await;
    client.send(json!({ "t": "close" })).await;
    assert_eq!(timeout(WAIT, host.wait()).await.expect("it exits").expect("a status").code(), Some(0));
}
