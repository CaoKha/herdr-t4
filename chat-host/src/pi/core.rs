//! Pi's RPC protocol: each line Pi prints and each command from the host becomes calls on the timeline and commands for
//! Pi's input.
use super::tools;
use super::wire::{
    AssistantEvent, Cleared, CommandSource, Commands, Disposition, Levels, Message, Messages, Models, NotifyLevel, Out, Past, PastBlock, Prompted,
    Record, Response, State, Stats, StopReason, Streaming, UiCall, UiReply, UiRequest, text_of, typed,
};
use crate::adapter::{Adapter, Answer, How, Setting, Writes};
use crate::timeline::{Ask, Call, Command, Done, ItemId, Level, Mode, Model, Timeline};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const RETRY: &str = "retry";
const COMPACT: &str = "compact";
const YES_NO: [&str; 2] = ["Yes", "No"];

/// How a message reached Pi, in the order Pi takes them: a prompt at once, then steers, then follow-ups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Prompt,
    Steer,
    FollowUp,
}

impl From<Streaming> for Kind {
    fn from(lane: Streaming) -> Self {
        match lane {
            Streaming::Steer => Self::Steer,
            Streaming::FollowUp => Self::FollowUp,
        }
    }
}

/// What Pi answered to a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Nothing,
    Started,
    Queued,
}

/// A message Pi hasn't echoed. Its echo carries no id, so it's matched by text, in the order Pi takes messages.
#[derive(Debug)]
struct Sent {
    id: ItemId,
    kind: Kind,
    /// Where Pi queues it if it's busy.
    lane: Streaming,
    said: Said,
}

/// An extension's dialog. Its options are the timeline's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialog {
    Select,
    Confirm,
    Input,
}

#[derive(Debug)]
struct Open {
    /// Pi's id for the dialog.
    id: String,
    dialog: Dialog,
    /// When Pi stops waiting for it.
    until: Option<Instant>,
}

/// What a command the host sent does once Pi answers.
#[derive(Debug)]
enum Effect {
    State,
    Models,
    Levels,
    Stats,
    /// A message of the host's: an extension command may take it, and then it's never echoed.
    Prompt(ItemId),
    Commands,
    /// A queued message sent again after a cancel, that the host didn't send.
    Resent,
    /// Pi's queue, cleared to take out the cancelled messages, or all of them for a stop.
    Clear,
    Abort,
    /// A model or thinking level: Pi may clamp it, so the header reads it back.
    Setting,
    /// The resumed session's messages.
    History,
}

#[derive(Debug)]
pub struct Pi {
    cwd: PathBuf,
    /// The session's file: what the terminal UI opens.
    session: Option<String>,
    /// Stop was asked and the run hasn't ended, or Pi hasn't said it started a message just sent.
    stopping: bool,
    /// The assistant message's text and thinking blocks, by content index.
    blocks: Vec<(u64, ItemId)>,
    /// Tool cards, by Pi's tool call id.
    tools: HashMap<String, ItemId>,
    asks: Vec<(ItemId, Open)>,
    /// In the order sent. An extension's command isn't: it runs at once and is never echoed.
    sent: Vec<Sent>,
    /// Messages the person took back that may still be in Pi's queue.
    cancels: Vec<ItemId>,
    /// clear_queue commands Pi hasn't answered: a second one before the first's answer would find the queue empty.
    clearing: usize,
    /// The extension commands, by name.
    commands: Vec<String>,
    /// The last answer's error, shown if the run ends on it: a retry may yet recover.
    error: Option<String>,
    requests: HashMap<String, Effect>,
    next_request: u64,
}

