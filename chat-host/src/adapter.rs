//! How the host drives an agent: each adapter speaks one agent's own protocol, turning its lines into timeline calls
//! and the host's commands into lines for its input.
use crate::timeline::{ItemId, Question, Timeline};
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// An answer to an ask. One the ask didn't offer (a pick past its choices, answers to a permission) leaves it open.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// A permission's choice or a choose's option, by its place in the list.
    Pick(usize),
    /// A question ask's answers, one per question in order.
    Answers(Vec<Picked>),
    /// An input's text; to a permission, a no with the person's reason.
    Text(String),
    /// Closed without an answer.
    Dismiss,
}

/// The options picked for one question, by place, and what the person typed instead.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Picked {
    #[serde(default)]
    pub options: Vec<usize>,
    pub other: Option<String>,
}

/// A reason the person typed that says something.
pub fn said(reason: &str) -> Option<&str> {
    Some(reason).filter(|r| !r.trim().is_empty())
}

impl Picked {
    /// The labels picked for `question`, then what was typed. None unless they fit: options it has, each once, one in
    /// all unless it takes several, and typed text only where it may be typed and isn't blank.
    pub fn labels<'a>(&'a self, question: &'a Question) -> Option<Vec<&'a str>> {
        let typed = match self.other.as_deref() {
            None => None,
            Some(t) if question.other && !t.trim().is_empty() => Some(t),
            Some(_) => return None,
        };
        let mut labels = Vec::with_capacity(self.options.len() + 1);
        for (i, &o) in self.options.iter().enumerate() {
            if self.options[..i].contains(&o) {
                return None;
            }
            labels.push(question.options.get(o)?.label.as_str());
        }
        labels.extend(typed);
        let fits = if question.multiple { !labels.is_empty() } else { labels.len() == 1 };
        fits.then_some(labels)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// After the work under way.
    Send,
    /// Into it.
    Steer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Model,
    Mode,
}

/// Lines for the agent's input, each a record serialized once.
#[derive(Debug, Default)]
pub struct Writes(Vec<String>);

impl Writes {
    pub fn write(&mut self, record: &impl Serialize) {
        let mut line = serde_json::to_string(record).expect("a record the host builds is plain JSON");
        line.push('\n');
        self.0.push(line);
    }

    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.0)
    }
}

/// One agent's protocol, with no I/O. Each call may change the timeline and write lines for the agent.
pub trait Adapter: Send + 'static {
    /// How the chat names the agent.
    const NAME: &'static str;
    /// What the agent's program needs in its environment.
    const ENV: &'static [(&'static str, &'static str)];

    /// The program's arguments, in the mode the chat drives.
    fn args(&self) -> Vec<&str>;
    /// The arguments that open the same conversation in the agent's terminal UI.
    fn tui_args(&self) -> Vec<&str>;
    /// The conversation a new run of the agent would continue, once there is one.
    fn session(&self) -> Option<&str>;
    fn initialize(&mut self, tl: &mut Timeline, out: &mut Writes);
    /// One line the agent printed. One that isn't a record it knows changes nothing.
    fn on_line(&mut self, line: &str, tl: &mut Timeline, out: &mut Writes) -> Result<(), serde_json::Error>;
    fn send(&mut self, text: String, how: How, from: Option<String>, tl: &mut Timeline, out: &mut Writes) -> ItemId;
    fn cancel(&mut self, id: ItemId, tl: &mut Timeline, out: &mut Writes);
    /// An answer the ask didn't offer leaves it open.
    fn answer(&mut self, id: ItemId, answer: &Answer, tl: &mut Timeline, out: &mut Writes);
    fn stop(&mut self, tl: &mut Timeline, out: &mut Writes);
    fn set(&mut self, setting: Setting, value: String, tl: &mut Timeline, out: &mut Writes);
    /// A stop is under way: the agent is ended if it doesn't stop in time.
    fn stopping(&self) -> bool;
    /// When the agent next stops waiting for an ask on its own, without saying so.
    fn deadline(&self) -> Option<Instant> {
        None
    }
    /// Closes the asks the agent no longer waits for at `now`.
    fn expire(&mut self, _now: Instant, _tl: &mut Timeline) {}
}
