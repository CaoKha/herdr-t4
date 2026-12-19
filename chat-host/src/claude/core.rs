//! Claude Code's stream-json and control protocol: each line Claude prints and each command from the host becomes calls
//! on the timeline and records for Claude's input.
use super::{history, tools};
use super::wire::{
    AssistantMessage, BlockStart, Cancelled, CompactResult, Content, Decision, Delta, Initialized, Input, LimitStatus, Lifecycle, Out,
    OutMessage, OutRequest, OutResponse, Outcome, PermissionMode, PermissionUpdate, Priority, RateLimit, Record, Request, Response,
    SessionState, SetMode, Status, StreamEvent, Suggestion, System, ToolRequest, UnknownMode, UserBlock, UserContent,
};
use crate::adapter::{Adapter, Answer, How, Picked, Setting, Writes, said};
use crate::timeline::{Ask, Call, Choice, ChoiceKind, Command, Done, ItemId, Level, Mode, Model, Question, QuestionOption, Timeline};
use serde::Deserialize;
use serde::de::Error as _;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const ARGS: [&str; 14] = [
    "-p", "--output-format", "stream-json", "--verbose", "--input-format", "stream-json", "--include-partial-messages",
    "--replay-user-messages", "--permission-prompt-tool", "stdio", "--permission-mode", "default", "--thinking-display", "summarized",
];
const DENIED: &str = "The person said no.";
const DISMISSED: &str = "The person dismissed the question.";
const NOT_APPROVED: &str = "Keep planning: the person didn't approve the plan yet.";
const KEEP_PLANNING: &str = "Keep planning:";
const RETRY: &str = "retry";
const COMPACT: &str = "compact";

/// What a control request the host sent does once Claude answers.
#[derive(Debug)]
enum Effect {
    Initialize,
    Model(String),
    Mode(PermissionMode),
    Cancel(Uuid),
    Interrupt,
}

