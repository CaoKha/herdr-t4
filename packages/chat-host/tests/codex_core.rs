use serde_json::{Value, json};
use t4_chat_host::adapter::{Adapter, Answer, How, Setting, Writes};
use t4_chat_host::codex::Codex;
use t4_chat_host::timeline::{Body, ItemId, Level, Timeline};

const THREAD: &str = "t-1";

/// Codex's adapter with the timeline it changes and the requests it writes.
struct Rig {
    codex: Codex,
    tl: Timeline,
    out: Writes,
}

impl Rig {
    /// Initialized, asking Codex for its thread.
    fn starting(session: Option<&str>) -> (Self, Value) {
        let mut rig = Self { codex: Codex::new("/w".into(), session.map(str::to_owned)), tl: Timeline::default(), out: Writes::default() };
        rig.codex.initialize(&mut rig.tl, &mut rig.out);
        let init = rig.wrote().remove(0);
        rig.answer(&init, json!({}));
        let open = rig.wrote().into_iter().find(|w| w.get("id").is_some()).expect("a thread request");
        (rig, open)
    }

    /// The thread open, in the Auto preset.
    fn open() -> Self {
        let (mut rig, open) = Self::starting(None);
        rig.answer(&open, json!({ "thread": { "id": THREAD }, "model": "m1", "approvalPolicy": "on-request", "sandbox": { "type": "workspaceWrite" } }));
        rig.wrote();
        rig
    }

    fn line(&mut self, v: Value) {
        self.codex.on_line(&v.to_string(), &mut self.tl, &mut self.out).expect("a record Codex writes");
    }

    fn wrote(&mut self) -> Vec<Value> {
        self.out.take().iter().map(|l| serde_json::from_str(l).expect("JSON")).collect()
    }

    fn answer(&mut self, request: &Value, result: Value) {
        self.line(json!({ "id": request["id"], "result": result }));
    }

    fn refuse(&mut self, request: &Value, code: i64) {
        self.line(json!({ "id": request["id"], "error": { "code": code, "message": "nope" } }));
    }

    fn send(&mut self, text: &str, how: How) -> (ItemId, Vec<Value>) {
        let id = self.codex.send(text.into(), how, None, &mut self.tl, &mut self.out);
        (id, self.wrote())
    }

    fn turn(&mut self, method: &str, id: &str, status: &str) {
        self.line(json!({ "method": method, "params": { "threadId": THREAD, "turn": { "id": id, "status": status } } }));
    }

    /// A message sent and running in turn `id`.
    fn running(&mut self, text: &str, id: &str) -> ItemId {
        let (msg, wrote) = self.send(text, How::Send);
        self.answer(&wrote[0], json!({ "turn": { "id": id } }));
        msg
    }

    fn methods(wrote: &[Value]) -> Vec<&str> {
        wrote.iter().filter_map(|w| w["method"].as_str()).collect()
    }

    fn notices(&self, level: Level) -> Vec<&str> {
        self.tl.items().iter().filter_map(|it| if let Body::Notice { level: l, text, .. } = &it.body { (*l == level).then_some(text.as_str()) } else { None }).collect()
    }
}

#[test]
fn a_message_sent_before_the_thread_opens_starts_once_it_does() {
    let (mut rig, open) = Rig::starting(None);
    let (msg, wrote) = rig.send("hi", How::Send);
    assert!(wrote.is_empty());
    rig.answer(&open, json!({ "thread": { "id": THREAD } }));
    let wrote = rig.wrote();
    let start = wrote.iter().find(|w| w["method"] == "turn/start").expect("the turn starts");
    assert_eq!((start["params"]["threadId"].as_str(), start["params"]["input"][0]["text"].as_str()), (Some(THREAD), Some("hi")));
    assert_eq!(start["params"]["clientUserMessageId"], msg.to_string());
}

#[test]
fn a_new_thread_is_resumed_only_once_a_turn_has_written_it() {
    let mut rig = Rig::open();
    assert_eq!((rig.codex.session(), rig.codex.tui_args().len()), (None, 0));
    rig.running("hi", "u-1");
    assert_eq!(rig.codex.session(), Some(THREAD));
}

