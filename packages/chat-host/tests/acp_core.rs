use serde_json::{Value, json};
use t4_chat_host::acp::{Acp, Agy, Defaults, Devin, Omp, Profile};
use t4_chat_host::adapter::{Adapter, Answer, How, Setting, Writes};
use t4_chat_host::timeline::{Ask, Body, Call, ItemId, Level, Status, Timeline, ToolStatus};

const SESSION: &str = "s-1";

/// An ACP agent's adapter with the timeline it changes and the requests it writes.
struct Rig<P: Profile> {
    acp: Acp<P>,
    tl: Timeline,
    out: Writes,
}

impl<P: Profile> Rig<P> {
    /// Initialized, asking for its session.
    fn starting(session: Option<&str>, defaults: Defaults) -> (Self, Value) {
        let mut rig = Self { acp: Acp::new("/w".into(), session.map(str::to_owned), defaults), tl: Timeline::default(), out: Writes::default() };
        rig.acp.initialize(&mut rig.tl, &mut rig.out);
        let init = rig.wrote().remove(0);
        assert_eq!((init["jsonrpc"].as_str(), init["params"]["clientCapabilities"]["terminal"].as_bool()), (Some("2.0"), Some(false)));
        rig.answer(&init, json!({ "protocolVersion": 1 }));
        let open = rig.wrote().remove(0);
        (rig, open)
    }

    /// A new session open, its model a config option and its modes the older form.
    fn open() -> Self {
        let (mut rig, open) = Self::starting(None, Defaults::default());
        rig.answer(&open, json!({
            "sessionId": SESSION,
            "configOptions": [{ "id": "m", "category": "model", "currentValue": "fast", "options": [{ "value": "fast", "name": "Fast" }, { "group": "more", "name": "More", "options": [{ "value": "slow" }] }] }],
            "modes": { "currentModeId": "default", "availableModes": [{ "id": "default", "name": "Default" }, { "id": "plan", "name": "Plan" }] },
        }));
        rig.wrote();
        rig
    }

    fn line(&mut self, v: Value) {
        self.acp.on_line(&v.to_string(), &mut self.tl, &mut self.out).expect("a record the agent writes");
    }

    fn wrote(&mut self) -> Vec<Value> {
        self.out.take().iter().map(|l| serde_json::from_str(l).expect("JSON")).collect()
    }

    fn answer(&mut self, request: &Value, result: Value) {
        self.line(json!({ "jsonrpc": "2.0", "id": request["id"], "result": result }));
    }

    fn refuse(&mut self, request: &Value) {
        self.line(json!({ "jsonrpc": "2.0", "id": request["id"], "error": { "code": -32603, "message": "nope" } }));
    }