/// What one of a permission's choices tells Claude.
#[derive(Debug)]
enum Pick {
    Allow(Vec<PermissionUpdate>),
    Deny(&'static str),
}

#[derive(Debug)]
enum Pending {
    /// `picks`: one per choice the ask shows. `plan`: ExitPlanMode's, where a no with a reason says to keep planning.
    Permission { picks: Vec<Pick>, plan: bool },
    /// AskUserQuestion's input, sent back whole with the answers; the timeline keeps the questions as the person reads
    /// them.
    Questions(Map<String, Value>),
}

#[derive(Debug)]
struct PendingAsk {
    request_id: String,
    tool_use_id: Option<String>,
    pending: Pending,
}

/// A text or thinking block a message streamed. Its final copy lands on the first unfinished one of its kind.
#[derive(Debug)]
struct Block {
    index: u64,
    thinking: bool,
    item: Option<ItemId>,
    done: bool,
}

#[derive(Debug)]
pub struct Claude {
    session: String,
    /// The session has a saved turn: the terminal UI resumes it, else it starts it by id.
    saved: bool,
    /// Stop was asked and the run hasn't ended, or Claude hasn't said it was running a message just sent.
    stopping: bool,
    /// The model each of Claude's model values stands for, so the state names a model the way the list does.
    resolved: HashMap<String, String>,
    /// The blocks each message streams this turn, by the API's message id.
    blocks: HashMap<String, Vec<Block>>,
    /// Tool cards, by Claude's tool_use id.
    tools: HashMap<String, ItemId>,
    asks: HashMap<ItemId, PendingAsk>,
    /// Messages Claude hasn't taken yet, by the uuid they were sent with.
    sent: HashMap<Uuid, ItemId>,
    requests: HashMap<String, Effect>,
    next_request: u64,
    /// The resumed session's transcript, shown before Claude starts.
    history: Option<PathBuf>,
}

/// AskUserQuestion's input, as the chat reads it.
#[derive(Deserialize)]
struct Questions {
    questions: Vec<QuestionIn>,
}

#[derive(Deserialize)]
struct QuestionIn {
    question: String,
    header: Option<String>,
    #[serde(rename = "multiSelect", default)]
    multi_select: bool,
    #[serde(default)]
    options: Vec<OptionIn>,
}

#[derive(Deserialize)]
struct OptionIn {
    label: String,
    description: Option<String>,
}

/// The ask the person sees, the tool call it's for, and what answering it tells Claude. Input the chat can't read is
/// an error.
fn ask_of(req: ToolRequest, call: Option<ItemId>) -> Result<(Ask, Option<String>, Pending), serde_json::Error> {
    let ToolRequest { tool_name, input, tool_use_id, title, permission_suggestions, suppress_always_allow_rule } = req;
    if tool_name == "AskUserQuestion" {
        let read = Questions::deserialize(&input)?;
        let Value::Object(input) = input else { return Err(serde_json::Error::custom("AskUserQuestion's input isn't an object")) };
        let questions = read
            .questions
            .into_iter()
            .map(|q| Question {
                options: q.options.into_iter().map(|o| QuestionOption { label: o.label, description: o.description }).collect(),
                text: q.question,
                header: q.header,
                multiple: q.multi_select,
                other: true,
            })
            .collect();
        return Ok((Ask::Question { questions }, tool_use_id, Pending::Questions(input)));
    }
    let plan = tool_name == "ExitPlanMode";
    let start = |mode| Pick::Allow(vec![PermissionUpdate::SetMode(SetMode::session(mode))]);
    let choices = if plan {
        vec![
            ("Start", ChoiceKind::Allow, start(PermissionMode::Default)),
            ("Start, accept edits", ChoiceKind::Allow, start(PermissionMode::AcceptEdits)),
            ("Keep planning", ChoiceKind::Deny, Pick::Deny(NOT_APPROVED)),
        ]
    } else {
        let always: Vec<PermissionUpdate> = permission_suggestions.into_iter().filter(Suggestion::is_always).map(PermissionUpdate::Suggested).collect();
        let mut c = vec![("Allow", ChoiceKind::Allow, Pick::Allow(Vec::new()))];
        if !always.is_empty() && !suppress_always_allow_rule {
            c.push(("Always allow", ChoiceKind::AllowAlways, Pick::Allow(always)));
        }
        c.push(("Deny", ChoiceKind::Deny, Pick::Deny(DENIED)));
        c
    };
    let (choices, picks) = choices.into_iter().map(|(label, kind, pick)| (Choice { label: label.to_owned(), kind }, pick)).unzip();
    let title = match title {
        _ if plan => "Start on this plan?".to_owned(),
        Some(title) => title,
        None => tools::title(&input).unwrap_or(&tool_name).to_owned(),
    };
    Ok((Ask::Permission { tool: tool_name, call, title, input, choices }, tool_use_id, Pending::Permission { picks, plan }))
}

/// Each question's answer as Claude takes it, by question text: what was picked and typed, joined. None unless each
/// question has an answer that fits it.
fn answers_of<'a>(questions: &'a [Question], answers: &'a [Picked]) -> Option<BTreeMap<&'a str, String>> {
    if questions.len() != answers.len() {
        return None;
    }
    questions.iter().zip(answers).map(|(q, p)| Some((q.text.as_str(), p.labels(q)?.join(", ")))).collect()
}

/// What the answer tells Claude, or nothing when the ask didn't offer it: a pick past the choices, answers that don't
/// fit, a blank reason, or the wrong kind of answer.
fn decide<'a>(pending: &'a PendingAsk, ask: &'a Ask, answer: &'a Answer) -> Option<Decision<'a>> {
    let tool_use_id = pending.tool_use_id.as_deref();
    let deny = |message: Cow<'a, str>| Some(Decision::Deny { message, tool_use_id });
    match (&pending.pending, answer) {
        (Pending::Questions(input), Answer::Answers(picked)) => {
            let Ask::Question { questions } = ask else { return None };
            Some(Decision::Allow { updated_input: Input::Answered { input, answers: answers_of(questions, picked)? }, tool_use_id, updated_permissions: &[] })
        }
        (Pending::Permission { picks, .. }, Answer::Pick(i)) => match picks.get(*i)? {
            Pick::Allow(updates) => {
                let Ask::Permission { input, .. } = ask else { return None };
                Some(Decision::Allow { updated_input: Input::Same(input), tool_use_id, updated_permissions: updates })
            }
            Pick::Deny(message) => deny(Cow::Borrowed(message)),
        },
        (Pending::Permission { plan: true, .. }, Answer::Text(reason)) => deny(Cow::Owned(format!("{KEEP_PLANNING} {}", said(reason)?))),
        (Pending::Permission { plan: false, .. }, Answer::Text(reason)) => deny(Cow::Borrowed(said(reason)?)),
        (Pending::Permission { .. }, Answer::Dismiss) => deny(Cow::Borrowed(DENIED)),
        (Pending::Questions(_), Answer::Dismiss) => deny(Cow::Borrowed(DISMISSED)),
        (Pending::Questions(_), Answer::Pick(_) | Answer::Text(_)) | (Pending::Permission { .. }, Answer::Answers(_)) => None,
    }
}