#[test]
fn a_thread_that_cant_be_resumed_starts_a_new_one_and_says_so() {
    let (mut rig, open) = Rig::starting(Some("gone"));
    assert_eq!((open["method"].as_str(), open["params"]["threadId"].as_str()), (Some("thread/resume"), Some("gone")));
    assert_eq!(rig.codex.session(), Some("gone"), "until Codex says otherwise, the chat keeps its session");
    rig.refuse(&open, -32600);
    let wrote = rig.wrote();
    assert_eq!(Rig::methods(&wrote), ["thread/start"]);
    rig.answer(&wrote[0], json!({ "thread": { "id": THREAD } }));
    assert_eq!(rig.codex.session(), None);
    assert!(rig.notices(Level::Warning)[0].starts_with("Couldn't resume the Codex session"));
}

#[test]
fn a_resumed_thread_shows_its_latest_turns_then_sends_what_waited() {
    let (mut rig, open) = Rig::starting(Some(THREAD));
    rig.answer(&open, json!({ "thread": { "id": THREAD } }));
    let list = rig.wrote().into_iter().find(|w| w["method"] == "thread/turns/list").expect("the turns are asked for");
    assert_eq!((list["params"]["threadId"].as_str(), list["params"]["sortDirection"].as_str()), (Some(THREAD), Some("desc")));
    let (_, wrote) = rig.send("next", How::Send);
    assert!(Rig::methods(&wrote).is_empty(), "the message waits for the history");
    let turns = json!([
        { "items": [
            { "type": "userMessage", "id": "i3", "content": [{ "type": "text", "text": "$review and then?" }, { "type": "skill", "name": "review", "path": "/s" }] },
            { "type": "someNewKind", "id": "i4" },
            { "type": "agentMessage", "id": "i5", "text": "Then this." },
        ] },
        { "items": [
            { "type": "userMessage", "id": "i1", "content": [{ "type": "text", "text": "first" }] },
            { "type": "agentMessage", "id": "i2", "text": "Done." },
            { "type": "commandExecution", "id": "i6", "command": "make", "cwd": "/w", "status": "inProgress", "commandActions": [] },
            { "type": "commandExecution", "unreadable": true },
        ] },
    ]);
    rig.answer(&list, json!({ "data": turns, "nextCursor": "older" }));
    let shown: Vec<String> = rig
        .tl
        .items()
        .iter()
        .map(|it| match &it.body {
            Body::User { text, .. } => format!("user: {text}"),
            Body::Text { text, .. } => format!("text: {text}"),
            Body::Notice { text, .. } => format!("notice: {text}"),
            Body::Tool(t) => format!("Tool({:?})", t.status),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        shown,
        ["notice: Showing the last 50 turns of this conversation.", "user: first", "text: Done.", "Tool(Stopped)", "user: /review and then?", "text: Then this."]
    );
    assert_eq!(Rig::methods(&rig.wrote()), ["turn/start"], "then what waited goes");
}

#[test]
fn history_codex_cant_list_is_said_and_the_chat_goes_on() {
    let (mut rig, open) = Rig::starting(Some(THREAD));
    rig.answer(&open, json!({ "thread": { "id": THREAD } }));
    let list = rig.wrote().into_iter().find(|w| w["method"] == "thread/turns/list").expect("the turns are asked for");
    rig.send("next", How::Send);
    rig.refuse(&list, -32601);
    assert!(rig.notices(Level::Warning)[0].starts_with("Couldn't show the conversation's history"));
    assert_eq!(Rig::methods(&rig.wrote()), ["turn/start"]);
}

#[test]
fn history_codex_answers_unreadably_is_said_and_the_chat_goes_on() {
    let (mut rig, open) = Rig::starting(Some(THREAD));
    rig.answer(&open, json!({ "thread": { "id": THREAD } }));
    let list = rig.wrote().into_iter().find(|w| w["method"] == "thread/turns/list").expect("the turns are asked for");
    rig.send("next", How::Send);
    rig.answer(&list, json!({ "data": "not a list" }));
    assert!(rig.notices(Level::Warning)[0].starts_with("Couldn't show the conversation's history"));
    assert_eq!(Rig::methods(&rig.wrote()), ["turn/start"]);
}

#[test]
fn a_message_sent_during_a_turn_waits_for_it_and_can_be_taken_back() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let (two, wrote) = rig.send("two", How::Send);
    let (three, _) = rig.send("three", How::Send);
    assert!(wrote.is_empty() && rig.tl.queue().count() == 2);
    rig.codex.cancel(three, &mut rig.tl, &mut rig.out);
    assert_eq!(rig.tl.queue().map(|m| m.id).collect::<Vec<_>>(), [two]);
    rig.turn("turn/completed", "u-1", "completed");
    let wrote = rig.wrote();
    assert_eq!(Rig::methods(&wrote), ["turn/start"]);
    assert_eq!(wrote[0]["params"]["input"][0]["text"], "two");
}

