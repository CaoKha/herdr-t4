//! A resumed Claude Code session shows its transcript's active branch first.
use serde_json::{Value, json};
use t4_chat_host::adapter::{Adapter, Writes};
use t4_chat_host::claude::Claude;
use t4_chat_host::timeline::{Body, Call, Timeline, ToolStatus};

/// A label's UUID, as transcripts name records.
fn id(label: &str) -> String {
    format!("00000000-0000-0000-0000-{:012x}", label.bytes().fold(0u64, |a, b| a * 256 + u64::from(b)))
}

fn rec(uuid: &str, parent: Option<&str>, kind: &str, content: Value, extra: Value) -> String {
    let mut r = json!({ "type": kind, "uuid": id(uuid), "parentUuid": parent.map(id), "message": { "role": kind, "content": content } });
    if kind == "assistant" {
        r["message"]["id"] = json!(format!("m-{uuid}"));
    }
    r.as_object_mut().expect("an object").extend(extra.as_object().cloned().unwrap_or_default());
    r.to_string()
}

/// One call of the API message `message`: each block of a message has its own record.
fn call(uuid: &str, parent: &str, message: &str, tool: &str) -> String {
    let content = json!([{ "type": "tool_use", "id": tool, "name": "Bash", "input": { "command": "make" } }]);
    rec(uuid, Some(parent), "assistant", json!(null), json!({ "message": { "id": message, "role": "assistant", "content": content } }))
}

fn result(uuid: &str, parent: &str, tool: &str, output: &str) -> String {
    rec(uuid, Some(parent), "user", json!([{ "type": "tool_result", "tool_use_id": tool, "content": output }]), json!({}))
}

/// A message Claude got while it worked.
fn queued(uuid: &str, parent: &str, prompt: Value, mode: &str, origin: Value) -> String {
    let attachment = json!({ "type": "queued_command", "prompt": prompt, "commandMode": mode, "origin": origin });
    rec(uuid, Some(parent), "attachment", json!(null), json!({ "attachment": attachment }))
}

fn said(uuid: &str, parent: Option<&str>, kind: &str, text: &str) -> String {
    rec(uuid, parent, kind, json!([{ "type": "text", "text": text }]), json!({}))
}

