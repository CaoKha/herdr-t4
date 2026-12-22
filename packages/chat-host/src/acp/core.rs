//! ACP (`<agent> acp`) for Antigravity, omp and Devin: each line the agent prints and each command from the host
//! becomes calls on the timeline and JSON-RPC for the agent's input. What differs per agent is its `Profile`.
use super::refs::Refs;
use super::tools;
use super::wire::{
    Block, Call, ConfigOption, Configured, Content, Entry, Envelope, INVALID_PARAMS, METHOD_NOT_FOUND, Models, Modes, Notify, Opened, Outcome, PermissionKind, PermissionRequest,
    Permitted, Prompted, Refusal, Reply, Request, RequestId, RpcError, StopReason, ToolUpdate, Update, UpdateEvent, Initialize,
};
use crate::adapter::{Adapter, Answer, How, Setting, Writes, said};
use crate::timeline::{Ask, Call as Shown, Choice, ChoiceKind, Command, Done, ItemId, Known, Level, Mode, Model, Timeline};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::marker::PhantomData;
use std::path::PathBuf;

/// What one ACP agent does its own way.
pub trait Profile: Send + 'static {
    const NAME: &'static str;
    /// The terminal UI's option that opens a session by its id.
    const RESUME: &'static str;
    /// The `_meta` key with the agent's own name for a tool.
    const TOOL_NAME: Option<&'static str> = None;
    /// Its replies cite files in `<ref_file>` tags.
    const REF_TAGS: bool = false;
}

#[derive(Debug)]
pub struct Agy;

impl Profile for Agy {
    const NAME: &'static str = "Antigravity";
    const RESUME: &'static str = "--conversation";
}

#[derive(Debug)]
pub struct Omp;

impl Profile for Omp {
    const NAME: &'static str = "omp";
    const RESUME: &'static str = "--resume";
}

#[derive(Debug)]
pub struct Devin;

impl Profile for Devin {
    const NAME: &'static str = "Devin";
    const RESUME: &'static str = "--resume";
    const TOOL_NAME: Option<&'static str> = Some("cognition.ai/inferenceToolName");
    const REF_TAGS: bool = true;
}

/// The person's own model and mode, for an agent whose ACP mode doesn't apply them itself (Antigravity).
#[derive(Debug, Default)]
pub struct Defaults {
    pub model: Option<String>,
    pub mode: Option<String>,
}

#[derive(Debug)]
enum Session {
    /// Not open yet: the one to load, if any.
    Pending { session: Option<String>, opening: Opening },
    /// `saved`: a new run can load it, which the agent allows once a prompt has gone to it.
    Open { id: String, saved: bool },
}

#[derive(Debug)]
enum Opening {
    Resume,
    StartNew,
    Failed,
}

#[derive(Debug)]
enum Turn {
    Idle,
    /// A prompt the agent hasn't answered; `stop`, the person asked to stop it.
    Running { stop: bool },
}

#[derive(Debug)]
enum Effect {
    Initialize,
    Open { loaded: bool },
    Prompt,
    /// session/set_config_option; its answer may leave the options out.
    Option { id: String, value: String },
    Model(String),
    Mode(String),
}

#[derive(Debug)]
struct Open {
    rpc: RequestId,
    /// Each choice's option id, in order.
    options: Vec<String>,
    /// The first option that says no: the answer to a dismiss or a reason.
    deny: Option<usize>,
}

/// A text block the agent is still streaming.
#[derive(Debug, Clone, Copy)]
struct Streaming {
    id: ItemId,
    thinking: bool,
}

/// A setting's value: its id and its name.
type Named = (String, Option<String>);

/// The session's settings as the agent last said them, in ACP's newer form (`options`) or its older one.
#[derive(Debug, Default)]
struct Settings {
    options: Vec<ConfigOption>,
    models: Option<Models>,
    modes: Option<Modes>,
}

impl Settings {
    fn read(&mut self, o: Opened) {
        self.options = o.config_options.unwrap_or_default();
        self.models = o.models;
        self.modes = o.modes;
    }