/// Claude Code's commands that do something only in its terminal UI.
const TUI_ONLY: &[&str] = &[
    "doctor", "color", "focus", "reload-plugins", "theme", "login", "logout", "config", "terminal-setup", "statusline", "vim", "ide", "resume", "exit",
    "quit", "install-github-app", "keybindings",
];

impl Claude {
    /// For `session`, a conversation to continue, else a new one.
    pub fn new(session: Option<String>) -> Self {
        Self {
            saved: session.is_some(),
            session: session.unwrap_or_else(|| Uuid::new_v4().to_string()),
            stopping: false,
            resolved: HashMap::new(),
            blocks: HashMap::new(),
            tools: HashMap::new(),
            asks: HashMap::new(),
            sent: HashMap::new(),
            requests: HashMap::new(),
            next_request: 0,
            history: None,
        }
    }

    /// Shows the session's transcript, `file`, first.
    #[must_use]
    pub fn with_history(mut self, file: PathBuf) -> Self {
        self.history = Some(file);
        self
    }

    /// The transcript's active branch, as the live records would have drawn it. The timeline is idle: a call the
    /// transcript leaves unanswered shows stopped.
    fn replay(&mut self, file: &Path, tl: &mut Timeline, out: &mut Writes) {
        let Ok(bytes) = std::fs::read(file) else {
            tl.notice(Level::Warning, format!("Couldn't read the conversation's history ({}).", file.display()), None);
            return;
        };
        // A torn last write costs that line, not the history.
        let text = String::from_utf8_lossy(&bytes);
        for line in history::branch(&text) {
            let Ok(rec) = serde_json::from_str::<Value>(line) else { continue };
            if let Some(text) = history::prompt(&rec) {
                tl.add_user(text);
            } else if rec["type"] == "assistant" || rec["type"] == "user" || rec["subtype"] == "compact_boundary" {
                // A record the live stream doesn't know (an older CLI's) is left out.
                let _ = self.on_line(line, tl, out);
            }
        }
    }

    fn session_args(&self) -> [&str; 2] {
        [if self.saved { "--resume" } else { "--session-id" }, &self.session]
    }

    fn request_id(&mut self) -> String {
        self.next_request += 1;
        format!("req_{}", self.next_request)
    }

    fn control(&mut self, request: OutRequest<'_>, effect: Effect, out: &mut Writes) {
        let request_id = self.request_id();
        out.write(&Out::ControlRequest { request_id: &request_id, request });
        self.requests.insert(request_id, effect);
    }

    fn unsend(&mut self, uuid: Uuid, tl: &mut Timeline) {
        if let Some(id) = self.sent.remove(&uuid) {
            tl.unsend(id);
        }
    }

    fn on_request(&mut self, request_id: String, request: Value, tl: &mut Timeline, out: &mut Writes) {
        let why = match Request::deserialize(request) {
            Ok(Request::CanUseTool(req)) => {
                let call = req.tool_use_id.as_deref().and_then(|t| self.tools.get(t).copied());
                match ask_of(req, call) {
                    Ok((ask, tool_use_id, pending)) => {
                        let id = tl.open_ask(ask);
                        self.asks.insert(id, PendingAsk { request_id, tool_use_id, pending });
                        return;
                    }
                    Err(e) => format!("The chat can't read this request: {e}"),
                }
            }
            Ok(Request::Other) => "The chat doesn't support this request.".to_owned(),
            Err(e) => format!("The chat can't read this request: {e}"),
        };
        out.write(&Out::ControlResponse { response: OutResponse::Error { request_id: &request_id, error: &why } });
    }

