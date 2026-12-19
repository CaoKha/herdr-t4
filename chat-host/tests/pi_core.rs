use serde_json::{Value, json};
use std::time::{Duration, Instant};
use t4_chat_host::adapter::{Adapter, Answer, How, Setting, Writes};
use t4_chat_host::pi::Pi;
use t4_chat_host::timeline::{Ask, Body, Call, ItemId, Level, Timeline};

/// Pi's adapter with the timeline it changes and the commands it writes.
struct Rig {
    pi: Pi,
    tl: Timeline,
    out: Writes,
}

impl Rig {
    fn new() -> Self {
        Self { pi: Pi::new("/w".into(), None), tl: Timeline::default(), out: Writes::default() }
    }

    fn busy() -> Self {
        let mut rig = Self::new();
        rig.rec(json!({ "type": "agent_start" }));
        rig
    }

    fn rec(&mut self, v: Value) {
        self.pi.on_line(&v.to_string(), &mut self.tl, &mut self.out).expect("a record Pi writes");
    }

    fn wrote(&mut self) -> Vec<Value> {
        self.out.take().iter().map(|l| serde_json::from_str(l).expect("JSON")).collect()
    }

    fn send(&mut self, text: &str, how: How) -> (ItemId, Value) {
        let id = self.pi.send(text.into(), how, None, &mut self.tl, &mut self.out);
        (id, self.wrote().remove(0))
    }

    fn respond(&mut self, command: &Value, success: bool, data: Value) {
        self.rec(json!({ "type": "response", "id": command["id"], "command": command["type"], "success": success, "data": data, "error": "nope" }));
    }

    /// A message Pi queued.
    fn queued(&mut self, text: &str, how: How) -> ItemId {
        let (id, sent) = self.send(text, how);
        self.respond(&sent, true, json!({ "disposition": "queued" }));
        id
    }

    fn cancel(&mut self, id: ItemId) -> Vec<Value> {
        self.pi.cancel(id, &mut self.tl, &mut self.out);
        self.wrote()
    }

    fn stop(&mut self) -> Vec<Value> {
        self.pi.stop(&mut self.tl, &mut self.out);
        self.wrote()
    }

    fn echo(&mut self, text: &str) {
        self.rec(json!({ "type": "message_start", "message": { "role": "user", "content": [{ "type": "text", "text": text }] } }));
    }

    fn dialog(&mut self, request: Value) -> Option<ItemId> {
        let before = self.tl.items().len();
        self.rec(request);
        (self.tl.items().len() > before).then(|| self.tl.items().last().expect("the ask").id)
    }

    fn answer(&mut self, id: ItemId, answer: Answer) -> Vec<Value> {
        self.pi.answer(id, &answer, &mut self.tl, &mut self.out);
        self.wrote()
    }

    fn users(&self) -> Vec<&str> {
        self.tl.items().iter().filter_map(|it| if let Body::User { text, .. } = &it.body { Some(text.as_str()) } else { None }).collect()
    }

    fn queue(&self) -> Vec<&str> {
        self.tl.queue().map(|m| m.text.as_str()).collect()
    }

    fn notices(&self, level: Level) -> Vec<&str> {
        self.tl.items().iter().filter_map(|it| if let Body::Notice { level: l, text, .. } = &it.body { (*l == level).then_some(text.as_str()) } else { None }).collect()
    }
}

/// What a write sent again: its text and how.
fn resent(writes: &[Value]) -> Vec<(&str, &str)> {
    writes.iter().map(|w| (w["message"].as_str().unwrap_or(""), w["streamingBehavior"].as_str().unwrap_or(""))).collect()
}

fn types(writes: &[Value]) -> Vec<&str> {
    writes.iter().map(|w| w["type"].as_str().unwrap_or("")).collect()
}

fn select(id: &str, timeout: Option<f64>) -> Value {
    json!({ "type": "extension_ui_request", "id": id, "method": "select", "title": "Dangerous?", "options": ["Allow", "Block"], "timeout": timeout })
}

#[test]
fn a_message_while_working_is_steered_or_followed_up_and_waits_in_the_queue() {
    let mut rig = Rig::busy();
    let (_, later) = rig.send("later", How::Send);
    let (_, now) = rig.send("now", How::Steer);
    assert_eq!((later["streamingBehavior"].as_str(), now["streamingBehavior"].as_str()), (Some("followUp"), Some("steer")));
    assert_eq!(rig.queue(), ["later", "now"]);
    rig.echo("now");
    assert_eq!((rig.users(), rig.queue()), (vec!["now"], vec!["later"]));
}