/// What the answer tells the extension, or nothing when the dialog didn't offer it: a pick past the options, or the
/// wrong kind of answer.
fn reply<'a>(dialog: Dialog, ask: &'a Ask, answer: &'a Answer) -> Option<UiReply<'a>> {
    match (dialog, answer) {
        (Dialog::Select, Answer::Pick(i)) => {
            let Ask::Choose { options, .. } = ask else { return None };
            Some(UiReply::Value { value: options.get(*i)? })
        }
        (Dialog::Confirm, Answer::Pick(i)) => (*i < YES_NO.len()).then_some(UiReply::Confirmed { confirmed: *i == 0 }),
        (Dialog::Input, Answer::Text(value)) => Some(UiReply::Value { value }),
        (Dialog::Select | Dialog::Confirm | Dialog::Input, Answer::Dismiss) => Some(UiReply::Cancelled { cancelled: true }),
        (Dialog::Select | Dialog::Confirm, Answer::Text(_))
        | (Dialog::Input, Answer::Pick(_))
        | (Dialog::Select | Dialog::Confirm | Dialog::Input, Answer::Answers(_)) => None,
    }
}

fn cancelled(id: &str) -> Out<'_> {
    Out::ExtensionUiResponse { id, reply: UiReply::Cancelled { cancelled: true } }
}

/// Pi's answer as `T`, or a word that it can't be read.
fn read<T: DeserializeOwned>(data: Value, tl: &mut Timeline) -> Option<T> {
    T::deserialize(data).map_err(|e| tl.notice(Level::Warning, format!("Pi's answer can't be read: {e}"), None)).ok()
}

impl Pi {
    /// In `cwd`; `session`, a session file to continue, else a new one.
    pub fn new(cwd: PathBuf, session: Option<String>) -> Self {
        Self {
            cwd,
            session,
            stopping: false,
            blocks: Vec::new(),
            tools: HashMap::new(),
            asks: Vec::new(),
            sent: Vec::new(),
            cancels: Vec::new(),
            clearing: 0,
            commands: Vec::new(),
            error: None,
            requests: HashMap::new(),
            next_request: 0,
        }
    }

    fn session_args(&self) -> Vec<&str> {
        self.session.as_deref().map_or_else(Vec::new, |file| vec!["--session", file])
    }

    fn request_id(&mut self) -> String {
        self.next_request += 1;
        format!("req_{}", self.next_request)
    }

    fn command(&mut self, effect: Effect, out: &mut Writes, record: fn(&str) -> Out<'_>) {
        let id = self.request_id();
        out.write(&record(&id));
        self.requests.insert(id, effect);
    }

    fn prompt(&mut self, message: &str, streaming: Streaming, effect: Effect, out: &mut Writes) {
        let id = self.request_id();
        out.write(&Out::Prompt { id: &id, message, streaming });
        self.requests.insert(id, effect);
    }

    fn unsend(&mut self, id: ItemId, tl: &mut Timeline) {
        self.sent.retain(|s| s.id != id);
        self.cancels.retain(|c| *c != id);
        tl.unsend(id);
    }

    fn sent_mut(&mut self, id: ItemId) -> Option<&mut Sent> {
        self.sent.iter_mut().find(|s| s.id == id)
    }

    /// Sends a clear_queue if a cancelled message is in Pi's queue and no clear is under way.
    fn clear(&mut self, out: &mut Writes) {
        let queued = |id: &ItemId| self.sent.iter().any(|s| s.id == *id && s.said == Said::Queued);
        if self.clearing == 0 && self.cancels.iter().any(queued) {
            self.clearing += 1;
            self.command(Effect::Clear, out, |id| Out::ClearQueue { id });
        }
    }

    /// The host's message Pi queued as `text` in `lane`, among those not found yet: the same text, else a `/` command
    /// Pi expanded, else the oldest, which an extension rewrote.
    fn queued_as(&self, text: &str, lane: Streaming, tl: &Timeline, found: &[ItemId]) -> Option<ItemId> {
        let queued = || self.sent.iter().filter(|s| s.said == Said::Queued && s.lane == lane && !found.contains(&s.id));
        let with = |matches: &dyn Fn(&str) -> bool| queued().find(|s| tl.sent(s.id).is_some_and(|m| matches(&m.text))).map(|s| s.id);
        with(&|t| t == text).or_else(|| with(&|t| t.starts_with('/'))).or_else(|| queued().next().map(|s| s.id))
    }

    /// Whether `text` runs an extension's command.
    fn command_in(&self, text: &str) -> bool {
        let name = text.strip_prefix('/').and_then(|t| t.split_whitespace().next());
        name.is_some_and(|name| self.commands.iter().any(|c| c == name))
    }