    fn option(&self, category: &str) -> Option<&ConfigOption> {
        self.options.iter().find(|o| o.category.as_deref() == Some(category))
    }

    fn option_mut(&mut self, category: &str) -> Option<&mut ConfigOption> {
        self.options.iter_mut().find(|o| o.category.as_deref() == Some(category))
    }

    /// A select's values, as id and name, and its current one.
    fn select(&self, category: &str) -> Option<(Vec<Named>, Option<String>)> {
        let o = self.option(category)?;
        let values = o
            .options
            .iter()
            .flat_map(|e| match e {
                Entry::Value(c) => std::slice::from_ref(c),
                Entry::Group { options } => options.as_slice(),
                Entry::Other(_) => &[],
            })
            .map(|c| (c.value.clone(), c.name.clone()))
            .collect();
        Some((values, o.current_value.as_str().map(str::to_owned)))
    }

    fn models(&self) -> (Vec<Model>, Option<String>) {
        let (values, current) = self.select("model").unwrap_or_else(|| match &self.models {
            Some(m) => (m.available_models.iter().map(|m| (m.model_id.clone(), m.name.clone())).collect(), m.current_model_id.clone()),
            None => (Vec::new(), None),
        });
        (values.into_iter().map(|(id, name)| Model { id, name }).collect(), current)
    }

    fn modes(&self) -> (Vec<Mode>, Option<String>) {
        let (values, current) = self.select("mode").unwrap_or_else(|| match &self.modes {
            Some(m) => (m.available_modes.iter().map(|m| (m.id.clone(), m.name.clone())).collect(), m.current_mode_id.clone()),
            None => (Vec::new(), None),
        });
        (values.into_iter().map(|(id, name)| Mode { label: name.unwrap_or_else(|| id.clone()), id }).collect(), current)
    }

    fn set_mode(&mut self, mode: String) {
        if let Some(o) = self.option_mut("mode") {
            o.current_value = Value::from(mode.as_str());
        }
        if let Some(m) = &mut self.modes {
            m.current_mode_id = Some(mode);
        }
    }

    fn show(&self, tl: &mut Timeline) {
        let ((models, model), (modes, mode)) = (self.models(), self.modes());
        tl.update_state(|s| (s.models, s.model, s.modes, s.mode) = (models, model, modes, mode));
    }
}

/// The host's requests: numbered, and what each does once the agent answers.
#[derive(Debug, Default)]
struct Rpc {
    next: u64,
    effects: HashMap<u64, Effect>,
}

impl Rpc {
    fn call(&mut self, call: Call<'_>, effect: Effect, out: &mut Writes) {
        self.next += 1;
        out.write(&Request::new(self.next, call));
        self.effects.insert(self.next, effect);
    }
}

#[derive(Debug)]
pub struct Acp<P: Profile> {
    cwd: PathBuf,
    session: Session,
    turn: Turn,
    /// Messages not sent yet: before the session opens, or behind the prompt under way. ACP takes one at a time.
    waiting: VecDeque<ItemId>,
    streaming: Option<Streaming>,
    refs: Refs,
    /// The turn's tool calls by the agent's id: their card, and the call as far as it's known.
    tools: HashMap<String, (ItemId, ToolUpdate)>,
    /// The person's message a load's replay is spelling out.
    past_prompt: String,
    settings: Settings,
    defaults: Defaults,
    /// The defaults' settings not answered yet.
    settling: usize,
    asks: HashMap<ItemId, Open>,
    rpc: Rpc,
    profile: PhantomData<P>,
}

fn read<T: DeserializeOwned>(params: Value) -> Result<T, serde_json::Error> {
    serde_json::from_value(params)
}

