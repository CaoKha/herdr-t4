use serde_json::json;
use t4_chat_host::timeline::{Ask, Body, Call, Change, Choice, ChoiceKind, Done, ItemId, Known, Level, Model, SHOWN_BYTES, SHOWN_LINES, Status, Timeline, Tool, ToolStatus};

fn call(title: &str) -> Call {
    Call::Known(Known { name: "Bash".into(), title: Some(title.into()), paths: vec![], edits: false, input: json!({}) })
}

fn busy() -> Timeline {
    let mut tl = Timeline::default();
    tl.start();
    tl.take_changes();
    tl
}

fn ask() -> Ask {
    Ask::Permission { tool: "Bash".into(), call: None, title: "Bash".into(), input: json!({ "command": "rm -rf build" }), choices: vec![Choice { label: "Allow".into(), kind: ChoiceKind::Allow }] }
}

fn tool(tl: &Timeline, id: ItemId) -> &Tool {
    tl.tool(id).expect("a tool")
}

/// Each item's kind, and a tool's status.
fn kinds(tl: &Timeline) -> Vec<String> {
    tl.items()
        .iter()
        .map(|it| match &it.body {
            Body::User { .. } => "User".to_owned(),
            Body::Text { .. } => "Text".to_owned(),
            Body::Tool(t) => format!("{:?}", t.status),
            Body::Ask(_) => "Ask".to_owned(),
            Body::Notice { .. } => "Notice".to_owned(),
        })
        .collect()
}

#[test]
fn text_grows_by_appends_and_its_final_copy_replaces_it_only_when_different() {
    let mut tl = busy();
    let id = tl.add_text(None, false, "Hel");
    tl.append(id, "lo");
    assert_eq!(tl.take_changes(), [Change::Put(id), Change::Append { id, from: 3 }]);
    tl.replace(id, "Hello");
    assert!(tl.take_changes().is_empty(), "the same final copy changes nothing");
    tl.replace(id, "Done");
    assert_eq!(tl.take_changes(), [Change::Put(id)]);
    assert!(matches!(&tl.items()[0].body, Body::Text { text, .. } if text == "Done"));
}

#[test]
fn a_call_known_better_keeps_its_result() {
    let mut tl = busy();
    let id = tl.add_tool(None, call(""));
    tl.finish_tool(id, true, "a");
    tl.set_call(id, call("ls -la"));
    let t = tool(&tl, id);
    assert!(matches!(&t.call, Call::Known(k) if k.title.as_deref() == Some("ls -la")));
    assert_eq!((t.status, t.output.as_str()), (ToolStatus::Ok, "a"));
}

#[test]
fn an_edit_names_its_files_only_once_it_succeeded() {
    let mut tl = busy();
    let edit = Call::Known(Known { name: "Edit".into(), title: Some("a.rs".into()), paths: vec!["/w/a.rs".into()], edits: true, input: json!({}) });
    let (ok, failed) = (tl.add_tool(None, edit.clone()), tl.add_tool(None, edit));
    tl.finish_tool(ok, true, "");
    tl.finish_tool(failed, false, "");
    assert_eq!((tool(&tl, ok).edited(), tool(&tl, failed).edited()), (&["/w/a.rs".to_owned()][..], &[][..]));
}

#[test]
fn a_queued_message_waits_in_the_queue_until_the_agent_takes_it() {
    let mut tl = busy();
    let now = tl.send("now".into(), None, false);
    let later = tl.send("later".into(), Some("orchestrator".into()), true);
    assert_eq!((tl.queue().map(|m| m.id).collect::<Vec<_>>(), tl.take_changes()), (vec![later], vec![Change::Queue]));
    tl.echo(now);
    assert_eq!(tl.take_changes(), [Change::Put(now)], "a message that didn't wait leaves no queue behind");
    tl.echo(later);
    assert_eq!((tl.queue().count(), tl.take_changes()), (0, vec![Change::Queue, Change::Put(later)]));
    assert!(matches!(&tl.items()[1].body, Body::User { text, from: Some(f) } if text == "later" && f == "orchestrator"));
    tl.echo(later);
    assert!(tl.take_changes().is_empty(), "taken once");
}