#[test]
fn a_message_pi_queues_though_the_chat_thought_it_idle_shows_in_the_queue() {
    let mut rig = Rig::new();
    let (_, sent) = rig.send("hi", How::Send);
    assert!(rig.queue().is_empty());
    rig.respond(&sent, true, json!({ "disposition": "queued" }));
    assert_eq!(rig.queue(), ["hi"]);
}

#[test]
fn an_echo_is_the_message_pi_takes_first_steers_before_follow_ups() {
    let mut rig = Rig::busy();
    let (later, _) = rig.send("same", How::Send);
    let (steer, _) = rig.send("same", How::Steer);
    rig.echo("same");
    assert_eq!(rig.tl.items().last().map(|it| it.id), Some(steer));
    assert_eq!(rig.tl.queue().map(|m| m.id).collect::<Vec<_>>(), [later]);
}

#[test]
fn a_command_pi_expands_shows_as_sent_and_a_message_pi_made_shows_as_is() {
    let mut rig = Rig::busy();
    rig.send("/review the diff", How::Send);
    rig.echo("<skill>Review carefully…</skill> the diff");
    rig.echo("an extension's follow-up");
    assert_eq!(rig.users(), ["/review the diff", "an extension's follow-up"]);
}

#[test]
fn a_message_pi_refuses_or_an_extension_takes_doesnt_wait_for_an_echo() {
    let mut rig = Rig::new();
    let (_, sent) = rig.send("hi", How::Send);
    rig.respond(&sent, false, json!(null));
    let (_, command) = rig.send("/rpc-input", How::Send);
    rig.respond(&command, true, json!({ "disposition": "handled" }));
    assert_eq!(rig.notices(Level::Error), ["Pi didn't take the message: nope"]);
    assert!(rig.wrote().is_empty());
    assert!(rig.stop().is_empty(), "nothing is left to stop");
}

#[test]
fn an_extensions_command_never_takes_an_echo() {
    let mut rig = Rig::new();
    rig.pi.initialize(&mut rig.tl, &mut rig.out);
    let commands = rig.wrote().into_iter().find(|w| w["type"] == "get_commands").expect("commands asked for");
    rig.respond(&commands, true, json!({ "commands": [{ "name": "rpc-input", "source": "extension" }, { "name": "review", "source": "skill" }] }));
    rig.rec(json!({ "type": "agent_start" }));
    rig.send("/rpc-input", How::Send);
    assert!(rig.queue().is_empty(), "it runs at once");
    rig.echo("what the extension sent");
    assert_eq!(rig.users(), ["what the extension sent"]);
}

#[test]
fn a_message_an_extension_rewrote_is_the_one_pi_took() {
    let mut rig = Rig::new();
    let (id, sent) = rig.send("hi", How::Send);
    rig.respond(&sent, true, json!({ "disposition": "started" }));
    rig.echo("hi (translated)");
    assert_eq!((rig.users(), rig.tl.sent(id).is_none()), (vec!["hi"], true));
}

#[test]
fn a_cancel_clears_pis_queue_and_sends_the_rest_back_as_pi_had_them() {
    let mut rig = Rig::busy();
    let a = rig.queued("a", How::Send);
    let b = rig.queued("b", How::Steer);
    let [clear] = &rig.cancel(a)[..] else { panic!("one command") };
    assert_eq!(clear["type"], "clear_queue");
    rig.respond(clear, true, json!({ "steering": ["b"], "followUp": ["a", "c"] }));
    let writes = rig.wrote();
    assert_eq!(resent(&writes), [("b", "steer"), ("c", "followUp")], "an extension's queued message goes back too");
    assert_eq!(rig.tl.queue().map(|m| m.id).collect::<Vec<_>>(), [b], "the same message, still waiting");
    assert!(rig.cancel(a).is_empty(), "it's gone");
}

