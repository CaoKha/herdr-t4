//! Real Claude Code sessions (tests/fixtures/claude, recorded from the CLI and scrubbed) through the adapter.
use serde_json::Value;
use std::collections::HashMap;
use t4_chat_host::adapter::{Adapter, Answer, How, Writes};
use t4_chat_host::claude::Claude;
use t4_chat_host::timeline::{Ask, Body, Call, ChoiceKind, Known, Timeline, Tool, ToolStatus};

fn records(name: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(format!("{}/tests/fixtures/claude/{name}.jsonl", env!("CARGO_MANIFEST_DIR"))).expect("the fixture is there");
    text.lines().map(|l| serde_json::from_str(l).expect("each line is JSON")).collect()
}

fn known(t: &Tool) -> Option<&Known> {
    if let Call::Known(k) = &t.call { Some(k) } else { None }
}

/// A known call with this name and, when given, this title.
fn is(t: &Tool, name: &str, title: Option<&str>) -> bool {
    known(t).is_some_and(|k| k.name == name && (title.is_none() || k.title.as_deref() == title))
}

fn feed(claude: &mut Claude, tl: &mut Timeline, out: &mut Writes, rec: &Value) {
    claude.on_line(&rec.to_string(), tl, out).unwrap_or_else(|e| panic!("{e}: {rec}"));
}

/// Claude's side of the recording, as if the host had sent what the recording sent. Every record must parse.
fn replay(name: &str) -> Timeline {
    let (mut claude, mut tl, mut out) = (Claude::new(None), Timeline::default(), Writes::default());
    claude.initialize(&mut tl, &mut out);
    // The recorded uuids of the host's messages, to the ones the adapter sent them with.
    let mut uuids: HashMap<String, Value> = HashMap::new();
    for l in records(name) {
        let rec = &l["rec"];
        match l["dir"].as_str() {
            Some("in") if rec["type"] == "user" => {
                // main and extra were recorded without echoes: their messages have no uuid to match.
                let (Some(uuid), Some(text)) = (rec["uuid"].as_str(), rec.pointer("/message/content").and_then(Value::as_str)) else { continue };
                let how = if rec["priority"] == "later" { How::Send } else { How::Steer };
                claude.send(text.to_owned(), how, None, &mut tl, &mut out);
                let sent: Value = serde_json::from_str(&out.take()[0]).expect("JSON");
                uuids.insert(uuid.to_owned(), sent["uuid"].clone());
            }
            Some("out") => {
                let mut rec = rec.clone();
                for key in ["uuid", "command_uuid"] {
                    if let Some(ours) = rec[key].as_str().and_then(|u| uuids.get(u)) {
                        rec[key] = ours.clone();
                    }
                }
                feed(&mut claude, &mut tl, &mut out, &rec);
            }
            _ => {}
        }
        out.take();
    }
    tl
}

fn tools(tl: &Timeline) -> Vec<&Tool> {
    tl.items().iter().filter_map(|it| if let Body::Tool(t) = &it.body { Some(t) } else { None }).collect()
}

#[test]
fn v2_the_recommended_run_settles_every_turn() {
    let tl = replay("v2");
    let users: Vec<&str> = tl.items().iter().filter_map(|it| if let Body::User { text, .. } = &it.body { Some(text.as_str()) } else { None }).collect();
    assert_eq!(users.len(), 7, "the person's messages, each echoed once; the local /context output isn't one");
    assert_eq!(users.last(), Some(&"/context"), "a slash command shows as typed, not as the CLI's markup");
    assert!(!tl.busy() && tl.queue().count() == 0, "the last turn ended and nothing waits");
    assert!(tl.items().iter().all(|it| !matches!(it.body, Body::Ask(_))), "no question left waiting");
    assert!(matches!(&tl.items()[1].body, Body::Text { text, thinking: false, .. } if text == "hi"));
    let t = tools(&tl);
    assert!(t.iter().any(|t| is(t, "Bash", Some("Print the word one")) && t.status == ToolStatus::Ok));
    assert!(t.iter().any(|t| is(t, "ExitPlanMode", None) && t.status == ToolStatus::Failed), "a denied plan");
    assert!(tl.state().models.len() > 1 && tl.state().mode.as_deref() == Some("default"));
    let model = tl.state().model.as_deref().expect("a model");
    assert!(tl.state().models.iter().any(|m| m.id == model), "{model} is one the list offers");
    assert!(tl.items().iter().all(|it| !matches!(&it.body, Body::Text { text, .. } if text.is_empty())), "no empty thinking");
}