    fn update(&mut self, update: Value) {
        self.line(json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": SESSION, "update": update } }));
    }

    fn chunk(&mut self, kind: &str, text: &str) {
        self.update(json!({ "sessionUpdate": kind, "content": { "type": "text", "text": text } }));
    }

    fn send(&mut self, text: &str) -> (ItemId, Vec<Value>) {
        let id = self.acp.send(text.into(), How::Send, None, &mut self.tl, &mut self.out);
        (id, self.wrote())
    }

    /// A message prompted: its request.
    fn prompted(&mut self, text: &str) -> Value {
        let (_, mut wrote) = self.send(text);
        assert_eq!(wrote.len(), 1, "{wrote:?}");
        wrote.remove(0)
    }

    fn texts(&self) -> Vec<(bool, &str)> {
        self.tl.items().iter().filter_map(|it| if let Body::Text { thinking, text, .. } = &it.body { Some((*thinking, text.as_str())) } else { None }).collect()
    }

    fn users(&self) -> Vec<&str> {
        self.tl.items().iter().filter_map(|it| if let Body::User { text, .. } = &it.body { Some(text.as_str()) } else { None }).collect()
    }

    fn tools(&self) -> Vec<(&str, Option<&str>, ToolStatus, &str)> {
        self.tl
            .items()
            .iter()
            .filter_map(|it| match &it.body {
                Body::Tool(t) => match &t.call {
                    Call::Known(k) => Some((k.name.as_str(), k.title.as_deref(), t.status, t.output.as_str())),
                    Call::Named(_) | Call::Unknown => None,
                },
                _ => None,
            })
            .collect()
    }

    fn ask(&self) -> Option<(ItemId, &Ask)> {
        self.tl.items().iter().find_map(|it| if let Body::Ask(a) = &it.body { Some((it.id, a)) } else { None })
    }

    fn notices(&self, level: Level) -> Vec<&str> {
        self.tl.items().iter().filter_map(|it| if let Body::Notice { level: l, text, .. } = &it.body { (*l == level).then_some(text.as_str()) } else { None }).collect()
    }

    fn permission(&mut self, tool_call: Value) {
        let options = json!([
            { "optionId": "yes", "name": "Allow", "kind": "allow_once" },
            { "optionId": "always", "name": "Always allow", "kind": "allow_always" },
            { "optionId": "no", "name": "Reject", "kind": "reject_once" },
        ]);
        self.line(json!({ "jsonrpc": "2.0", "id": 7, "method": "session/request_permission", "params": { "sessionId": SESSION, "toolCall": tool_call, "options": options } }));
    }
}

fn method(w: &Value) -> &str {
    w["method"].as_str().unwrap_or_default()
}

#[test]
fn a_message_sent_before_the_session_opens_is_prompted_once_it_does_and_shows_as_taken() {
    let (mut rig, open) = Rig::<Omp>::starting(None, Defaults::default());
    assert_eq!((method(&open), open["params"]["cwd"].as_str(), open["params"]["mcpServers"].as_array().map(Vec::len)), ("session/new", Some("/w"), Some(0)));
    let (_, wrote) = rig.send("hi");
    assert!(wrote.is_empty());
    // omp 18.18.8's own answer, without credentials: no model option, its modes in both forms.
    let real: Value = serde_json::from_str(include_str!("fixtures/acp/omp-session-new.json")).expect("JSON");
    rig.answer(&open, real["result"].clone());
    let wrote = rig.wrote();
    assert_eq!(wrote.iter().map(method).collect::<Vec<_>>(), ["session/prompt"]);
    assert_eq!(wrote[0]["params"]["prompt"], json!([{ "type": "text", "text": "hi" }]));
    assert_eq!(wrote[0]["params"]["sessionId"], real["result"]["sessionId"]);
    assert_eq!((rig.users(), rig.tl.busy()), (vec!["hi"], true));
    let state = rig.tl.state();
    assert_eq!((state.mode.as_deref(), state.modes.iter().map(|m| m.label.as_str()).collect::<Vec<_>>()), (Some("default"), vec!["Default", "Plan"]));
}

#[test]
fn a_message_sent_during_a_prompt_waits_for_its_answer_and_can_be_taken_back() {
    let mut rig = Rig::<Omp>::open();
    let first = rig.prompted("one");
    let (two, wrote) = rig.send("two");
    let three = rig.acp.send("three".into(), How::Steer, None, &mut rig.tl, &mut rig.out);
    assert!(wrote.is_empty() && rig.wrote().is_empty(), "ACP takes one prompt at a time, a steer too");
    assert_eq!(rig.tl.queue().count(), 2);
    rig.acp.cancel(three, &mut rig.tl, &mut rig.out);
    assert_eq!(rig.tl.queue().map(|m| m.id).collect::<Vec<_>>(), [two]);
    rig.answer(&first, json!({ "stopReason": "end_turn" }));
    let wrote = rig.wrote();
    assert_eq!((wrote.len(), wrote[0]["params"]["prompt"][0]["text"].as_str()), (1, Some("two")));
    assert_eq!(rig.users(), ["one", "two"]);
}

#[test]
fn a_new_session_is_resumed_only_once_a_prompt_has_gone_to_it() {
    let mut rig = Rig::<Agy>::open();
    assert_eq!((rig.acp.session(), rig.acp.tui_args().len()), (None, 0));
    rig.prompted("hi");
    assert_eq!(rig.acp.tui_args(), ["--conversation", SESSION]);
}

#[test]
fn a_loaded_session_shows_its_replay_and_resumes_as_itself() {
    let (mut rig, open) = Rig::<Devin>::starting(Some("popular-puck"), Defaults::default());
    assert_eq!((method(&open), open["params"]["sessionId"].as_str()), ("session/load", Some("popular-puck")));
    let update = |u: Value| json!({ "method": "session/update", "params": { "sessionId": "popular-puck", "update": u } });
    rig.line(update(json!({ "sessionUpdate": "user_message_chunk", "content": { "type": "text", "text": "fix " } })));
    rig.line(update(json!({ "sessionUpdate": "user_message_chunk", "content": { "type": "text", "text": "it" } })));
    rig.line(update(json!({ "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": "look" } })));
    rig.line(update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "title": "ls", "kind": "execute", "status": "in_progress" })));
    rig.line(update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "old " } })));
    rig.line(update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "answer" } })));
    rig.line(update(json!({ "sessionUpdate": "user_message_chunk", "content": { "type": "text", "text": "thanks" } })));
    rig.answer(&open, json!({}));
    let shown: Vec<String> = rig
        .tl
        .items()
        .iter()
        .map(|it| match &it.body {
            Body::User { text, .. } => format!("user: {text}"),
            Body::Text { thinking, text, .. } => format!("{}: {text}", if *thinking { "thought" } else { "text" }),
            Body::Tool(t) => format!("tool: {:?}", t.status),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(shown, ["user: fix it", "thought: look", "tool: Stopped", "text: old answer", "user: thanks"]);
    assert_eq!(rig.acp.tui_args(), ["--resume", "popular-puck"]);
}

#[test]
fn a_session_that_cant_be_loaded_starts_a_new_one_and_says_so() {
    let (mut rig, open) = Rig::<Omp>::starting(Some("gone"), Defaults::default());
    assert_eq!(rig.acp.session(), Some("gone"), "until the agent says otherwise, the chat keeps its session");
    rig.line(json!({ "method": "session/update", "params": { "sessionId": "gone", "update": { "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "half a replay" } } } }));
    rig.refuse(&open);
    assert!(rig.tl.items().iter().all(|it| !matches!(it.body, Body::Text { .. })), "the replay goes with the session");
    let wrote = rig.wrote();
    assert_eq!(wrote.iter().map(method).collect::<Vec<_>>(), ["session/new"]);
    rig.answer(&wrote[0], json!({ "sessionId": SESSION }));
    assert_eq!(rig.acp.session(), None);
    assert!(rig.notices(Level::Warning)[0].starts_with("Couldn't resume the omp session"));
}

#[test]
fn an_agent_that_wont_start_takes_no_message_and_says_why() {
    let mut rig = Rig::<Omp> { acp: Acp::new("/w".into(), None, Defaults::default()), tl: Timeline::default(), out: Writes::default() };
    rig.acp.initialize(&mut rig.tl, &mut rig.out);
    let init = rig.wrote().remove(0);
    let (waiting, _) = rig.send("early");
    rig.refuse(&init);
    rig.send("late");
    assert!(rig.tl.sent(waiting).is_none() && rig.tl.queue().count() == 0);
    assert_eq!(rig.notices(Level::Error), ["omp didn't start: nope", "omp has no session open: start the chat again."]);
}

#[test]
fn an_agent_that_wont_start_keeps_the_session_it_was_continuing() {
    let mut rig = Rig::<Omp> { acp: Acp::new("/w".into(), Some("old".into()), Defaults::default()), tl: Timeline::default(), out: Writes::default() };
    rig.acp.initialize(&mut rig.tl, &mut rig.out);
    let init = rig.wrote().remove(0);
    rig.refuse(&init);
    assert_eq!(rig.acp.session(), Some("old"));
    assert_eq!(rig.acp.tui_args(), ["--resume", "old"]);
    let (msg, wrote) = rig.send("hi");
    assert!(wrote.is_empty() && rig.tl.sent(msg).is_none());
}

#[test]
fn a_signed_out_agent_keeps_the_session_it_was_continuing() {
    let (mut rig, open) = Rig::<Omp>::starting(Some("old"), Defaults::default());
    rig.refuse(&open);
    let wrote = rig.wrote();
    assert_eq!(wrote.iter().map(method).collect::<Vec<_>>(), ["session/new"]);
    rig.refuse(&wrote[0]);
    assert_eq!(rig.acp.session(), Some("old"));
    assert_eq!(rig.acp.tui_args(), ["--resume", "old"]);
}

#[test]
fn thinking_text_and_tool_calls_show_in_order_each_in_its_own_row() {
    let mut rig = Rig::<Omp>::open();
    let prompt = rig.prompted("go");
    rig.chunk("agent_thought_chunk", "Checking ");
    rig.chunk("agent_thought_chunk", "the repo.");
    rig.chunk("agent_message_chunk", "Let me look.");
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "name": "bash", "title": "ls", "kind": "execute", "status": "in_progress", "rawInput": { "command": "ls -a\necho" } }));
    rig.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed", "content": [{ "type": "content", "content": { "type": "text", "text": "README.md" } }] }));
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c2", "name": "bash", "rawInput": { "command": "false" } }));
    rig.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c2", "status": "completed", "rawOutput": { "output": "", "exit_code": 1 } }));
    rig.chunk("agent_message_chunk", "Done.");
    rig.answer(&prompt, json!({ "stopReason": "end_turn" }));
    assert_eq!(rig.texts(), [(true, "Checking the repo."), (false, "Let me look."), (false, "Done.")]);
    assert_eq!(rig.tools(), [("bash", Some("ls -a"), ToolStatus::Ok, "README.md"), ("bash", Some("false"), ToolStatus::Failed, "")]);
    assert_eq!(*rig.tl.status(), Status::Idle);
}

#[test]
fn an_edit_names_the_files_it_changes() {
    let mut rig = Rig::<Agy>::open();
    rig.prompted("go");
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "e", "name": "replace_file_content", "args": { "TargetFile": "src/a.rs", "Target": "x" } }));
    rig.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "e", "status": "completed", "content": [{ "type": "diff", "path": "/w/src/a.rs", "oldText": "x", "newText": "y" }] }));
    let card = rig.tl.items().iter().find_map(|it| if let Body::Tool(t) = &it.body { Some(t) } else { None }).expect("the card");
    assert_eq!((card.edited(), card.output.as_str()), (&["/w/src/a.rs".to_owned()][..], "--- /w/src/a.rs\n+++ /w/src/a.rs\n-x\n+y"));
}