impl<P: Profile> Acp<P> {
    /// In `cwd`; `session`, one to load, else a new one, which takes `defaults`.
    pub fn new(cwd: PathBuf, session: Option<String>, defaults: Defaults) -> Self {
        Self {
            cwd,
            session: Session::Pending { session, opening: Opening::Resume },
            turn: Turn::Idle,
            waiting: VecDeque::new(),
            streaming: None,
            refs: Refs::default(),
            tools: HashMap::new(),
            past_prompt: String::new(),
            settings: Settings::default(),
            defaults,
            settling: 0,
            asks: HashMap::new(),
            rpc: Rpc::default(),
            profile: PhantomData,
        }
    }

    fn open_session(&mut self, out: &mut Writes) {
        match &self.session {
            Session::Pending { session: Some(id), opening: Opening::Resume } => self.rpc.call(Call::Load { session_id: id, cwd: &self.cwd, mcp_servers: [] }, Effect::Open { loaded: true }, out),
            Session::Pending { opening: Opening::Resume | Opening::StartNew | Opening::Failed, .. } | Session::Open { .. } => {
                self.rpc.call(Call::New { cwd: &self.cwd, mcp_servers: [] }, Effect::Open { loaded: false }, out)
            }
        }
    }

    fn own(&self, session: &str) -> bool {
        matches!(&self.session, Session::Open { id, .. } if id == session)
    }

    /// Prompts the first message waiting once the session is open and no prompt runs.
    fn flush(&mut self, tl: &mut Timeline, out: &mut Writes) {
        if self.settling > 0 {
            return;
        }
        let (Session::Open { id: session, saved }, Turn::Idle) = (&mut self.session, &self.turn) else { return };
        let Some((id, m)) = std::iter::from_fn(|| self.waiting.pop_front()).find_map(|id| Some((id, tl.sent(id)?))) else { return };
        self.rpc.call(Call::Prompt { session_id: session, prompt: [Block::Text { text: &m.text }] }, Effect::Prompt, out);
        *saved = true;
        self.turn = Turn::Running { stop: false };
        tl.start();
        // ACP doesn't echo a prompt: the agent has it now.
        tl.echo(id);
        for id in &self.waiting {
            tl.hold(*id);
        }
    }

    fn ended(&mut self, reason: Result<StopReason, String>, tl: &mut Timeline, out: &mut Writes) {
        let stopped = self.stopping() || reason == Ok(StopReason::Cancelled);
        self.close_text(tl);
        match reason {
            Ok(StopReason::MaxTokens) => tl.notice(Level::Warning, format!("{} stopped: the reply reached its length limit.", P::NAME), None),
            Ok(StopReason::MaxTurnRequests) => tl.notice(Level::Warning, format!("{} stopped: the turn reached its limit of model requests.", P::NAME), None),
            Ok(StopReason::Refusal) => tl.notice(Level::Warning, format!("{} refused to go on.", P::NAME), None),
            Ok(StopReason::EndTurn | StopReason::Cancelled | StopReason::Other) => {}
            Err(_) if self.stopping() => {}
            Err(why) => tl.notice(Level::Error, format!("{}: {why}", P::NAME), None),
        }
        // The prompt's answer settles the turn: an ask still open no longer waits.
        for (id, _) in self.asks.drain() {
            tl.close_ask(id);
        }
        self.tools.clear();
        self.turn = Turn::Idle;
        tl.done(if stopped { Done::Stopped } else { Done::End });
        self.flush(tl, out);
    }

    /// The agent can't take messages: what waits goes back, and what's sent later says so.
    fn fail(&mut self, tl: &mut Timeline) {
        if let Session::Pending { opening, .. } = &mut self.session {
            *opening = Opening::Failed;
        }
        for id in self.waiting.drain(..) {
            tl.unsend(id);
        }
    }