    fn on_response(&mut self, response: Response, tl: &mut Timeline) {
        let (request_id, body) = match response {
            Response::Success { request_id, response } => (request_id, response),
            Response::Error { request_id, error } => {
                let Some(effect) = self.requests.remove(&request_id) else { return };
                if let Effect::Interrupt = effect {
                    // Claude didn't take the stop: the run ends as it would have.
                    self.stopping = false;
                }
                let text = error.map_or_else(|| "Claude Code said no.".to_owned(), |e| format!("Claude Code said no: {e}"));
                return tl.notice(Level::Warning, text, None);
            }
        };
        let Some(effect) = self.requests.remove(&request_id) else { return };
        match effect {
            Effect::Initialize => match Initialized::deserialize(body) {
                Ok(init) => tl.update_state(|s| {
                    for m in &init.models {
                        if let Some(resolved) = &m.resolved_model {
                            self.resolved.insert(m.value.clone(), resolved.clone());
                        }
                    }
                    s.models = init.models.into_iter().map(|m| Model { id: m.value, name: m.display_name }).collect();
                    s.modes = PermissionMode::ALL.map(|m| Mode { id: m.id().to_owned(), label: m.label().to_owned() }).into();
                    s.commands = init.commands.into_iter().filter(|c| !TUI_ONLY.contains(&c.name.as_str())).map(|c| Command::new(c.name, c.description)).collect();
                    if let Some(mode) = init.current_permission_mode {
                        s.mode = Some(mode);
                    }
                }),
                Err(e) => tl.notice(Level::Warning, format!("Claude Code's models can't be read: {e}"), None),
            },
            Effect::Model(model) => tl.update_state(|s| s.model = Some(model)),
            Effect::Mode(mode) => tl.update_state(|s| s.mode = Some(mode.id().to_owned())),
            Effect::Cancel(uuid) => match Cancelled::deserialize(body) {
                Ok(Cancelled { cancelled: true }) => self.unsend(uuid, tl),
                // It started already.
                Ok(Cancelled { cancelled: false }) => {}
                Err(e) => tl.notice(Level::Warning, format!("Claude Code's answer can't be read: {e}"), None),
            },
            Effect::Interrupt => {
                // Nothing was running: nothing will end stopped.
                if !tl.busy() {
                    self.stopping = false;
                }
            }
        }
    }

    fn blocks_of(&mut self, message: &str) -> &mut Vec<Block> {
        if !self.blocks.contains_key(message) {
            self.blocks.insert(message.to_owned(), Vec::new());
        }
        self.blocks.get_mut(message).expect("the message's blocks were just added")
    }

    fn on_stream(&mut self, event: StreamEvent<'_>, message: &str, parent: Option<&str>, tl: &mut Timeline) {
        let card = parent.and_then(|p| self.tools.get(p).copied());
        match event {
            StreamEvent::MessageStart { message: m } => {
                tl.clear_notice(RETRY);
                if parent.is_none() {
                    tl.update_state(|s| s.usage.context_tokens = Some(m.usage.context()));
                }
            }
            StreamEvent::ContentBlockStart { content_block: BlockStart::ToolUse { id, name }, .. } => {
                let item = tl.add_tool(card, Call::Named(name));
                self.tools.insert(id, item);
            }
            StreamEvent::ContentBlockStart { index, content_block: kind @ (BlockStart::Text | BlockStart::Thinking) } => {
                let thinking = matches!(kind, BlockStart::Thinking);
                self.blocks_of(message).push(Block { index, thinking, item: None, done: false });
            }
            StreamEvent::ContentBlockDelta { index, delta } => {
                let (thinking, text) = match delta {
                    Delta::Text { text } => (false, text),
                    Delta::Thinking { thinking } => (true, thinking),
                    Delta::Other => return,
                };
                if text.is_empty() {
                    return;
                }
                let blocks = self.blocks_of(message);
                let at = blocks.iter().position(|b| b.index == index).unwrap_or_else(|| {
                    blocks.push(Block { index, thinking, item: None, done: false });
                    blocks.len() - 1
                });
                let block = &mut blocks[at];
                match block.item {
                    Some(item) => tl.append(item, &text),
                    None => block.item = Some(tl.add_text(card, thinking, &text)),
                }
            }
            StreamEvent::ContentBlockStart { content_block: BlockStart::Other, .. } | StreamEvent::Other => {}
        }
    }