    /// The session's messages, as the live records would have drawn them. The timeline is idle: a call they leave
    /// unanswered shows stopped.
    fn replay(&mut self, messages: Vec<Value>, tl: &mut Timeline) {
        for past in messages.into_iter().filter_map(|m| serde_json::from_value(m).ok()) {
            match past {
                Past::User { content } => {
                    let text = typed(&text_of(&content));
                    if !text.is_empty() {
                        tl.add_user(text);
                    }
                }
                Past::Assistant { content } => {
                    for block in content {
                        match block {
                            PastBlock::Text { text } if !text.is_empty() => _ = tl.add_text(None, false, &text),
                            PastBlock::Thinking { thinking } if !thinking.is_empty() => _ = tl.add_text(None, true, &thinking),
                            PastBlock::ToolCall(c) => {
                                let item = tl.add_tool(None, tools::call(&self.cwd, c.name, c.arguments));
                                self.tools.insert(c.id, item);
                            }
                            PastBlock::Text { .. } | PastBlock::Thinking { .. } | PastBlock::Other => {}
                        }
                    }
                }
                Past::ToolResult { tool_call_id, content, is_error } => {
                    if let Some(&item) = self.tools.get(&tool_call_id) {
                        tl.finish_tool(item, !is_error, &text_of(&content));
                    }
                }
                Past::BashExecution { command, output, exit_code, cancelled } => {
                    let item = tl.add_tool(None, tools::call(&self.cwd, "bash".to_owned(), json!({ "command": command })));
                    tl.finish_tool(item, !cancelled && exit_code.unwrap_or(0) == 0, &output);
                }
                Past::CompactionSummary {} => tl.notice(Level::Info, "Compacted the conversation.", None),
                Past::Other => {}
            }
        }
        self.tools.clear();
    }

    fn on_response(&mut self, response: Response, tl: &mut Timeline, out: &mut Writes) {
        let Response { id, success, data, error } = response;
        let Some(effect) = id.and_then(|id| self.requests.remove(&id)) else { return };
        if !success {
            let why = error.as_deref().unwrap_or("no reason given");
            match effect {
                Effect::Prompt(id) => {
                    self.unsend(id, tl);
                    tl.notice(Level::Error, format!("Pi didn't take the message: {why}"), None);
                }
                Effect::Abort => {
                    // Pi didn't take the stop: the run ends as it would have.
                    self.stopping = false;
                    tl.notice(Level::Warning, format!("Pi didn't stop: {why}"), None);
                }
                Effect::Clear => {
                    // What was cancelled stays in Pi's queue.
                    self.clearing -= 1;
                    let sent = &self.sent;
                    self.cancels.retain(|id| sent.iter().any(|s| s.id == *id && s.said == Said::Nothing));
                    tl.notice(Level::Warning, format!("Pi didn't take the message back: {why}"), None);
                }
                Effect::History => tl.notice(Level::Warning, format!("Couldn't show the conversation's history: {why}"), None),
                Effect::State | Effect::Models | Effect::Levels | Effect::Stats | Effect::Commands | Effect::Resent | Effect::Setting => {
                    tl.notice(Level::Warning, format!("Pi said no: {why}"), None);
                }
            }
            return;
        }
        match effect {
            Effect::History => {
                let Some(Messages { messages }) = read(data, tl) else { return };
                self.replay(messages, tl);
            }
            Effect::State => {
                let Some(state) = read::<State>(data, tl) else { return };
                self.session = state.session_file;
                tl.update_state(|s| {
                    s.title = state.session_name.filter(|n| !n.is_empty());
                    s.model = state.model.map(|m| m.key()).or(s.model.take());
                    s.mode = state.thinking_level.or(s.mode.take());
                });
            }
            Effect::Models => {
                let Some(m) = read::<Models>(data, tl) else { return };
                tl.update_state(|s| s.models = m.models.into_iter().map(|m| Model { id: m.key(), name: m.name }).collect());
            }
            Effect::Levels => {
                let Some(l) = read::<Levels>(data, tl) else { return };
                tl.update_state(|s| s.modes = l.levels.into_iter().map(|id| Mode { label: format!("Thinking: {id}"), id }).collect());
            }
            Effect::Stats => {
                let Some(stats) = read::<Stats>(data, tl) else { return };
                tl.update_state(|s| {
                    s.usage.cost = stats.cost.or(s.usage.cost);
                    if let Some(c) = stats.context_usage {
                        (s.usage.context_tokens, s.usage.context_window) = (c.tokens, c.context_window.or(s.usage.context_window));
                    }
                });
            }
            Effect::Commands => {
                let Some(c) = read::<Commands>(data, tl) else { return };
                self.commands = c.commands.iter().filter(|c| c.source == CommandSource::Extension).map(|c| c.name.clone()).collect();
                let commands = c.commands.into_iter().map(|c| Command::new(c.name, c.description)).collect();
                tl.update_state(|s| s.commands = commands);
            }
            Effect::Prompt(id) => match read::<Prompted>(data, tl).map(|p| p.disposition) {
                Some(Disposition::Queued) => {
                    if let Some(s) = self.sent_mut(id) {
                        (s.said, s.kind) = (Said::Queued, s.lane.into());
                    }
                    tl.hold(id);
                    self.clear(out);
                }
                Some(Disposition::Started) => {
                    if let Some(s) = self.sent_mut(id) {
                        s.said = Said::Started;
                    }
                    // Too late to take it back.
                    self.cancels.retain(|c| *c != id);
                }
                Some(Disposition::Handled) => self.unsend(id, tl),
                Some(Disposition::Other) | None => {}
            },
            Effect::Clear => {
                self.clearing -= 1;
                if let Some(c) = read::<Cleared>(data, tl) {
                    self.requeue(c, tl, out);
                }
                self.clear(out);
            }
            Effect::Abort => {
                // Nothing was running: nothing will end stopped.
                if !tl.busy() {
                    self.stopping = false;
                }
            }
            Effect::Resent => {}
            Effect::Setting => {
                self.command(Effect::State, out, |id| Out::GetState { id });
                self.command(Effect::Levels, out, |id| Out::GetAvailableThinkingLevels { id });
            }
        }
    }

