//! The host's own Herdr terminal: the agent's status and the chat's title for Herdr, a plain transcript for `hc read`,
//! and what `hc send` pastes for the agent.
use crate::timeline::{Ask, Body, Call, Change, ItemId, Level, Status, Timeline, ToolStatus};
use std::collections::HashSet;
use std::io::Write;

const TITLE_CHARS: usize = 60;
const STATUS_MSG_CHARS: usize = 200;
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { char::from(ABC[(n >> (18 - 6 * i)) as usize & 63]) } else { '=' });
        }
    }
    out
}

/// OSC 7501, Herdr's agent status: working, blocked, done, error or idle, and a line saying why.
pub fn osc7501(state: &str, app: &str, msg: Option<&str>) -> String {
    let msg = msg.and_then(|m| m.lines().next()).map(|m| m.chars().take(STATUS_MSG_CHARS).collect::<String>());
    let msg = msg.map(|m| format!(":msg={}", base64(m.as_bytes()))).unwrap_or_default();
    format!("\x1b]7501;state={state}:app={app}{msg}\x1b\\")
}

/// OSC 0, the terminal's title: Herdr names its notifications after it.
pub fn osc0(title: &str) -> String {
    let title: String = title.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("\x1b]0;{title}\x07")
}

/// `<hc from="t7 review" …>body</hc>`, `hc send`'s envelope: the body and who sent it.
pub fn envelope(text: &str) -> (String, Option<String>) {
    let trimmed = text.trim();
    let opened = trimmed.strip_prefix("<hc").filter(|rest| rest.starts_with([' ', '>']));
    let Some((attrs, body)) = opened.and_then(|rest| rest.strip_suffix("</hc>")).and_then(|rest| rest.split_once('>')) else {
        return (text.to_owned(), None);
    };
    let from = attrs.split_once("from=\"").and_then(|(_, rest)| rest.split_once('"')).map(|(from, _)| from.to_owned());
    (body.trim().to_owned(), from)
}

/// What a key or a paste in the terminal asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Key {
    Submit(String),
    /// Escape or Ctrl-C.
    Stop,
}

/// The terminal's input in raw mode: a paste is taken whole, Enter submits, Escape or Ctrl-C stops, Backspace edits.
/// Other escape sequences are skipped.
#[derive(Debug, Default)]
pub struct Input {
    line: Vec<u8>,
    pasting: bool,
    /// The paste's last byte was a CR: an LF right after it, in the next read too, is the same newline.
    cr: bool,
    /// The start of a sequence the next read completes.
    rest: Vec<u8>,
}

impl Input {
    /// One read's bytes; `more`: the read filled its buffer, so more is coming at once. An Escape that ends a read is
    /// the key itself, since a sequence arrives in one read, unless more is coming.
    pub fn feed(&mut self, bytes: &[u8], more: bool) -> Vec<Key> {
        let mut data = std::mem::take(&mut self.rest);
        data.extend_from_slice(bytes);
        let mut keys = Vec::new();
        let mut i = 0;
        while i < data.len() {
            if self.pasting {
                match data[i..].windows(PASTE_END.len()).position(|w| w == PASTE_END) {
                    Some(end) => {
                        self.paste(&data[i..i + end]);
                        self.pasting = false;
                        i += end + PASTE_END.len();
                    }
                    None => {
                        // The end marker may be split across reads.
                        let keep = (1..PASTE_END.len()).rev().find(|&k| data[i..].ends_with(&PASTE_END[..k])).unwrap_or(0);
                        self.paste(&data[i..data.len() - keep]);
                        self.rest = data[data.len() - keep..].to_vec();
                        return keys;
                    }
                }
                continue;
            }
            match data[i] {
                0x1b => match data.get(i + 1) {
                    None if more => {
                        self.rest = vec![0x1b];
                        return keys;
                    }
                    None => {
                        keys.push(Key::Stop);
                        i += 1;
                    }
                    Some(b'[' | b'O') if data[i..].starts_with(PASTE_START) => {
                        self.pasting = true;
                        i += PASTE_START.len();
                    }
                    Some(b'[' | b'O') => match data[i + 2..].iter().position(|b| (0x40..=0x7e).contains(b)) {
                        Some(end) => i += 2 + end + 1,
                        None if PASTE_START.starts_with(&data[i..]) || data.len() - i < 16 => {
                            self.rest = data[i..].to_vec();
                            return keys;
                        }
                        None => i = data.len(),
                    },
                    Some(0x1b) => {
                        keys.push(Key::Stop);
                        i += 2;
                    }
                    // Alt and a key.
                    Some(_) => i += 2,
                },
                b'\r' | b'\n' => {
                    let line = String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned();
                    if !line.trim().is_empty() {
                        keys.push(Key::Submit(line));
                    }
                    i += if data[i] == b'\r' && data.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
                }
                0x03 => {
                    self.line.clear();
                    keys.push(Key::Stop);
                    i += 1;
                }
                0x7f | 0x08 => {
                    // A whole character: its continuation bytes, then its first.
                    while self.line.pop().is_some_and(|b| b & 0xc0 == 0x80) {}
                    i += 1;
                }
                0x15 => {
                    self.line.clear();
                    i += 1;
                }
                b'\t' => {
                    self.line.push(b'\t');
                    i += 1;
                }
                b if b < 0x20 => i += 1,
                b => {
                    self.line.push(b);
                    i += 1;
                }
            }
        }
        keys
    }