#[test]
fn devin_names_its_tools_and_its_exit_codes_in_its_own_meta() {
    let mut rig = Rig::<Devin>::open();
    rig.prompted("go");
    let meta = |exit: i64| json!({ "cognition.ai/inferenceToolName": "exec", "terminal_exit": { "exit_code": exit, "signal": null } });
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "d", "title": "Ran command", "kind": "execute", "rawInput": { "command": "make" }, "_meta": { "cognition.ai/inferenceToolName": "exec" } }));
    rig.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "d", "status": "completed", "_meta": meta(2) }));
    assert_eq!(rig.tools(), [("exec", Some("make"), ToolStatus::Failed, "")]);
}

#[test]
fn devin_cites_files_as_links_even_when_a_tag_is_cut_by_a_chunk_or_the_turn() {
    let mut rig = Rig::<Devin>::open();
    let prompt = rig.prompted("go");
    rig.chunk("agent_message_chunk", "See <ref_file file=\"/a/b.rs\" /> and <ref_sni");
    rig.chunk("agent_message_chunk", "ppet file=\"/x.py\" lines=\"3-9\" /> then <ref_file file=\"/z");
    rig.answer(&prompt, json!({ "stopReason": "end_turn" }));
    assert_eq!(rig.texts(), [(false, "See [b.rs](</a/b.rs>) and [x.py:3-9](</x.py>) then <ref_file file=\"/z")]);
}