    /// Pi's queue came back whole: all but the cancelled messages go back as Pi had them, in the same order. In a
    /// stop, none do.
    fn requeue(&mut self, cleared: Cleared, tl: &mut Timeline, out: &mut Writes) {
        let mut found = Vec::new();
        let queue = cleared.steering.into_iter().map(|t| (Streaming::Steer, t)).chain(cleared.follow_up.into_iter().map(|t| (Streaming::FollowUp, t)));
        for (lane, text) in queue {
            let id = self.queued_as(&text, lane, tl, &found);
            found.extend(id);
            match id {
                Some(id) if self.stopping || self.cancels.contains(&id) => self.unsend(id, tl),
                Some(id) => {
                    if let Some(s) = self.sent_mut(id) {
                        s.said = Said::Nothing;
                    }
                    self.prompt(&text, lane, Effect::Prompt(id), out);
                }
                None if self.stopping => {}
                None => self.prompt(&text, lane, Effect::Resent, out),
            }
        }
        // Pi had taken the rest it had queued before the clear.
        let sent = &self.sent;
        self.cancels.retain(|id| sent.iter().any(|s| s.id == *id && s.said == Said::Nothing));
    }

    /// Pi took a message: the host's that it matches, else one an extension sent. Pi expands a `/` command, so its echo
    /// matches the first such message instead; an extension may rewrite one, so then the first Pi answered.
    fn on_echo(&mut self, text: &str, tl: &mut Timeline) {
        let first = |matches: &dyn Fn(&Sent, &str) -> bool| {
            let sent = self.sent.iter().enumerate().filter(|(_, s)| tl.sent(s.id).is_some_and(|m| matches(s, &m.text)));
            sent.min_by_key(|(at, s)| (s.kind, *at)).map(|(at, _)| at)
        };
        let found = first(&|_, t| t == text).or_else(|| first(&|_, t| t.starts_with('/'))).or_else(|| first(&|s, _| s.said != Said::Nothing));
        match found {
            Some(at) => tl.echo(self.sent.remove(at).id),
            None => {
                tl.add_user(text.to_owned());
            }
        }
    }

