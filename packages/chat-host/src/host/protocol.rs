//! The records between the host and its clients, one JSON object each. A client sends one per WebSocket message; the
//! host joins several with `\n`.
use crate::adapter::{Answer, How, Setting};
use crate::timeline::{AgentState, Body, Change, Item, ItemId, Message, Status, Timeline};
use serde::{Deserialize, Serialize};

pub const VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum In {
    /// The first record, within the time the host waits for it.
    Hello { token: String },
    /// One per message the client has read.
    Ack,
    Send { text: String, how: How },
    Cancel { id: ItemId },
    Answer { id: ItemId, answer: Answer },
    Stop,
    Set { setting: Setting, value: String },
    /// Ends the agent; the client gets the command that opens its terminal UI on the same conversation.
    Handoff,
    /// Ends the agent and the host.
    Close,
}

#[derive(Debug, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Out<'a> {
    Welcome { v: u32, chat: &'a str, agent: &'a str },
    Snapshot { items: &'a [Item], queue: Vec<&'a Message>, state: &'a AgentState, status: &'a Status },
    Put { item: &'a Item },
    /// The item's text grew by `text`.
    Append { id: ItemId, text: &'a str },
    Remove { id: ItemId },
    /// Every item went: another conversation.
    Clear,
    Queue { queue: Vec<&'a Message> },
    State { state: &'a AgentState },
    Status { status: &'a Status },
    Handoff { argv: &'a [String] },
}

impl Out<'_> {
    pub fn line(&self) -> String {
        serde_json::to_string(self).expect("a record the host builds is plain JSON")
    }
}

pub fn snapshot(tl: &Timeline) -> String {
    Out::Snapshot { items: tl.items(), queue: tl.queue().collect(), state: tl.state(), status: tl.status() }.line()
}

/// The records for what changed. The timeline holds the content now, so an item sent whole or appended to once in
/// this batch already carries what later appends add.
pub fn records(tl: &Timeline, changes: &[Change]) -> Vec<String> {
    let mut sent: Vec<ItemId> = Vec::new();
    changes
        .iter()
        .filter_map(|change| match *change {
            Change::Put(id) => {
                sent.push(id);
                tl.item(id).map(|item| Out::Put { item }.line())
            }
            Change::Append { id, from } => {
                if sent.contains(&id) {
                    return None;
                }
                sent.push(id);
                match tl.item(id).map(|it| &it.body) {
                    Some(Body::Text { text, .. }) => text.get(from..).map(|text| Out::Append { id, text }.line()),
                    Some(Body::User { .. } | Body::Tool(_) | Body::Ask(_) | Body::Notice { .. }) | None => None,
                }
            }
            Change::Remove(id) => Some(Out::Remove { id }.line()),
            Change::Clear => Some(Out::Clear.line()),
            Change::Queue => Some(Out::Queue { queue: tl.queue().collect() }.line()),
            Change::State => Some(Out::State { state: tl.state() }.line()),
            Change::Status => Some(Out::Status { status: tl.status() }.line()),
            // A client opens the host's file (`Outputs`).
            Change::Output(..) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::Level;
    use serde_json::{Value, json};

    fn parsed(records: Vec<String>) -> Vec<Value> {
        records.iter().map(|r| serde_json::from_str(r).expect("JSON")).collect()
    }

    #[test]
    fn a_batch_sends_each_text_once() {
        let mut tl = Timeline::default();
        let a = tl.add_text(None, false, "he");
        tl.take_changes();
        tl.append(a, "l");
        tl.append(a, "lo");
        let b = tl.add_text(None, false, "x");
        tl.append(b, "y");
        tl.notice(Level::Info, "hi", None);
        let changes = tl.take_changes();
        let records = parsed(records(&tl, &changes));
        assert_eq!(records[0], json!({ "t": "append", "id": a, "text": "llo" }));
        assert_eq!(records[1]["item"]["text"], "xy");
        assert_eq!(records.len(), 3, "{records:?}");
    }
}