#[test]
fn cancels_wait_for_pi_to_queue_the_message_and_for_the_clear_under_way() {
    let mut rig = Rig::busy();
    let (a, sent_a) = rig.send("a", How::Send);
    assert!(rig.cancel(a).is_empty(), "Pi hasn't queued it: a clear now would miss it");
    rig.respond(&sent_a, true, json!({ "disposition": "queued" }));
    let clear = rig.wrote().remove(0);
    let b = rig.queued("b", How::Send);
    let (c, sent_c) = rig.send("c", How::Send);
    assert!(rig.cancel(b).is_empty() && rig.cancel(c).is_empty(), "the first clear takes the queue: a second would find it empty");
    rig.respond(&clear, true, json!({ "steering": [], "followUp": ["a", "b"] }));
    assert!(rig.wrote().is_empty(), "c wasn't queued yet");
    rig.respond(&sent_c, true, json!({ "disposition": "queued" }));
    let clear = rig.wrote().remove(0);
    rig.respond(&clear, true, json!({ "steering": [], "followUp": ["c"] }));
    assert_eq!((rig.queue().len(), rig.wrote().len()), (0, 0));
}

#[test]
fn a_cancelled_command_is_found_by_what_pi_expanded_it_to() {
    let mut rig = Rig::busy();
    let a = rig.queued("/skill:review the diff", How::Send);
    let clear = rig.cancel(a).remove(0);
    rig.respond(&clear, true, json!({ "steering": [], "followUp": ["<skill>Review…</skill> the diff"] }));
    assert_eq!((rig.queue().len(), rig.wrote().len()), (0, 0));
}

#[test]
fn a_cancelled_message_pi_started_first_runs() {
    let mut rig = Rig::busy();
    let a = rig.queued("a", How::Send);
    let clear = rig.cancel(a).remove(0);
    rig.respond(&clear, true, json!({ "steering": [], "followUp": [] }));
    rig.echo("a");
    assert_eq!((rig.users(), rig.queue().len()), (vec!["a"], 0));
}

#[test]
fn stop_clears_the_queue_then_aborts_and_the_run_ends_stopped_without_its_error() {
    let mut rig = Rig::busy();
    rig.queued("later", How::Send);
    let writes = rig.stop();
    assert_eq!(types(&writes), ["clear_queue", "abort"]);
    rig.respond(&writes[0], true, json!({ "steering": [], "followUp": ["later"] }));
    assert!(rig.queue().is_empty());
    rig.rec(json!({ "type": "message_end", "message": { "role": "assistant", "stopReason": "error", "errorMessage": "This operation was aborted" } }));
    rig.rec(json!({ "type": "agent_settled", "aborted": true }));
    assert_eq!((rig.notices(Level::Error).len(), rig.notices(Level::Info)), (0, vec!["Stopped."]));
    assert_eq!(types(&rig.wrote()), ["get_session_stats", "get_state"], "the run's cost and context, once it's over");
}

#[test]
fn a_stop_during_a_cancel_sends_nothing_back() {
    let mut rig = Rig::busy();
    let a = rig.queued("a", How::Send);
    rig.queued("b", How::Send);
    let clear = rig.cancel(a).remove(0);
    let stop = rig.stop();
    rig.respond(&clear, true, json!({ "steering": [], "followUp": ["a", "b"] }));
    rig.respond(&stop[0], true, json!({ "steering": [], "followUp": [] }));
    assert_eq!((rig.queue().len(), rig.wrote().len()), (0, 0));
}

#[test]
fn stop_closes_a_dialog_the_run_waits_on() {
    let mut rig = Rig::busy();
    let ask = rig.dialog(select("s1", None)).expect("asked");
    let writes = rig.stop();
    assert_eq!(writes[0], json!({ "type": "extension_ui_response", "id": "s1", "cancelled": true }));
    assert_eq!((types(&writes[1..]), rig.tl.ask(ask).is_none()), (vec!["clear_queue", "abort"], true));
}

#[test]
fn a_dialog_outlives_the_run_an_extension_command_opened_it_in() {
    let mut rig = Rig::busy();
    let ask = rig.dialog(json!({ "type": "extension_ui_request", "id": "i1", "method": "input", "title": "Name?" })).expect("asked");
    rig.rec(json!({ "type": "agent_settled" }));
    rig.wrote();
    assert_eq!(rig.answer(ask, Answer::Text("x".into())), [json!({ "type": "extension_ui_response", "id": "i1", "value": "x" })]);
}