    fn on_assistant(&mut self, message: AssistantMessage<'_>, parent: Option<&str>, tl: &mut Timeline) {
        let card = parent.and_then(|p| self.tools.get(p).copied());
        let AssistantMessage { id: message, content } = message;
        for block in content {
            match block {
                Content::Text { text } => self.final_copy(&message, card, false, &text, tl),
                Content::Thinking { thinking } => self.final_copy(&message, card, true, &thinking, tl),
                Content::ToolUse { id, name, input } => {
                    let call = tools::call(name, input);
                    match self.tools.get(&id) {
                        Some(&item) => tl.set_call(item, call),
                        None => {
                            let item = tl.add_tool(card, call);
                            self.tools.insert(id, item);
                        }
                    }
                }
                Content::Other => {}
            }
        }
    }

    /// A block's final copy, on the streamed block it finishes, else a block of its own (a sub-agent's, which don't
    /// stream).
    fn final_copy(&mut self, message: &str, parent: Option<ItemId>, thinking: bool, text: &str, tl: &mut Timeline) {
        let open = self.blocks.get_mut(message).and_then(|blocks| blocks.iter_mut().find(|b| !b.done && b.thinking == thinking));
        if let Some(block) = open {
            block.done = true;
            match block.item {
                Some(item) if !text.is_empty() => tl.replace(item, text),
                Some(_) => {}
                None if !text.is_empty() => block.item = Some(tl.add_text(parent, thinking, text)),
                None => {}
            }
        } else if !text.is_empty() {
            tl.add_text(parent, thinking, text);
        }
    }

    /// Claude took a message. An echo of one the host didn't send (a local command's output) isn't the person's.
    fn on_echo(&mut self, uuid: Option<Uuid>, tl: &mut Timeline) {
        self.saved = true;
        if let Some(id) = uuid.and_then(|u| self.sent.remove(&u)) {
            tl.echo(id);
        }
    }

    fn on_results(&mut self, content: UserContent<'_>, tl: &mut Timeline) {
        let UserContent::Blocks(blocks) = content else { return };
        for block in blocks {
            match block {
                UserBlock::ToolResult { tool_use_id, content, is_error } => {
                    // A result before its call: the card shows with what's known.
                    let item = match self.tools.get(&*tool_use_id) {
                        Some(&item) => item,
                        None => {
                            let item = tl.add_tool(None, Call::Unknown);
                            self.tools.insert(tool_use_id.0.into_owned(), item);
                            item
                        }
                    };
                    tl.finish_tool(item, !is_error, &content.text());
                }
                UserBlock::Other => {}
            }
        }
    }

    /// Each run's result says how it went. A stopped run's error is the stop, and a late one belongs to no run.
    fn on_outcome(&mut self, outcome: Outcome, tl: &mut Timeline) {
        if outcome.is_error && tl.busy() && !self.stopping {
            let errors: Vec<&str> = outcome.errors.iter().map(String::as_str).filter(|e| !e.starts_with("[ede_diagnostic]")).collect();
            let text = outcome.result.filter(|t| !t.is_empty()).or_else(|| (!errors.is_empty()).then(|| errors.join("; ")));
            tl.notice(Level::Error, text.unwrap_or_else(|| "Claude Code stopped on an error.".to_owned()), None);
        }
        let window = outcome.model_usage.values().filter_map(|u| u.context_window).max();
        tl.update_state(|s| {
            s.usage.cost = outcome.total_cost_usd.or(s.usage.cost);
            s.usage.context_window = window.or(s.usage.context_window);
        });
    }