#[test]
fn a_permission_is_an_ask_on_its_call_and_its_choice_goes_back_by_id() {
    let mut rig = Rig::<Devin>::open();
    rig.prompted("go");
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "d", "kind": "execute", "rawInput": { "command": "rm x" }, "_meta": { "cognition.ai/inferenceToolName": "exec" } }));
    // Devin names the call only by its id.
    rig.permission(json!({ "toolCallId": "d" }));
    let (id, ask) = rig.ask().expect("an ask");
    let Ask::Permission { tool, title, call, choices, .. } = ask else { panic!("{ask:?}") };
    assert_eq!((tool.as_str(), title.as_str(), call.is_some()), ("exec", "rm x", true));
    assert_eq!(choices.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["Allow", "Always allow", "Reject"]);
    rig.acp.answer(id, &Answer::Pick(3), &mut rig.tl, &mut rig.out);
    assert!(rig.wrote().is_empty(), "a choice it didn't offer leaves it open");
    rig.acp.answer(id, &Answer::Pick(1), &mut rig.tl, &mut rig.out);
    assert_eq!(rig.wrote(), [json!({ "jsonrpc": "2.0", "id": 7, "result": { "outcome": { "outcome": "selected", "optionId": "always" } } })]);
    assert!(rig.ask().is_none());
}

