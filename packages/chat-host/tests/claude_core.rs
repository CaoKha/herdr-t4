use serde_json::{Value, json};
use t4_chat_host::adapter::{Adapter, Answer, How, Picked, Setting, Writes};
use t4_chat_host::claude::Claude;
use t4_chat_host::timeline::{Ask, Body, Call, ItemId, Level, Timeline, ToolStatus};

/// Claude's adapter with the timeline it changes and the lines it writes.
struct Rig {
    claude: Claude,
    tl: Timeline,
    out: Writes,
}

impl Rig {
    fn new() -> Self {
        Self { claude: Claude::new(None), tl: Timeline::default(), out: Writes::default() }
    }

    fn busy() -> Self {
        let mut rig = Self::new();
        rig.state("running");
        rig
    }

    fn rec(&mut self, v: Value) {
        self.claude.on_line(&v.to_string(), &mut self.tl, &mut self.out).expect("a record Claude writes");
    }

    /// What was written since the last time.
    fn wrote(&mut self) -> Vec<Value> {
        self.out.take().iter().map(|l| serde_json::from_str(l).expect("JSON")).collect()
    }

    fn state(&mut self, s: &str) {
        self.rec(json!({ "type": "system", "subtype": "session_state_changed", "state": s }));
    }

    /// The message's item, and the record that sent it.
    fn send(&mut self, text: &str, how: How, from: Option<&str>) -> (ItemId, Value) {
        let id = self.claude.send(text.into(), how, from.map(Into::into), &mut self.tl, &mut self.out);
        (id, self.wrote().remove(0))
    }

    fn echo(&mut self, sent: &Value) {
        self.rec(json!({ "type": "user", "isReplay": true, "uuid": sent["uuid"], "message": { "content": "markup" } }));
    }

    fn respond(&mut self, request: &Value, response: Value) {
        self.rec(json!({ "type": "control_response", "response": { "subtype": "success", "request_id": request["request_id"], "response": response } }));
    }

    fn refuse(&mut self, request: &Value) {
        self.rec(json!({ "type": "control_response", "response": { "subtype": "error", "request_id": request["request_id"], "error": "not allowed" } }));
    }

    fn stop(&mut self) -> Vec<Value> {
        self.claude.stop(&mut self.tl, &mut self.out);
        self.wrote()
    }

    fn can_use(&mut self, tool: &str, input: Value, more: Value) -> ItemId {
        let mut req = json!({ "subtype": "can_use_tool", "tool_name": tool, "input": input, "tool_use_id": "t1" });
        req.as_object_mut().expect("an object").extend(more.as_object().cloned().unwrap_or_default());
        self.rec(json!({ "type": "control_request", "request_id": "r1", "request": req }));
        self.tl.items().last().filter(|it| matches!(it.body, Body::Ask(_))).expect("an ask").id
    }

    fn answer(&mut self, id: ItemId, answer: Answer) -> Vec<Value> {
        self.claude.answer(id, &answer, &mut self.tl, &mut self.out);
        self.wrote()
    }

    fn users(&self) -> Vec<(&str, Option<&str>)> {
        self.tl.items().iter().filter_map(|it| if let Body::User { text, from } = &it.body { Some((text.as_str(), from.as_deref())) } else { None }).collect()
    }

    fn queue(&self) -> Vec<&str> {
        self.tl.queue().map(|m| m.text.as_str()).collect()
    }

    fn notices(&self, level: Level) -> Vec<&str> {
        self.tl.items().iter().filter_map(|it| if let Body::Notice { level: l, text, .. } = &it.body { (*l == level).then_some(text.as_str()) } else { None }).collect()
    }

    fn texts(&self) -> Vec<&str> {
        self.tl.items().iter().filter_map(|it| if let Body::Text { text, .. } = &it.body { Some(text.as_str()) } else { None }).collect()
    }
}