    fn on_system(&mut self, system: System, tl: &mut Timeline) {
        match system {
            System::Init { session_id, model, permission_mode } => {
                if let Some(id) = session_id {
                    self.session = id;
                }
                tl.update_state(|s| {
                    if let Some(model) = model
                        && s.model.as_ref().and_then(|m| self.resolved.get(m)) != Some(&model)
                    {
                        // The list's first value for the model, as the person would pick it.
                        let value = s.models.iter().find(|m| self.resolved.get(&m.id) == Some(&model)).map(|m| m.id.clone());
                        s.model = Some(value.unwrap_or(model));
                    }
                    s.mode = permission_mode.or(s.mode.take());
                });
            }
            System::SessionStateChanged { state: SessionState::Running } => {
                if !tl.busy() {
                    tl.start();
                }
            }
            System::SessionStateChanged { state: SessionState::Idle } => self.settle(tl),
            System::Status { status, compact_result, compact_error, permission_mode } => {
                if status == Some(Status::Compacting) {
                    tl.notice(Level::Info, "Compacting the conversation…", Some(COMPACT));
                } else if compact_result == Some(CompactResult::Failed) {
                    let why = compact_error.as_deref().unwrap_or("no reason given");
                    tl.notice(Level::Error, format!("Compacting failed: {why}"), Some(COMPACT));
                }
                if let Some(mode) = permission_mode {
                    tl.update_state(|s| s.mode = Some(mode));
                }
            }
            System::CompactBoundary => {
                tl.clear_notice(COMPACT);
                tl.notice(Level::Info, "Compacted the conversation.", None);
            }
            System::ApiRetry { attempt, max_retries, error, error_status } => {
                let tries = match (attempt, max_retries) {
                    (Some(n), Some(max)) => format!("Retrying ({n}/{max})"),
                    (Some(n), None) => format!("Retrying ({n})"),
                    (None, _) => "Retrying".to_owned(),
                };
                let text = match (error, error_status) {
                    (Some(why), _) => format!("{tries}: {why}"),
                    (None, Some(status)) => format!("{tries}: HTTP {status}"),
                    (None, None) => tries,
                };
                tl.notice(Level::Warning, text, Some(RETRY));
            }
            System::SessionTitleChanged { title } => tl.update_state(|s| s.title = title.filter(|t| !t.is_empty())),
            System::SessionStateChanged { state: SessionState::Other } | System::Other => {}
        }
    }

    /// Claude went idle: the run is over. What waits stays: Claude runs it next, after going idle, or says it cancelled
    /// it.
    fn settle(&mut self, tl: &mut Timeline) {
        if !tl.busy() {
            return;
        }
        let stopping = std::mem::take(&mut self.stopping);
        tl.clear_notice(RETRY);
        for (id, _) in self.asks.drain() {
            tl.close_ask(id);
        }
        self.blocks.clear();
        tl.done(if stopping { Done::Stopped } else { Done::End });
    }
}

impl Adapter for Claude {
    const NAME: &'static str = "Claude Code";
    const ENV: &'static [(&'static str, &'static str)] = &[("CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS", "1")];

    fn args(&self) -> Vec<&str> {
        ARGS.iter().copied().chain(self.session_args()).collect()
    }

    fn tui_args(&self) -> Vec<&str> {
        self.session_args().into()
    }

    fn session(&self) -> Option<&str> {
        self.saved.then_some(self.session.as_str())
    }

    fn initialize(&mut self, tl: &mut Timeline, out: &mut Writes) {
        if let Some(file) = self.history.take() {
            self.replay(&file, tl, out);
        }
        self.control(OutRequest::Initialize, Effect::Initialize, out);
    }