#[test]
fn a_no_with_a_reason_rejects_and_sends_the_reason_after_the_turn() {
    let mut rig = Rig::<Agy>::open();
    let prompt = rig.prompted("go");
    rig.permission(json!({ "toolCallId": "c", "name": "run_command", "rawInput": { "CommandLine": "rm -rf /" } }));
    let (id, _) = rig.ask().expect("an ask");
    rig.acp.answer(id, &Answer::Text("not that".into()), &mut rig.tl, &mut rig.out);
    assert_eq!(rig.wrote()[0]["result"]["outcome"]["optionId"], "no");
    assert_eq!(rig.tl.queue().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["not that"]);
    rig.answer(&prompt, json!({ "stopReason": "end_turn" }));
    assert_eq!(rig.wrote()[0]["params"]["prompt"][0]["text"], "not that");
}

#[test]
fn a_stop_cancels_the_prompt_and_every_ask_it_left_open() {
    let mut rig = Rig::<Omp>::open();
    let prompt = rig.prompted("go");
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "name": "bash", "status": "in_progress" }));
    rig.permission(json!({ "toolCallId": "c" }));
    let (waiting, _) = rig.send("next");
    rig.acp.stop(&mut rig.tl, &mut rig.out);
    let wrote = rig.wrote();
    assert_eq!(wrote[0], json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": SESSION } }));
    assert_eq!(wrote[1]["result"]["outcome"]["outcome"], "cancelled");
    assert!(rig.ask().is_none() && rig.tl.sent(waiting).is_none());
    assert!(rig.acp.stopping());
    rig.answer(&prompt, json!({ "stopReason": "cancelled" }));
    assert!(!rig.acp.stopping());
    assert_eq!(rig.tools()[0].2, ToolStatus::Stopped);
}

#[test]
fn a_prompt_that_fails_says_why_and_the_next_message_goes() {
    let mut rig = Rig::<Omp>::open();
    let prompt = rig.prompted("one");
    rig.send("two");
    rig.refuse(&prompt);
    assert_eq!(rig.notices(Level::Error), ["omp: nope"]);
    assert_eq!(rig.wrote()[0]["params"]["prompt"][0]["text"], "two");
}

#[test]
fn a_turn_cut_short_says_so() {
    let mut rig = Rig::<Omp>::open();
    let prompt = rig.prompted("one");
    rig.answer(&prompt, json!({ "stopReason": "max_tokens" }));
    assert_eq!(rig.notices(Level::Warning), ["omp stopped: the reply reached its length limit."]);
}

#[test]
fn a_setting_goes_by_the_agents_own_option_and_shows_once_taken() {
    let mut rig = Rig::<Omp>::open();
    let state = rig.tl.state();
    assert_eq!((state.model.as_deref(), state.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>()), (Some("fast"), vec!["fast", "slow"]));
    rig.acp.set(Setting::Model, "slow".into(), &mut rig.tl, &mut rig.out);
    let wrote = rig.wrote();
    assert_eq!((method(&wrote[0]), &wrote[0]["params"]), ("session/set_config_option", &json!({ "sessionId": SESSION, "configId": "m", "value": "slow" })));
    assert_eq!(rig.tl.state().model.as_deref(), Some("fast"));
    rig.answer(&wrote[0], json!({}));
    assert_eq!(rig.tl.state().model.as_deref(), Some("slow"));
    // No mode option: the older session/set_mode.
    rig.acp.set(Setting::Mode, "plan".into(), &mut rig.tl, &mut rig.out);
    let wrote = rig.wrote();
    assert_eq!((method(&wrote[0]), wrote[0]["params"]["modeId"].as_str()), ("session/set_mode", Some("plan")));
    rig.refuse(&wrote[0]);
    assert_eq!((rig.tl.state().mode.as_deref(), rig.notices(Level::Warning)), (Some("default"), vec!["omp didn't change the setting: nope"]));
    rig.update(json!({ "sessionUpdate": "current_mode_update", "currentModeId": "plan" }));
    assert_eq!(rig.tl.state().mode.as_deref(), Some("plan"));
}