fn choices(ask: &Ask) -> Vec<&str> {
    match ask {
        Ask::Permission { choices, .. } => choices.iter().map(|c| c.label.as_str()).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_message_while_working_waits_after_it_or_steers_into_it() {
    let mut rig = Rig::busy();
    let (_, after) = rig.send("after", How::Send, None);
    let (_, now) = rig.send("now", How::Steer, Some("orchestrator"));
    assert_eq!((after["priority"].as_str(), now["priority"].as_str()), (Some("later"), Some("next")));
    assert_eq!(rig.queue(), ["after", "now"]);
    rig.echo(&now);
    assert_eq!((rig.users(), rig.queue()), (vec![("now", Some("orchestrator"))], vec!["after"]));
    rig.echo(&after);
    rig.echo(&after);
    assert_eq!((rig.users().len(), rig.queue().len()), (2, 0), "an echo that isn't one of ours (a local command's output) isn't the person's");
}

#[test]
fn a_message_while_idle_starts_a_turn_and_waits_for_nothing() {
    let mut rig = Rig::new();
    let (_, sent) = rig.send("hi", How::Send, None);
    assert_eq!((sent["priority"].as_str(), rig.queue().len()), (Some("next"), 0));
}

#[test]
fn a_cancel_takes_a_queued_message_back_unless_it_already_started() {
    for (cancelled, left) in [(true, 0), (false, 1)] {
        let mut rig = Rig::busy();
        let (id, sent) = rig.send("after", How::Send, None);
        rig.claude.cancel(id, &mut rig.tl, &mut rig.out);
        let req = rig.wrote().remove(0);
        assert_eq!(req["request"], json!({ "subtype": "cancel_async_message", "message_uuid": sent["uuid"] }));
        rig.respond(&req, json!({ "cancelled": cancelled }));
        assert_eq!(rig.queue().len(), left);
    }
}

#[test]
fn stop_interrupts_drops_what_waits_and_the_run_ends_stopped_even_after_claudes_error_result() {
    let mut rig = Rig::busy();
    let (_, sent) = rig.send("after", How::Send, None);
    let req = rig.stop().remove(0);
    assert_eq!(req["request"], json!({ "subtype": "interrupt", "cancel_queued": true }));
    rig.rec(json!({ "type": "command_lifecycle", "command_uuid": sent["uuid"], "state": "cancelled" }));
    assert!(rig.queue().is_empty());
    rig.rec(json!({ "type": "result", "subtype": "error_during_execution", "is_error": true, "errors": ["[ede_diagnostic] x"] }));
    rig.state("idle");
    assert_eq!((rig.tl.busy(), rig.notices(Level::Error).len(), rig.notices(Level::Info)), (false, 0, vec!["Stopped."]));
    assert!(rig.stop().is_empty(), "nothing to stop while idle");
}

#[test]
fn stop_before_claude_says_its_running_still_stops_the_message_just_sent() {
    let mut rig = Rig::new();
    rig.send("hi", How::Send, None);
    assert_eq!(rig.stop()[0]["request"]["subtype"], "interrupt");
    assert!(rig.claude.stopping(), "a stop under way, though nothing runs yet");
    rig.state("running");
    rig.state("idle");
    assert_eq!(rig.notices(Level::Info), ["Stopped."]);

    let mut rig = Rig::new();
    let (_, sent) = rig.send("hi", How::Send, None);
    let req = rig.stop().remove(0);
    rig.rec(json!({ "type": "command_lifecycle", "command_uuid": sent["uuid"], "state": "cancelled" }));
    rig.respond(&req, json!({}));
    assert!(!rig.claude.stopping() && rig.stop().is_empty(), "the message was cancelled: nothing is left to stop");
    rig.state("running");
    rig.state("idle");
    assert!(rig.notices(Level::Info).is_empty(), "an interrupt that found nothing running doesn't stop the next run");
}

#[test]
fn a_refused_stop_lets_the_run_end_as_it_would_have() {
    let mut rig = Rig::busy();
    let req = rig.stop().remove(0);
    rig.refuse(&req);
    assert!(!rig.claude.stopping());
    rig.state("idle");
    assert_eq!((rig.notices(Level::Info).len(), rig.notices(Level::Warning).len()), (0, 1));
}

#[test]
fn each_runs_error_is_said_once_and_a_run_after_it_starts_clean() {
    let mut rig = Rig::busy();
    rig.rec(json!({ "type": "assistant", "error": "authentication_failed", "message": { "id": "m1", "content": [{ "type": "text", "text": "API Error: 401" }] } }));
    assert!(rig.texts().is_empty(), "the error message isn't shown as the agent's text: the result says it");
    let (_, later) = rig.send("later", How::Send, None);
    rig.rec(json!({ "type": "result", "subtype": "success", "is_error": true, "result": "API Error: 401" }));
    // The queued message runs on, without going idle between.
    rig.echo(&later);
    rig.rec(json!({ "type": "result", "subtype": "success", "is_error": false }));
    rig.state("idle");
    rig.rec(json!({ "type": "result", "is_error": true, "result": "late" }));
    rig.state("idle");
    assert_eq!((rig.notices(Level::Error), rig.notices(Level::Info).len(), rig.tl.busy()), (vec!["API Error: 401"], 0, false));
}

#[test]
fn a_failed_compaction_keeps_its_notice_and_the_next_compaction_starts_a_new_one() {
    let mut rig = Rig::busy();
    let compacting = json!({ "type": "system", "subtype": "status", "status": "compacting" });
    let failed = json!({ "type": "system", "subtype": "status", "status": null, "compact_result": "failed", "compact_error": "too long" });

    rig.rec(compacting.clone());
    let first = rig.tl.items().last().expect("the Compacting notice").id;
    rig.rec(failed);
    assert_eq!(rig.tl.items().len(), 1, "the result replaces the Compacting notice in place");
    assert_eq!(rig.tl.items()[0].id, first);
    assert_eq!(rig.notices(Level::Error), ["Compacting failed: too long"]);
    assert!(rig.notices(Level::Info).is_empty());

    let (_, sent) = rig.send("carry on", How::Send, None);
    rig.echo(&sent);
    rig.rec(compacting);
    assert_eq!(rig.tl.items().len(), 3);
    assert_eq!(rig.tl.items()[0].id, first, "the old failure stays where it happened");
    assert_eq!(rig.notices(Level::Error), ["Compacting failed: too long"]);
    assert!(matches!(&rig.tl.items()[1].body, Body::User { text, .. } if text == "carry on"));
    assert_eq!(rig.notices(Level::Info), ["Compacting the conversation…"]);
}

#[test]
fn a_successful_compaction_changes_its_notice_in_place() {
    let mut rig = Rig::busy();
    rig.rec(json!({ "type": "system", "subtype": "status", "status": "compacting" }));
    let id = rig.tl.items().last().expect("the Compacting notice").id;
    rig.rec(json!({ "type": "system", "subtype": "compact_boundary" }));
    assert_eq!(rig.tl.items().len(), 1);
    assert_eq!(rig.tl.items()[0].id, id);
    assert_eq!(rig.notices(Level::Info), ["Compacted the conversation."]);
}

#[test]
fn settings_change_once_claude_says_yes() {
    let mut rig = Rig::new();
    rig.claude.set(Setting::Model, "opus".into(), &mut rig.tl, &mut rig.out);
    let req = rig.wrote().remove(0);
    assert_eq!(req["request"], json!({ "subtype": "set_model", "model": "opus" }));
    rig.respond(&req, json!({}));
    assert_eq!(rig.tl.state().model.as_deref(), Some("opus"));
    rig.claude.set(Setting::Mode, "plan".into(), &mut rig.tl, &mut rig.out);
    let req = rig.wrote().remove(0);
    assert_eq!(req["request"], json!({ "subtype": "set_permission_mode", "mode": "plan" }));
    rig.refuse(&req);
    assert_eq!((rig.tl.state().mode.as_deref(), rig.notices(Level::Warning).len()), (None, 1), "a refusal is said, the mode stays");
    rig.claude.set(Setting::Mode, "yolo".into(), &mut rig.tl, &mut rig.out);
    assert_eq!((rig.wrote().len(), rig.notices(Level::Warning).len()), (0, 2), "a mode Claude doesn't have isn't asked for");
    rig.claude.set(Setting::Mode, "auto".into(), &mut rig.tl, &mut rig.out);
    assert_eq!(rig.wrote().remove(0)["request"], json!({ "subtype": "set_permission_mode", "mode": "auto" }), "Claude's auto mode is offered");
}

#[test]
fn the_model_is_named_as_the_list_names_it() {
    let mut rig = Rig::new();
    rig.claude.initialize(&mut rig.tl, &mut rig.out);
    let init = rig.wrote().remove(0);
    let model = |value: &str, resolved: &str| json!({ "value": value, "resolvedModel": resolved });
    rig.respond(&init, json!({ "models": [model("default", "claude-opus"), model("opus", "claude-opus"), model("haiku", "claude-haiku")] }));
    let init = |rig: &mut Rig, model: &str| rig.rec(json!({ "type": "system", "subtype": "init", "model": model }));
    init(&mut rig, "claude-opus");
    assert_eq!(rig.tl.state().model.as_deref(), Some("default"), "the list's first value for it");
    rig.claude.set(Setting::Model, "opus".into(), &mut rig.tl, &mut rig.out);
    let req = rig.wrote().remove(0);
    rig.respond(&req, json!({}));
    init(&mut rig, "claude-opus");
    assert_eq!(rig.tl.state().model.as_deref(), Some("opus"), "the person's pick stays while it's the model that runs");
    init(&mut rig, "claude-haiku");
    assert_eq!(rig.tl.state().model.as_deref(), Some("haiku"), "a model changed another way (/model) shows");
    init(&mut rig, "claude-new");
    assert_eq!(rig.tl.state().model.as_deref(), Some("claude-new"), "one the list lacks shows by its id");
}

#[test]
fn a_request_the_chat_cant_answer_is_refused_not_left_hanging() {
    let mut rig = Rig::busy();
    for (request_id, request) in [
        ("r1", json!({ "subtype": "hook_callback" })),
        ("r2", json!({ "subtype": "can_use_tool" })),
        ("r3", json!({ "subtype": "can_use_tool", "tool_name": "AskUserQuestion", "input": { "questions": [{ "header": "no text" }] } })),
        ("r4", json!({ "subtype": "can_use_tool", "tool_name": "AskUserQuestion", "input": [[]] })),
    ] {
        rig.rec(json!({ "type": "control_request", "request_id": request_id, "request": request }));
        let refusal = rig.wrote().remove(0);
        assert_eq!((refusal["response"]["subtype"].as_str(), refusal["response"]["request_id"].as_str()), (Some("error"), Some(request_id)));
    }
    assert!(rig.tl.items().is_empty(), "nothing shows empty");
}

#[test]
fn a_permission_shows_what_the_tool_would_get_and_names_its_card() {
    let mut rig = Rig::busy();
    let start = json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "tool_use", "id": "t1", "name": "Bash" } });
    rig.rec(json!({ "type": "stream_event", "api_message_id": "m1", "event": start }));
    let card = rig.tl.items()[0].id;
    let id = rig.can_use("Bash", json!({ "command": "rm -rf ~/projects", "description": "List the files" }), json!({}));
    let Some(Ask::Permission { call, input, title, .. }) = rig.tl.ask(id) else { panic!("a permission") };
    assert_eq!((*call, input["command"].as_str(), title.as_str()), (Some(card), Some("rm -rf ~/projects"), "List the files"));
}

