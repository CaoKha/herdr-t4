//! Real Codex sessions (tests/fixtures/codex, recorded from `codex app-server` 0.163) through the adapter.
use serde_json::{Value, json};
use std::collections::HashMap;
use t4_chat_host::adapter::{Adapter, Answer, How, Picked, Writes};
use t4_chat_host::codex::Codex;
use t4_chat_host::timeline::{Ask, Body, Call, ItemId, Known, Level, Timeline, Tool, ToolStatus};

const CWD: &str = "/tmp/codex-fixture";

fn records(name: &str) -> Vec<(String, Value)> {
    let text = std::fs::read_to_string(format!("{}/tests/fixtures/codex/{name}.jsonl", env!("CARGO_MANIFEST_DIR"))).expect("the fixture is there");
    let parse = |l: &str| -> (String, Value) {
        let v: Value = serde_json::from_str(l).expect("each line is JSON");
        (v["dir"].as_str().expect("a dir").to_owned(), v["msg"].clone())
    };
    text.lines().map(parse).collect()
}

/// The recording replayed against the adapter, as if the host had done what the recorded host did.
struct Replay {
    codex: Codex,
    tl: Timeline,
    out: Writes,
    /// Requests the adapter wrote that the recording hasn't sent yet: their method and id.
    written: Vec<(String, u64)>,
    /// The recording's request ids, to the adapter's.
    ids: HashMap<u64, u64>,
    /// Codex's request ids, to their asks.
    asks: HashMap<u64, ItemId>,
    /// What the adapter answered each of Codex's requests with, by its id.
    replies: HashMap<u64, Value>,
}

impl Replay {
    fn take(&mut self) {
        for line in self.out.take() {
            let v: Value = serde_json::from_str(&line).expect("JSON");
            match (v["method"].as_str(), v["id"].as_u64()) {
                (Some(method), Some(id)) => self.written.push((method.to_owned(), id)),
                (None, Some(id)) => drop(self.replies.insert(id, v)),
                (Some(_), None) => {}
                (None, None) => panic!("{v}"),
            }
        }
    }

    fn feed(&mut self, msg: &Value) {
        self.codex.on_line(&msg.to_string(), &mut self.tl, &mut self.out).unwrap_or_else(|e| panic!("{e}: {msg}"));
        self.take();
    }

    /// What the recorded host did, done through the adapter; then the recorded request is the adapter's first unsent
    /// one of its method.
    fn on_out(&mut self, msg: &Value) {
        let (tl, out) = (&mut self.tl, &mut self.out);
        let text = || msg["params"]["input"][0]["text"].as_str().expect("a text").to_owned();
        match (msg["method"].as_str(), msg["id"].as_u64()) {
            (Some("turn/start"), _) => drop(self.codex.send(text(), How::Send, None, tl, out)),
            (Some("turn/steer"), _) => drop(self.codex.send(text(), How::Steer, None, tl, out)),
            (Some("turn/interrupt"), _) => self.codex.stop(tl, out),
            (None, Some(rpc)) => {
                let ask = self.asks[&rpc];
                let answer = answer_like(tl.ask(ask).expect("still open"), &msg["result"]);
                self.codex.answer(ask, &answer, tl, out);
            }
            _ => {}
        }
        self.take();
        if let (Some(method), Some(theirs)) = (msg["method"].as_str(), msg["id"].as_u64())
            && let Some(at) = self.written.iter().position(|(m, _)| m == method)
        {
            self.ids.insert(theirs, self.written.remove(at).1);
        }
    }

    fn on_in(&mut self, msg: &Value) {
        let mut msg = msg.clone();
        if msg.get("method").is_none()
            && let Some(ours) = msg["id"].as_u64().and_then(|id| self.ids.get(&id))
        {
            msg["id"] = (*ours).into();
        }
        let shown = self.tl.items().last().map(|it| it.id);
        self.feed(&msg);
        if let (Some(_), Some(rpc)) = (msg["method"].as_str(), msg["id"].as_u64())
            && let Some(it) = self.tl.items().last().filter(|it| Some(it.id) != shown && matches!(it.body, Body::Ask(_)))
        {
            self.asks.insert(rpc, it.id);
        }
    }
}