#[test]
fn antigravity_takes_the_persons_own_model_and_mode_in_a_new_session_only() {
    let defaults = || Defaults { model: Some("Slow".into()), mode: Some("plan".into()) };
    let answer = json!({ "sessionId": SESSION, "models": { "currentModelId": "fast", "availableModels": [{ "modelId": "fast" }, { "modelId": "slow", "name": "Slow" }] },
        "modes": { "currentModeId": "default", "availableModes": [{ "id": "default" }, { "id": "plan" }] } });
    let (mut rig, open) = Rig::<Agy>::starting(None, defaults());
    rig.answer(&open, answer.clone());
    let wrote = rig.wrote();
    assert_eq!(wrote.iter().map(|w| (method(w), w["params"]["modelId"].as_str().or(w["params"]["modeId"].as_str()))).collect::<Vec<_>>(), [("session/set_model", Some("slow")), ("session/set_mode", Some("plan"))]);
    let (mut rig, open) = Rig::<Agy>::starting(Some(SESSION), defaults());
    rig.answer(&open, answer.clone());
    assert!(rig.wrote().is_empty(), "a loaded session keeps its own");
    let (mut rig, open) = Rig::<Agy>::starting(None, Defaults { model: Some("fast".into()), mode: None });
    rig.answer(&open, answer);
    assert!(rig.wrote().is_empty(), "already the person's own");
}

#[test]
fn a_request_the_chat_cant_answer_is_refused_at_once() {
    let mut rig = Rig::<Agy>::open();
    rig.line(json!({ "jsonrpc": "2.0", "id": "r", "method": "fs/read_text_file", "params": { "path": "/x" } }));
    assert_eq!(rig.wrote(), [json!({ "jsonrpc": "2.0", "id": "r", "error": { "code": -32601, "message": "The chat can't answer this request." } })]);
    assert!(rig.notices(Level::Warning)[0].contains("fs/read_text_file"));
}

#[test]
fn usage_and_the_title_show_in_the_header() {
    let mut rig = Rig::<Omp>::open();
    rig.update(json!({ "sessionUpdate": "usage_update", "used": 1800, "size": 200000, "cost": { "amount": 0.25, "currency": "USD" } }));
    rig.update(json!({ "sessionUpdate": "session_info_update", "updatedAt": "2026-12-19T15:04:40.847Z" }));
    rig.update(json!({ "sessionUpdate": "session_info_update", "title": "Fix the build" }));
    rig.update(json!({ "sessionUpdate": "session_info_update", "title": "" }));
    let s = rig.tl.state();
    assert_eq!((s.usage.context_tokens, s.usage.context_window, s.usage.cost, s.title.as_deref()), (Some(1800), Some(200000), Some(0.25), Some("Fix the build")));
}

#[test]
fn a_message_behind_the_first_prompt_shows_queued() {
    let (mut rig, open) = Rig::<Omp>::starting(None, Defaults::default());
    rig.send("one");
    let (two, _) = rig.send("two");
    assert_eq!(rig.tl.queue().count(), 0, "nothing runs yet");
    rig.answer(&open, json!({ "sessionId": SESSION }));
    assert_eq!(rig.tl.queue().map(|m| m.id).collect::<Vec<_>>(), [two]);
}

#[test]
fn a_turn_ends_with_its_asks_and_its_tool_ids() {
    let mut rig = Rig::<Omp>::open();
    let prompt = rig.prompted("one");
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "name": "bash", "rawInput": { "command": "ls" } }));
    rig.permission(json!({ "toolCallId": "c" }));
    rig.answer(&prompt, json!({ "stopReason": "end_turn" }));
    assert!(rig.ask().is_none(), "the agent no longer waits");
    let prompt = rig.prompted("two");
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "name": "bash", "rawInput": { "command": "pwd" } }));
    rig.answer(&prompt, json!({ "stopReason": "end_turn" }));
    assert_eq!(rig.tools().iter().map(|t| t.1).collect::<Vec<_>>(), [Some("ls"), Some("pwd")], "the next turn's call is its own");
}