#[test]
fn only_an_answer_the_ask_offered_answers_it() {
    let mut rig = Rig::busy();
    let id = rig.can_use("Bash", json!({ "command": "rm -rf /" }), json!({}));
    for wrong in [Answer::Answers(vec![]), Answer::Pick(3)] {
        let shown = format!("{wrong:?}");
        assert!(rig.answer(id, wrong).is_empty() && rig.tl.ask(id).is_some(), "{shown} leaves it open");
    }
    assert_eq!(rig.answer(id, Answer::Pick(1))[0]["response"]["response"]["behavior"], "deny");
    assert!(rig.tl.ask(id).is_none());

    let questions = json!({ "questions": [
        { "question": "Which?", "options": [{ "label": "A" }, { "label": "B" }] },
        { "question": "And?", "multiSelect": true, "options": [{ "label": "C" }, { "label": "D" }] },
    ] });
    let mut rig = Rig::busy();
    let id = rig.can_use("AskUserQuestion", questions, json!({}));
    let p = |options: &[usize], other: Option<&str>| Picked { options: options.to_vec(), other: other.map(Into::into) };
    for (wrong, why) in [
        (Answer::Pick(0), "a question isn't answered by a pick"),
        (Answer::Text("A".into()), "nor by text"),
        (Answer::Answers(vec![p(&[0], None)]), "one answer for two questions"),
        (Answer::Answers(vec![p(&[2], None), p(&[0], None)]), "an option it doesn't have"),
        (Answer::Answers(vec![p(&[0, 1], None), p(&[0], None)]), "two picks where one is asked for"),
        (Answer::Answers(vec![p(&[0], Some("and B")), p(&[0], None)]), "a pick and typed text where one is asked for"),
        (Answer::Answers(vec![p(&[0], None), p(&[1, 1], None)]), "the same option twice"),
        (Answer::Answers(vec![p(&[], Some("  ")), p(&[0], None)]), "blank text"),
        (Answer::Answers(vec![p(&[0], None), p(&[], None)]), "no answer"),
    ] {
        assert!(rig.answer(id, wrong).is_empty(), "{why}");
    }
    let step = rig.answer(id, Answer::Answers(vec![p(&[], Some("E")), p(&[1, 0], Some("and F"))]));
    let input = &step[0]["response"]["response"]["updatedInput"];
    assert_eq!(input["answers"], json!({ "Which?": "E", "And?": "D, C, and F" }));
    assert_eq!(input["questions"][0]["question"], "Which?", "the input goes back whole");
}