#[test]
fn a_stop_before_pi_starts_is_under_way_until_pi_says_nothing_ran_or_refuses() {
    let mut rig = Rig::new();
    rig.send("hi", How::Send);
    rig.pi.stop(&mut rig.tl, &mut rig.out);
    let abort = rig.wrote().remove(1);
    assert!(rig.pi.stopping());
    rig.respond(&abort, true, json!(null));
    assert!(!rig.pi.stopping());

    let mut rig = Rig::busy();
    rig.pi.stop(&mut rig.tl, &mut rig.out);
    let abort = rig.wrote().remove(1);
    rig.respond(&abort, false, json!(null));
    assert!(!rig.pi.stopping());
    rig.rec(json!({ "type": "agent_settled", "aborted": false }));
    assert!(rig.notices(Level::Info).is_empty(), "a refused stop doesn't end the run stopped");
}

#[test]
fn a_runs_error_is_said() {
    let mut rig = Rig::busy();
    rig.rec(json!({ "type": "message_end", "message": { "role": "assistant", "stopReason": "error", "errorMessage": "529 overloaded" } }));
    rig.rec(json!({ "type": "agent_settled" }));
    assert_eq!((rig.notices(Level::Error), rig.tl.busy()), (vec!["529 overloaded"], false));
}

#[test]
fn an_error_pi_retries_past_isnt_said() {
    let mut rig = Rig::busy();
    rig.rec(json!({ "type": "message_end", "message": { "role": "assistant", "stopReason": "error", "errorMessage": "529 overloaded" } }));
    rig.rec(json!({ "type": "auto_retry_start", "attempt": 1, "maxAttempts": 3, "errorMessage": "529 overloaded" }));
    rig.rec(json!({ "type": "auto_retry_end", "success": true }));
    rig.rec(json!({ "type": "message_end", "message": { "role": "assistant", "stopReason": "stop" } }));
    rig.rec(json!({ "type": "agent_settled" }));
    assert!(rig.notices(Level::Error).is_empty());
}

#[test]
fn only_an_answer_the_dialog_offered_answers_it() {
    let mut rig = Rig::busy();
    let ask = rig.dialog(select("s1", None)).expect("asked");
    for wrong in [Answer::Pick(2), Answer::Text("Allow".into())] {
        assert!(rig.answer(ask, wrong).is_empty());
    }
    assert_eq!(rig.answer(ask, Answer::Pick(1)), [json!({ "type": "extension_ui_response", "id": "s1", "value": "Block" })]);

    let confirm = rig.dialog(json!({ "type": "extension_ui_request", "id": "c1", "method": "confirm", "title": "Sure?", "message": "It can't be undone." })).expect("asked");
    assert!(matches!(rig.tl.ask(confirm), Some(Ask::Choose { options, message: Some(_), .. }) if options == &["Yes", "No"]));
    assert!(rig.answer(confirm, Answer::Pick(2)).is_empty());
    assert_eq!(rig.answer(confirm, Answer::Pick(1))[0]["confirmed"], false);

    let editor = rig.dialog(json!({ "type": "extension_ui_request", "id": "e1", "method": "editor", "title": "Edit", "prefill": "draft" })).expect("asked");
    assert!(matches!(rig.tl.ask(editor), Some(Ask::Input { multiline: true, prefill: Some(p), .. }) if p == "draft"));
    assert_eq!(rig.answer(editor, Answer::Dismiss)[0]["cancelled"], true);
}

#[test]
fn a_dialog_the_chat_cant_show_is_cancelled_and_the_terminal_uis_furniture_is_skipped() {
    let mut rig = Rig::busy();
    assert!(rig.dialog(json!({ "type": "extension_ui_request", "id": "x1", "method": "pickFile" })).is_none());
    assert_eq!(rig.wrote(), [json!({ "type": "extension_ui_response", "id": "x1", "cancelled": true })]);
    assert!(rig.dialog(json!({ "type": "extension_ui_request", "id": "w1", "method": "setWidget", "widgetKey": "k" })).is_none());
    assert!(rig.wrote().is_empty());
    rig.rec(json!({ "type": "extension_ui_request", "id": "s2", "method": "select", "title": 7 }));
    assert_eq!(rig.wrote(), [json!({ "type": "extension_ui_response", "id": "s2", "cancelled": true })], "one it can't read still gets an answer");
    assert_eq!(rig.notices(Level::Warning).len(), 1);
}