#[test]
fn a_steer_goes_into_the_turn_and_one_too_late_starts_the_next() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let (_, wrote) = rig.send("also", How::Steer);
    assert_eq!((wrote[0]["method"].as_str(), wrote[0]["params"]["expectedTurnId"].as_str()), (Some("turn/steer"), Some("u-1")));
    rig.turn("turn/completed", "u-1", "completed");
    rig.wrote();
    rig.refuse(&wrote[0], -32600);
    let wrote = rig.wrote();
    assert_eq!((Rig::methods(&wrote), wrote[0]["params"]["input"][0]["text"].as_str()), (vec!["turn/start"], Some("also")));
}

#[test]
fn a_stopped_steer_refused_after_the_turn_ended_does_not_start_a_turn() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let (steer, wrote) = rig.send("also", How::Steer);
    rig.codex.stop(&mut rig.tl, &mut rig.out);
    assert_eq!(Rig::methods(&rig.wrote()), ["turn/interrupt"]);
    rig.turn("turn/completed", "u-1", "completed");
    rig.wrote();
    rig.refuse(&wrote[0], -32600);
    assert!(rig.tl.sent(steer).is_none(), "the steered message is dropped");
    assert!(rig.notices(Level::Error).is_empty() && rig.notices(Level::Warning).is_empty());
    let wrote = rig.wrote();
    assert!(wrote.is_empty(), "nothing starts after a stop: {wrote:?}");
}

#[test]
fn a_stopped_steer_refused_before_the_turn_ended_does_not_start_a_turn() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let (steer, wrote) = rig.send("also", How::Steer);
    rig.codex.stop(&mut rig.tl, &mut rig.out);
    rig.wrote();
    rig.refuse(&wrote[0], -32600);
    rig.turn("turn/completed", "u-1", "completed");
    assert!(rig.tl.sent(steer).is_none(), "the steered message is dropped");
    let wrote = rig.wrote();
    assert!(wrote.is_empty(), "nothing starts after a stop: {wrote:?}");
}

#[test]
fn a_steer_codex_took_and_never_showed_goes_with_its_turn() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let (_, wrote) = rig.send("also", How::Steer);
    rig.answer(&wrote[0], json!({ "turnId": "u-1" }));
    rig.turn("turn/completed", "u-1", "completed");
    assert!(rig.tl.queue().count() == 0 && rig.wrote().is_empty());
}

#[test]
fn a_steer_while_the_turn_starts_goes_in_once_it_runs() {
    let mut rig = Rig::open();
    let (_, wrote) = rig.send("one", How::Send);
    let (_, held) = rig.send("also", How::Steer);
    assert!(held.is_empty());
    rig.answer(&wrote[0], json!({ "turn": { "id": "u-1" } }));
    assert_eq!(Rig::methods(&rig.wrote()), ["turn/steer"]);
}

#[test]
fn a_stop_while_the_turn_starts_interrupts_it_once_it_runs_and_drops_what_waits() {
    let mut rig = Rig::open();
    let (_, wrote) = rig.send("one", How::Send);
    rig.send("two", How::Send);
    rig.codex.stop(&mut rig.tl, &mut rig.out);
    assert!(rig.wrote().is_empty() && rig.codex.stopping() && rig.tl.queue().count() == 0);
    rig.answer(&wrote[0], json!({ "turn": { "id": "u-1" } }));
    let wrote = rig.wrote();
    assert_eq!((Rig::methods(&wrote), wrote[0]["params"]["turnId"].as_str()), (vec!["turn/interrupt"], Some("u-1")));
    rig.turn("turn/completed", "u-1", "interrupted");
    assert!(!rig.codex.stopping() && !rig.tl.busy() && rig.wrote().is_empty(), "nothing starts after a stop");
}