    fn on_update(&mut self, event: AssistantEvent<'_>, tl: &mut Timeline) {
        let block = |blocks: &[(u64, ItemId)], index: u64| blocks.iter().find(|(i, _)| *i == index).map(|(_, id)| *id);
        let (index, thinking, text, full) = match event {
            AssistantEvent::TextDelta { index, delta } => (index, false, delta, false),
            AssistantEvent::ThinkingDelta { index, delta } => (index, true, delta, false),
            AssistantEvent::TextEnd { index, content } => (index, false, content, true),
            AssistantEvent::ThinkingEnd { index, content } => (index, true, content, true),
            AssistantEvent::ToolcallStart { id, name } => {
                let item = tl.add_tool(None, Call::Named(name));
                self.tools.insert(id, item);
                return;
            }
            AssistantEvent::ToolcallEnd { call } => {
                let item = self.tools.get(&call.id).copied();
                let described = tools::call(&self.cwd, call.name, call.arguments);
                match item {
                    Some(item) => tl.set_call(item, described),
                    None => {
                        let item = tl.add_tool(None, described);
                        self.tools.insert(call.id, item);
                    }
                }
                return;
            }
            AssistantEvent::Other => return,
        };
        if text.is_empty() {
            return;
        }
        match (block(&self.blocks, index), full) {
            (Some(item), false) => tl.append(item, &text),
            (Some(item), true) => tl.replace(item, &text),
            (None, _) => self.blocks.push((index, tl.add_text(None, thinking, &text))),
        }
    }

    fn on_ui(&mut self, request: UiRequest, tl: &mut Timeline, out: &mut Writes) {
        let UiRequest { id, call } = request;
        let call = match UiCall::deserialize(Value::Object(call)) {
            Ok(call) => call,
            Err(e) => {
                // It may wait for an answer: it gets one.
                tl.notice(Level::Warning, format!("An extension's request can't be read: {e}"), None);
                return out.write(&cancelled(&id));
            }
        };
        let until = |timeout: Option<f64>| {
            let wait = Duration::try_from_secs_f64(timeout? / 1000.0).ok().filter(|d| !d.is_zero())?;
            Instant::now().checked_add(wait)
        };
        let (ask, dialog, until) = match call {
            UiCall::Select { title, options, timeout } => (Ask::Choose { title, message: None, options }, Dialog::Select, until(timeout)),
            UiCall::Confirm { title, message, timeout } => (Ask::Choose { title, message, options: YES_NO.map(str::to_owned).into() }, Dialog::Confirm, until(timeout)),
            UiCall::Input { title, placeholder, timeout } => (Ask::Input { title, placeholder, prefill: None, multiline: false }, Dialog::Input, until(timeout)),
            UiCall::Editor { title, prefill } => (Ask::Input { title, placeholder: None, prefill, multiline: true }, Dialog::Input, None),
            UiCall::Notify { message, level } => {
                let level = match level {
                    Some(NotifyLevel::Error) => Level::Error,
                    Some(NotifyLevel::Warning) => Level::Warning,
                    Some(NotifyLevel::Info) | None => Level::Info,
                };
                return tl.notice(level, message, None);
            }
            UiCall::SetTitle {} | UiCall::SetStatus {} | UiCall::SetWidget {} | UiCall::SetEditorText {} => return,
            // It may wait for an answer the chat can't give.
            UiCall::Other => return out.write(&cancelled(&id)),
        };
        let item = tl.open_ask(ask);
        self.asks.push((item, Open { id, dialog, until }));
    }

    /// Pi settled: the run is over. Then its cost, context and session, which an extension may have switched. A dialog
    /// still open is an extension command's, which outlives the run.
    fn settle(&mut self, aborted: bool, tl: &mut Timeline, out: &mut Writes) {
        if !tl.busy() {
            return;
        }
        let stopped = std::mem::take(&mut self.stopping) || aborted;
        if let Some(error) = self.error.take().filter(|_| !stopped) {
            tl.notice(Level::Error, error, None);
        }
        self.blocks.clear();
        self.tools.clear();
        tl.done(if stopped { Done::Stopped } else { Done::End });
        self.command(Effect::Stats, out, |id| Out::GetSessionStats { id });
        self.command(Effect::State, out, |id| Out::GetState { id });
    }
}