#[test]
fn a_dialog_pi_stops_waiting_for_closes() {
    let mut rig = Rig::busy();
    let ask = rig.dialog(select("s1", Some(1000.5))).expect("asked");
    let untimed = rig.dialog(select("s2", None)).expect("asked");
    let by = rig.pi.deadline().expect("a deadline");
    rig.pi.expire(by - Duration::from_millis(1), &mut rig.tl);
    assert!(rig.tl.ask(ask).is_some(), "not yet");
    rig.pi.expire(Instant::now() + Duration::from_secs(2), &mut rig.tl);
    assert_eq!((rig.tl.ask(ask).is_none(), rig.tl.ask(untimed).is_some(), rig.pi.deadline()), (true, true, None));
    assert!(rig.answer(ask, Answer::Pick(0)).is_empty(), "a late answer writes nothing");
}

#[test]
fn a_setting_shows_as_pi_has_it_once_it_says_yes() {
    let mut rig = Rig::new();
    rig.pi.set(Setting::Model, "anthropic/claude-opus".into(), &mut rig.tl, &mut rig.out);
    let req = rig.wrote().remove(0);
    assert_eq!((req["provider"].as_str(), req["modelId"].as_str()), (Some("anthropic"), Some("claude-opus")));
    rig.respond(&req, true, json!({}));
    let reads = rig.wrote();
    assert_eq!(types(&reads), ["get_state", "get_available_thinking_levels"], "the level Pi clamped to, and the model's levels");
    rig.pi.set(Setting::Mode, "high".into(), &mut rig.tl, &mut rig.out);
    let req = rig.wrote().remove(0);
    assert_eq!((req["type"].as_str(), req["level"].as_str()), (Some("set_thinking_level"), Some("high")));
    rig.respond(&req, true, json!({}));
    rig.respond(&reads[0], true, json!({ "model": { "id": "claude-opus", "provider": "anthropic" }, "thinkingLevel": "off" }));
    assert_eq!((rig.tl.state().model.as_deref(), rig.tl.state().mode.as_deref()), (Some("anthropic/claude-opus"), Some("off")));
    rig.wrote();
    rig.pi.set(Setting::Model, "opus".into(), &mut rig.tl, &mut rig.out);
    assert_eq!((rig.wrote().len(), rig.notices(Level::Warning).len()), (0, 1), "a model without its provider isn't asked for");
}

#[test]
fn the_header_comes_from_pis_state_models_levels_and_stats() {
    let mut rig = Rig::new();
    rig.pi.initialize(&mut rig.tl, &mut rig.out);
    let [state, models, levels, stats, _commands] = &rig.wrote()[..] else { panic!("five commands") };
    rig.respond(state, true, json!({ "model": { "id": "haiku", "provider": "anthropic" }, "thinkingLevel": "low", "sessionFile": "/s/1.jsonl", "sessionName": "Fix login" }));
    rig.respond(models, true, json!({ "models": [{ "id": "haiku", "name": "Haiku", "provider": "anthropic" }] }));
    rig.respond(levels, true, json!({ "levels": ["off", "low"] }));
    rig.respond(stats, true, json!({ "cost": 0.25, "contextUsage": { "tokens": 1200, "contextWindow": 200000 } }));
    let s = rig.tl.state();
    assert_eq!((s.title.as_deref(), s.model.as_deref(), s.mode.as_deref(), s.models[0].id.as_str(), s.modes[1].label.as_str()), (Some("Fix login"), Some("anthropic/haiku"), Some("low"), "anthropic/haiku", "Thinking: low"));
    assert_eq!((s.usage.cost, s.usage.context_tokens, s.usage.context_window), (Some(0.25), Some(1200), Some(200000)));
    assert_eq!(rig.pi.tui_args(), ["--session", "/s/1.jsonl"]);
    assert_eq!(Pi::new("/w".into(), Some("/s/2.jsonl".into())).args(), ["--mode", "rpc", "--session", "/s/2.jsonl"]);
}