#[test]
fn always_allow_keeps_rules_or_folders_unless_claude_says_it_cant() {
    let rules = json!({ "type": "addRules", "rules": [{ "toolName": "Bash" }], "behavior": "allow", "destination": "localSettings" });
    let folder = json!({ "type": "addDirectories", "directories": ["/tmp/x"], "destination": "session" });
    for (more, offered) in [
        (json!({ "permission_suggestions": [rules] }), vec!["Allow", "Always allow", "Deny"]),
        (json!({ "permission_suggestions": [folder.clone()] }), vec!["Allow", "Always allow", "Deny"]),
        (json!({ "permission_suggestions": [folder.clone()], "suppress_always_allow_rule": true }), vec!["Allow", "Deny"]),
    ] {
        let mut rig = Rig::busy();
        let id = rig.can_use("Read", json!({ "file_path": "/tmp/x/a" }), more);
        assert_eq!(choices(rig.tl.ask(id).expect("open")), offered);
    }
    let mut rig = Rig::busy();
    let id = rig.can_use("Read", json!({}), json!({ "permission_suggestions": [folder] }));
    assert_eq!(rig.answer(id, Answer::Pick(1))[0]["response"]["response"]["updatedPermissions"][0]["type"], "addDirectories");
}

#[test]
fn starting_on_a_plan_leaves_plan_mode_and_keeping_planning_says_so() {
    for (pick, mode) in [(0, Some("default")), (1, Some("acceptEdits")), (2, None)] {
        let mut rig = Rig::busy();
        let id = rig.can_use("ExitPlanMode", json!({ "plan": "1. do it" }), json!({}));
        assert_eq!(choices(rig.tl.ask(id).expect("open")), ["Start", "Start, accept edits", "Keep planning"]);
        let r = rig.answer(id, Answer::Pick(pick)).remove(0)["response"]["response"].take();
        match mode {
            Some(mode) => assert_eq!(r["updatedPermissions"], json!([{ "type": "setMode", "mode": mode, "destination": "session" }])),
            None => assert_eq!((r["behavior"].as_str(), r["message"].as_str().is_some_and(|m| m.starts_with("Keep planning"))), (Some("deny"), true)),
        }
    }
}

