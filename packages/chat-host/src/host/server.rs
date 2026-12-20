//! The host's clients over a WebSocket on the loopback: a token first, then the chat's records under an ACK window.
use super::protocol::{In, Out, VERSION};
use crate::shell::{Command, Listener};
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes, http};
use tokio_tungstenite::{WebSocketStream, accept_hdr_async};

/// Messages a client may leave unacknowledged. Herdr closes a mod's WebSocket once 8 wait unread.
pub const WINDOW: usize = 4;
/// What one message carries at most, unless one record alone is larger.
pub const MESSAGE_MAX: usize = 8 << 20;
/// What may wait for a client that stopped reading before it's cut off.
pub const BACKLOG_MAX: usize = 64 << 20;
/// How long a connection gets to finish its handshake, and then to say hello.
const HELLO_WITHIN: Duration = Duration::from_secs(5);
/// A pause after a failed accept: out of descriptors, the next would fail at once.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// A client's records waiting for room in its window: when a slot frees, all that waits goes in one message.
#[derive(Debug, Default)]
pub(crate) struct Outbox {
    waiting: VecDeque<Arc<str>>,
    bytes: usize,
    unacked: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Backlogged;

impl Outbox {
    pub fn push(&mut self, record: Arc<str>) -> Result<(), Backlogged> {
        self.bytes += record.len();
        self.waiting.push_back(record);
        if self.bytes > BACKLOG_MAX { Err(Backlogged) } else { Ok(()) }
    }

    pub fn ack(&mut self) {
        self.unacked = self.unacked.saturating_sub(1);
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// A message is waiting and the window has room for it.
    pub fn ready(&self) -> bool {
        self.unacked < WINDOW && !self.waiting.is_empty()
    }

    /// The next message, when the window has room: the records waiting, oldest first, up to the size of one.
    pub fn message(&mut self) -> Option<String> {
        if self.unacked >= WINDOW {
            return None;
        }
        let first = self.waiting.pop_front()?;
        self.bytes -= first.len();
        let mut message = String::from(&*first);
        while let Some(record) = self.waiting.pop_front() {
            if message.len() + 1 + record.len() > MESSAGE_MAX {
                self.waiting.push_front(record);
                break;
            }
            self.bytes -= record.len();
            message.push('\n');
            message.push_str(&record);
        }
        self.unacked += 1;
        Some(message)
    }
}

/// What every client needs to be let in and served.
#[derive(Debug, Clone)]
pub(crate) struct Door {
    pub token: Arc<str>,
    pub chat: Arc<str>,
    pub agent: &'static str,
    pub commands: mpsc::Sender<Command>,
    /// Held by each client: the host waits for all to finish sending once the chat ends.
    pub alive: mpsc::Sender<()>,
}

/// Lets clients in until the task is aborted.
pub(crate) async fn accept(listener: TcpListener, door: Door) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => drop(tokio::spawn(client(stream, door.clone()))),
            Err(_) => sleep(ACCEPT_RETRY).await,
        }
    }
}