/// The answer the person would have given for the recorded reply.
fn answer_like(ask: &Ask, result: &Value) -> Answer {
    match ask {
        Ask::Permission { choices, .. } => {
            let label = match result["decision"].as_str() {
                Some("accept") => "Allow",
                Some("acceptForSession") => "Always allow",
                Some("decline") => "Deny",
                other => panic!("{other:?}"),
            };
            Answer::Pick(choices.iter().position(|c| c.label == label).expect("offered"))
        }
        Ask::Question { questions } => Answer::Answers(
            questions
                .iter()
                .map(|q| {
                    let picked = result["answers"].as_object().expect("answers").values().next().expect("one")["answers"][0].as_str().expect("a label");
                    Picked { options: vec![q.options.iter().position(|o| o.label == picked).expect("offered")], other: None }
                })
                .collect(),
        ),
        other => panic!("{other:?}"),
    }
}

/// Every record must parse. A recording that starts mid-session gets its thread opened first.
fn replay(name: &str) -> Replay {
    let recs = records(name);
    let resumed = recs.iter().find(|(d, m)| d == "out" && m["method"] == "thread/resume").map(|(_, m)| m["params"]["threadId"].as_str().expect("an id").to_owned());
    let mut r = Replay {
        codex: Codex::new(CWD.into(), resumed),
        tl: Timeline::default(),
        out: Writes::default(),
        written: Vec::new(),
        ids: HashMap::new(),
        asks: HashMap::new(),
        replies: HashMap::new(),
    };
    r.codex.initialize(&mut r.tl, &mut r.out);
    r.take();
    if !recs.iter().any(|(d, m)| d == "out" && m["method"] == "initialize") {
        let thread = recs.iter().find_map(|(_, m)| m["params"]["threadId"].as_str()).expect("a thread").to_owned();
        r.feed(&json!({ "id": 1, "result": {} }));
        r.feed(&json!({ "id": 2, "result": { "thread": { "id": thread } } }));
        r.written.clear();
    }
    for (dir, msg) in recs {
        match dir.as_str() {
            "out" => r.on_out(&msg),
            "in" => r.on_in(&msg),
            _ => {}
        }
    }
    r
}

fn users(tl: &Timeline) -> Vec<&str> {
    tl.items().iter().filter_map(|it| if let Body::User { text, .. } = &it.body { Some(text.as_str()) } else { None }).collect()
}

