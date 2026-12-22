//! What the chat shows, and its one owner. An adapter calls it as its agent speaks; each call records what it changed,
//! by id only, and the host reads what to send from here.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;

/// A tool's output in its card: its last lines. The rest is in the host's file, opened in a terminal.
pub const SHOWN_LINES: usize = 20;
/// The most of a tool's output its card keeps, whichever comes first with `SHOWN_LINES`.
pub const SHOWN_BYTES: usize = 16 * 1024;

/// A message or an item, named once by the timeline and never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(u32);

impl std::fmt::Display for ItemId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChoiceKind {
    Allow,
    AllowAlways,
    Deny,
}

/// One of a permission's choices, answered by its place in the list (`Answer::Pick`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub label: String,
    pub kind: ChoiceKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuestionOption {
    pub label: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Question {
    pub text: String,
    pub header: Option<String>,
    pub options: Vec<QuestionOption>,
    pub multiple: bool,
    /// The person may type an answer of their own.
    pub other: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask {
    /// `call`: the tool card it's for; `input`: what the tool would get, which is what the person approves.
    Permission { tool: String, call: Option<ItemId>, title: String, input: Value, choices: Vec<Choice> },
    Question { questions: Vec<Question> },
    /// An extension's own dialog (Pi's select and confirm), answered by an option's place.
    Choose { title: String, message: Option<String>, options: Vec<String> },
    /// An extension's input or editor, answered by the text.
    Input { title: String, placeholder: Option<String>, prefill: Option<String>, multiline: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolStatus {
    Running,
    Ok,
    Failed,
    Stopped,
}

/// A tool call, as far as its agent has described it.
/// On the wire: null, the name, or the known call.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Call {
    /// Its result came before the call.
    Unknown,
    /// Its name, while its input streams.
    Named(String),
    Known(Known),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Known {
    pub name: String,
    /// What it does in a line. None: shown by its name.
    pub title: Option<String>,
    /// The files it reads or changes.
    pub paths: Vec<String>,
    /// A successful call changes `paths`.
    pub edits: bool,
    pub input: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tool {
    /// The tool whose sub-agent made this call.
    pub parent: Option<ItemId>,
    pub call: Call,
    pub status: ToolStatus,
    /// The output's last lines, up to `SHOWN_BYTES`.
    pub output: String,
    pub lines: usize,
    /// Its card shows only part of the output; the whole is in the host's file.
    pub shortened: bool,
}

impl Tool {
    /// The files the call changed.
    pub fn edited(&self) -> &[String] {
        match &self.call {
            Call::Known(k) if k.edits && self.status == ToolStatus::Ok => &k.paths,
            Call::Known(_) | Call::Named(_) | Call::Unknown => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    /// A message the agent took: the chat's, or another sender's (`hc send`), named by `from`.
    User { text: String, from: Option<String> },
    /// `parent`: the tool whose sub-agent said it.
    Text { parent: Option<ItemId>, thinking: bool, text: String },
    Tool(Tool),
    Ask(Ask),
    /// A notice with a key replaces the last one with that key (a retry's attempts).
    Notice {
        level: Level,
        text: String,
        #[serde(skip)]
        key: Option<&'static str>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub id: ItemId,
    #[serde(flatten)]
    pub body: Body,
}

/// A message sent to the agent that it hasn't taken yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Message {
    pub id: ItemId,
    pub text: String,
    pub from: Option<String>,
    /// It waits behind the work under way, in the queue the chat shows.
    pub queued: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Usage {
    pub context_tokens: Option<u64>,
    pub context_window: Option<u64>,
    pub cost: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Model {
    pub id: String,
    /// None: shown by its id.
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mode {
    pub id: String,
    pub label: String,
}

/// What the chat's header and pickers show.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct AgentState {
    pub title: Option<String>,
    pub model: Option<String>,
    pub models: Vec<Model>,
    pub mode: Option<String>,
    pub modes: Vec<Mode>,
    pub usage: Usage,
    /// What a message can start with as `/name`.
    pub commands: Vec<Command>,
}

/// A skill, a prompt or a command the agent runs when a message starts with `/name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Command {
    pub name: String,
    pub description: Option<String>,
}

impl Command {
    /// An empty description is none.
    pub fn new(name: String, description: Option<String>) -> Self {
        Self { name, description: description.filter(|d| !d.is_empty()) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Exited {
    pub code: Option<i32>,
    pub why: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum Status {
    /// The host runs; the agent doesn't yet.
    #[default]
    Starting,
    /// The terminal UI that has the conversation open must close first.
    Waiting { pid: u32 },
    Idle,
    Busy,
    Exited(Exited),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    End,
    Stopped,
}

/// What a call changed. The content is read from the timeline, but for a long output, which it doesn't keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The item is new or different: send it whole.
    Put(ItemId),
    /// The item's text grew from this byte on.
    Append { id: ItemId, from: usize },
    Remove(ItemId),
    /// Every item went.
    Clear,
    Queue,
    State,
    Status,
    /// The tool's whole output, when its card shows only the end.
    Output(ItemId, Arc<str>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Timeline {
    items: Vec<Item>,
    sent: Vec<Message>,
    state: AgentState,
    status: Status,
    changes: Vec<Change>,
    last_id: u32,
}

impl Timeline {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.at(id).map(|i| &self.items[i])
    }

    /// Messages waiting behind the work under way, in order.
    pub fn queue(&self) -> impl Iterator<Item = &Message> {
        self.sent.iter().filter(|m| m.queued)
    }

    pub fn state(&self) -> &AgentState {
        &self.state
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn busy(&self) -> bool {
        self.status == Status::Busy
    }

    pub fn tool(&self, id: ItemId) -> Option<&Tool> {
        match self.item(id) {
            Some(Item { body: Body::Tool(t), .. }) => Some(t),
            _ => None,
        }
    }

    pub fn ask(&self, id: ItemId) -> Option<&Ask> {
        match self.item(id) {
            Some(Item { body: Body::Ask(a), .. }) => Some(a),
            _ => None,
        }
    }

    /// What changed since the last time, in order.
    pub fn take_changes(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.changes)
    }

    fn issue(&mut self) -> ItemId {
        self.last_id = self.last_id.checked_add(1).expect("a chat has fewer than 4 billion items");
        ItemId(self.last_id)
    }

    /// Recent items are the ones that change: the search starts at the end.
    fn at(&self, id: ItemId) -> Option<usize> {
        self.items.iter().rposition(|it| it.id == id)
    }

    fn push(&mut self, body: Body) -> ItemId {
        let id = self.issue();
        self.items.push(Item { id, body });
        self.changes.push(Change::Put(id));
        id
    }

    fn remove(&mut self, at: usize) {
        let id = self.items.remove(at).id;
        self.changes.push(Change::Remove(id));
    }

    fn body_mut(&mut self, id: ItemId) -> Option<&mut Body> {
        let at = self.at(id)?;
        Some(&mut self.items[at].body)
    }

    fn tool_mut(&mut self, id: ItemId) -> Option<&mut Tool> {
        match self.body_mut(id) {
            Some(Body::Tool(t)) => Some(t),
            _ => None,
        }
    }

    /// A message the agent hasn't taken yet. `queued`: it waits behind the work under way.
    pub fn send(&mut self, text: String, from: Option<String>, queued: bool) -> ItemId {
        let id = self.issue();
        self.sent.push(Message { id, text, from, queued });
        if queued {
            self.changes.push(Change::Queue);
        }
        id
    }

    pub fn sent(&self, id: ItemId) -> Option<&Message> {
        self.sent.iter().find(|m| m.id == id)
    }

    /// The agent put the message behind the work under way.
    pub fn hold(&mut self, id: ItemId) {
        if let Some(m) = self.sent.iter_mut().find(|m| m.id == id && !m.queued) {
            m.queued = true;
            self.changes.push(Change::Queue);
        }
    }

    fn take_sent(&mut self, id: ItemId) -> Option<Message> {
        let at = self.sent.iter().position(|m| m.id == id)?;
        let m = self.sent.remove(at);
        if m.queued {
            self.changes.push(Change::Queue);
        }
        Some(m)
    }

    /// The agent took the message: it shows.
    pub fn echo(&mut self, id: ItemId) {
        if let Some(Message { id, text, from, .. }) = self.take_sent(id) {
            self.items.push(Item { id, body: Body::User { text, from } });
            self.changes.push(Change::Put(id));
        }
    }

    /// A message the agent took that the host didn't send (an extension's).
    pub fn add_user(&mut self, text: String) -> ItemId {
        self.push(Body::User { text, from: None })
    }

    /// The agent won't take the message.
    pub fn unsend(&mut self, id: ItemId) {
        self.take_sent(id);
    }

    pub fn add_text(&mut self, parent: Option<ItemId>, thinking: bool, text: &str) -> ItemId {
        self.push(Body::Text { parent, thinking, text: text.to_owned() })
    }

    pub fn append(&mut self, id: ItemId, delta: &str) {
        if let Some(Body::Text { text, .. }) = self.body_mut(id) {
            let from = text.len();
            text.push_str(delta);
            self.changes.push(Change::Append { id, from });
        }
    }

    /// The text's final copy.
    pub fn replace(&mut self, id: ItemId, full: &str) {
        if let Some(Body::Text { text, .. }) = self.body_mut(id)
            && text != full
        {
            full.clone_into(text);
            self.changes.push(Change::Put(id));
        }
    }

    /// While nothing works (a late call after a stop), nothing shows as running.
    pub fn add_tool(&mut self, parent: Option<ItemId>, call: Call) -> ItemId {
        let status = if self.busy() { ToolStatus::Running } else { ToolStatus::Stopped };
        self.push(Body::Tool(Tool { parent, call, status, output: String::new(), lines: 0, shortened: false }))
    }

    /// More of the call is known.
    pub fn set_call(&mut self, id: ItemId, call: Call) {
        if let Some(t) = self.tool_mut(id) {
            t.call = call;
            self.changes.push(Change::Put(id));
        }
    }

    pub fn finish_tool(&mut self, id: ItemId, ok: bool, output: &str) {
        let output = output.trim_end_matches(['\r', '\n']);
        let lines: Vec<&str> = if output.is_empty() { Vec::new() } else { output.lines().collect() };
        let mut shown = lines[lines.len().saturating_sub(SHOWN_LINES)..].join("\n");
        let mut shortened = lines.len() > SHOWN_LINES;
        if shown.len() > SHOWN_BYTES {
            let mut at = shown.len() - SHOWN_BYTES;
            while !shown.is_char_boundary(at) {
                at += 1;
            }
            shown = shown.split_off(at);
            if shown.starts_with('\n') {
                shown.remove(0);
            }
            shortened = true;
        }
        if let Some(t) = self.tool_mut(id) {
            t.status = if ok { ToolStatus::Ok } else { ToolStatus::Failed };
            t.output = shown;
            t.lines = lines.len();
            t.shortened = shortened;
            self.changes.push(Change::Put(id));
            if shortened {
                self.changes.push(Change::Output(id, output.into()));
            }
        }
    }

    pub fn open_ask(&mut self, ask: Ask) -> ItemId {
        self.push(Body::Ask(ask))
    }

    /// Answered, withdrawn, or no longer waited for.
    pub fn close_ask(&mut self, id: ItemId) {
        if let Some(at) = self.at(id).filter(|&at| matches!(self.items[at].body, Body::Ask(_))) {
            self.remove(at);
        }
    }

    fn keyed_notice(&self, key: &str) -> Option<usize> {
        self.items.iter().rposition(|it| matches!(it.body, Body::Notice { key: Some(k), .. } if k == key))
    }

    fn put_notice(&mut self, at: Option<usize>, level: Level, text: String, key: Option<&'static str>) {
        let body = Body::Notice { level, text, key };
        match at {
            Some(at) => {
                let it = &mut self.items[at];
                it.body = body;
                self.changes.push(Change::Put(it.id));
            }
            None => {
                self.push(body);
            }
        }
    }

    pub fn notice(&mut self, level: Level, text: impl Into<String>, key: Option<&'static str>) {
        let at = key.and_then(|k| self.keyed_notice(k));
        self.put_notice(at, level, text.into(), key);
    }

    pub(crate) fn finish_notice(&mut self, key: &str, level: Level, text: impl Into<String>) {
        let at = self.keyed_notice(key);
        self.put_notice(at, level, text.into(), None);
    }

    pub fn clear_notice(&mut self, key: &str) {
        if let Some(at) = self.keyed_notice(key) {
            self.remove(at);
        }
    }

    pub fn update_state(&mut self, change: impl FnOnce(&mut AgentState)) {
        change(&mut self.state);
        self.changes.push(Change::State);
    }

    fn set_status(&mut self, status: Status) {
        if self.status != status {
            self.status = status;
            self.changes.push(Change::Status);
        }
    }

    /// The agent waits for the terminal UI with `pid` to close.
    pub fn waiting(&mut self, pid: u32) {
        self.set_status(Status::Waiting { pid });
    }

    /// The agent runs, ready for a message.
    pub fn ready(&mut self) {
        self.set_status(Status::Idle);
    }

    /// The agent works.
    pub fn start(&mut self) {
        self.set_status(Status::Busy);
    }

    fn stop_tools(&mut self) {
        for it in &mut self.items {
            if let Body::Tool(t) = &mut it.body
                && t.status == ToolStatus::Running
            {
                t.status = ToolStatus::Stopped;
                self.changes.push(Change::Put(it.id));
            }
        }
    }

    /// The work ended: nothing stays running.
    pub fn done(&mut self, done: Done) {
        self.stop_tools();
        let was_busy = self.busy();
        self.set_status(Status::Idle);
        // A second report of the same stop says nothing more.
        if done == Done::Stopped && was_busy {
            self.notice(Level::Info, "Stopped.", None);
        }
    }

    /// The agent's program ended: nothing runs, waits or asks any more.
    pub fn exit(&mut self, code: Option<i32>, why: Option<String>) {
        self.stop_tools();
        let changes = &mut self.changes;
        self.items.retain(|it| {
            let ask = matches!(it.body, Body::Ask(_));
            if ask {
                changes.push(Change::Remove(it.id));
            }
            !ask
        });
        if self.sent.drain(..).any(|m| m.queued) {
            self.changes.push(Change::Queue);
        }
        self.set_status(Status::Exited(Exited { code, why }));
    }

    /// Another session: what was shown belongs to the last one. What was sent still goes to the agent.
    pub fn reset(&mut self) {
        self.items.clear();
        self.changes.push(Change::Clear);
        self.update_state(|s| (s.title, s.usage) = (None, Usage::default()));
    }
}