#[test]
fn a_failed_turn_says_why() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    rig.line(json!({ "method": "turn/completed", "params": { "threadId": THREAD, "turn": { "id": "u-1", "status": "failed", "error": { "message": "quota" } } } }));
    assert_eq!(rig.notices(Level::Error), ["quota"]);
}

#[test]
fn a_mode_is_a_preset_codex_is_set_to() {
    let mut rig = Rig::open();
    assert_eq!(rig.tl.state().mode.as_deref(), Some("auto"));
    rig.codex.set(Setting::Mode, "full".into(), &mut rig.tl, &mut rig.out);
    let wrote = rig.wrote();
    let p = &wrote[0]["params"];
    assert_eq!((wrote[0]["method"].as_str(), p["approvalPolicy"].as_str(), p["sandboxPolicy"]["type"].as_str()), (Some("thread/settings/update"), Some("never"), Some("dangerFullAccess")));
    assert_eq!(p["collaborationMode"]["mode"], "default");
    assert_eq!(rig.tl.state().mode.as_deref(), Some("auto"), "until Codex takes it");
    rig.answer(&wrote[0], json!({}));
    assert_eq!(rig.tl.state().mode.as_deref(), Some("full"));
    rig.codex.set(Setting::Mode, "yolo".into(), &mut rig.tl, &mut rig.out);
    assert!(rig.wrote().is_empty() && rig.notices(Level::Warning) == ["Codex has no mode yolo."]);
}

#[test]
fn a_reason_for_a_no_declines_and_goes_to_codex() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    rig.line(json!({ "method": "item/commandExecution/requestApproval", "id": 7, "params": { "threadId": THREAD, "itemId": "x", "command": "/bin/zsh -lc 'rm -rf /'", "availableDecisions": ["accept", "cancel"] } }));
    let ask = rig.tl.items().last().expect("the ask").id;
    let Some(t4_chat_host::timeline::Ask::Permission { choices, input, .. }) = rig.tl.ask(ask) else { panic!() };
    assert_eq!(choices.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Allow", "Deny", "Deny and stop"], "a plain no is always offered");
    assert_eq!(input["command"], "rm -rf /");
    rig.codex.answer(ask, &Answer::Text("not that".into()), &mut rig.tl, &mut rig.out);
    let wrote = rig.wrote();
    assert_eq!(wrote[0], json!({ "id": 7, "result": { "decision": "decline" } }));
    assert_eq!((wrote[1]["method"].as_str(), wrote[1]["params"]["input"][0]["text"].as_str()), (Some("turn/steer"), Some("not that")));
    assert!(rig.tl.ask(ask).is_none());
}

#[test]
fn an_ask_codex_settles_itself_closes() {
    let mut rig = Rig::open();
    rig.line(json!({ "method": "item/permissions/requestApproval", "id": 3, "params": { "threadId": THREAD, "permissions": { "network": { "enabled": true } } } }));
    let ask = rig.tl.items().last().expect("the ask").id;
    rig.line(json!({ "method": "serverRequest/resolved", "params": { "threadId": THREAD, "requestId": 3 } }));
    assert!(rig.tl.ask(ask).is_none());
}

#[test]
fn permissions_are_granted_for_the_turn_or_the_session_or_none() {
    let mut rig = Rig::open();
    let perms = json!({ "network": { "enabled": true } });
    for (pick, want) in [(0, json!({ "permissions": perms, "scope": "turn" })), (1, json!({ "permissions": perms, "scope": "session" })), (2, json!({ "permissions": {}, "scope": "turn" }))] {
        rig.line(json!({ "method": "item/permissions/requestApproval", "id": pick, "params": { "threadId": THREAD, "permissions": perms } }));
        let ask = rig.tl.items().last().expect("the ask").id;
        rig.codex.answer(ask, &Answer::Pick(pick), &mut rig.tl, &mut rig.out);
        assert_eq!(rig.wrote()[0]["result"], want);
    }
}