impl Adapter for Pi {
    const NAME: &'static str = "Pi";
    const ENV: &'static [(&'static str, &'static str)] = &[];

    fn args(&self) -> Vec<&str> {
        ["--mode", "rpc"].into_iter().chain(self.session_args()).collect()
    }

    fn tui_args(&self) -> Vec<&str> {
        self.session_args()
    }

    fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    fn initialize(&mut self, _tl: &mut Timeline, out: &mut Writes) {
        // First, so it shows before anything Pi says after.
        if self.session.is_some() {
            self.command(Effect::History, out, |id| Out::GetMessages { id });
        }
        self.command(Effect::State, out, |id| Out::GetState { id });
        self.command(Effect::Models, out, |id| Out::GetAvailableModels { id });
        self.command(Effect::Levels, out, |id| Out::GetAvailableThinkingLevels { id });
        self.command(Effect::Stats, out, |id| Out::GetSessionStats { id });
        self.command(Effect::Commands, out, |id| Out::GetCommands { id });
    }

    fn on_line(&mut self, line: &str, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        match serde_json::from_str(line)? {
            Record::Response(response) => self.on_response(response, tl, out),
            Record::AgentStart {} => {
                if !tl.busy() {
                    self.error = None;
                    tl.start();
                }
            }
            Record::AgentSettled { aborted } => self.settle(aborted, tl, out),
            Record::MessageStart { message: Message::User { content } } => self.on_echo(&content.text(), tl),
            Record::MessageStart { message: Message::Assistant { .. } } => self.blocks.clear(),
            Record::MessageEnd { message: Message::Assistant { stop_reason, error } } => {
                self.error = match stop_reason {
                    Some(StopReason::Error) => Some(error.unwrap_or_else(|| "Pi stopped on an error.".to_owned())),
                    Some(StopReason::Aborted | StopReason::Other) | None => None,
                };
            }
            Record::MessageUpdate { event } => self.on_update(event, tl),
            Record::ToolExecutionStart { id, name, args } => {
                // An extension's own call shows here; the model's showed as it was made.
                if !self.tools.contains_key(&id) {
                    let item = tl.add_tool(None, tools::call(&self.cwd, name, args));
                    self.tools.insert(id, item);
                }
            }
            Record::ToolExecutionEnd { id, result, is_error } => {
                let item = match self.tools.get(&*id) {
                    Some(&item) => item,
                    None => {
                        let item = tl.add_tool(None, Call::Unknown);
                        self.tools.insert(id.0.into_owned(), item);
                        item
                    }
                };
                tl.finish_tool(item, !is_error, &result.content.text());
            }
            Record::CompactionStart {} => tl.notice(Level::Info, "Compacting the conversation…", Some(COMPACT)),
            Record::CompactionEnd { result, aborted, error } => {
                tl.clear_notice(COMPACT);
                match (result, error) {
                    (Some(_), _) => tl.notice(Level::Info, "Compacted the conversation.", None),
                    (None, Some(why)) => tl.notice(Level::Error, format!("Compacting failed: {why}"), None),
                    (None, None) if aborted => {}
                    (None, None) => tl.notice(Level::Error, "Compacting failed.", None),
                }
            }
            Record::AutoRetryStart { attempt, max_attempts, error } => {
                // The retry's notice says it.
                self.error = None;
                let tries = match (attempt, max_attempts) {
                    (Some(n), Some(max)) => format!("Retrying ({n}/{max})"),
                    (Some(n), None) => format!("Retrying ({n})"),
                    (None, _) => "Retrying".to_owned(),
                };
                let text = match error {
                    Some(why) => format!("{tries}: {why}"),
                    None => tries,
                };
                tl.notice(Level::Warning, text, Some(RETRY));
            }
            Record::AutoRetryEnd {} => tl.clear_notice(RETRY),
            Record::ExtensionError { extension, error } => {
                let name = extension.as_deref().map(|p| p.rsplit('/').next().unwrap_or(p));
                let text = match (name, error) {
                    (Some(name), Some(why)) => format!("The extension {name} failed: {why}"),
                    (Some(name), None) => format!("The extension {name} failed."),
                    (None, Some(why)) => format!("An extension failed: {why}"),
                    (None, None) => "An extension failed.".to_owned(),
                };
                tl.notice(Level::Error, text, None);
            }
            Record::ExtensionUiRequest(request) => self.on_ui(request, tl, out),
            Record::SessionInfoChanged { name } => tl.update_state(|s| s.title = name.filter(|n| !n.is_empty())),
            Record::ThinkingLevelChanged { level } => tl.update_state(|s| s.mode = Some(level)),
            Record::MessageStart { message: Message::Other }
            | Record::MessageEnd { message: Message::User { .. } | Message::Other }
            | Record::Other => {}
        }
        Ok(())
    }