#[test]
fn closing_an_ask_takes_away_that_ask_only() {
    let mut tl = busy();
    let t = tl.add_tool(None, call("ls"));
    let (a1, a2) = (tl.open_ask(ask()), tl.open_ask(ask()));
    tl.close_ask(a1);
    tl.close_ask(t);
    assert_eq!(tl.items().iter().map(|it| it.id).collect::<Vec<_>>(), [t, a2], "a tool isn't an ask");
}

#[test]
fn a_sub_agents_result_doesnt_end_its_parent_and_a_stop_ends_both() {
    let mut tl = busy();
    let task = tl.add_tool(None, call("Explore"));
    let sub = tl.add_tool(Some(task), call("ls"));
    tl.add_text(Some(task), false, "x");
    tl.finish_tool(sub, true, "");
    assert_eq!(kinds(&tl), ["Running", "Ok", "Text"]);
    tl.add_tool(Some(task), call("ls"));
    tl.done(Done::Stopped);
    assert_eq!(kinds(&tl), ["Stopped", "Ok", "Text", "Stopped", "Notice"]);
}

#[test]
fn after_done_nothing_late_runs_and_a_second_stop_says_nothing_more() {
    let mut tl = busy();
    tl.done(Done::Stopped);
    tl.add_tool(None, call("ls"));
    tl.done(Done::Stopped);
    assert_eq!((tl.busy(), kinds(&tl)), (false, vec!["Notice".to_owned(), "Stopped".to_owned()]));
}

#[test]
fn a_keyed_notice_replaces_its_last_attempt_and_goes_when_its_over() {
    let mut tl = busy();
    for n in 1..=2 {
        tl.notice(Level::Warning, format!("Retrying ({n}/10)"), Some("retry"));
    }
    assert!(matches!(tl.items(), [it] if matches!(&it.body, Body::Notice { text, .. } if text == "Retrying (2/10)")));
    tl.clear_notice("retry");
    assert!(tl.items().is_empty());
}

#[test]
fn reset_empties_the_last_sessions_timeline_and_header_but_keeps_the_models_and_what_was_sent() {
    let mut tl = busy();
    tl.update_state(|s| {
        s.title = Some("Fix login".into());
        s.models = vec![Model { id: "opus".into(), name: None }];
        s.usage.context_tokens = Some(10);
    });
    tl.add_text(None, false, "hi");
    tl.send("next".into(), None, true);
    tl.take_changes();
    tl.reset();
    assert_eq!(tl.take_changes(), [Change::Clear, Change::State]);
    assert!(tl.items().is_empty() && tl.state().title.is_none() && tl.state().usage.context_tokens.is_none());
    assert_eq!((tl.state().models.len(), tl.queue().count()), (1, 1));
}

#[test]
fn exit_ends_everything_and_says_how() {
    let mut tl = busy();
    let t = tl.add_tool(None, call("ls"));
    tl.open_ask(ask());
    tl.send("next".into(), None, true);
    tl.exit(Some(1), Some("claude: command not found".into()));
    assert_eq!((tool(&tl, t).status, tl.queue().count(), tl.items().len()), (ToolStatus::Stopped, 0, 1));
    assert!(matches!(tl.status(), Status::Exited(e) if e.code == Some(1) && e.why.as_deref() == Some("claude: command not found")));
}