#[test]
fn a_turn_the_agent_cancels_itself_ends_stopped_and_a_stopped_prompts_error_says_nothing() {
    let mut rig = Rig::<Omp>::open();
    let prompt = rig.prompted("one");
    rig.answer(&prompt, json!({ "stopReason": "cancelled" }));
    assert_eq!(rig.notices(Level::Info), ["Stopped."]);
    let prompt = rig.prompted("two");
    rig.acp.stop(&mut rig.tl, &mut rig.out);
    rig.refuse(&prompt);
    assert!(rig.notices(Level::Error).is_empty());
}

#[test]
fn a_dismissed_permission_takes_its_first_no() {
    let mut rig = Rig::<Agy>::open();
    rig.prompted("go");
    let options = json!([
        { "optionId": "yes", "name": "Allow", "kind": "allow_once" },
        { "optionId": "no-once", "name": "Reject", "kind": "reject_once" },
        { "optionId": "no-ever", "name": "Never", "kind": "reject_always" },
    ]);
    rig.line(json!({ "jsonrpc": "2.0", "id": 8, "method": "session/request_permission", "params": { "sessionId": SESSION, "toolCall": { "toolCallId": "c" }, "options": options } }));
    let (id, _) = rig.ask().expect("an ask");
    rig.acp.answer(id, &Answer::Dismiss, &mut rig.tl, &mut rig.out);
    assert_eq!(rig.wrote()[0]["result"]["outcome"]["optionId"], "no-once");
}

#[test]
fn a_permission_for_another_session_is_cancelled_unasked() {
    let mut rig = Rig::<Agy>::open();
    rig.line(json!({ "jsonrpc": "2.0", "id": 9, "method": "session/request_permission", "params": { "sessionId": "other", "toolCall": { "toolCallId": "c" }, "options": [] } }));
    assert_eq!(rig.wrote()[0]["result"]["outcome"]["outcome"], "cancelled");
    assert!(rig.ask().is_none());
}

#[test]
fn a_setting_answered_with_every_option_shows_them_as_they_are() {
    let mut rig = Rig::<Omp>::open();
    rig.acp.set(Setting::Model, "slow".into(), &mut rig.tl, &mut rig.out);
    let wrote = rig.wrote();
    rig.answer(&wrote[0], json!({ "configOptions": [{ "id": "m", "category": "model", "currentValue": "slow", "options": [{ "value": "slow", "name": "Slow" }] }] }));
    let s = rig.tl.state();
    assert_eq!((s.model.as_deref(), s.models.iter().map(|m| m.name.as_deref()).collect::<Vec<_>>()), (Some("slow"), vec![Some("Slow")]));
}

#[test]
fn a_call_without_a_command_is_titled_by_its_file_or_query_and_a_write_edits_its_file() {
    let mut rig = Rig::<Agy>::open();
    rig.prompted("go");
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "r", "name": "view_file", "args": { "AbsolutePath": "/w/a.rs" } }));
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "g", "name": "grep_search", "args": { "Query": "fn main" } }));
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "w", "name": "write_to_file", "args": { "TargetFile": "b.rs" }, "status": "completed" }));
    rig.update(json!({ "sessionUpdate": "tool_call", "toolCallId": "d", "name": "dispatch_agent", "args": { "Path": "c.rs" }, "status": "completed" }));
    assert_eq!(rig.tools().iter().map(|t| t.1).collect::<Vec<_>>(), [Some("/w/a.rs"), Some("fn main"), Some("b.rs"), Some("c.rs")]);
    let edited: Vec<&[String]> = rig.tl.items().iter().filter_map(|it| if let Body::Tool(t) = &it.body { Some(t.edited()) } else { None }).collect();
    assert_eq!((edited[2], edited[3]), (&["/w/b.rs".to_owned()][..], &[][..]), "a name edits by its words, not inside one");
}

#[test]
fn a_permission_that_crosses_a_stop_is_cancelled_unasked() {
    let mut rig = Rig::<Omp>::open();
    rig.prompted("go");
    rig.acp.stop(&mut rig.tl, &mut rig.out);
    rig.wrote();
    rig.permission(json!({ "toolCallId": "c" }));
    assert_eq!(rig.wrote()[0]["result"]["outcome"]["outcome"], "cancelled");
    assert!(rig.ask().is_none());
}