#[test]
fn main_edits_name_their_file_and_a_denial_fails_its_tool() {
    let tl = replay("main");
    let edited: Vec<&[String]> = tools(&tl).into_iter().map(Tool::edited).filter(|e| !e.is_empty()).collect();
    assert_eq!(edited, [["/tmp/ws/notes.txt".to_owned()], ["/tmp/ws/notes.txt".to_owned()]], "Write then Edit");
    assert!(tools(&tl).iter().any(|t| is(t, "Bash", Some("Delete marker.txt")) && t.status == ToolStatus::Failed));
    assert_eq!(tl.state().title.as_deref(), Some("probe session"));
    let notices: Vec<&str> = tl.items().iter().filter_map(|it| if let Body::Notice { text, .. } = &it.body { Some(text.as_str()) } else { None }).collect();
    assert!(notices.contains(&"Compacted the conversation.") && !notices.iter().any(|n| n.starts_with("Compacting the")), "{notices:?}");
}

#[test]
fn extra_a_sub_agents_tools_sit_under_its_call() {
    let tl = replay("extra");
    let agent = tl.items().iter().find(|it| matches!(&it.body, Body::Tool(t) if is(t, "Agent", None) || is(t, "Task", None))).expect("the Agent call").id;
    assert!(tools(&tl).iter().any(|t| is(t, "Bash", None) && t.parent == Some(agent)), "its nested Bash sits under it");
}

#[test]
fn the_adapter_answers_as_the_recorded_host_did() {
    let mut checked = 0;
    for name in ["main", "extra", "v2"] {
        let all = records(name);
        let answers = all.iter().filter(|l| l["dir"] == "in" && l["rec"]["type"] == "control_response").map(|l| &l["rec"]);
        for recorded in answers {
            let id = &recorded["response"]["request_id"];
            let Some(request) = all.iter().map(|l| &l["rec"]).find(|r| r["type"] == "control_request" && r["request_id"] == *id) else { continue };
            if request["request"]["subtype"] != "can_use_tool" {
                continue;
            }
            let (mut claude, mut tl, mut out) = (Claude::new(None), Timeline::default(), Writes::default());
            feed(&mut claude, &mut tl, &mut out, request);
            let item = tl.items().last().expect("the ask").id;
            let want = &recorded["response"]["response"];
            let answer = match (tl.ask(item).expect("an ask"), want["behavior"].as_str()) {
                // The recording's probe closed a question by allowing it without answers; the chat dismisses it instead.
                (Ask::Question { .. }, _) => continue,
                (Ask::Choose { .. } | Ask::Input { .. }, _) => panic!("Claude has no extension dialogs"),
                (Ask::Permission { .. }, Some("deny")) if want["message"].as_str().is_some_and(|m| m.starts_with("Keep planning: ")) => {
                    Answer::Text(want["message"].as_str().unwrap_or_default().trim_start_matches("Keep planning: ").to_owned())
                }
                // The first choice of the kind the host picked.
                (Ask::Permission { choices, .. }, behavior) => {
                    let kind = if behavior == Some("allow") { ChoiceKind::Allow } else { ChoiceKind::Deny };
                    Answer::Pick(choices.iter().position(|c| c.kind == kind).expect("offered"))
                }
            };
            let with_reason = matches!(answer, Answer::Text(_));
            claude.answer(item, &answer, &mut tl, &mut out);
            let wrote: Value = serde_json::from_str(&out.take()[0]).expect("JSON");
            let got = &wrote["response"]["response"];
            for key in ["behavior", "toolUseID"] {
                assert_eq!(got[key], want[key], "{name} {id} {key}");
            }
            if with_reason {
                assert_eq!(got["message"], want["message"], "{name} {id}");
            }
            if want["behavior"] == "allow" {
                assert_eq!(got["updatedInput"], want["updatedInput"], "{name} {id}");
            }
            checked += 1;
        }
    }
    assert!(checked >= 5, "{checked} answers compared");
}