    fn send(&mut self, text: String, how: How, from: Option<String>, tl: &mut Timeline, out: &mut Writes) -> ItemId {
        let lane = match how {
            How::Steer => Streaming::Steer,
            How::Send => Streaming::FollowUp,
        };
        let (busy, command) = (tl.busy(), self.command_in(&text));
        let id = tl.send(text, from, busy && !command);
        if !command {
            let kind = if busy { lane.into() } else { Kind::Prompt };
            self.sent.push(Sent { id, kind, lane, said: Said::Nothing });
        }
        let message = &tl.sent(id).expect("the message was just sent").text;
        self.prompt(message, lane, Effect::Prompt(id), out);
        id
    }

    /// Pi can't take one message back: once it has queued it, its queue is cleared and the others are sent again.
    fn cancel(&mut self, id: ItemId, tl: &mut Timeline, out: &mut Writes) {
        if tl.sent(id).is_some_and(|m| m.queued) && !self.cancels.contains(&id) {
            self.cancels.push(id);
            self.clear(out);
        }
    }

    fn answer(&mut self, id: ItemId, answer: &Answer, tl: &mut Timeline, out: &mut Writes) {
        let Some(at) = self.asks.iter().position(|(item, _)| *item == id) else { return };
        let (Some(ask), open) = (tl.ask(id), &self.asks[at].1) else { return };
        let Some(reply) = reply(open.dialog, ask, answer) else { return };
        out.write(&Out::ExtensionUiResponse { id: &open.id, reply });
        self.asks.remove(at);
        tl.close_ask(id);
    }

    /// Also before Pi says it started: a message it hasn't taken may be about to.
    fn stop(&mut self, tl: &mut Timeline, out: &mut Writes) {
        // As Esc in Pi's own UI: an extension waiting on its dialog holds the run, which then never ends.
        for (item, open) in self.asks.drain(..) {
            out.write(&cancelled(&open.id));
            tl.close_ask(item);
        }
        if !tl.busy() && self.sent.is_empty() {
            return;
        }
        self.stopping = true;
        // The queue first: what waits would start as soon as the run is aborted.
        self.clearing += 1;
        self.command(Effect::Clear, out, |id| Out::ClearQueue { id });
        self.command(Effect::Abort, out, |id| Out::Abort { id });
    }

    fn set(&mut self, setting: Setting, value: String, tl: &mut Timeline, out: &mut Writes) {
        let id = self.request_id();
        match setting {
            Setting::Model => {
                let Some((provider, model)) = value.split_once('/') else {
                    return tl.notice(Level::Warning, format!("Pi names a model provider/id, not {value}."), None);
                };
                out.write(&Out::SetModel { id: &id, provider, model });
            }
            Setting::Mode => out.write(&Out::SetThinkingLevel { id: &id, level: &value }),
        }
        self.requests.insert(id, Effect::Setting);
    }

    fn stopping(&self) -> bool {
        self.stopping
    }

    fn deadline(&self) -> Option<Instant> {
        self.asks.iter().filter_map(|(_, o)| o.until).min()
    }

    fn expire(&mut self, now: Instant, tl: &mut Timeline) {
        self.asks.retain(|(id, open)| {
            let waited = open.until.is_none_or(|until| until > now);
            if !waited {
                tl.close_ask(*id);
            }
            waited
        });
    }
}