#[test]
fn a_load_answered_with_null_opens_and_one_unreadable_starts_anew() {
    let (mut rig, open) = Rig::<Omp>::starting(Some("old"), Defaults::default());
    rig.send("hi");
    rig.answer(&open, Value::Null);
    assert_eq!(rig.wrote()[0]["params"]["sessionId"], "old");
    let (mut rig, open) = Rig::<Omp>::starting(Some("old"), Defaults::default());
    rig.answer(&open, json!("garbled"));
    assert_eq!(method(&rig.wrote()[0]), "session/new");
}

#[test]
fn a_mode_goes_by_set_mode_wherever_the_agent_offers_it() {
    let (mut rig, open) = Rig::<Omp>::starting(None, Defaults::default());
    let real: Value = serde_json::from_str(include_str!("fixtures/acp/omp-session-new.json")).expect("JSON");
    rig.answer(&open, real["result"].clone());
    rig.acp.set(Setting::Mode, "plan".into(), &mut rig.tl, &mut rig.out);
    let wrote = rig.wrote();
    assert_eq!((method(&wrote[0]), wrote[0]["params"]["modeId"].as_str()), ("session/set_mode", Some("plan")));
    rig.answer(&wrote[0], json!({}));
    assert_eq!(rig.tl.state().mode.as_deref(), Some("plan"));
}

#[test]
fn a_ref_tag_cut_before_thinking_shows_in_its_own_turn() {
    let mut rig = Rig::<Devin>::open();
    let prompt = rig.prompted("one");
    rig.chunk("agent_message_chunk", "<ref_f");
    rig.chunk("agent_thought_chunk", "hmm");
    rig.answer(&prompt, json!({ "stopReason": "end_turn" }));
    let prompt = rig.prompted("two");
    rig.chunk("agent_message_chunk", "hello");
    rig.answer(&prompt, json!({ "stopReason": "end_turn" }));
    assert_eq!(rig.texts(), [(false, "<ref_f"), (true, "hmm"), (false, "hello")]);
}

#[test]
fn the_first_prompt_waits_for_antigravitys_defaults() {
    let (mut rig, open) = Rig::<Agy>::starting(None, Defaults { model: Some("slow".into()), mode: Some("plan".into()) });
    rig.send("hi");
    rig.answer(&open, json!({ "sessionId": SESSION, "models": { "currentModelId": "fast", "availableModels": [{ "modelId": "fast" }, { "modelId": "slow" }] },
        "modes": { "currentModeId": "default", "availableModes": [{ "id": "default" }, { "id": "plan" }] } }));
    let wrote = rig.wrote();
    assert_eq!(wrote.iter().map(method).collect::<Vec<_>>(), ["session/set_model", "session/set_mode"]);
    rig.answer(&wrote[0], json!({}));
    assert!(rig.wrote().is_empty());
    rig.refuse(&wrote[1]);
    assert_eq!(rig.wrote().iter().map(method).collect::<Vec<_>>(), ["session/prompt"]);
}

#[test]
fn a_loads_replay_shows_where_the_session_stands() {
    let (mut rig, open) = Rig::<Omp>::starting(Some("old"), Defaults::default());
    rig.line(json!({ "method": "session/update", "params": { "sessionId": "old", "update": { "sessionUpdate": "usage_update", "used": 4200, "size": 100000 } } }));
    rig.line(json!({ "method": "session/update", "params": { "sessionId": "old", "update": { "sessionUpdate": "session_info_update", "title": "Old" } } }));
    rig.answer(&open, json!({}));
    assert_eq!((rig.tl.state().usage.context_tokens, rig.tl.state().title.as_deref()), (Some(4200), Some("Old")));
}

#[test]
fn its_commands_are_the_ones_it_says_are_available() {
    let mut rig = Rig::<Omp>::open();
    rig.line(json!({ "method": "session/update", "params": { "sessionId": SESSION, "update": { "sessionUpdate": "available_commands_update",
        "availableCommands": [{ "name": "plan", "description": "Plan first", "input": null }] } } }));
    let c: Vec<_> = rig.tl.state().commands.iter().map(|c| (c.name.as_str(), c.description.as_deref())).collect();
    assert_eq!(c, [("plan", Some("Plan first"))]);
}