    fn on_response(&mut self, id: i64, result: Value, error: Option<RpcError>, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        let Some(effect) = u64::try_from(id).ok().and_then(|id| self.rpc.effects.remove(&id)) else { return Ok(()) };
        if let Some(error) = error {
            self.refused(effect, error, tl, out);
            return Ok(());
        }
        match effect {
            Effect::Initialize => self.open_session(out),
            Effect::Open { loaded } => {
                // An older agent answers a load with null.
                let opened = match read::<Option<Opened>>(result) {
                    Ok(opened) => opened.unwrap_or_default(),
                    Err(e) => {
                        self.refused(Effect::Open { loaded }, RpcError { code: INVALID_PARAMS, message: e.to_string() }, tl, out);
                        return Ok(());
                    }
                };
                let pending = match &mut self.session {
                    Session::Pending { session, opening: Opening::Resume } if loaded => session.take(),
                    Session::Pending { opening: Opening::Resume | Opening::StartNew | Opening::Failed, .. } | Session::Open { .. } => None,
                };
                let Some(id) = opened.session_id.clone().or(pending) else {
                    tl.notice(Level::Error, format!("{} opened a session without an id.", P::NAME), None);
                    self.fail(tl);
                    return Ok(());
                };
                self.end_replay(tl);
                self.session = Session::Open { id, saved: loaded };
                self.settings.read(opened);
                self.settings.show(tl);
                if !loaded {
                    self.apply_defaults(tl, out);
                }
                self.flush(tl, out);
            }
            Effect::Prompt => self.ended(read::<Prompted>(result).map(|p| p.stop_reason).map_err(|e| e.to_string()), tl, out),
            Effect::Option { id, value } => {
                self.settled(tl, out);
                match read::<Configured>(result)?.config_options {
                    Some(options) => self.settings.options = options,
                    None => {
                        if let Some(o) = self.settings.options.iter_mut().find(|o| o.id == id) {
                            o.current_value = Value::from(value);
                        }
                    }
                }
                self.settings.show(tl);
            }
            Effect::Model(model) => {
                self.settled(tl, out);
                if let Some(m) = &mut self.settings.models {
                    m.current_model_id = Some(model);
                }
                self.settings.show(tl);
            }
            Effect::Mode(mode) => {
                self.settled(tl, out);
                self.settings.set_mode(mode);
                self.settings.show(tl);
            }
        }
        Ok(())
    }

    fn refused(&mut self, effect: Effect, error: RpcError, tl: &mut Timeline, out: &mut Writes) {
        let why = error.message;
        match effect {
            Effect::Initialize => {
                tl.notice(Level::Error, format!("{} didn't start: {why}", P::NAME), None);
                self.fail(tl);
            }
            Effect::Open { loaded: true } => {
                // What the replay showed belongs to the session that didn't load.
                self.end_replay(tl);
                tl.reset();
                tl.notice(Level::Warning, format!("Couldn't resume the {} session ({why}); started a new one.", P::NAME), None);
                if let Session::Pending { opening, .. } = &mut self.session {
                    *opening = Opening::StartNew;
                }
                self.open_session(out);
            }
            Effect::Open { loaded: false } => {
                tl.notice(Level::Error, format!("{} couldn't start a session: {why}", P::NAME), None);
                self.fail(tl);
            }
            Effect::Prompt => self.ended(Err(why), tl, out),
            Effect::Option { .. } | Effect::Model(_) | Effect::Mode(_) => {
                tl.notice(Level::Warning, format!("{} didn't change the setting: {why}", P::NAME), None);
                self.settled(tl, out);
            }
        }
    }

    /// A setting answered: once the defaults are, the first message goes.
    fn settled(&mut self, tl: &mut Timeline, out: &mut Writes) {
        if self.settling > 0 {
            self.settling -= 1;
            self.flush(tl, out);
        }
    }

    /// The person's own model and mode, where the agent offers them and runs another; the first prompt waits for them.
    fn apply_defaults(&mut self, tl: &mut Timeline, out: &mut Writes) {
        let Defaults { model, mode } = std::mem::take(&mut self.defaults);
        let (models, current) = self.settings.models();
        if let Some(m) = model.and_then(|want| models.into_iter().find(|m| m.id == want || m.name.as_ref() == Some(&want)))
            && current.as_ref() != Some(&m.id)
        {
            self.set(Setting::Model, m.id, tl, out);
            self.settling += 1;
        }
        let (modes, current) = self.settings.modes();
        if let Some(mode) = mode.filter(|want| current.as_ref() != Some(want) && modes.iter().any(|m| m.id == *want)) {
            self.set(Setting::Mode, mode, tl, out);
            self.settling += 1;
        }
    }

