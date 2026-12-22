//! Codex's app-server protocol: each line Codex prints and each command from the host becomes calls on the timeline
//! and JSON-RPC for Codex's input.
use super::tools;
use super::wire::{
    Answered, Answers, Call, Capabilities, ClientInfo, Collaboration, CollaborationSettings, CommandApproval, Decided, Delta, Envelope, ErrorEvent,
    FileApproval, Granted, INVALID_REQUEST, Input, Item, ItemEvent, METHOD_NOT_FOUND, Models, NameEvent, Notify, Opened, PastTurn, Patch, PermissionsApproval,
    Refusal, RefusalError, Reply, Request, RequestId, Rerouted, Resolved, RpcError, Settings, SettingsEvent, Skill, Skills, Started, TurnEvent, TurnStatus, Turns,
    UsageEvent, UserContent, UserInput, WarningEvent,
};
use crate::adapter::{Adapter, Answer, How, Setting, Writes, said};
use crate::timeline::{Ask, Call as Shown, Choice, ChoiceKind, Command, Done, ItemId, Level, Message, Mode, Model, Question, QuestionOption, Timeline};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;

const RETRY: &str = "retry";
const COMPACT: &str = "compact";
/// How many of a resumed thread's latest turns show.
const HISTORY_TURNS: u32 = 50;
const DECLINE: &str = "decline";

/// A mode the chat offers: an approval policy and a sandbox, as Codex's terminal UI's presets pair them.
struct Preset {
    id: &'static str,
    label: &'static str,
    approval: &'static str,
    sandbox: &'static str,
    /// Codex asks and plans instead of changing anything.
    plan: bool,
}

const PRESETS: [Preset; 5] = [
    Preset { id: "untrusted", label: "Ask first", approval: "untrusted", sandbox: "workspaceWrite", plan: false },
    Preset { id: "read-only", label: "Read only", approval: "on-request", sandbox: "readOnly", plan: false },
    Preset { id: "auto", label: "Auto", approval: "on-request", sandbox: "workspaceWrite", plan: false },
    Preset { id: "full", label: "Full access", approval: "never", sandbox: "dangerFullAccess", plan: false },
    Preset { id: "plan", label: "Plan", approval: "on-request", sandbox: "readOnly", plan: true },
];

/// A sandbox of `kind` as Codex's presets set it.
fn sandbox(kind: &str) -> Value {
    match kind {
        "workspaceWrite" => json!({ "type": kind, "writableRoots": [], "networkAccess": false, "excludeTmpdirEnvVar": false, "excludeSlashTmp": false }),
        "readOnly" => json!({ "type": kind, "networkAccess": false }),
        _ => json!({ "type": kind }),
    }
}

/// The thread's settings as Codex last said them: what the header's model and mode are read from.
#[derive(Debug, Default)]
struct Current {
    model: Option<String>,
    approval: Option<Value>,
    reviewer: Option<String>,
    sandbox: Option<Value>,
    plan: bool,
    effort: Option<String>,
    /// How reasoning is summed up: unset, Codex shows none.
    summary: Option<Value>,
}

impl Current {
    fn read(&mut self, s: Settings, sandbox: Option<Value>) {
        self.model = s.model.or(self.model.take());
        self.approval = s.approval_policy.or(self.approval.take());
        self.reviewer = s.approvals_reviewer.or(self.reviewer.take());
        self.sandbox = s.sandbox_policy.or(sandbox).or(self.sandbox.take());
        self.plan = s.collaboration_mode.map_or(self.plan, |m| m.mode == "plan");
        self.effort = s.effort.or(self.effort.take());
        self.summary = s.summary.or(self.summary.take());
    }

    fn took(&mut self, p: Patch) {
        self.model = p.model.or(self.model.take());
        self.approval = p.approval_policy.map(Value::from).or(self.approval.take());
        self.reviewer = p.approvals_reviewer.or(self.reviewer.take());
        self.sandbox = p.sandbox_policy.or(self.sandbox.take());
        self.plan = p.collaboration_mode.map_or(self.plan, |c| c.mode == "plan");
    }

    /// The preset these settings are, if any: the person's own configuration may be none.
    fn mode(&self) -> Option<&'static str> {
        if self.plan {
            return Some("plan");
        }
        let approval = self.approval.as_ref().and_then(Value::as_str);
        let sandbox = self.sandbox.as_ref().and_then(|s| s["type"].as_str());
        let by_user = self.reviewer.as_deref().is_none_or(|r| r == "user");
        PRESETS.iter().find(|p| !p.plan && by_user && approval == Some(p.approval) && sandbox == Some(p.sandbox)).map(|p| p.id)
    }

    /// The sandbox a preset takes: the current one when it's of that kind, which keeps the person's own folders.
    fn sandbox_for(&self, kind: &str) -> Value {
        self.sandbox.clone().filter(|s| s["type"] == kind).unwrap_or_else(|| sandbox(kind))
    }

    fn collaboration(&self, plan: bool) -> Collaboration {
        let settings = CollaborationSettings { model: self.model.clone().unwrap_or_default(), reasoning_effort: self.effort.clone(), developer_instructions: () };
        Collaboration { mode: if plan { "plan" } else { "default" }, settings }
    }

    fn show(&self, tl: &mut Timeline) {
        tl.update_state(|s| (s.model, s.mode) = (self.model.clone(), self.mode().map(str::to_owned)));
    }
}