#[test]
fn a_long_output_keeps_its_last_lines() {
    let mut tl = busy();
    let id = tl.add_tool(None, call("ls"));
    let output: String = (1..=50).map(|i| format!("line {i}\r\n")).collect();
    tl.finish_tool(id, false, &output);
    let t = tool(&tl, id);
    assert_eq!((t.status, t.lines, t.shortened, t.output.lines().count(), t.output.lines().last()), (ToolStatus::Failed, 50, true, SHOWN_LINES, Some("line 50")));
    let Some(Change::Output(at, full)) = tl.take_changes().pop() else { panic!("the whole output is there for the host's file") };
    assert_eq!((at, full.lines().count()), (id, 50));
    let short = tl.add_tool(None, call("ls"));
    tl.finish_tool(short, true, "one");
    assert_eq!((tool(&tl, short).output.as_str(), tool(&tl, short).shortened), ("one", false));
    assert!(!tl.take_changes().iter().any(|c| matches!(c, Change::Output(..))));
}

#[test]
fn a_long_single_line_is_shortened_and_kept_whole() {
    let mut tl = busy();
    let id = tl.add_tool(None, call("long"));
    let output = "x".repeat(5_000_000);
    tl.finish_tool(id, true, &output);
    let t = tool(&tl, id);
    assert_eq!((t.lines, t.shortened, t.output.len()), (1, true, SHOWN_BYTES));
    assert!(output.ends_with(&t.output));
    let Some(Change::Output(at, full)) = tl.take_changes().pop() else { panic!("the whole output is there for the host's file") };
    assert_eq!((at, full.len()), (id, 5_000_000));

    let few = tl.add_tool(None, call("short"));
    tl.finish_tool(few, true, "one\ntwo\nthree");
    let t = tool(&tl, few);
    assert_eq!((t.lines, t.shortened, t.output.as_str()), (3, false, "one\ntwo\nthree"));
    assert!(!tl.take_changes().iter().any(|c| matches!(c, Change::Output(..))));

    let wide = tl.add_tool(None, call("wide"));
    let output = format!("a{}", "€".repeat(10_000));
    tl.finish_tool(wide, true, &output);
    let t = tool(&tl, wide);
    assert!(t.shortened && t.output.len() < SHOWN_BYTES && t.output.starts_with('€') && output.ends_with(&t.output));
    assert!(matches!(tl.take_changes().pop(), Some(Change::Output(id, full)) if id == wide && full.len() == output.len()));

    let boundary = tl.add_tool(None, call("boundary"));
    let output = format!("{}\n{}", "a".repeat(100), "b".repeat(16_383));
    tl.finish_tool(boundary, true, &output);
    let t = tool(&tl, boundary);
    assert_eq!((t.lines, t.shortened, t.output.len(), t.output.starts_with('\n')), (2, true, 16_383, false));
    assert!(output.ends_with(&t.output));
    assert!(matches!(tl.take_changes().pop(), Some(Change::Output(id, full)) if id == boundary && full.len() == output.len()));
}

#[test]
fn each_call_reports_only_what_it_changed() {
    let mut base = busy();
    let t = base.add_tool(None, call("ls"));
    let a = base.open_ask(ask());
    base.take_changes();
    type Case = (&'static str, fn(&mut Timeline, ItemId, ItemId), Vec<Change>);
    let cases: Vec<Case> = vec![
        ("set_call", |tl, t, _| tl.set_call(t, call("ls -la")), vec![Change::Put(t)]),
        ("finish_tool", |tl, t, _| tl.finish_tool(t, true, ""), vec![Change::Put(t)]),
        ("close_ask", |tl, _, a| tl.close_ask(a), vec![Change::Remove(a)]),
        ("send now", |tl, _, _| { tl.send("x".into(), None, false); }, vec![]),
        ("start again", |tl, _, _| tl.start(), vec![]),
        ("done", |tl, _, _| tl.done(Done::End), vec![Change::Put(t), Change::Status]),
    ];
    for (name, call, want) in cases {
        let mut tl = base.clone();
        call(&mut tl, t, a);
        assert_eq!(tl.take_changes(), want, "{name}");
    }
}