#[test]
fn a_request_the_chat_cant_answer_is_refused() {
    let mut rig = Rig::open();
    rig.line(json!({ "method": "mcpServer/elicitation/request", "id": 4, "params": { "threadId": THREAD } }));
    let wrote = rig.wrote();
    assert_eq!((wrote[0]["id"].as_i64(), wrote[0]["error"]["code"].as_i64()), (Some(4), Some(-32601)));
    assert_eq!(rig.notices(Level::Warning).len(), 1);
}

#[test]
fn the_echo_names_the_message_it_takes() {
    let mut rig = Rig::open();
    rig.running("same", "u-1");
    let (two, _) = rig.send("same", How::Steer);
    rig.line(json!({ "method": "item/completed", "params": { "threadId": THREAD, "item": { "type": "userMessage", "id": "m", "clientId": two.to_string(), "content": [{ "type": "text", "text": "same" }] } } }));
    let shown: Vec<ItemId> = rig.tl.items().iter().filter(|it| matches!(it.body, Body::User { .. })).map(|it| it.id).collect();
    assert_eq!(shown, [two]);
}

#[test]
fn a_turn_that_ended_before_codex_answered_its_start_stays_ended() {
    let mut rig = Rig::open();
    let (_, wrote) = rig.send("one", How::Send);
    rig.turn("turn/started", "u-1", "inProgress");
    rig.turn("turn/completed", "u-1", "completed");
    rig.answer(&wrote[0], json!({ "turn": { "id": "u-1" } }));
    assert!(!rig.tl.busy());
}

#[test]
fn a_preset_keeps_the_sandbox_of_its_kind_and_sets_its_own_otherwise() {
    let mut rig = Rig::open();
    let mut set = |mode: &str| {
        rig.codex.set(Setting::Mode, mode.into(), &mut rig.tl, &mut rig.out);
        let wrote = rig.wrote();
        rig.answer(&wrote[0], json!({}));
        wrote[0]["params"]["sandboxPolicy"].clone()
    };
    assert_eq!(set("untrusted"), json!({ "type": "workspaceWrite" }), "the person's own, as Codex said it");
    assert_eq!(set("read-only"), json!({ "type": "readOnly", "networkAccess": false }));
    assert_eq!(set("auto"), json!({ "type": "workspaceWrite", "writableRoots": [], "networkAccess": false, "excludeTmpdirEnvVar": false, "excludeSlashTmp": false }));
}

#[test]
fn text_streams_then_shows_as_codex_ended_it() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let delta = |item: &str, method: &str, delta: &str| json!({ "method": method, "params": { "threadId": THREAD, "itemId": item, "delta": delta } });
    rig.line(delta("r", "item/reasoning/summaryPartAdded", ""));
    rig.line(delta("r", "item/reasoning/summaryTextDelta", "first"));
    rig.line(delta("r", "item/reasoning/summaryPartAdded", ""));
    rig.line(delta("r", "item/reasoning/summaryTextDelta", "second"));
    rig.line(delta("a", "item/agentMessage/delta", "hel"));
    rig.line(json!({ "method": "item/completed", "params": { "threadId": THREAD, "item": { "type": "agentMessage", "id": "a", "text": "hello" } } }));
    let texts: Vec<(&str, bool)> = rig.tl.items().iter().filter_map(|it| if let Body::Text { text, thinking, .. } = &it.body { Some((text.as_str(), *thinking)) } else { None }).collect();
    assert_eq!(texts, [("first\n\nsecond", true), ("hello", false)]);
}

#[test]
fn a_retry_shows_until_codex_says_something_again() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let retry = |n: u32| json!({ "method": "error", "params": { "threadId": THREAD, "willRetry": true, "error": { "message": format!("busy {n}") } } });
    rig.line(retry(1));
    rig.line(retry(2));
    assert_eq!(rig.notices(Level::Warning), ["Retrying: busy 2"]);
    rig.line(json!({ "method": "item/agentMessage/delta", "params": { "threadId": THREAD, "itemId": "a", "delta": "ok" } }));
    assert!(rig.notices(Level::Warning).is_empty());
}

