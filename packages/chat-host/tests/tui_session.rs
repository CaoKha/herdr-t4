//! Continue as chat: which process is the terminal UI, and which conversation it has open.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use t4_chat_host::host::Agent;
use t4_chat_host::tui::{find, parse_etime, Dirs, Found, Proc, Processes, Refused, Terminal};

struct Fake {
    table: Vec<Proc>,
    open: Option<Vec<PathBuf>>,
    started: SystemTime,
    cwds: HashMap<u32, PathBuf>,
    resume: Option<Vec<String>>,
}

impl Processes for Fake {
    fn table(&self) -> std::io::Result<Vec<Proc>> {
        Ok(self.table.clone())
    }
    fn open_files(&self, _pids: &[u32]) -> Option<Vec<PathBuf>> {
        self.open.clone()
    }
    fn started(&self, _pid: u32) -> Option<SystemTime> {
        Some(self.started)
    }
    fn cwd(&self, pid: u32) -> Option<PathBuf> {
        self.cwds.get(&pid).cloned()
    }
    fn resume_argv(&self, _address: &str, _pids: &[u32]) -> Option<Vec<String>> {
        self.resume.clone()
    }
}

fn proc(pid: u32, ppid: u32, pgid: u32, argv: &[&str]) -> Proc {
    Proc { pid, ppid, pgid, tpgid: -1, argv: argv.iter().map(|a| (*a).to_owned()).collect() }
}

/// A computer whose terminal UI is pid 11 running `argv`, under its shell (10), none with a file open, started an hour ago.
fn fake(argv: &[&str]) -> Fake {
    let table = vec![proc(10, 1, 10, &["zsh"]), proc(11, 10, 11, argv)];
    Fake { table, open: Some(vec![]), started: SystemTime::now() - Duration::from_secs(3600), cwds: HashMap::new(), resume: None }
}

fn terminal(json: &str) -> Terminal {
    Terminal::try_from(json).expect("a terminal")
}