fn texts(tl: &Timeline, thinking: bool) -> Vec<&str> {
    tl.items()
        .iter()
        .filter_map(|it| match &it.body {
            Body::Text { text, thinking: t, parent: None } if *t == thinking => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

fn tools(tl: &Timeline) -> Vec<&Tool> {
    tl.items().iter().filter_map(|it| if let Body::Tool(t) = &it.body { Some(t) } else { None }).collect()
}

fn known(t: &Tool) -> &Known {
    let Call::Known(k) = &t.call else { panic!("a known call: {t:?}") };
    k
}

#[test]
fn text_a_reply_the_header_and_a_session_to_resume() {
    let r = replay("text");
    assert_eq!((users(&r.tl), texts(&r.tl, false)), (vec!["Reply with exactly: hello from codex"], vec!["hello from codex"]));
    assert!(!r.tl.busy() && r.tl.queue().count() == 0);
    let s = r.tl.state();
    assert_eq!((s.model.as_deref(), s.mode.as_deref()), (Some("gpt-5.6-luna"), Some("untrusted")));
    assert!(s.usage.context_tokens.is_some() && s.usage.context_window.is_some());
    assert_eq!(r.codex.tui_args(), ["resume", "--no-daemon", "08ea03b5-cdee-75eb-b603-562895f4af09"], "written at its first turn");
}

#[test]
fn shell_approval_the_command_asks_and_its_card_shows_the_script() {
    let r = replay("shell-approval");
    assert_eq!(r.replies[&0]["result"], json!({ "decision": "accept" }));
    let t = tools(&r.tl);
    assert_eq!((known(t[0]).title.as_deref(), t[0].status), (Some("ls -la"), ToolStatus::Ok), "the shell's wrapper is left out");
    assert!(t[0].output.contains("total"));
    assert!(r.tl.items().iter().all(|it| !matches!(it.body, Body::Ask(_))));
    assert_eq!(texts(&r.tl, false), ["4"]);
}

#[test]
fn file_edit_each_change_asks_and_names_its_file() {
    let r = replay("file-edit");
    assert_eq!((r.replies[&1]["result"]["decision"].clone(), r.replies[&2]["result"]["decision"].clone()), (json!("accept"), json!("accept")));
    let t = tools(&r.tl);
    assert_eq!(t.len(), 2);
    assert!(t.iter().all(|t| t.edited() == ["/tmp/codex-probe/work/notes.txt"]));
}

#[test]
fn resume_approvals_a_denied_command_fails_and_the_thread_is_resumed() {
    let r = replay("resume-approvals");
    assert_eq!(r.replies[&1]["result"], json!({ "decision": "decline" }));
    let statuses: Vec<ToolStatus> = tools(&r.tl).iter().map(|t| t.status).collect();
    assert_eq!(statuses[..3], [ToolStatus::Ok; 3], "the thread's past turns show first");
    assert_eq!(statuses[3..], [ToolStatus::Ok, ToolStatus::Failed, ToolStatus::Ok, ToolStatus::Ok]);
    // The recording asked for its turns oldest first, so they show reversed here; codex_core checks the order.
    assert_eq!(users(&r.tl).len(), 6, "the five past prompts, then the new one");
    assert_eq!(r.codex.session(), Some("08ea03b5-cdee-75eb-b603-562895f4af09"));
}

#[test]
fn interrupt_ends_the_turn_stopped_with_its_command_stopped() {
    let r = replay("interrupt");
    assert!(!r.tl.busy() && !r.codex.stopping());
    assert_eq!(tools(&r.tl)[0].status, ToolStatus::Stopped);
    let notices: Vec<&str> = r.tl.items().iter().filter_map(|it| if let Body::Notice { level: Level::Info, text, .. } = &it.body { Some(text.as_str()) } else { None }).collect();
    assert_eq!(notices, ["Stopped."]);
}

#[test]
fn steer_shows_where_codex_took_it_and_a_late_one_starts_the_next_turn() {
    let r = replay("steer");
    assert_eq!(users(&r.tl), ["Write the numbers from 1 to 300 as English words, one per line. No tools.", "Stop. Instead reply only with the word STEERED."]);
    assert_eq!(texts(&r.tl, false).last(), Some(&"STEERED"));
    let late: Vec<&str> = r.tl.queue().map(|m| m.text.as_str()).collect();
    assert!(late.is_empty() && r.written.iter().any(|(m, _)| m == "turn/start"), "sent after the turn ended: it starts a turn");
}

#[test]
fn reasoning_websearch_thinking_and_a_search_show() {
    let r = replay("reasoning-websearch");
    assert!(texts(&r.tl, true).contains(&"**Searching latest Node.js stable version**"));
    let search = tools(&r.tl).into_iter().find(|t| known(t).name == "web_search").expect("a search");
    assert_eq!((known(search).title.as_deref(), search.status), (Some("site:nodejs.org current stable version Node.js"), ToolStatus::Ok));
    let failed = tools(&r.tl).into_iter().filter(|t| t.status == ToolStatus::Failed).count();
    assert_eq!(failed, 1, "the command not found");
}

#[test]
fn mcp_tool_its_result_is_the_output() {
    let r = replay("mcp-tool");
    let t = tools(&r.tl);
    assert_eq!((known(t[0]).title.as_deref(), t[0].output.as_str(), t[0].status), (Some("echo · echo"), "echo: ping", ToolStatus::Ok));
}

#[test]
fn subagent_its_reply_shows_under_the_call_that_started_it() {
    let r = replay("subagent");
    let spawn = r.tl.items().iter().find(|it| matches!(&it.body, Body::Tool(t) if known(t).title.as_deref() == Some("Reply with the digit 4 only."))).expect("the spawn");
    let under = r.tl.items().iter().any(|it| matches!(&it.body, Body::Text { parent: Some(p), text, .. } if *p == spawn.id && text == "4"));
    assert!(under, "{:#?}", r.tl.items());
    assert_eq!(users(&r.tl).len(), 1, "its task is the call's, not the person's");
    assert_eq!(texts(&r.tl, false).last(), Some(&"4"));
}

#[test]
fn plan_mode_a_question_is_asked_and_answered_by_its_id() {
    let r = replay("plan-mode");
    assert_eq!(r.replies[&0]["result"], json!({ "answers": { "greeting_word": { "answers": ["Hello (Recommended)"] } } }));
    assert!(texts(&r.tl, false).iter().any(|t| t.starts_with("# Tiny Greeting Script")), "the plan shows");
}