#[derive(Debug)]
enum Thread {
    /// Codex hasn't opened it: the one to resume, if any.
    Pending { session: Option<String>, opening: Opening },
    /// `saved`: Codex has written it, so a new run can resume it. A new thread is written at its first turn.
    Open { id: String, saved: bool },
}

#[derive(Debug)]
enum Opening {
    Resume,
    StartNew,
    Failed,
}

/// `stop`: the person asked to stop it.
#[derive(Debug)]
enum Turn {
    /// The resumed thread's past turns haven't come: a message waits, so it shows after them.
    Loading,
    Idle,
    /// A turn/start Codex hasn't answered.
    Starting { stop: bool },
    Running { id: String, stop: bool },
}

#[derive(Debug)]
enum Effect {
    Initialize,
    Open { resumed: bool },
    History,
    Models,
    Skills,
    Start(ItemId),
    Steer(ItemId),
    Interrupt,
    Setting(Patch),
}

/// What answering an ask tells Codex.
#[derive(Debug)]
enum Pending {
    /// Each choice's decision, in order.
    Decisions(Vec<Value>),
    /// The permissions asked for.
    Permissions(Value),
    /// Each question's id, in order.
    Questions(Vec<String>),
}

/// A message sent to Codex that it hasn't echoed.
#[derive(Debug)]
struct Sent {
    id: ItemId,
    /// Codex took the request: a turn that ends without echoing it drops it.
    taken: bool,
    stopped: bool,
}

#[derive(Debug)]
struct Open {
    rpc: RequestId,
    pending: Pending,
}

/// The host's requests: numbered, and what each does once Codex answers.
#[derive(Debug, Default)]
struct Rpc {
    next: u64,
    effects: HashMap<u64, Effect>,
}

impl Rpc {
    fn call(&mut self, call: Call<'_>, effect: Effect, out: &mut Writes) {
        self.next += 1;
        out.write(&Request { id: self.next, call });
        self.effects.insert(self.next, effect);
    }
}

#[derive(Debug)]
pub struct Codex {
    cwd: PathBuf,
    skills: Vec<SkillRef>,
    thread: Thread,
    turn: Turn,
    /// A retry's notice shows until Codex says something again.
    retrying: bool,
    /// Messages not sent to Codex yet: before its thread opens, while a turn starts, or behind the turn under way.
    waiting: VecDeque<(ItemId, How)>,
    /// Sent to Codex and not echoed, in the order sent.
    sent: Vec<Sent>,
    /// Text blocks and tool cards, by Codex's item id.
    items: HashMap<String, ItemId>,
    /// A sub-agent's thread, to the card of the call that started it.
    children: HashMap<String, ItemId>,
    current: Current,
    asks: HashMap<ItemId, Open>,
    rpc: Rpc,
}

fn read<T: DeserializeOwned>(params: Value) -> Result<T, serde_json::Error> {
    serde_json::from_value(params)
}

/// A message as Codex takes it: one that starts with a skill's `/name` names it as `$name`, as Codex's own UI does, with
/// the skill.
fn input<'a>(m: &'a Message, skills: &'a [SkillRef]) -> Vec<Input<'a>> {
    let word = m.text.split(char::is_whitespace).next().unwrap_or_default();
    let skill = word.strip_prefix('/').and_then(|name| skills.iter().find(|s| s.name == name));
    match skill {
        Some(s) => {
            let text = format!("${}{}", s.name, &m.text[word.len()..]);
            vec![Input::Text { text: text.into(), text_elements: [] }, Input::Skill { name: &s.name, path: &s.path }]
        }
        None => vec![Input::Text { text: m.text.as_str().into(), text_elements: [] }],
    }
}

/// A message as the person typed it: a skill it names as `$name` at its start, as `/name`.
fn typed(text: String, content: &[UserContent]) -> String {
    let named = content.iter().find_map(|c| match c {
        UserContent::Skill { name } => text.strip_prefix('$').and_then(|t| t.strip_prefix(name.as_str())).filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace)).map(|rest| format!("/{name}{rest}")),
        UserContent::Text { .. } | UserContent::Other => None,
    });
    named.unwrap_or(text)
}

/// A skill a message can name: its `/name` and its SKILL.md.
#[derive(Debug)]
struct SkillRef {
    name: String,
    path: String,
}

fn reply(rpc: &RequestId, result: impl Serialize, out: &mut Writes) {
    out.write(&Reply { id: rpc, result });
}