fn user(rig: &mut Rig, client: Value, text: &str) {
    rig.line(json!({ "method": "item/completed", "params": { "threadId": THREAD, "item": { "type": "userMessage", "id": format!("m-{text}"), "clientId": client, "content": [{ "type": "text", "text": text }] } } }));
}

fn shown_users(rig: &Rig) -> Vec<&str> {
    rig.tl.items().iter().filter_map(|it| if let Body::User { text, .. } = &it.body { Some(text.as_str()) } else { None }).collect()
}

#[test]
fn a_stop_ends_with_a_turn_codex_wouldnt_start() {
    let mut rig = Rig::open();
    let (_, wrote) = rig.send("one", How::Send);
    rig.codex.stop(&mut rig.tl, &mut rig.out);
    rig.refuse(&wrote[0], -32602);
    assert!(!rig.codex.stopping());
    rig.wrote();
    let (_, wrote) = rig.send("two", How::Send);
    rig.answer(&wrote[0], json!({ "turn": { "id": "u-2" } }));
    assert!(rig.wrote().is_empty(), "the next turn isn't interrupted");
}

#[test]
fn a_thread_codex_wont_open_takes_no_message() {
    let (mut rig, open) = Rig::starting(None);
    rig.refuse(&open, -32603);
    let (msg, wrote) = rig.send("hi", How::Send);
    assert!(wrote.is_empty() && rig.tl.sent(msg).is_none());
    assert_eq!(rig.notices(Level::Error).len(), 2);
}

#[test]
fn a_codex_that_wont_start_keeps_the_session_it_was_continuing() {
    let mut rig = Rig { codex: Codex::new("/w".into(), Some("old".into())), tl: Timeline::default(), out: Writes::default() };
    rig.codex.initialize(&mut rig.tl, &mut rig.out);
    let init = rig.wrote().remove(0);
    rig.refuse(&init, -32000);
    assert_eq!(rig.codex.session(), Some("old"));
    assert_eq!(rig.codex.tui_args(), ["resume", "--no-daemon", "old"]);
    let (msg, wrote) = rig.send("hi", How::Send);
    assert!(wrote.is_empty() && rig.tl.sent(msg).is_none());
}

#[test]
fn a_signed_out_codex_keeps_the_session_it_was_continuing() {
    let (mut rig, open) = Rig::starting(Some("old"));
    rig.refuse(&open, -32000);
    let wrote = rig.wrote();
    assert_eq!(Rig::methods(&wrote), ["thread/start"]);
    rig.refuse(&wrote[0], -32000);
    assert_eq!(rig.codex.session(), Some("old"));
    assert_eq!(rig.codex.tui_args(), ["resume", "--no-daemon", "old"]);
}

#[test]
fn a_message_the_host_didnt_send_shows_as_itself() {
    let mut rig = Rig::open();
    let one = rig.running("one", "u-1");
    user(&mut rig, json!(one.to_string()), "one");
    let (b, wrote) = rig.send("b", How::Steer);
    user(&mut rig, json!("someone else's"), "added");
    rig.answer(&wrote[0], json!({ "turnId": "u-1" }));
    user(&mut rig, json!(b.to_string()), "b");
    assert_eq!(shown_users(&rig), ["one", "added", "b"]);
}

#[test]
fn a_steer_refused_after_its_echo_was_taken_elsewhere_doesnt_panic() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let (_, wrote) = rig.send("b", How::Steer);
    user(&mut rig, Value::Null, "b");
    rig.refuse(&wrote[0], -32600);
    rig.turn("turn/completed", "u-1", "completed");
}