    fn show_past_prompt(&mut self, tl: &mut Timeline) {
        if !self.past_prompt.is_empty() {
            tl.add_user(std::mem::take(&mut self.past_prompt));
        }
    }

    /// The load's replay is over. The timeline is idle, so a call it left running shows stopped.
    fn end_replay(&mut self, tl: &mut Timeline) {
        self.show_past_prompt(tl);
        self.close_text(tl);
        self.tools.clear();
    }

    fn on_update(&mut self, update: Update, tl: &mut Timeline) {
        match update {
            Update::Message { content: Content::Text { text } } => self.say(false, &text, tl),
            Update::Thought { content: Content::Text { text } } => self.say(true, &text, tl),
            Update::ToolCall(u) | Update::ToolChange(u) => self.on_tool(u, tl),
            Update::Usage { used, size, cost } => tl.update_state(|s| {
                s.usage.context_tokens = used.or(s.usage.context_tokens);
                s.usage.context_window = size.filter(|&n| n > 0).or(s.usage.context_window);
                s.usage.cost = cost.filter(|c| c.currency == "USD").map(|c| c.amount).or(s.usage.cost);
            }),
            Update::Options { config_options } => {
                self.settings.options = config_options;
                self.settings.show(tl);
            }
            Update::Mode { current_mode_id } => {
                self.settings.set_mode(current_mode_id);
                self.settings.show(tl);
            }
            Update::Info { title: Some(title) } if !title.is_empty() => tl.update_state(|s| s.title = Some(title)),
            Update::Commands { available_commands } => tl.update_state(|s| {
                s.commands = available_commands.into_iter().map(|c| Command::new(c.name, c.description)).collect();
            }),
            Update::Message { content: Content::Other } | Update::Thought { content: Content::Other } | Update::Info { .. } | Update::User { .. } | Update::Other => {}
        }
    }

    fn say(&mut self, thinking: bool, chunk: &str, tl: &mut Timeline) {
        // Thinking after reply text the refs still hold: that text shows first.
        if self.streaming.map_or(thinking, |s| s.thinking != thinking) {
            self.close_text(tl);
        }
        let text = if P::REF_TAGS && !thinking { self.refs.push(chunk) } else { chunk.to_owned() };
        self.show_text(thinking, &text, tl);
    }

    fn show_text(&mut self, thinking: bool, text: &str, tl: &mut Timeline) {
        if text.is_empty() {
            return;
        }
        match self.streaming {
            Some(s) => tl.append(s.id, text),
            None => self.streaming = Some(Streaming { id: tl.add_text(None, thinking, text), thinking }),
        }
    }

    /// The text block ends: a tool call or a turn's end comes between it and the next.
    fn close_text(&mut self, tl: &mut Timeline) {
        if P::REF_TAGS {
            let rest = self.refs.flush();
            self.show_text(false, &rest, tl);
        }
        self.streaming = None;
    }

    fn on_tool(&mut self, u: ToolUpdate, tl: &mut Timeline) {
        self.close_text(tl);
        let (card, call) = match self.tools.remove(&u.tool_call_id) {
            Some((card, mut known)) => {
                known.merge(u);
                tl.set_call(card, Shown::Known(tools::call(&known, P::TOOL_NAME, &self.cwd)));
                (card, known)
            }
            None => (tl.add_tool(None, Shown::Known(tools::call(&u, P::TOOL_NAME, &self.cwd))), u),
        };
        if let Some((ok, output)) = tools::outcome(&call) {
            tl.finish_tool(card, ok, &output);
        }
        self.tools.insert(call.tool_call_id.clone(), (card, call));
    }