    fn on_line(&mut self, line: &str, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        match serde_json::from_str(line)? {
            Record::ControlRequest { request_id, request } => self.on_request(request_id, request, tl, out),
            Record::ControlCancelRequest { request_id } => {
                if let Some(id) = self.asks.iter().find_map(|(id, a)| (a.request_id == request_id).then_some(*id)) {
                    self.asks.remove(&id);
                    tl.close_ask(id);
                }
            }
            Record::ControlResponse { response } => self.on_response(response, tl),
            Record::StreamEvent { event, api_message_id, parent_tool_use_id } => self.on_stream(event, &api_message_id, parent_tool_use_id.as_deref(), tl),
            // An API error as a message: its result says it.
            Record::Assistant { error: Some(_), .. } => {}
            Record::Assistant { message, parent_tool_use_id, error: None } => self.on_assistant(message, parent_tool_use_id.as_deref(), tl),
            Record::User { is_replay: true, uuid, .. } => self.on_echo(uuid, tl),
            Record::User { message, is_replay: false, .. } => self.on_results(message.content, tl),
            Record::System(system) => self.on_system(system, tl),
            Record::ConversationReset {} => {
                self.blocks.clear();
                self.tools.clear();
                self.asks.clear();
                // The new session's transcript starts with the command.
                self.saved = true;
                tl.reset();
            }
            Record::CommandLifecycle { command_uuid, state: Lifecycle::Cancelled } => self.unsend(command_uuid, tl),
            Record::Outcome(outcome) => self.on_outcome(outcome, tl),
            Record::RateLimitEvent { rate_limit_info: RateLimit { status: Some(LimitStatus::Rejected) } } => {
                tl.notice(Level::Warning, "Claude Code's usage limit is reached.", None);
            }
            Record::CommandLifecycle { state: Lifecycle::Other, .. } | Record::RateLimitEvent { .. } | Record::Other => {}
        }
        Ok(())
    }

    fn send(&mut self, text: String, how: How, from: Option<String>, tl: &mut Timeline, out: &mut Writes) -> ItemId {
        let busy = tl.busy();
        // The CLI's default priority sits behind a feature flag: always set it.
        let priority = if busy && how == How::Send { Priority::Later } else { Priority::Next };
        let uuid = Uuid::new_v4();
        out.write(&Out::User { message: OutMessage { role: "user", content: &text }, parent_tool_use_id: (), uuid, priority });
        let id = tl.send(text, from, busy);
        self.sent.insert(uuid, id);
        id
    }

    fn cancel(&mut self, id: ItemId, _tl: &mut Timeline, out: &mut Writes) {
        if let Some(uuid) = self.sent.iter().find_map(|(uuid, sent)| (*sent == id).then_some(*uuid)) {
            self.control(OutRequest::CancelAsyncMessage { message_uuid: uuid }, Effect::Cancel(uuid), out);
        }
    }

    fn answer(&mut self, id: ItemId, answer: &Answer, tl: &mut Timeline, out: &mut Writes) {
        let (Some(pending), Some(ask)) = (self.asks.get(&id), tl.ask(id)) else { return };
        let Some(decision) = decide(pending, ask, answer) else { return };
        out.write(&Out::ControlResponse { response: OutResponse::Success { request_id: &pending.request_id, response: decision } });
        self.asks.remove(&id);
        tl.close_ask(id);
    }

    /// Also before Claude says it's running: a message it hasn't taken may be about to start.
    fn stop(&mut self, tl: &mut Timeline, out: &mut Writes) {
        if !tl.busy() && self.sent.is_empty() {
            return;
        }
        self.stopping = true;
        // Without cancel_queued, messages waiting behind the run start as soon as it's interrupted.
        self.control(OutRequest::Interrupt { cancel_queued: true }, Effect::Interrupt, out);
    }

    fn set(&mut self, setting: Setting, value: String, tl: &mut Timeline, out: &mut Writes) {
        match setting {
            Setting::Model => {
                let request_id = self.request_id();
                out.write(&Out::ControlRequest { request_id: &request_id, request: OutRequest::SetModel { model: &value } });
                self.requests.insert(request_id, Effect::Model(value));
            }
            Setting::Mode => match value.parse() {
                Ok(mode) => self.control(OutRequest::SetPermissionMode { mode }, Effect::Mode(mode), out),
                Err(UnknownMode) => tl.notice(Level::Warning, format!("Claude Code has no mode {value}."), None),
            },
        }
    }

    fn stopping(&self) -> bool {
        self.stopping
    }
}