    fn paste(&mut self, bytes: &[u8]) {
        for &b in bytes {
            match b {
                b'\r' => self.line.push(b'\n'),
                b'\n' if self.cr => {}
                b => self.line.push(b),
            }
            self.cr = b == b'\r';
        }
    }
}

/// What the terminal shows: its status, its title and the transcript.
#[derive(Debug)]
pub struct Terminal<W> {
    out: W,
    app: &'static str,
    name: &'static str,
    status: String,
    title: String,
    /// A turn ran since the agent started: idle after it is done.
    worked: bool,
    /// Answer texts not printed yet: an answer is printed once what follows it is, or the turn ends.
    texts: Vec<ItemId>,
    printed: HashSet<ItemId>,
}

impl<W: Write> Terminal<W> {
    /// `app`: the agent's id, which Herdr shows the icon of; `name`: how the chat names it.
    pub fn new(out: W, app: &'static str, name: &'static str) -> Self {
        Self { out, app, name, status: String::new(), title: String::new(), worked: false, texts: Vec::new(), printed: HashSet::new() }
    }

    pub fn show(&mut self, tl: &Timeline, changes: &[Change]) {
        for change in changes {
            match *change {
                Change::Put(id) => self.put(tl, id),
                Change::Clear => {
                    (self.texts, self.printed) = (Vec::new(), HashSet::new());
                    self.line("── new conversation ──");
                }
                Change::Status if !tl.busy() => self.print_texts(tl),
                Change::Append { .. } | Change::Remove(_) | Change::Queue | Change::State | Change::Status | Change::Output(..) => {}
            }
        }
        self.status(tl);
        self.title(tl);
        let _ = self.out.flush();
    }

    fn put(&mut self, tl: &Timeline, id: ItemId) {
        let Some(item) = tl.item(id) else { return };
        let line = match &item.body {
            Body::Text { parent: None, thinking: false, .. } => {
                if !self.texts.contains(&id) && !self.printed.contains(&id) {
                    self.texts.push(id);
                }
                return;
            }
            Body::User { text, from } => {
                let from = from.as_deref().map(|f| format!("[{f}] ")).unwrap_or_default();
                format!("> {from}{}", text.lines().collect::<Vec<_>>().join("\n  "))
            }
            Body::Tool(t) if t.parent.is_none() && t.status != ToolStatus::Running => {
                let name = match &t.call {
                    Call::Known(k) => k.title.as_deref().unwrap_or(&k.name),
                    Call::Named(name) => name,
                    Call::Unknown => "a tool",
                };
                let mark = match t.status {
                    ToolStatus::Ok => "✓",
                    ToolStatus::Failed => "✗",
                    ToolStatus::Stopped | ToolStatus::Running => "(stopped)",
                };
                format!("· {name} {mark}")
            }
            Body::Notice { level, text, .. } => format!("{} {text}", if *level == Level::Info { "·" } else { "!" }),
            Body::Text { .. } | Body::Tool(_) | Body::Ask(_) => return,
        };
        if self.printed.contains(&id) {
            return;
        }
        self.print_texts(tl);
        self.printed.insert(id);
        self.line(&line);
    }

    fn print_texts(&mut self, tl: &Timeline) {
        for id in std::mem::take(&mut self.texts) {
            if let Some(Body::Text { text, .. }) = tl.item(id).map(|it| &it.body)
                && !text.trim().is_empty()
            {
                self.printed.insert(id);
                self.line(text.trim_end());
            }
        }
    }

    /// Text from the agent and other senders, with no control characters: an escape in it could set the clipboard, the
    /// status or the title.
    fn line(&mut self, text: &str) {
        let shown: String = text.chars().map(|c| if c.is_control() && c != '\n' && c != '\t' { ' ' } else { c }).collect();
        let _ = write!(self.out, "{}\r\n", shown.replace('\n', "\r\n"));
    }

    fn status(&mut self, tl: &Timeline) {
        let ask = tl.items().iter().rev().find_map(|it| match &it.body {
            Body::Ask(ask) => Some(ask),
            Body::User { .. } | Body::Text { .. } | Body::Tool(_) | Body::Notice { .. } => None,
        });
        let (state, msg) = match tl.status() {
            Status::Exited(e) if e.code != Some(0) || e.why.is_some() => ("error", e.why.as_deref()),
            Status::Busy | Status::Idle if ask.is_some() => ("blocked", ask.map(ask_title)),
            Status::Busy => {
                self.worked = true;
                ("working", None)
            }
            Status::Idle if self.worked => ("done", None),
            Status::Starting | Status::Waiting { .. } | Status::Idle | Status::Exited(_) => ("idle", None),
        };
        let status = osc7501(state, self.app, msg);
        if status != self.status {
            let _ = self.out.write_all(status.as_bytes());
            self.status = status;
        }
    }