    /// One of the agent's requests: a permission becomes an ask; anything else is refused, as it may wait.
    fn on_request(&mut self, rpc: RequestId, method: &str, params: Value, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        if method != "session/request_permission" {
            out.write(&Refusal::new(&rpc, METHOD_NOT_FOUND, "The chat can't answer this request."));
            tl.notice(Level::Warning, format!("{} asked for something the chat can't answer ({method}); its terminal UI can.", P::NAME), None);
            return Ok(());
        }
        let r: PermissionRequest = match read(params) {
            Ok(r) => r,
            Err(e) => {
                // It waits for an answer: it gets one.
                out.write(&Reply::new(&rpc, Permitted { outcome: Outcome::Cancelled }));
                return Err(e);
            }
        };
        // After a stop the agent gets `cancelled` for every request (ACP).
        if !self.own(&r.session_id) || self.stopping() {
            out.write(&Reply::new(&rpc, Permitted { outcome: Outcome::Cancelled }));
            return Ok(());
        }
        // An ask may name its call only by id (Devin): its card says what it is.
        let (card, mut call) = self.tools.get(&r.tool_call.tool_call_id).map_or_else(|| (None, ToolUpdate::default()), |(card, u)| (Some(*card), u.clone()));
        call.merge(r.tool_call);
        let Known { name: tool, title, input, .. } = tools::call(&call, P::TOOL_NAME, &self.cwd);
        let title = title.unwrap_or_else(|| format!("Allow {tool}?"));
        let mut options = Vec::with_capacity(r.options.len());
        let mut choices = Vec::with_capacity(r.options.len());
        let mut deny = None;
        for o in r.options {
            let kind = match o.kind {
                PermissionKind::AllowOnce | PermissionKind::Other => ChoiceKind::Allow,
                PermissionKind::AllowAlways => ChoiceKind::AllowAlways,
                PermissionKind::RejectOnce | PermissionKind::RejectAlways => ChoiceKind::Deny,
            };
            if kind == ChoiceKind::Deny && deny.is_none() {
                deny = Some(options.len());
            }
            options.push(o.option_id);
            choices.push(Choice { label: o.name, kind });
        }
        let id = tl.open_ask(Ask::Permission { tool, call: card, title, input, choices });
        self.asks.insert(id, Open { rpc, options, deny });
        Ok(())
    }
}

impl<P: Profile> Adapter for Acp<P> {
    const NAME: &'static str = P::NAME;
    const ENV: &'static [(&'static str, &'static str)] = &[];

    fn args(&self) -> Vec<&str> {
        vec!["acp"]
    }

    fn tui_args(&self) -> Vec<&str> {
        self.session().map_or_else(Vec::new, |id| vec![P::RESUME, id])
    }

    fn session(&self) -> Option<&str> {
        match &self.session {
            Session::Pending { session, .. } => session.as_deref(),
            Session::Open { id, saved: true } => Some(id),
            Session::Open { saved: false, .. } => None,
        }
    }

    fn initialize(&mut self, _tl: &mut Timeline, out: &mut Writes) {
        self.rpc.call(Call::Initialize(Initialize::new(env!("CARGO_PKG_VERSION"))), Effect::Initialize, out);
    }

    fn on_line(&mut self, line: &str, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        let Envelope { id, method, params, result, error } = serde_json::from_str(line)?;
        match (id, method) {
            (Some(id), Some(method)) => self.on_request(id, &method, params, tl, out),
            (None, Some(method)) if method == "session/update" => {
                let UpdateEvent { session_id, update } = read(params)?;
                if self.own(&session_id) {
                    self.on_update(update, tl);
                } else if matches!(&self.session, Session::Pending { session: Some(id), opening: Opening::Resume } if *id == session_id) {
                    // A load replays the session before it answers, as it streamed.
                    match update {
                        Update::User { content: Content::Text { text } } => {
                            self.close_text(tl);
                            self.past_prompt.push_str(&text);
                        }
                        update => {
                            self.show_past_prompt(tl);
                            self.on_update(update, tl);
                        }
                    }
                }
                Ok(())
            }
            (Some(RequestId::Number(id)), None) => self.on_response(id, result, error, tl, out),
            (None, Some(_)) | (Some(RequestId::Text(_)) | None, None) => Ok(()),
        }
    }