#[test]
fn a_no_can_say_why_and_a_dismissed_question_is_a_no() {
    let mut rig = Rig::busy();
    let id = rig.can_use("Bash", json!({ "command": "npm i" }), json!({}));
    assert!(rig.answer(id, Answer::Text("  ".into())).is_empty(), "a blank reason says nothing");
    assert_eq!(rig.answer(id, Answer::Text("use pnpm".into()))[0]["response"]["response"]["message"], "use pnpm");
    let id = rig.can_use("ExitPlanMode", json!({}), json!({}));
    assert_eq!(rig.answer(id, Answer::Text("add a README".into()))[0]["response"]["response"]["message"], "Keep planning: add a README");
    let id = rig.can_use("AskUserQuestion", json!({ "questions": [] }), json!({}));
    assert_eq!(rig.answer(id, Answer::Dismiss)[0]["response"]["response"]["behavior"], "deny");
}

#[test]
fn an_ask_claude_withdraws_closes() {
    let mut rig = Rig::busy();
    let id = rig.can_use("Bash", json!({ "command": "ls" }), json!({}));
    rig.rec(json!({ "type": "control_cancel_request", "request_id": "r1" }));
    assert!(rig.tl.ask(id).is_none());
    assert!(rig.answer(id, Answer::Pick(0)).is_empty(), "a late answer writes nothing");
}