/// The choices Codex offers for a command, in its order, with a plain deny always among them.
fn command_choices(offered: Option<Vec<Value>>) -> (Vec<Choice>, Vec<Value>) {
    let offered = offered.filter(|o| !o.is_empty()).unwrap_or_else(|| ["accept", "acceptForSession", DECLINE, "cancel"].map(Value::from).into());
    let mut choices: Vec<(Choice, Value)> = Vec::with_capacity(offered.len() + 1);
    for decision in offered {
        let (label, kind) = match decision.as_str() {
            Some("accept") => ("Allow".to_owned(), ChoiceKind::Allow),
            Some("acceptForSession") => ("Always allow".to_owned(), ChoiceKind::AllowAlways),
            Some(DECLINE) => ("Deny".to_owned(), ChoiceKind::Deny),
            Some("cancel") => ("Deny and stop".to_owned(), ChoiceKind::Deny),
            Some(_) => continue,
            None => {
                let rule = decision.pointer("/acceptWithExecpolicyAmendment/execpolicy_amendment").and_then(Value::as_array);
                let host = decision.pointer("/applyNetworkPolicyAmendment/network_policy_amendment/host").and_then(Value::as_str);
                match (rule, host) {
                    (Some(rule), _) => (format!("Always allow `{}`", rule.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")), ChoiceKind::AllowAlways),
                    (None, Some(host)) => (format!("Always allow {host}"), ChoiceKind::AllowAlways),
                    (None, None) => continue,
                }
            }
        };
        choices.push((Choice { label, kind }, decision));
    }
    if !choices.iter().any(|(_, d)| d == DECLINE) {
        let at = choices.iter().position(|(_, d)| d == "cancel").unwrap_or(choices.len());
        choices.insert(at, (Choice { label: "Deny".to_owned(), kind: ChoiceKind::Deny }, DECLINE.into()));
    }
    choices.into_iter().unzip()
}

impl Codex {
    /// In `cwd`; `session`, a thread to resume, else a new one.
    pub fn new(cwd: PathBuf, session: Option<String>) -> Self {
        Self {
            cwd,
            skills: Vec::new(),
            thread: Thread::Pending { session, opening: Opening::Resume },
            turn: Turn::Idle,
            retrying: false,
            waiting: VecDeque::new(),
            sent: Vec::new(),
            items: HashMap::new(),
            children: HashMap::new(),
            current: Current::default(),
            asks: HashMap::new(),
            rpc: Rpc::default(),
        }
    }

    fn open_thread(&mut self, out: &mut Writes) {
        match &self.thread {
            Thread::Pending { session: Some(id), opening: Opening::Resume } => self.rpc.call(Call::ThreadResume { thread_id: id, exclude_turns: true, cwd: &self.cwd }, Effect::Open { resumed: true }, out),
            Thread::Pending { opening: Opening::Resume | Opening::StartNew | Opening::Failed, .. } | Thread::Open { .. } => {
                self.rpc.call(Call::ThreadStart { cwd: &self.cwd }, Effect::Open { resumed: false }, out)
            }
        }
    }

    /// The past turns, which Codex lists newest first, as their items would have drawn live; then the messages that
    /// waited. The timeline is idle: an item an interrupted turn left in progress shows stopped.
    fn replay(&mut self, turns: Vec<PastTurn>, tl: &mut Timeline, out: &mut Writes) {
        self.turn = Turn::Idle;
        if let Thread::Open { id, .. } = &self.thread {
            let thread = id.clone();
            for raw in turns.into_iter().rev().flat_map(|t| t.items) {
                let done = raw["status"] != "inProgress";
                if let Ok(item) = serde_json::from_value(raw) {
                    self.on_item(&thread, item, done, tl);
                }
            }
            self.items.clear();
        }
        self.flush(tl, out);
    }

    fn own(&self, thread: &str) -> bool {
        matches!(&self.thread, Thread::Open { id, .. } if id == thread)
    }

    /// Where the thread's items show: Some(None) at the top for Codex's own thread, under the call that started it for a
    /// sub-agent's, None for a thread the chat doesn't know.
    fn parent(&self, thread: &str) -> Option<Option<ItemId>> {
        if self.own(thread) { Some(None) } else { self.children.get(thread).map(|card| Some(*card)) }
    }

    /// Sends what waits that Codex can take now: a message when no turn runs, steers into the turn running.
    fn flush(&mut self, tl: &mut Timeline, out: &mut Writes) {
        let Thread::Open { id: thread, .. } = &self.thread else { return };
        match &self.turn {
            Turn::Idle => {
                let Some((id, m)) = std::iter::from_fn(|| self.waiting.pop_front()).find_map(|(id, _)| Some((id, tl.sent(id)?))) else { return };
                let summary = self.current.summary.is_none().then_some("auto");
                self.rpc.call(Call::TurnStart { thread_id: thread, input: input(m, &self.skills), client_user_message_id: id.to_string(), summary }, Effect::Start(id), out);
                self.sent.push(Sent { id, taken: false, stopped: false });
                self.turn = Turn::Starting { stop: false };
                for (id, _) in &self.waiting {
                    tl.hold(*id);
                }
            }
            Turn::Running { id: turn, .. } => {
                let steers;
                (steers, self.waiting) = std::mem::take(&mut self.waiting).into_iter().partition::<VecDeque<_>, _>(|(_, how)| *how == How::Steer);
                for (id, m) in steers.into_iter().filter_map(|(id, _)| Some((id, tl.sent(id)?))) {
                    let call = Call::TurnSteer { thread_id: thread, expected_turn_id: turn, input: input(m, &self.skills), client_user_message_id: id.to_string() };
                    self.rpc.call(call, Effect::Steer(id), out);
                    self.sent.push(Sent { id, taken: false, stopped: false });
                }
            }
            Turn::Loading | Turn::Starting { .. } => {}
        }
    }

    fn interrupt(&mut self, out: &mut Writes) {
        if let (Thread::Open { id: thread, .. }, Turn::Running { id: turn, .. }) = (&self.thread, &self.turn) {
            self.rpc.call(Call::TurnInterrupt { thread_id: thread, turn_id: turn }, Effect::Interrupt, out);
        }
    }

    /// The turn runs: a stop asked while it started stops it now.
    fn running(&mut self, turn: String, tl: &mut Timeline, out: &mut Writes) {
        let stop = matches!(self.turn, Turn::Starting { stop: true });
        self.turn = Turn::Running { id: turn, stop };
        if let Thread::Open { saved, .. } = &mut self.thread {
            *saved = true;
        }
        tl.start();
        if stop {
            self.interrupt(out);
        }
        self.flush(tl, out);
    }

    fn ended(&mut self, status: Option<TurnStatus>, error: Option<String>, tl: &mut Timeline, out: &mut Writes) {
        let stopped = self.stopping() || status == Some(TurnStatus::Interrupted);
        if status == Some(TurnStatus::Failed) {
            tl.notice(Level::Error, error.unwrap_or_else(|| "The turn failed.".to_owned()), None);
        }
        if std::mem::take(&mut self.retrying) {
            tl.clear_notice(RETRY);
        }
        // A steer Codex took and didn't echo went with the turn; one it hasn't answered, its answer settles.
        for s in self.sent.extract_if(.., |s| s.taken) {
            tl.unsend(s.id);
        }
        self.turn = Turn::Idle;
        tl.done(if stopped { Done::Stopped } else { Done::End });
        self.flush(tl, out);
    }

    /// Codex can't take messages: what waits goes back, and what's sent later says so.
    fn fail(&mut self, tl: &mut Timeline) {
        if let Thread::Pending { opening, .. } = &mut self.thread {
            *opening = Opening::Failed;
        }
        for (id, _) in self.waiting.drain(..) {
            tl.unsend(id);
        }
    }

    fn took(&mut self, id: ItemId) {
        if let Some(s) = self.sent.iter_mut().find(|s| s.id == id) {
            s.taken = true;
        }
    }

    fn quiet_retry(&mut self, tl: &mut Timeline) {
        if std::mem::take(&mut self.retrying) {
            tl.clear_notice(RETRY);
        }
    }

    fn on_response(&mut self, id: i64, result: Value, error: Option<RpcError>, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        let Some(effect) = u64::try_from(id).ok().and_then(|id| self.rpc.effects.remove(&id)) else { return Ok(()) };
        if let Some(error) = error {
            self.refused(effect, error, tl, out);
            return Ok(());
        }
        match effect {
            Effect::Initialize => {
                out.write(&Notify { method: "initialized" });
                self.open_thread(out);
            }
            Effect::Open { resumed } => {
                let Opened { thread, settings, sandbox } = read(result)?;
                self.thread = Thread::Open { id: thread.id, saved: resumed };
                self.current.read(settings, sandbox);
                self.current.show(tl);
                tl.update_state(|s| s.title = thread.name.filter(|n| !n.is_empty()));
                self.rpc.call(Call::ModelList {}, Effect::Models, out);
                self.rpc.call(Call::SkillsList { cwds: [&self.cwd] }, Effect::Skills, out);
                if let (true, Thread::Open { id, .. }) = (resumed, &self.thread) {
                    self.turn = Turn::Loading;
                    self.rpc.call(Call::TurnsList { thread_id: id, limit: HISTORY_TURNS, sort_direction: "desc", items_view: "full" }, Effect::History, out);
                } else {
                    self.flush(tl, out);
                }
            }
            Effect::History => match read::<Turns>(result) {
                Ok(Turns { data, next_cursor }) => {
                    if next_cursor.is_some() {
                        tl.notice(Level::Info, format!("Showing the last {HISTORY_TURNS} turns of this conversation."), None);
                    }
                    self.replay(data, tl, out);
                }
                Err(e) => {
                    tl.notice(Level::Warning, format!("Couldn't show the conversation's history: {e}"), None);
                    self.replay(Vec::new(), tl, out);
                }
            },
            Effect::Models => {
                let Models { data } = read(result)?;
                let models = data.into_iter().filter(|m| !m.hidden).map(|m| Model { id: m.model.unwrap_or(m.id), name: m.display_name }).collect();
                tl.update_state(|s| s.models = models);
            }
            Effect::Skills => {
                let Skills { data } = read(result)?;
                let skills: Vec<Skill> = data.into_iter().flat_map(|d| d.skills).filter(|s| s.enabled).collect();
                tl.update_state(|s| s.commands = skills.iter().map(|k| Command::new(k.name.clone(), k.summary())).collect());
                self.skills = skills.into_iter().map(|s| SkillRef { name: s.name, path: s.path }).collect();
            }
            Effect::Start(id) => {
                self.took(id);
                let Started { turn } = read(result)?;
                // The answer can come after turn/started.
                if matches!(self.turn, Turn::Starting { .. }) {
                    self.running(turn.id, tl, out);
                }
            }
            Effect::Steer(id) => {
                self.took(id);
                // Codex answered after its turn ended: it went with the turn.
                if matches!(self.turn, Turn::Idle) && self.sent.iter().any(|s| s.id == id) {
                    self.sent.retain(|s| s.id != id);
                    tl.unsend(id);
                }
            }
            Effect::Interrupt => {}
            Effect::Setting(patch) => {
                self.current.took(patch);
                self.current.show(tl);
            }
        }
        Ok(())
    }

    fn refused(&mut self, effect: Effect, error: RpcError, tl: &mut Timeline, out: &mut Writes) {
        let why = error.message;
        match effect {
            Effect::Initialize => {
                tl.notice(Level::Error, format!("Codex didn't start: {why}"), None);
                self.fail(tl);
            }
            Effect::Open { resumed: true } => {
                tl.notice(Level::Warning, format!("Couldn't resume the Codex session ({why}); started a new one."), None);
                if let Thread::Pending { opening, .. } = &mut self.thread {
                    *opening = Opening::StartNew;
                }
                self.open_thread(out);
            }
            Effect::Open { resumed: false } => {
                tl.notice(Level::Error, format!("Codex couldn't start a conversation: {why}"), None);
                self.fail(tl);
            }
            Effect::History => {
                tl.notice(Level::Warning, format!("Couldn't show the conversation's history: {why}"), None);
                self.replay(Vec::new(), tl, out);
            }
            Effect::Models | Effect::Skills => {}
            Effect::Start(id) => {
                self.sent.retain(|s| s.id != id);
                tl.unsend(id);
                tl.notice(Level::Error, format!("Codex didn't take the message: {why}"), None);
                self.turn = Turn::Idle;
                self.flush(tl, out);
            }
            Effect::Steer(id) => {
                let stopped = self.sent.iter().any(|s| s.id == id && s.stopped);
                self.sent.retain(|s| s.id != id);
                if error.code == INVALID_REQUEST && !stopped {
                    // The turn ended first: the message starts the next one.
                    self.waiting.push_front((id, How::Send));
                    self.flush(tl, out);
                } else {
                    tl.unsend(id);
                    if error.code != INVALID_REQUEST {
                        tl.notice(Level::Error, format!("Codex didn't take the message: {why}"), None);
                    }
                }
            }
            Effect::Interrupt => {
                // A turn that ended meanwhile stopped anyway.
                if let Turn::Running { stop, .. } = &mut self.turn {
                    *stop = false;
                    tl.notice(Level::Warning, format!("Codex didn't stop: {why}"), None);
                }
            }
            Effect::Setting(_) => tl.notice(Level::Warning, format!("Codex didn't change the setting: {why}"), None),
        }
    }

    fn on_notification(&mut self, method: &str, params: Value, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        match method {
            "turn/started" => {
                let TurnEvent { thread_id, turn } = read(params)?;
                if self.own(&thread_id) && !matches!(&self.turn, Turn::Running { id, .. } if *id == turn.id) {
                    self.running(turn.id, tl, out);
                }
            }
            "turn/completed" => {
                let TurnEvent { thread_id, turn } = read(params)?;
                if self.own(&thread_id) {
                    self.ended(turn.status, turn.error.map(|e| e.message), tl, out);
                }
            }
            "item/started" | "item/completed" => {
                let ItemEvent { thread_id, item } = read(params)?;
                self.on_item(&thread_id, item, method == "item/completed", tl);
            }
            "item/agentMessage/delta" | "item/plan/delta" | "item/reasoning/summaryTextDelta" => {
                let Delta { thread_id, item_id, delta } = read(params)?;
                let Some(parent) = self.parent(&thread_id) else { return Ok(()) };
                if delta.is_empty() {
                    return Ok(());
                }
                self.quiet_retry(tl);
                match self.items.get(&item_id) {
                    Some(&block) => tl.append(block, &delta),
                    None => {
                        let block = tl.add_text(parent, method == "item/reasoning/summaryTextDelta", &delta);
                        self.items.insert(item_id, block);
                    }
                }
            }
            "item/reasoning/summaryPartAdded" => {
                let Delta { thread_id, item_id, .. } = read(params)?;
                if self.parent(&thread_id).is_some()
                    && let Some(&block) = self.items.get(&item_id)
                {
                    tl.append(block, "\n\n");
                }
            }
            "thread/tokenUsage/updated" => {
                let UsageEvent { thread_id, token_usage } = read(params)?;
                if self.own(&thread_id) {
                    tl.update_state(|s| {
                        s.usage.context_tokens = Some(token_usage.last.total_tokens);
                        s.usage.context_window = token_usage.model_context_window.or(s.usage.context_window);
                    });
                }
            }
            "thread/name/updated" => {
                let NameEvent { thread_id, thread_name } = read(params)?;
                if self.own(&thread_id) {
                    tl.update_state(|s| s.title = thread_name.filter(|n| !n.is_empty()));
                }
            }
            "thread/settings/updated" => {
                let SettingsEvent { thread_id, thread_settings } = read(params)?;
                if self.own(&thread_id) {
                    self.current.read(thread_settings, None);
                    self.current.show(tl);
                }
            }
            "serverRequest/resolved" => {
                let Resolved { request_id } = read(params)?;
                // Codex settled it itself: the turn ended, or a reviewer answered.
                if let Some(&id) = self.asks.iter().find_map(|(id, open)| (open.rpc == request_id).then_some(id)) {
                    self.asks.remove(&id);
                    tl.close_ask(id);
                }
            }
            "error" => {
                let ErrorEvent { thread_id, error, will_retry } = read(params)?;
                if thread_id.is_some_and(|t| self.parent(&t).is_none()) {
                    return Ok(());
                }
                let text = match error.additional_details {
                    Some(details) => format!("{} ({details})", error.message),
                    None => error.message,
                };
                if will_retry {
                    tl.notice(Level::Warning, format!("Retrying: {text}"), Some(RETRY));
                    self.retrying = true;
                } else if matches!(self.turn, Turn::Idle) {
                    // In a turn, its end says it.
                    tl.notice(Level::Error, format!("Codex: {text}"), None);
                }
            }
            "warning" => {
                let WarningEvent { thread_id, message } = read(params)?;
                if thread_id.is_none_or(|t| self.own(&t)) {
                    tl.notice(Level::Warning, message, None);
                }
            }
            "model/rerouted" => {
                let Rerouted { thread_id, from_model, to_model } = read(params)?;
                if self.own(&thread_id) {
                    tl.notice(Level::Info, format!("Codex switched from {from_model} to {to_model}."), None);
                    self.current.model = Some(to_model);
                    self.current.show(tl);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn on_item(&mut self, thread: &str, item: Item, done: bool, tl: &mut Timeline) {
        let (Some(parent), Some(id)) = (self.parent(thread), item.id()) else { return };
        if !done {
            self.quiet_retry(tl);
        }
        let text = match &item {
            Item::UserMessage { client_id, content, .. } => {
                // A sub-agent's task shows in the call that started it.
                if done && parent.is_none() {
                    let text: Vec<&str> = content.iter().filter_map(|c| if let UserContent::Text { text } = c { Some(text.as_str()) } else { None }).collect();
                    self.echo(client_id.as_deref(), &typed(text.join("\n"), content), tl);
                }
                return;
            }
            Item::AgentMessage { text, .. } | Item::Plan { text, .. } => Some((false, text.clone())),
            Item::Reasoning { summary, content, .. } => Some((true, if summary.is_empty() { content } else { summary }.join("\n\n"))),
            Item::ContextCompaction { .. } => {
                if done {
                    tl.clear_notice(COMPACT);
                    tl.notice(Level::Info, "Compacted the conversation.", None);
                } else {
                    tl.notice(Level::Info, "Compacting the conversation…", Some(COMPACT));
                }
                return;
            }
            Item::CommandExecution(_)
            | Item::FileChange(_)
            | Item::McpToolCall(_)
            | Item::DynamicToolCall(_)
            | Item::WebSearch(_)
            | Item::ImageView(_)
            | Item::CollabAgentToolCall(_)
            | Item::Other => None,
        };
        if let Some((thinking, full)) = text {
            let block = if done { self.items.remove(id) } else { self.items.get(id).copied() };
            match block {
                Some(block) if done && !full.is_empty() => tl.replace(block, &full),
                None if done && !full.is_empty() => {
                    let block = tl.add_text(parent, thinking, &full);
                    self.items.insert(id.to_owned(), block);
                }
                Some(_) | None => {}
            }
            return;
        }
        let Some(call) = tools::call(&item) else { return };
        let card = match self.items.get(id) {
            Some(&card) => {
                tl.set_call(card, call);
                card
            }
            None => {
                let card = tl.add_tool(parent, call);
                self.items.insert(id.to_owned(), card);
                card
            }
        };
        if !done {
            return;
        }
        if let Item::CollabAgentToolCall(a) = &item
            && a.tool == "spawnAgent"
        {
            self.children.extend(a.receiver_thread_ids.iter().map(|t| (t.clone(), card)));
        }
        self.items.remove(id);
        let (ok, output) = tools::outcome(&item);
        tl.finish_tool(card, ok, &output);
    }

    /// Codex took a message: the host's it names; one that names none (an older Codex), the first with its text, else
    /// the first sent; one that names another, someone else's.
    fn echo(&mut self, client_id: Option<&str>, text: &str, tl: &mut Timeline) {
        let at = match client_id {
            Some(c) => self.sent.iter().position(|s| s.id.to_string() == c),
            None => self.sent.iter().position(|s| tl.sent(s.id).is_some_and(|m| m.text == text)).or_else(|| (!self.sent.is_empty()).then_some(0)),
        };
        match at {
            Some(at) => tl.echo(self.sent.remove(at).id),
            None => {
                tl.add_user(text.to_owned());
            }
        }
    }

    /// One of Codex's requests: an approval or a question becomes an ask; anything else is refused, as it may wait.
    fn on_request(&mut self, rpc: RequestId, method: &str, params: Value, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        let asked = match method {
            "item/commandExecution/requestApproval" => read::<CommandApproval>(params).map(|r| {
                let (choices, decisions) = command_choices(r.available_decisions);
                let command = r.command.as_deref().map(tools::unwrap_shell);
                let title = match (r.network_approval_context.and_then(|n| n.host), r.reason) {
                    (Some(host), _) => format!("Allow network access to {host}?"),
                    (None, Some(reason)) => reason,
                    (None, None) => "Run this command?".to_owned(),
                };
                let call = self.items.get(&r.item_id).copied();
                (Ask::Permission { tool: "shell".to_owned(), call, title, input: json!({ "command": command, "cwd": r.cwd }), choices }, Pending::Decisions(decisions))
            }),
            "item/fileChange/requestApproval" => read::<FileApproval>(params).map(|r| {
                let (choices, decisions) = command_choices(None);
                let call = self.items.get(&r.item_id).copied();
                let input = call.and_then(|c| tl.tool(c)).and_then(|t| if let Shown::Known(k) = &t.call { Some(k.input.clone()) } else { None });
                let title = match (r.grant_root, r.reason) {
                    (Some(root), _) => format!("Allow Codex to write under {root} for this session?"),
                    (None, Some(reason)) => reason,
                    (None, None) => "Apply this change?".to_owned(),
                };
                (Ask::Permission { tool: "apply_patch".to_owned(), call, title, input: input.unwrap_or(Value::Null), choices }, Pending::Decisions(decisions))
            }),
            "item/permissions/requestApproval" => read::<PermissionsApproval>(params).map(|r| {
                let choices = [("Allow", ChoiceKind::Allow), ("Allow for this session", ChoiceKind::AllowAlways), ("Deny", ChoiceKind::Deny)];
                let choices = choices.map(|(label, kind)| Choice { label: label.to_owned(), kind }).into();
                let title = r.reason.unwrap_or_else(|| "Grant Codex more permissions?".to_owned());
                (Ask::Permission { tool: "permissions".to_owned(), call: None, title, input: r.permissions.clone(), choices }, Pending::Permissions(r.permissions))
            }),
            "item/tool/requestUserInput" => read::<UserInput>(params).map(|r| {
                let (ids, questions) = r
                    .questions
                    .into_iter()
                    .map(|q| {
                        let options: Vec<QuestionOption> = q.options.unwrap_or_default().into_iter().map(|o| QuestionOption { label: o.label, description: o.description }).collect();
                        let other = q.is_other || options.is_empty();
                        (q.id, Question { text: q.question, header: q.header, options, multiple: false, other })
                    })
                    .unzip();
                (Ask::Question { questions }, Pending::Questions(ids))
            }),
            _ => {
                out.write(&Refusal { id: &rpc, error: RefusalError { code: METHOD_NOT_FOUND, message: "The chat can't answer this request." } });
                tl.notice(Level::Warning, format!("Codex asked for something the chat can't answer ({method}); its terminal UI can."), None);
                return Ok(());
            }
        };
        let (ask, pending) = match asked {
            Ok(asked) => asked,
            Err(e) => {
                // It waits for an answer: it gets one.
                out.write(&Refusal { id: &rpc, error: RefusalError { code: INVALID_REQUEST, message: "The chat can't read this request." } });
                return Err(e);
            }
        };
        let id = tl.open_ask(ask);
        self.asks.insert(id, Open { rpc, pending });
        Ok(())
    }
}

impl Adapter for Codex {
    const NAME: &'static str = "Codex";
    const ENV: &'static [(&'static str, &'static str)] = &[];

    /// The person's notify program is for the terminal UI's turns.
    fn args(&self) -> Vec<&str> {
        vec!["-c", "notify=[]", "app-server"]
    }

    /// --no-daemon: a terminal UI that loads the thread into Codex's shared daemon keeps the next chat from resuming it.
    fn tui_args(&self) -> Vec<&str> {
        self.session().map_or_else(Vec::new, |id| vec!["resume", "--no-daemon", id])
    }

    fn session(&self) -> Option<&str> {
        match &self.thread {
            Thread::Pending { session, .. } => session.as_deref(),
            Thread::Open { id, saved: true } => Some(id),
            Thread::Open { saved: false, .. } => None,
        }
    }

    fn initialize(&mut self, tl: &mut Timeline, out: &mut Writes) {
        tl.update_state(|s| s.modes = PRESETS.iter().map(|p| Mode { id: p.id.to_owned(), label: p.label.to_owned() }).collect());
        let client_info = ClientInfo { name: "herdr_t4_chat", title: "Herdr T4 chat", version: env!("CARGO_PKG_VERSION") };
        self.rpc.call(Call::Initialize { client_info, capabilities: Capabilities { experimental_api: true } }, Effect::Initialize, out);
    }

    fn on_line(&mut self, line: &str, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error> {
        let Envelope { id, method, params, result, error } = serde_json::from_str(line)?;
        match (id, method) {
            (Some(id), Some(method)) => self.on_request(id, &method, params, tl, out),
            (None, Some(method)) => self.on_notification(&method, params, tl, out),
            (Some(RequestId::Number(id)), None) => self.on_response(id, result, error, tl, out),
            (Some(RequestId::Text(_)) | None, None) => Ok(()),
        }
    }

    fn send(&mut self, text: String, how: How, from: Option<String>, tl: &mut Timeline, out: &mut Writes) -> ItemId {
        let id = tl.send(text, from, !matches!(self.turn, Turn::Idle));
        if let Thread::Pending { opening: Opening::Failed, .. } = &self.thread {
            tl.unsend(id);
            tl.notice(Level::Error, "Codex has no conversation open: start the chat again.", None);
            return id;
        }
        self.waiting.push_back((id, how));
        self.flush(tl, out);
        id
    }

    /// Only a message Codex hasn't been sent comes back: a steer it took stays.
    fn cancel(&mut self, id: ItemId, tl: &mut Timeline, _out: &mut Writes) {
        if let Some(at) = self.waiting.iter().position(|(w, _)| *w == id) {
            self.waiting.remove(at);
            tl.unsend(id);
        }
    }

    fn answer(&mut self, id: ItemId, answer: &Answer, tl: &mut Timeline, out: &mut Writes) {
        let (Some(open), Some(ask)) = (self.asks.get(&id), tl.ask(id)) else { return };
        let decline = Value::from(DECLINE);
        let none = json!({});
        let mut reason = None;
        match (&open.pending, answer) {
            (Pending::Decisions(decisions), Answer::Pick(i)) => {
                let Some(decision) = decisions.get(*i) else { return };
                reply(&open.rpc, Decided { decision }, out);
            }
            (Pending::Decisions(_), Answer::Dismiss) => reply(&open.rpc, Decided { decision: &decline }, out),
            (Pending::Permissions(asked), Answer::Pick(i @ (0 | 1))) => {
                reply(&open.rpc, Granted { permissions: asked, scope: if *i == 0 { "turn" } else { "session" } }, out);
            }
            (Pending::Permissions(_), Answer::Pick(2) | Answer::Dismiss) => reply(&open.rpc, Granted { permissions: &none, scope: "turn" }, out),
            (Pending::Decisions(_), Answer::Text(text)) => {
                let Some(text) = said(text) else { return };
                reason = Some(text.to_owned());
                reply(&open.rpc, Decided { decision: &decline }, out);
            }
            (Pending::Permissions(_), Answer::Text(text)) => {
                let Some(text) = said(text) else { return };
                reason = Some(text.to_owned());
                reply(&open.rpc, Granted { permissions: &none, scope: "turn" }, out);
            }
            (Pending::Questions(ids), Answer::Answers(picked)) => {
                let Ask::Question { questions } = ask else { return };
                if questions.len() != picked.len() {
                    return;
                }
                let answers: Option<BTreeMap<&str, Answers<'_>>> =
                    ids.iter().zip(questions).zip(picked).map(|((id, q), p)| Some((id.as_str(), Answers { answers: p.labels(q)? }))).collect();
                let Some(answers) = answers else { return };
                reply(&open.rpc, Answered { answers }, out);
            }
            (Pending::Questions(_), Answer::Dismiss) => reply(&open.rpc, Answered { answers: BTreeMap::new() }, out),
            (Pending::Permissions(_), Answer::Pick(_)) | (Pending::Questions(_), Answer::Pick(_) | Answer::Text(_)) | (Pending::Decisions(_) | Pending::Permissions(_), Answer::Answers(_)) => {
                return;
            }
        }
        self.asks.remove(&id);
        tl.close_ask(id);
        // The reason for a no goes to Codex as the person's message, into the turn.
        if let Some(reason) = reason {
            self.send(reason, How::Steer, None, tl, out);
        }
    }

    fn stop(&mut self, tl: &mut Timeline, out: &mut Writes) {
        for (id, _) in self.waiting.drain(..) {
            tl.unsend(id);
        }
        for s in self.sent.iter_mut().filter(|s| !s.taken) {
            s.stopped = true;
        }
        match &mut self.turn {
            Turn::Loading | Turn::Idle => {}
            Turn::Starting { stop } => *stop = true,
            Turn::Running { stop, .. } => {
                *stop = true;
                self.interrupt(out);
            }
        }
    }

    fn set(&mut self, setting: Setting, value: String, tl: &mut Timeline, out: &mut Writes) {
        let Thread::Open { id: thread, .. } = &self.thread else {
            return tl.notice(Level::Warning, "Codex hasn't opened the conversation yet.", None);
        };
        let patch = match setting {
            Setting::Model => {
                // The mode carries a model of its own.
                let mut mode = self.current.collaboration(self.current.plan);
                mode.settings.model.clone_from(&value);
                Patch { model: Some(value), collaboration_mode: Some(mode), ..Patch::default() }
            }
            Setting::Mode => {
                let Some(p) = PRESETS.iter().find(|p| p.id == value) else {
                    return tl.notice(Level::Warning, format!("Codex has no mode {value}."), None);
                };
                Patch {
                    model: None,
                    approval_policy: Some(p.approval.to_owned()),
                    approvals_reviewer: Some("user".to_owned()),
                    sandbox_policy: Some(self.current.sandbox_for(p.sandbox)),
                    collaboration_mode: Some(self.current.collaboration(p.plan)),
                }
            }
        };
        self.rpc.call(Call::SettingsUpdate { thread_id: thread, patch: patch.clone() }, Effect::Setting(patch), out);
    }

    fn stopping(&self) -> bool {
        matches!(self.turn, Turn::Starting { stop: true } | Turn::Running { stop: true, .. })
    }
}