    /// ACP has no steer: a message waits for the prompt under way.
    fn send(&mut self, text: String, _how: How, from: Option<String>, tl: &mut Timeline, out: &mut Writes) -> ItemId {
        let id = tl.send(text, from, matches!(self.turn, Turn::Running { .. }));
        if let Session::Pending { opening: Opening::Failed, .. } = &self.session {
            tl.unsend(id);
            tl.notice(Level::Error, format!("{} has no session open: start the chat again.", P::NAME), None);
            return id;
        }
        self.waiting.push_back(id);
        self.flush(tl, out);
        id
    }

    fn cancel(&mut self, id: ItemId, tl: &mut Timeline, _out: &mut Writes) {
        if let Some(at) = self.waiting.iter().position(|w| *w == id) {
            self.waiting.remove(at);
            tl.unsend(id);
        }
    }

    fn answer(&mut self, id: ItemId, answer: &Answer, tl: &mut Timeline, out: &mut Writes) {
        let Some(open) = self.asks.get(&id) else { return };
        let mut reason = None;
        let pick = match answer {
            Answer::Pick(i) if *i < open.options.len() => Some(*i),
            Answer::Pick(_) | Answer::Answers(_) => return,
            Answer::Dismiss => open.deny,
            Answer::Text(text) => {
                let Some(text) = said(text) else { return };
                reason = Some(text.to_owned());
                open.deny
            }
        };
        let outcome = match pick {
            Some(i) => Outcome::Selected { option_id: &open.options[i] },
            None => Outcome::Cancelled,
        };
        out.write(&Reply::new(&open.rpc, Permitted { outcome }));
        self.asks.remove(&id);
        tl.close_ask(id);
        // The reason for a no goes to the agent as the person's next message.
        if let Some(reason) = reason {
            self.send(reason, How::Send, None, tl, out);
        }
    }

    /// ACP's cancel: the agent answers the prompt as cancelled, and every request it left open as cancelled too.
    fn stop(&mut self, tl: &mut Timeline, out: &mut Writes) {
        for id in self.waiting.drain(..) {
            tl.unsend(id);
        }
        let (Session::Open { id: session, .. }, Turn::Running { stop }) = (&self.session, &mut self.turn) else { return };
        *stop = true;
        out.write(&Notify::new(Call::Cancel { session_id: session }));
        for (id, open) in self.asks.drain() {
            out.write(&Reply::new(&open.rpc, Permitted { outcome: Outcome::Cancelled }));
            tl.close_ask(id);
        }
    }

    fn set(&mut self, setting: Setting, value: String, tl: &mut Timeline, out: &mut Writes) {
        let Session::Open { id: session, .. } = &self.session else {
            return tl.notice(Level::Warning, format!("{} hasn't opened the session yet.", P::NAME), None);
        };
        let category = match setting {
            Setting::Model => "model",
            Setting::Mode => "mode",
        };
        // A mode goes by session/set_mode wherever the agent offers it: Antigravity takes no mode option.
        let option = self.settings.option(category).filter(|_| setting == Setting::Model || self.settings.modes.is_none());
        let (call, effect) = match (option, setting) {
            (Some(o), _) => (Call::SetOption { session_id: session, config_id: &o.id, value: &value }, Effect::Option { id: o.id.clone(), value: value.clone() }),
            (None, Setting::Model) => (Call::SetModel { session_id: session, model_id: &value }, Effect::Model(value.clone())),
            (None, Setting::Mode) => (Call::SetMode { session_id: session, mode_id: &value }, Effect::Mode(value.clone())),
        };
        self.rpc.call(call, effect, out);
    }

    fn stopping(&self) -> bool {
        matches!(self.turn, Turn::Running { stop: true })
    }
}