fn resumed(lines: &[String]) -> Timeline {
    let dir = std::env::temp_dir().join(format!("t4-chat-history-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let file = dir.join("s-1.jsonl");
    std::fs::write(&file, lines.join("\n")).expect("the transcript");
    let (mut claude, mut tl, mut out) = (Claude::new(Some("s-1".into())).with_history(file), Timeline::default(), Writes::default());
    claude.initialize(&mut tl, &mut out);
    let _ = std::fs::remove_dir_all(&dir);
    tl
}

/// What the timeline shows, one line per item.
fn shown(tl: &Timeline) -> Vec<String> {
    tl.items()
        .iter()
        .map(|it| match &it.body {
            Body::User { text, .. } => format!("user: {text}"),
            Body::Text { thinking, text, .. } => format!("{}: {text}", if *thinking { "thought" } else { "text" }),
            Body::Tool(t) => format!("tool: {:?}", t.status),
            Body::Notice { text, .. } => format!("notice: {text}"),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_resumed_session_shows_its_active_branch_first() {
    let none = json!({});
    let lines = [
        r#"{"type":"file-history-snapshot","messageId":"x"}"#.to_owned(),
        rec("u1", None, "user", json!("<command-name>/clear</command-name>"), none.clone()),
        rec("u0", Some("u1"), "user", json!([{ "type": "image", "source": {} }]), none.clone()),
        rec("b1", Some("u0"), "system", json!(null), json!({ "subtype": "compact_boundary", "compactMetadata": { "trigger": "auto" } })),
        rec("u2", Some("b1"), "user", json!("fix the bug"), none.clone()),
        rec("a1", Some("u2"), "assistant", json!([{ "type": "thinking", "thinking": "look first" }]), none.clone()),
        rec("a2", Some("a1"), "assistant", json!([{ "type": "tool_use", "id": "tu1", "name": "Read", "input": { "file_path": "/w/a.rs" } }]), none.clone()),
        // A sub-agent's records aren't the conversation's.
        rec("s1", Some("a2"), "assistant", json!([{ "type": "text", "text": "sub-agent talk" }]), json!({ "isSidechain": true })),
        rec("r1", Some("a2"), "user", json!([{ "type": "tool_result", "tool_use_id": "tu1", "content": "fn a() {}" }]), none.clone()),
        rec("a3", Some("r1"), "assistant", json!([{ "type": "text", "text": "Fixed." }]), none.clone()),
        // An edited message leaves the first try on a dead branch.
        rec("u3", Some("a3"), "user", json!("first try"), none.clone()),
        rec("a4", Some("u3"), "assistant", json!([{ "type": "text", "text": "dead reply" }]), none.clone()),
        rec("u4", Some("a3"), "user", json!([{ "type": "text", "text": "<command-message>review</command-message>\n<command-name>/review</command-name>\n<command-args>src</command-args>" }]), none.clone()),
        rec("u5", Some("u4"), "user", json!("<local-command-stdout>done</local-command-stdout>"), none.clone()),
        rec("u6", Some("u5"), "user", json!("Caveat: ..."), json!({ "isMeta": true })),
        rec("a5", Some("u6"), "assistant", json!([{ "type": "tool_use", "id": "tu2", "name": "Bash", "input": { "command": "make" } }]), none.clone()),
    ];
    assert_eq!(
        shown(&resumed(&lines)),
        [
            "user: [image]",
            "notice: Compacted the conversation.",
            "user: fix the bug",
            "thought: look first",
            &format!("tool: {:?}", ToolStatus::Ok),
            "text: Fixed.",
            "user: /review src",
            &format!("tool: {:?}", ToolStatus::Stopped),
        ]
    );
}

#[test]
fn parallel_calls_each_show_with_their_result() {
    let calls = [said("u1", None, "user", "go"), call("a1", "u1", "m", "t1"), call("a2", "a1", "m", "t2")];
    let (first, second) = (result("r1", "a1", "t1", "A"), result("r2", "a2", "t2", "B"));
    // The reply hangs off the result saved last, so either call can be the one off its chain.
    for (results, last) in [([first.clone(), second.clone()], "r2"), ([second, first], "r1")] {
        let tl = resumed(&[&calls[..], &results, &[said("a3", Some(last), "assistant", "done")]].concat());
        assert_eq!(shown(&tl), ["user: go", "tool: Ok", "tool: Ok", "text: done"], "{last} last");
        let tools = tl.items().iter().filter_map(|it| if let Body::Tool(t) = &it.body { Some(t) } else { None });
        let calls: Vec<(bool, &str)> = tools.map(|t| (matches!(t.call, Call::Known(_)), t.output.as_str())).collect();
        assert_eq!(calls, [(true, "A"), (true, "B")], "{last} last: each call is read, with its output");
    }
}

#[test]
fn a_message_sent_while_claude_works_shows_in_its_place() {
    let (text, blocks) = (json!("also fix b"), json!([{ "type": "text", "text": "also fix b" }]));
    for (prompt, origin) in [(text.clone(), json!({ "kind": "human" })), (blocks, json!({ "kind": "human" })), (text, json!(null))] {
        let tl = resumed(&[
            said("u1", None, "user", "go"),
            call("a1", "u1", "m", "t1"),
            result("r1", "a1", "t1", "A"),
            queued("q1", "r1", prompt, "prompt", origin.clone()),
            said("a2", Some("q1"), "assistant", "done"),
        ]);
        assert_eq!(shown(&tl), ["user: go", "tool: Ok", "user: also fix b", "text: done"], "origin {origin}");
    }
}

#[test]
fn what_an_agent_or_a_task_says_isnt_the_persons_message() {
    let note = json!("<task-notification>\n<task-id>x</task-id>\n<status>completed</status>\n</task-notification>");
    let (task, peer) = (json!({ "kind": "task-notification" }), json!({ "kind": "peer" }));
    let tl = resumed(&[
        said("u1", None, "user", "go"),
        rec("u2", Some("u1"), "user", note.clone(), json!({ "origin": task })),
        queued("q1", "u2", note, "task-notification", task),
        queued("q2", "q1", json!("<agent-message from=\"helper\">b is fixed</agent-message>"), "prompt", peer),
        said("a1", Some("q2"), "assistant", "done"),
    ]);
    assert_eq!(shown(&tl), ["user: go", "text: done"]);
}

#[test]
fn a_missing_transcript_is_said_and_the_chat_goes_on() {
    let (mut claude, mut tl, mut out) = (Claude::new(Some("s-1".into())).with_history("/nowhere/s-1.jsonl".into()), Timeline::default(), Writes::default());
    claude.initialize(&mut tl, &mut out);
    assert_eq!(tl.items().len(), 1, "a warning");
    assert!(!out.take().is_empty(), "Claude is still initialized");
}