#[test]
fn a_final_copy_lands_on_the_block_it_finishes_even_when_one_has_none() {
    let mut rig = Rig::busy();
    let stream = |ev: Value| json!({ "type": "stream_event", "api_message_id": "m1", "event": ev });
    for (index, kind) in [(0, "thinking"), (1, "text")] {
        rig.rec(stream(json!({ "type": "content_block_start", "index": index, "content_block": { "type": kind } })));
    }
    rig.rec(stream(json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "text_delta", "text": "Hel" } })));
    // The thinking block's own record never came.
    rig.rec(json!({ "type": "assistant", "message": { "id": "m1", "content": [{ "type": "text", "text": "Hello" }] } }));
    assert_eq!(rig.texts(), ["Hello"]);
    rig.rec(json!({ "type": "assistant", "parent_tool_use_id": "t9", "message": { "id": "m2", "content": [{ "type": "text", "text": "a sub-agent's" }] } }));
    assert_eq!(rig.texts(), ["Hello", "a sub-agent's"], "a block that never streamed still shows");
}

#[test]
fn a_result_before_its_call_makes_the_card_which_the_call_names() {
    let mut rig = Rig::busy();
    rig.rec(json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t9", "content": "x" }] } }));
    rig.rec(json!({ "type": "assistant", "message": { "id": "m1", "content": [{ "type": "tool_use", "id": "t9", "name": "Bash", "input": { "command": "ls" } }] } }));
    let [item] = rig.tl.items() else { panic!("one card") };
    let Body::Tool(t) = &item.body else { panic!("a tool") };
    assert!(matches!(&t.call, Call::Known(k) if k.name == "Bash" && k.title.as_deref() == Some("ls")), "{t:?}");
    assert_eq!(t.status, ToolStatus::Ok);
}

#[test]
fn the_terminal_ui_resumes_a_saved_turn_else_starts_the_session_by_id() {
    let mut rig = Rig::new();
    let [flag, first] = rig.claude.tui_args()[..] else { panic!("two arguments") };
    let first = first.to_owned();
    assert_eq!(flag, "--session-id", "a new chat with no turn yet has nothing to resume");
    let (_, sent) = rig.send("hi", How::Send, None);
    rig.echo(&sent);
    assert_eq!(rig.claude.tui_args(), ["--resume", first.as_str()]);
    // As the CLI says /clear: the new session's transcript is written at once.
    rig.rec(json!({ "type": "conversation_reset", "new_conversation_id": "c2", "trigger": "clear", "session_id": first }));
    assert!(rig.tl.items().is_empty());
    rig.rec(json!({ "type": "system", "subtype": "init", "session_id": "s-after-clear" }));
    assert_eq!(rig.claude.tui_args(), ["--resume", "s-after-clear"], "after /clear it's the new session");
    assert_eq!(Claude::new(Some("s-1".into())).tui_args(), ["--resume", "s-1"]);
}

#[test]
fn the_result_says_the_cost_and_the_context_window() {
    let mut rig = Rig::busy();
    rig.rec(json!({ "type": "result", "total_cost_usd": 0.5, "modelUsage": { "claude-opus": { "contextWindow": 1_000_000 }, "claude-haiku": { "contextWindow": 200_000 } } }));
    let u = rig.tl.state().usage;
    assert_eq!((u.context_window, u.cost), (Some(1_000_000), Some(0.5)));
}

#[test]
fn its_commands_are_what_a_message_can_start_with() {
    let mut rig = Rig::new();
    rig.claude.initialize(&mut rig.tl, &mut rig.out);
    let init = rig.wrote().remove(0);
    rig.respond(&init, json!({ "commands": [{ "name": "review", "description": "Review a diff", "argumentHint": "" }, { "name": "compact", "description": "" }, { "name": "theme", "description": "Change the theme" }] }));
    let c: Vec<_> = rig.tl.state().commands.iter().map(|c| (c.name.as_str(), c.description.as_deref())).collect();
    assert_eq!(c, [("review", Some("Review a diff")), ("compact", None)]);
}