/// A web page sends an Origin: only programs on this machine may connect.
fn no_origin(request: &Request, response: Response) -> Result<Response, ErrorResponse> {
    if request.headers().contains_key(http::header::ORIGIN) {
        let mut refused = ErrorResponse::new(None);
        *refused.status_mut() = http::StatusCode::FORBIDDEN;
        return Err(refused);
    }
    Ok(response)
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

async fn hello(ws: &mut WebSocketStream<TcpStream>, token: &str) -> bool {
    let Ok(Some(Ok(Message::Text(text)))) = timeout(HELLO_WITHIN, ws.next()).await else { return false };
    matches!(serde_json::from_str(&text), Ok(In::Hello { token: t }) if same(t.as_bytes(), token.as_bytes()))
}

/// Sends each message the client loop hands it, then closes. Apart, so the loop keeps counting what waits while a
/// client that doesn't read holds a send.
async fn write(mut sink: SplitSink<WebSocketStream<TcpStream>, Message>, mut messages: mpsc::Receiver<String>) {
    while let Some(message) = messages.recv().await {
        if sink.send(Message::Text(Utf8Bytes::from(message))).await.is_err() {
            return;
        }
    }
    let _ = sink.close().await;
}

async fn client(stream: TcpStream, door: Door) {
    let Ok(Ok(mut ws)) = timeout(HELLO_WITHIN, accept_hdr_async(stream, no_origin)).await else { return };
    if !hello(&mut ws, &door.token).await {
        return;
    }
    let _alive = door.alive;
    let mut outbox = Outbox::default();
    let welcome = Out::Welcome { v: VERSION, chat: &door.chat, agent: door.agent }.line();
    let _ = outbox.push(welcome.into());
    let (listener, mut records): (Listener, _) = mpsc::unbounded_channel();
    if door.commands.send(Command::Attach(listener)).await.is_err() {
        return;
    }
    let (sink, mut stream) = ws.split();
    let (messages, sending) = mpsc::channel(1);
    let writer = tokio::spawn(write(sink, sending));
    let mut handoff: Option<oneshot::Receiver<Vec<String>>> = None;
    let mut open = true;
    loop {
        // A hand-off ends the chat before its answer arrives: it still goes out.
        if !open && outbox.is_empty() && handoff.is_none() {
            break;
        }
        tokio::select! {
            permit = messages.reserve(), if outbox.ready() => match (permit, outbox.message()) {
                (Ok(permit), Some(message)) => permit.send(message),
                (Err(_), _) => return,
                (Ok(_), None) => {}
            },
            record = records.recv(), if open => match record {
                Some(record) => if outbox.push(record).is_err() {
                    return eprintln!("t4-chat-host: a client stopped reading, cut off");
                },
                // The chat ended: what waits still goes out.
                None => open = false,
            },
            argv = async { handoff.as_mut().expect("guarded by is_some").await }, if handoff.is_some() => {
                handoff = None;
                if let Ok(argv) = argv {
                    let _ = outbox.push(Out::Handoff { argv: &argv }.line().into());
                }
            }
            message = stream.next() => match message {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<In>(&text) {
                    Ok(In::Ack) => outbox.ack(),
                    Ok(In::Handoff) => {
                        let (reply, wait) = oneshot::channel();
                        if door.commands.send(Command::Handoff(reply)).await.is_ok() {
                            handoff = Some(wait);
                        }
                    }
                    Ok(record) => {
                        if let Some(command) = command(record) {
                            let _ = door.commands.send(command).await;
                        }
                    }
                    Err(e) => eprintln!("t4-chat-host: a client's record can't be read: {e}"),
                },
                Some(Ok(Message::Binary(_) | Message::Ping(_) | Message::Pong(_) | Message::Frame(_))) => {}
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
            },
        }
    }
    drop(messages);
    let _ = writer.await;
}

/// The chat command a client's record asks for; a second hello asks for nothing.
fn command(record: In) -> Option<Command> {
    Some(match record {
        In::Send { text, how } => Command::Send { text, how, from: None },
        In::Cancel { id } => Command::Cancel { id },
        In::Answer { id, answer } => Command::Answer { id, answer },
        In::Stop => Command::Stop,
        In::Set { setting, value } => Command::Set { setting, value },
        In::Close => Command::Close,
        In::Hello { .. } | In::Ack | In::Handoff => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(n: usize) -> impl Iterator<Item = Arc<str>> {
        (0..n).map(|i| Arc::from(format!("r{i}")))
    }

    #[test]
    fn a_client_has_at_most_a_window_of_messages_unread_and_an_ack_sends_all_that_waits_in_one() {
        let mut outbox = Outbox::default();
        let mut sent = Vec::new();
        for record in records(10) {
            outbox.push(record).expect("room");
            sent.extend(outbox.message());
        }
        assert_eq!(sent, ["r0", "r1", "r2", "r3"]);
        assert_eq!(outbox.message(), None);
        outbox.ack();
        assert_eq!(outbox.message().as_deref(), Some("r4\nr5\nr6\nr7\nr8\nr9"));
        assert_eq!((outbox.message(), outbox.bytes), (None, 0));
    }

    #[test]
    fn a_message_stops_short_of_its_size_and_a_client_that_stops_reading_is_cut_off() {
        let mut outbox = Outbox::default();
        let big: Arc<str> = "x".repeat(MESSAGE_MAX / 2 - 1).into();
        for _ in 0..3 {
            outbox.push(big.clone()).expect("room");
        }
        assert_eq!(outbox.message().map(|m| m.len()), Some(MESSAGE_MAX - 1), "two and the newline between them");
        assert_eq!(outbox.message().map(|m| m.len()), Some(big.len()));
        let mut outbox = Outbox { unacked: WINDOW, ..Outbox::default() };
        let pushed: Result<Vec<()>, _> = (0..=BACKLOG_MAX / big.len()).map(|_| outbox.push(big.clone())).collect();
        assert_eq!(pushed, Err(Backlogged));
    }
}