    /// The conversation's name, else its first message, else the agent's.
    fn title(&mut self, tl: &Timeline) {
        let first = || tl.items().iter().find_map(|it| if let Body::User { text, .. } = &it.body { text.lines().next() } else { None });
        let title: String = tl.state().title.as_deref().or_else(first).unwrap_or(self.name).chars().take(TITLE_CHARS).collect();
        if title != self.title {
            let _ = self.out.write_all(osc0(&title).as_bytes());
            self.title = title;
        }
    }
}

fn ask_title(ask: &Ask) -> &str {
    match ask {
        Ask::Permission { title, .. } | Ask::Choose { title, .. } | Ask::Input { title, .. } => title,
        Ask::Question { questions } => questions.first().map_or("", |q| &q.text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_is_taken_whole_and_enter_submits_it() {
        let mut input = Input::default();
        assert_eq!(input.feed(b"\x1b[200~one\r\ntwo\x1b[20", false), []);
        assert_eq!(input.feed(b"1~\r", false), [Key::Submit("one\ntwo".into())]);
        assert_eq!(input.feed(b"caf\xc3\xa9\x7f\x7fe!\r", false), [Key::Submit("cae!".into())]);
        assert_eq!(input.feed(b"\x1b[A  \r", false), [], "an arrow is skipped, a blank line sends nothing");
        assert_eq!(input.feed(b"\x1b", false), [Key::Stop]);
        assert_eq!(input.feed(b"half\x03", false), [Key::Stop]);
        assert_eq!(input.feed(b"\r", false), [], "Ctrl-C took the line");
    }

    #[test]
    fn an_escape_or_a_newline_split_across_reads_is_one_key() {
        let mut input = Input::default();
        assert_eq!(input.feed(b"\x1b[200~a\x1b[201~\r\x1b", true), [Key::Submit("a".into())], "a full read: more follows");
        assert_eq!(input.feed(b"[200~b\x1b[201~\r", false), [Key::Submit("b".into())]);
        assert_eq!(input.feed(b"\x1b[200~one\r", false), []);
        assert_eq!(input.feed(b"\ntwo\x1b[201~\r", false), [Key::Submit("one\ntwo".into())]);
    }

    #[test]
    fn hc_sends_envelope_names_the_sender() {
        assert_eq!(envelope("<hc from=\"t7 review\" reach=\"x\">\n  look  \n</hc>\n"), ("look".into(), Some("t7 review".into())));
        assert_eq!(envelope("<hcx>no</hcx>"), ("<hcx>no</hcx>".into(), None));
        assert_eq!(envelope("<hc>plain</hc>"), ("plain".into(), None));
    }

    fn shown(term: &mut Terminal<Vec<u8>>) -> String {
        String::from_utf8(std::mem::take(&mut term.out)).expect("UTF-8")
    }

    #[test]
    fn status_says_what_the_agent_does_and_the_transcript_carries_no_escapes() {
        use crate::timeline::Done;
        let (mut tl, mut term) = (Timeline::default(), Terminal::new(Vec::new(), "pi", "Pi"));
        let step = |tl: &mut Timeline, term: &mut Terminal<Vec<u8>>| {
            let changes = tl.take_changes();
            term.show(tl, &changes);
            shown(term)
        };
        tl.ready();
        assert!(step(&mut tl, &mut term).contains("state=idle"));
        tl.start();
        let answer = tl.add_text(None, false, "evil \x1b]52;c;aGk=\x07 text");
        assert!(step(&mut tl, &mut term).contains("state=working"));
        let ask = tl.open_ask(Ask::Input { title: "Name?".into(), placeholder: None, prefill: None, multiline: false });
        assert!(step(&mut tl, &mut term).contains(&osc7501("blocked", "pi", Some("Name?"))));
        tl.close_ask(ask);
        tl.done(Done::End);
        let out = step(&mut tl, &mut term);
        assert!(out.contains("state=done") && out.contains("evil  ]52;c;aGk=  text\r\n") && !out.contains("\x1b]52"), "{out:?}");
        assert!(tl.item(answer).is_some());
        tl.exit(Some(1), Some("boom".into()));
        assert!(step(&mut tl, &mut term).contains(&osc7501("error", "pi", Some("boom"))));
    }

    #[test]
    fn status_is_osc_7501_with_its_line_in_base64() {
        assert_eq!(osc7501("blocked", "pi", Some("Allow?\nmore")), "\x1b]7501;state=blocked:app=pi:msg=QWxsb3c/\x1b\\");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(osc0("a\tb"), "\x1b]0;a b\x07");
    }
}