#[test]
fn a_sub_agent_that_outlives_its_parents_turn_keeps_its_card() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    rig.line(json!({ "method": "item/completed", "params": { "threadId": THREAD, "item": { "type": "collabAgentToolCall", "id": "s", "tool": "spawnAgent", "status": "completed", "receiverThreadIds": ["c-1"] } } }));
    rig.line(json!({ "method": "item/started", "params": { "threadId": "c-1", "item": { "type": "commandExecution", "id": "x", "command": "ls" } } }));
    rig.turn("turn/completed", "u-1", "completed");
    rig.line(json!({ "method": "item/completed", "params": { "threadId": "c-1", "item": { "type": "commandExecution", "id": "x", "command": "ls", "status": "completed", "exitCode": 0 } } }));
    let tools: Vec<_> = rig.tl.items().iter().filter_map(|it| if let Body::Tool(t) = &it.body { Some(t.status) } else { None }).collect();
    assert_eq!(tools, [t4_chat_host::timeline::ToolStatus::Ok, t4_chat_host::timeline::ToolStatus::Ok]);
}

#[test]
fn a_message_behind_the_first_turn_shows_queued() {
    let (mut rig, open) = Rig::starting(None);
    rig.send("a", How::Send);
    let (b, _) = rig.send("b", How::Send);
    rig.answer(&open, json!({ "thread": { "id": THREAD } }));
    assert!(rig.tl.sent(b).is_some_and(|m| m.queued));
}

#[test]
fn a_steer_codex_takes_after_its_turn_ended_goes() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    let (b, wrote) = rig.send("b", How::Steer);
    rig.turn("turn/completed", "u-1", "completed");
    rig.answer(&wrote[0], json!({ "turnId": "u-1" }));
    assert!(rig.tl.sent(b).is_none());
}

#[test]
fn an_interrupt_refused_after_the_turn_ended_says_nothing() {
    let mut rig = Rig::open();
    rig.running("one", "u-1");
    rig.codex.stop(&mut rig.tl, &mut rig.out);
    let wrote = rig.wrote();
    rig.turn("turn/completed", "u-1", "completed");
    rig.refuse(&wrote[0], -32600);
    assert!(rig.notices(Level::Warning).is_empty());
}

#[test]
fn thinking_is_asked_summed_up_until_codex_says_how() {
    let mut rig = Rig::open();
    let (_, wrote) = rig.send("one", How::Send);
    assert_eq!(wrote[0]["params"]["summary"], "auto");
    rig.answer(&wrote[0], json!({ "turn": { "id": "u-1" } }));
    rig.line(json!({ "method": "thread/settings/updated", "params": { "threadId": THREAD, "threadSettings": { "summary": "concise", "effort": "high" } } }));
    rig.turn("turn/completed", "u-1", "completed");
    let (_, wrote) = rig.send("two", How::Send);
    assert!(wrote[0]["params"].get("summary").is_none(), "{}", wrote[0]);
    rig.codex.set(Setting::Mode, "plan".into(), &mut rig.tl, &mut rig.out);
    let settings = &rig.wrote()[0]["params"]["collaborationMode"]["settings"];
    assert_eq!((settings["model"].as_str(), settings["reasoning_effort"].as_str()), (Some("m1"), Some("high")), "a mode keeps the model and effort");
}

#[test]
fn a_message_that_starts_with_a_skill_names_it_as_codex_does() {
    let (mut rig, open) = Rig::starting(None);
    rig.answer(&open, json!({ "thread": { "id": THREAD } }));
    let skills = rig.wrote().into_iter().find(|w| w["method"] == "skills/list").expect("the skills are asked for");
    rig.answer(&skills, json!({ "data": [{ "cwd": "/w", "errors": [], "skills": [
        { "name": "review", "path": "/s/review/SKILL.md", "enabled": true, "description": "Long", "interface": { "shortDescription": "Review a diff" } },
        { "name": "off", "path": "/s/off/SKILL.md", "enabled": false, "description": "Off" },
    ] }] }));
    let c: Vec<_> = rig.tl.state().commands.iter().map(|c| (c.name.as_str(), c.description.as_deref())).collect();
    assert_eq!(c, [("review", Some("Review a diff"))]);
    let (_, wrote) = rig.send("/review  src/", How::Send);
    assert_eq!(wrote[0]["params"]["input"], json!([{ "type": "text", "text": "$review  src/", "text_elements": [] }, { "type": "skill", "name": "review", "path": "/s/review/SKILL.md" }]));
}
