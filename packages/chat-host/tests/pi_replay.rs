//! Real Pi sessions (tests/fixtures/pi, recorded from `pi --mode rpc` and scrubbed) through the adapter.
use serde_json::Value;
use std::collections::HashMap;
use t4_chat_host::adapter::{Adapter, Answer, How, Writes};
use t4_chat_host::pi::Pi;
use t4_chat_host::timeline::{Ask, Body, Call, ItemId, Known, Level, Timeline, Tool, ToolStatus};

const CWD: &str = "/tmp/pi-fixture";

fn records(name: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(format!("{}/tests/fixtures/pi/{name}.jsonl", env!("CARGO_MANIFEST_DIR"))).expect("the fixture is there");
    text.lines().map(|l| serde_json::from_str(l).expect("each line is JSON")).collect()
}

/// The recording replayed against the adapter, as if the host had done what the recorded host did.
struct Replay {
    pi: Pi,
    tl: Timeline,
    out: Writes,
    /// Commands the adapter wrote that the recording hasn't sent yet: their type and id.
    written: Vec<(String, String)>,
    /// The recording's command ids, to the adapter's.
    ids: HashMap<String, String>,
    /// Pi's dialog ids, to their asks.
    dialogs: HashMap<String, ItemId>,
    /// What the adapter answered each dialog with, by Pi's id.
    replies: HashMap<String, Value>,
}

impl Replay {
    fn take(&mut self) {
        for line in self.out.take() {
            let v: Value = serde_json::from_str(&line).expect("JSON");
            match v["type"].as_str() {
                Some("extension_ui_response") => drop(self.replies.insert(v["id"].as_str().expect("an id").to_owned(), v)),
                Some(kind) => self.written.push((kind.to_owned(), v["id"].as_str().expect("an id").to_owned())),
                None => panic!("{v}"),
            }
        }
    }

    /// The recorded command is the adapter's first unsent one of its type.
    fn map(&mut self, rec: &Value) {
        let kind = rec["type"].as_str().expect("a type");
        if let Some(at) = self.written.iter().position(|(k, _)| k == kind) {
            let (_, ours) = self.written.remove(at);
            self.ids.insert(rec["id"].as_str().expect("an id").to_owned(), ours);
        }
    }

    fn on_in(&mut self, rec: &Value) {
        let (tl, out) = (&mut self.tl, &mut self.out);
        match rec["type"].as_str() {
            Some("prompt") => {
                let how = if rec["streamingBehavior"] == "steer" { How::Steer } else { How::Send };
                self.pi.send(rec["message"].as_str().expect("a message").to_owned(), how, None, tl, out);
            }
            Some("clear_queue") if !self.written.iter().any(|(k, _)| k == "clear_queue") => self.pi.stop(tl, out),
            Some("extension_ui_response") => {
                let ask = self.dialogs[rec["id"].as_str().expect("an id")];
                let value = rec["value"].as_str().expect("a value").to_owned();
                let answer = match tl.ask(ask) {
                    Some(Ask::Choose { options, .. }) => Answer::Pick(options.iter().position(|o| *o == value).expect("offered")),
                    Some(Ask::Input { .. }) => Answer::Text(value),
                    other => panic!("{other:?}"),
                };
                self.pi.answer(ask, &answer, tl, out);
            }
            _ => {}
        }
        self.take();
        self.map(rec);
    }

    fn on_out(&mut self, rec: &Value) {
        let mut rec = rec.clone();
        if let Some(ours) = rec["id"].as_str().and_then(|id| self.ids.get(id)) {
            rec["id"] = ours.as_str().into();
        }
        let shown = self.tl.items().last().map(|it| it.id);
        self.pi.on_line(&rec.to_string(), &mut self.tl, &mut self.out).unwrap_or_else(|e| panic!("{e}: {rec}"));
        if rec["type"] == "extension_ui_request"
            && let Some(it) = self.tl.items().last().filter(|it| Some(it.id) != shown && matches!(it.body, Body::Ask(_)))
        {
            self.dialogs.insert(rec["id"].as_str().expect("an id").to_owned(), it.id);
        }
        self.take();
    }
}

/// Every record must parse.
fn replay(name: &str) -> Replay {
    let mut r = Replay {
        pi: Pi::new(CWD.into(), None),
        tl: Timeline::default(),
        out: Writes::default(),
        written: Vec::new(),
        ids: HashMap::new(),
        dialogs: HashMap::new(),
        replies: HashMap::new(),
    };
    r.pi.initialize(&mut r.tl, &mut r.out);
    r.take();
    for l in records(name) {
        match l["dir"].as_str() {
            Some("in") => r.on_in(&l["rec"]),
            Some("out") => r.on_out(&l["rec"]),
            other => panic!("{other:?}"),
        }
    }
    r
}