/// Its foreground is the agent, pid 11.
fn running(agent: &str) -> Terminal {
    terminal(&format!(r#"{{"pid": 10, "argv": ["zsh"], "foreground": {{"pid": 11, "argv": ["/usr/local/bin/{agent}"]}}}}"#))
}

struct Home(PathBuf);

impl Home {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("t4-chat-tui-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("w")).expect("a scratch folder");
        Self(std::fs::canonicalize(dir).expect("a real path"))
    }
    fn cwd(&self) -> PathBuf {
        self.0.join("w")
    }
    fn dirs(&self) -> Dirs {
        let d = &self.0;
        Dirs { claude: d.join("claude"), codex: d.join("codex"), pi: d.join("pi"), omp: d.join("omp"), agy: d.join("agy") }
    }
    fn write(&self, path: &Path, text: &str) -> PathBuf {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        std::fs::write(path, text).expect("a file");
        path.to_owned()
    }
    /// A Pi or omp session file of folder `cwd`.
    fn session(&self, path: &Path, id: &str, cwd: &Path) -> PathBuf {
        self.write(path, &format!("{{\"type\":\"session\",\"id\":\"{id}\",\"cwd\":\"{}\"}}\n", cwd.display()))
    }
    /// A Codex rollout of folder `cwd`; `source` its session_meta's.
    fn rollout(&self, name: &str, id: &str, cwd: &Path, source: &str) -> PathBuf {
        let line = format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"cwd\":\"{}\",\"source\":{source}}}}}\n", cwd.display());
        self.write(&self.dirs().codex.join("sessions/2026/12/19").join(name), &line)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn found(agent: Agent, t: &Terminal, h: &Home, os: &Fake) -> Result<Found, Refused> {
    find(agent, t, &h.cwd(), &h.dirs(), os)
}

fn session(agent: Agent, h: &Home, os: &Fake) -> Result<Option<String>, Refused> {
    found(agent, &running(agent.id()), h, os).map(|f| f.session)
}

#[test]
fn claude_continues_the_session_its_process_registered() {
    let h = Home::new();
    let os = fake(&["claude"]);
    let d = h.dirs();
    h.write(&d.claude.join("sessions/11.json"), &format!(r#"{{"sessionId": "s-1", "cwd": "{}"}}"#, h.cwd().display()));
    let none = found(Agent::Claude, &running("claude"), &h, &os).expect("found");
    assert_eq!(none, Found { pid: 11, session: None, in_command: false }, "no transcript yet: a new chat");
    let project: String = h.cwd().to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let transcript = h.write(&d.claude.join("projects").join(project).join("s-1.jsonl"), "{\"type\":\"user\"}\n");
    assert_eq!(session(Agent::Claude, &h, &os).expect("found").as_deref(), Some("s-1"));
    h.write(&transcript, "{\"type\":\"repl-mode\",\"replMode\":true}\n");
    assert!(matches!(session(Agent::Claude, &h, &os), Err(Refused::CodeMode)));
    std::fs::remove_file(d.claude.join("sessions/11.json")).expect("removed");
    assert!(matches!(session(Agent::Claude, &h, &os), Err(Refused::Unregistered)));
}

#[test]
fn the_tui_under_a_terminal_command_is_the_one_in_its_foreground_group() {
    let h = Home::new();
    let shell = terminal(r#"{"pid": 10, "argv": ["fish", "-ic", "pi; exec fish -i"]}"#);
    let mut top = proc(10, 1, 10, &["fish", "-ic"]);
    top.tpgid = 10;
    // The agent runs under node; a background pi in another group isn't the TUI on screen.
    let table = vec![top, proc(11, 10, 10, &["node", "/opt/pi/bin/pi"]), proc(12, 11, 10, &["git"]), proc(13, 10, 13, &["pi"])];
    let at = |table: Vec<Proc>| Fake { table, ..fake(&[]) };
    let one = found(Agent::Pi, &shell, &h, &at(table.clone())).expect("found");
    assert_eq!((one.pid, one.in_command), (11, true));
    let two = [table.clone(), vec![proc(14, 10, 10, &["pi"])]].concat();
    assert!(matches!(found(Agent::Pi, &shell, &h, &at(two)), Err(Refused::Several(_, p)) if p == [11, 14]));
    assert!(matches!(found(Agent::Codex, &shell, &h, &at(table)), Err(Refused::NoAgent(_))));
    // A pid Herdr names that this computer doesn't run (another machine's) is never the one stopped.
    assert!(matches!(found(Agent::Pi, &running("pi"), &h, &at(vec![])), Err(Refused::NoAgent(_))));
}

#[test]
fn pi_continues_the_one_session_of_its_folder_since_it_started() {
    let h = Home::new();
    let d = h.dirs();
    let os = fake(&["pi"]);
    assert_eq!(session(Agent::Pi, &h, &os).expect("found"), None, "none yet: a new chat");
    let mine = h.session(&d.pi.join("--w--/2026_a.jsonl"), "a", &h.cwd());
    h.session(&d.pi.join("--x--/2026_b.jsonl"), "b", Path::new("/elsewhere"));
    let path = Some(mine.to_string_lossy().into_owned());
    assert_eq!(session(Agent::Pi, &h, &os).expect("found"), path);
    // Written before it started: not this TUI's.
    let later = Fake { started: SystemTime::now() + Duration::from_secs(60), ..fake(&["pi"]) };
    assert_eq!(session(Agent::Pi, &h, &later).expect("found"), None);
    h.session(&d.pi.join("--w--/2026_c.jsonl"), "c", &h.cwd());
    assert!(matches!(session(Agent::Pi, &h, &os), Err(Refused::Unclear(_, 2))));
    // The file it names, or has open, settles it.
    assert_eq!(session(Agent::Pi, &h, &fake(&["pi", "--session", "../pi/--w--/2026_a.jsonl"])).expect("found"), path);
    let open = Fake { open: Some(vec![mine.clone()]), ..fake(&["pi"]) };
    assert_eq!(session(Agent::Pi, &h, &open).expect("found"), path);
    // Pi overwrites its argv with its title, so the terminal's OSC 7577 resume command names the session.
    let shadowed = Fake { started: SystemTime::now() + Duration::from_secs(60), resume: Some(vec!["pi".to_owned(), "--session".to_owned(), "a".to_owned()]), ..fake(&["pi"]) };
    assert_eq!(session(Agent::Pi, &h, &shadowed).expect("found"), path);
    let missing = Fake { resume: Some(vec!["pi".to_owned(), "--session".to_owned(), "gone".to_owned()]), ..fake(&["pi"]) };
    assert!(matches!(session(Agent::Pi, &h, &missing), Err(Refused::Resumed(_))));
}

#[test]
fn a_guess_by_folder_is_refused_where_it_could_be_another_programs_conversation() {
    let h = Home::new();
    let d = h.dirs();
    // Another Pi in the folder (busy, or a chat's) writes there: this one's empty, its file could be taken for this one's.
    h.session(&d.pi.join("--w--/2026_b.jsonl"), "b", &h.cwd());
    let mut os = fake(&["pi"]);
    os.table.push(proc(20, 1, 20, &["node", "/opt/pi/bin/pi", "--mode", "rpc"]));
    os.cwds.insert(20, h.cwd());
    assert!(matches!(session(Agent::Pi, &h, &os), Err(Refused::Rival(_))));
    // One elsewhere doesn't count.
    os.cwds.insert(20, PathBuf::from("/elsewhere"));
    assert!(session(Agent::Pi, &h, &os).is_ok());
    // A resumed one that hasn't written since: which conversation can't be told.
    let resumed = fake(&["pi", "-c"]);
    std::fs::remove_file(d.pi.join("--w--/2026_b.jsonl")).expect("removed");
    assert!(matches!(session(Agent::Pi, &h, &resumed), Err(Refused::Resumed(_))));
}

#[test]
fn omp_continues_by_its_session_id_and_needs_a_message_first() {
    let h = Home::new();
    let d = h.dirs();
    assert!(matches!(session(Agent::Omp, &h, &fake(&["omp"])), Err(Refused::NoMessageYet(_))));
    let file = h.session(&d.omp.join("w/2026_o1.jsonl"), "o-1", &h.cwd());
    let open = Fake { open: Some(vec![file]), ..fake(&["omp"]) };
    assert_eq!(session(Agent::Omp, &h, &open).expect("found").as_deref(), Some("o-1"));
}

#[test]
fn codex_continues_the_rollout_it_has_open_else_its_folders_one_main_thread() {
    let h = Home::new();
    let held = h.rollout("rollout-x-t1.jsonl", "t-1", Path::new("/elsewhere"), "\"cli\"");
    h.rollout("rollout-y-t2.jsonl", "t-2", &h.cwd(), "\"cli\"");
    h.rollout("rollout-z-t3.jsonl", "t-3", Path::new("/elsewhere"), "\"cli\"");
    // A sub-agent's thread of the same folder isn't the conversation.
    h.rollout("rollout-s-t4.jsonl", "t-4", &h.cwd(), "{\"subagent\":{}}");
    assert_eq!(session(Agent::Codex, &h, &fake(&["codex"])).expect("found").as_deref(), Some("t-2"));
    let open = Fake { open: Some(vec![held]), ..fake(&["codex"]) };
    assert_eq!(session(Agent::Codex, &h, &open).expect("found").as_deref(), Some("t-1"));
    assert!(matches!(session(Agent::Codex, &h, &fake(&["codex", "resume", "t-9"])), Err(Refused::Resumed(_))));
    h.rollout("rollout-w-t5.jsonl", "t-5", &h.cwd(), "\"cli\"");
    assert!(matches!(session(Agent::Codex, &h, &fake(&["codex"])), Err(Refused::Unclear(_, 2))));
}

#[test]
fn antigravity_continues_the_conversation_it_has_open_only() {
    let h = Home::new();
    let d = h.dirs();
    std::fs::create_dir_all(&d.agy).expect("its folder");
    let at = |files: &[&str]| Fake { open: Some(files.iter().map(|f| d.agy.join(f)).collect()), ..fake(&["agy"]) };
    assert_eq!(session(Agent::Agy, &h, &at(&["a1.db", "a1.db-wal"])).expect("found").as_deref(), Some("a1"));
    assert_eq!(session(Agent::Agy, &h, &at(&[])).expect("found"), None);
    assert!(matches!(session(Agent::Agy, &h, &at(&["a1.db", "a2.db"])), Err(Refused::Unclear(_, 2))));
    let blind = Fake { open: None, ..fake(&["agy"]) };
    assert!(matches!(session(Agent::Agy, &h, &blind), Err(Refused::Unclear(_, 0))));
}

#[test]
fn devin_and_a_terminal_with_no_process_are_refused() {
    let h = Home::new();
    assert!(matches!(session(Agent::Devin, &h, &fake(&["devin"])), Err(Refused::Devin)));
    assert!(Terminal::try_from(r#"{"pid": 0}"#).is_err());
    // No foreground: its own program stands in.
    let own = terminal(r#"{"pid": 11, "argv": ["claude"]}"#);
    h.write(&h.dirs().claude.join("sessions/11.json"), r#"{"sessionId": "s"}"#);
    assert_eq!(found(Agent::Claude, &own, &h, &fake(&["claude"])).expect("found").pid, 11);
}

#[test]
fn ps_elapsed_times_read_as_durations() {
    let s = |n| Some(Duration::from_secs(n));
    assert_eq!([parse_etime("05:07"), parse_etime(" 02:05:07\n"), parse_etime("3-02:05:07")], [s(307), s(7507), s(3 * 86_400 + 7507)]);
    assert_eq!([parse_etime(""), parse_etime("7"), parse_etime("x:01")], [None, None, None]);
}