#[test]
fn compaction_retries_and_extension_errors_are_said_and_go_when_over() {
    let mut rig = Rig::busy();
    rig.rec(json!({ "type": "compaction_start", "reason": "threshold" }));
    rig.rec(json!({ "type": "compaction_end", "result": { "summary": "…" } }));
    rig.rec(json!({ "type": "auto_retry_start", "attempt": 1, "maxAttempts": 3, "errorMessage": "overloaded" }));
    assert_eq!(rig.notices(Level::Warning), ["Retrying (1/3): overloaded"]);
    rig.rec(json!({ "type": "auto_retry_end", "success": true }));
    rig.rec(json!({ "type": "extension_error", "extensionPath": "/x/guard.ts", "error": "boom" }));
    assert_eq!((rig.notices(Level::Info), rig.notices(Level::Warning).len(), rig.notices(Level::Error)), (vec!["Compacted the conversation."], 0, vec!["The extension guard.ts failed: boom"]));
}

#[test]
fn a_tool_an_extension_runs_shows_and_a_path_resolves_as_pi_resolves_it() {
    let mut rig = Rig::busy();
    rig.rec(json!({ "type": "tool_execution_start", "toolCallId": "t1", "toolName": "write", "args": { "path": "@src/a.rs" } }));
    let tool = rig.tl.items().last().map(|it| it.id).expect("a card");
    let Some(Call::Known(k)) = rig.tl.tool(tool).map(|t| &t.call) else { panic!("a known call") };
    assert_eq!(k.paths, ["/w/src/a.rs"]);
}

#[test]
fn a_resumed_session_shows_its_messages_first() {
    let mut rig = Rig { pi: Pi::new("/w".into(), Some("/s/1.jsonl".into())), tl: Timeline::default(), out: Writes::default() };
    rig.pi.initialize(&mut rig.tl, &mut rig.out);
    let asked = rig.wrote().remove(0);
    assert_eq!(asked["type"], "get_messages", "asked first");
    let messages = json!([
        { "role": "user", "content": [{ "type": "text", "text": "list it" }] },
        { "role": "assistant", "content": [
            { "type": "thinking", "thinking": "ls first" },
            { "type": "toolCall", "id": "c1", "name": "bash", "arguments": { "command": "ls" } },
            { "type": "toolCall", "id": "c2", "name": "bash", "arguments": { "command": "sleep 99" } },
        ] },
        { "role": "toolResult", "toolCallId": "c1", "toolName": "bash", "content": [{ "type": "text", "text": "a.rs" }], "isError": false },
        { "role": "somethingNew", "content": "x" },
        { "role": "bashExecution", "command": "make", "output": "boom", "exitCode": 2, "cancelled": false },
        { "role": "compactionSummary", "summary": "s", "tokensBefore": 1000 },
        { "role": "assistant", "content": [{ "type": "text", "text": "Here." }] },
        { "role": "user", "content": "<skill name=\"review\" location=\"/s/review/SKILL.md\">\nReferences are relative to /s/review.\n\nRead the diff.\n</skill>\n\nsrc/" },
    ]);
    rig.respond(&asked, true, json!({ "messages": messages }));
    let shown: Vec<String> = rig
        .tl
        .items()
        .iter()
        .map(|it| match &it.body {
            Body::User { text, .. } => format!("user: {text}"),
            Body::Text { thinking, text, .. } => format!("{}: {text}", if *thinking { "thought" } else { "text" }),
            Body::Tool(t) => format!("tool: {:?}", t.status),
            Body::Notice { text, .. } => format!("notice: {text}"),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        shown,
        ["user: list it", "thought: ls first", "tool: Ok", "tool: Stopped", "tool: Failed", "notice: Compacted the conversation.", "text: Here.", "user: /skill:review src/"]
    );
}

#[test]
fn a_new_session_asks_for_no_history() {
    let mut rig = Rig::new();
    rig.pi.initialize(&mut rig.tl, &mut rig.out);
    assert!(rig.wrote().iter().all(|w| w["type"] != "get_messages"));
}

#[test]
fn its_commands_are_its_extensions_prompts_and_skills() {
    let mut rig = Rig::new();
    rig.pi.initialize(&mut rig.tl, &mut rig.out);
    let commands = rig.wrote().into_iter().find(|w| w["type"] == "get_commands").expect("asked for");
    rig.respond(&commands, true, json!({ "commands": [
        { "name": "lock", "description": "Lock it", "source": "extension" },
        { "name": "skill:review", "description": "Review a diff", "source": "skill" },
    ] }));
    let c: Vec<_> = rig.tl.state().commands.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(c, ["lock", "skill:review"]);
}