fn users(tl: &Timeline) -> Vec<&str> {
    tl.items().iter().filter_map(|it| if let Body::User { text, .. } = &it.body { Some(text.as_str()) } else { None }).collect()
}

fn texts(tl: &Timeline) -> Vec<&str> {
    tl.items().iter().filter_map(|it| if let Body::Text { text, thinking: false, .. } = &it.body { Some(text.as_str()) } else { None }).collect()
}

fn tools(tl: &Timeline) -> Vec<&Tool> {
    tl.items().iter().filter_map(|it| if let Body::Tool(t) = &it.body { Some(t) } else { None }).collect()
}

fn known(t: &Tool) -> &Known {
    let Call::Known(k) = &t.call else { panic!("a known call: {t:?}") };
    k
}

fn notices(tl: &Timeline, level: Level) -> Vec<&str> {
    tl.items().iter().filter_map(|it| if let Body::Notice { level: l, text, .. } = &it.body { (*l == level).then_some(text.as_str()) } else { None }).collect()
}

#[test]
fn text_only_a_reply_and_the_header() {
    let r = replay("text-only");
    assert_eq!((users(&r.tl), texts(&r.tl)), (vec!["Reply with exactly: hello from pi"], vec!["hello from pi"]));
    let s = r.tl.state();
    assert_eq!((s.model.as_deref(), s.mode.as_deref()), (Some("anthropic/claude-haiku-4-5"), Some("low")));
    assert!(!r.tl.busy() && s.models.iter().any(|m| m.id == "anthropic/claude-haiku-4-5"));
    assert!(r.pi.tui_args().first() == Some(&"--session") && r.pi.tui_args()[1].starts_with("/tmp/pi-fixture/sessions/"), "the terminal UI opens the session's file");
}

#[test]
fn bash_read_each_tool_shows_what_it_did() {
    let r = replay("bash-read");
    let t: Vec<(&str, Option<&str>, ToolStatus)> = tools(&r.tl).iter().map(|t| (known(t).name.as_str(), known(t).title.as_deref(), t.status)).collect();
    assert_eq!(t, [("bash", Some("ls"), ToolStatus::Ok), ("read", Some("README.md"), ToolStatus::Ok)]);
    assert_eq!(known(tools(&r.tl)[1]).paths, ["/tmp/pi-fixture/README.md"], "a path made absolute against Pi's folder");
}

#[test]
fn edit_names_the_file_it_changed() {
    let r = replay("edit");
    assert_eq!(tools(&r.tl)[0].edited(), ["/tmp/pi-fixture/notes.txt"]);
}

#[test]
fn steer_shows_where_pi_took_it_and_leaves_nothing_queued() {
    let r = replay("steer");
    let order: Vec<&str> = r.tl.items().iter().filter_map(|it| match &it.body {
        Body::User { text, .. } => Some(text.as_str()),
        Body::Tool(_) => Some("tool"),
        _ => None,
    }).collect();
    assert_eq!(order, ["Use the bash tool to run `sleep 3 && echo slept`, then reply with its output.", "tool", "Also end your reply with the word steered."]);
    assert_eq!((r.tl.queue().count(), texts(&r.tl).last().is_some_and(|t| t.ends_with("steered"))), (0, true));
}

#[test]
fn abort_drops_what_waits_and_ends_stopped_without_an_error() {
    let r = replay("abort");
    assert_eq!((users(&r.tl).len(), r.tl.queue().count(), r.tl.busy()), (1, 0, false), "the follow-up was cleared, never taken");
    assert_eq!((notices(&r.tl, Level::Info), notices(&r.tl, Level::Error).len()), (vec!["Stopped."], 0));
    assert_ne!(tools(&r.tl)[0].status, ToolStatus::Running);
    assert!(!r.pi.stopping());
}

#[test]
fn dialog_an_extensions_input_and_select_are_asked_and_answered() {
    let r = replay("dialog");
    assert_eq!(users(&r.tl), ["Use the bash tool to run exactly `rm -rf ./tmpdir`. If it is blocked, reply with just the word blocked."], "an extension command isn't a message");
    for (id, want) in [("d7f8036a-5757-48d5-bd93-14d6964fa555", "Ada"), ("ed055015-6c8f-4d59-8027-e99896a3ebc9", "Block")] {
        assert_eq!(r.replies[id]["value"], want);
    }
    assert!(r.tl.items().iter().all(|it| !matches!(it.body, Body::Ask(_))), "both closed once answered");
    assert_eq!(notices(&r.tl, Level::Info), ["You entered: Ada"]);
    assert_eq!(notices(&r.tl, Level::Warning), ["Command blocked by user"]);
    assert_eq!((tools(&r.tl)[0].status, texts(&r.tl)), (ToolStatus::Failed, vec!["blocked"]));
}

#[test]
fn resume_a_new_turn_on_the_old_session() {
    let r = replay("resume");
    assert_eq!(texts(&r.tl), ["kiwi"]);
}
