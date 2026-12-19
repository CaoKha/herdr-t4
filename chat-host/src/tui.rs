//! Continue as chat: the agent's terminal UI in a terminal, and the conversation it has open, so a chat can take it over.
//! A conversation only a guess names is refused when the guess could be another program's: two writers would share it.
use crate::host::Agent;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

/// How far back a TUI's sessions are looked for when its start can't be read, and how early before its start one counts.
const UNKNOWN_START: Duration = Duration::from_secs(86_400);
const START_SLACK: Duration = Duration::from_secs(5);
/// How much of a session file's first line is read for its header.
const HEADER_BYTES: u64 = 64 * 1024;
/// How long `ps` or `lsof` may take: `lsof` can hang on a dead network mount.
const TOOL_WITHIN: Duration = Duration::from_secs(5);

/// A process from the table, with its argv (`ps` splits it at spaces where `/proc` can't be read).
#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub pgid: u32,
    /// The foreground group of its terminal, -1 without one.
    pub tpgid: i32,
    pub argv: Vec<String>,
}

/// What the computer tells of its processes: the OS, or a fake in tests.
pub trait Processes {
    fn table(&self) -> std::io::Result<Vec<Proc>>;
    /// The files these processes have open; None when this computer can't tell.
    fn open_files(&self, pids: &[u32]) -> Option<Vec<PathBuf>>;
    fn started(&self, pid: u32) -> Option<SystemTime>;
    fn cwd(&self, pid: u32) -> Option<PathBuf>;
    /// The argv of the OSC 7577 resume command the terminal reported, when one of `pids` owns it.
    fn resume_argv(&self, address: &str, pids: &[u32]) -> Option<Vec<String>>;
}

/// A program a terminal runs, as Herdr reports it.
#[derive(Debug, Clone, Deserialize)]
pub struct Launched {
    pub pid: u32,
    #[serde(default)]
    pub argv: Vec<String>,
}

/// A terminal from its `hc get --json`: its address, foreground program, and its own (the command it started with).
#[derive(Debug, Clone)]
pub struct Terminal {
    address: String,
    foreground: Launched,
    own: Option<Launched>,
}

#[derive(Deserialize)]
struct HcGet {
    #[serde(default)]
    address: String,
    pid: Option<u32>,
    #[serde(default)]
    argv: Vec<String>,
    foreground: Option<Launched>,
}

impl TryFrom<&str> for Terminal {
    type Error = Refused;
    fn try_from(json: &str) -> Result<Self, Refused> {
        let g: HcGet = serde_json::from_str(json).map_err(|_| Refused::NoProcess)?;
        let own = g.pid.filter(|&p| p > 0).map(|pid| Launched { pid, argv: g.argv });
        let foreground = g.foreground.filter(|f| f.pid > 0).or_else(|| own.clone()).ok_or(Refused::NoProcess)?;
        Ok(Self { address: g.address, foreground, own })
    }
}

/// The TUI's process and its conversation: None when it has none yet, and a new chat takes its place. `in_command`: it
/// runs under the terminal's own command, which goes on once it quits.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    pub pid: u32,
    pub session: Option<String>,
    pub in_command: bool,
}

/// Why a terminal UI can't continue as a chat.
#[derive(Debug)]
pub enum Refused {
    NoProcess,
    Table(std::io::Error),
    NoAgent(Agent),
    Several(Agent, Vec<u32>),
    Devin,
    Unregistered,
    CodeMode,
    NoMessageYet(Agent),
    /// It was started on a conversation it hasn't written since, so which one can't be told.
    Resumed(Agent),
    /// Another of the agent's programs runs in its folder: a conversation found by folder could be that one's.
    Rival(Agent),
    /// Which of these conversations it has open can't be told; 0 where this computer can't read open files.
    Unclear(Agent, usize),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProcess => f.write_str("the terminal reports no process"),
            Self::Table(e) => write!(f, "can't read the process table: {e}"),
            Self::NoAgent(a) => write!(f, "no {} process in the terminal", a.id()),
            Self::Several(a, pids) => write!(f, "{} {} processes in the terminal ({pids:?}): not sure which is the terminal UI, so none is stopped", pids.len(), a.id()),
            Self::Devin => f.write_str("Devin's terminal UI can't continue as a chat: use /resume in a new Devin chat"),
            Self::Unregistered => f.write_str("Claude Code didn't register this process (no sessions/<pid>.json)"),
            Self::CodeMode => f.write_str("this Claude Code session runs in Code Mode, which Claude Code resumes only in its terminal: keep it there"),
            Self::NoMessageYet(a) => write!(f, "{} has no conversation in this folder yet: send it a message first", a.id()),
            Self::Resumed(a) => write!(f, "can't tell which conversation this {} resumed until it writes to it: send it a message first", a.id()),
            Self::Rival(a) => write!(f, "another {} runs in this folder, so its conversation can't be told from this one's: use /resume in a new chat", a.id()),
            Self::Unclear(a, 0) => write!(f, "this computer can't tell which conversation {} has open: use /resume in a new chat", a.id()),
            Self::Unclear(a, n) => write!(f, "{n} {} conversations could be this terminal UI's: use /resume in a new chat", a.id()),
        }
    }
}

/// Where each agent keeps its conversations.
#[derive(Debug, Clone)]
pub struct Dirs {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub pi: PathBuf,
    pub omp: PathBuf,
    pub agy: PathBuf,
}

impl Dirs {
    /// As each agent finds them, from the environment.
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = var("HOME").unwrap_or_default();
        let omp_xdg = var("XDG_DATA_HOME").filter(|_| var("PI_CODING_AGENT_DIR").is_none()).map(|d| d.join("omp")).filter(|d| d.exists());
        let omp_agent = var("PI_CODING_AGENT_DIR").unwrap_or_else(|| home.join(var("PI_CONFIG_DIR").unwrap_or_else(|| ".omp".into())).join("agent"));
        Self {
            claude: var("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.join(".claude")),
            codex: var("CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
            pi: var("PI_CODING_AGENT_DIR").unwrap_or_else(|| home.join(".pi/agent")).join("sessions"),
            omp: omp_xdg.unwrap_or(omp_agent).join("sessions"),
            agy: home.join(".gemini/antigravity-cli/conversations"),
        }
    }
}

/// The TUI as `find` sees it: its process, the processes under it, its argv and the folder its conversation is of.
struct Tui<'a> {
    agent: Agent,
    tree: Vec<u32>,
    argv: Vec<String>,
    cwd: PathBuf,
    since: SystemTime,
    table: &'a [Proc],
}

impl Tui<'_> {
    /// Whether its command line starts it on an earlier conversation.
    fn resumed(&self, flags: &[&str]) -> bool {
        self.argv.iter().skip(1).any(|a| flags.contains(&a.as_str()) || flags.iter().any(|f| f.starts_with("--") && a.starts_with(&format!("{f}="))))
    }

    /// The value of `flag` on its command line.
    fn flag(&self, flag: &str) -> Option<&str> {
        flag_of(&self.argv, flag)
    }

    /// Refused when another of the agent's programs (not one above or under the TUI) runs in its folder.
    fn alone(&self, os: &impl Processes) -> Result<(), Refused> {
        let mut mine: HashSet<u32> = self.tree.iter().copied().collect();
        let by_pid: HashMap<u32, &Proc> = self.table.iter().map(|p| (p.pid, p)).collect();
        let mut up = by_pid.get(&self.tree[0]).map(|p| p.ppid);
        while let Some(pid) = up.filter(|p| mine.insert(*p)) {
            up = by_pid.get(&pid).map(|p| p.ppid);
        }
        let rival = self.table.iter().filter(|p| !mine.contains(&p.pid) && runs(p, self.agent.id())).any(|p| os.cwd(p.pid).is_some_and(|c| real(&c) == self.cwd));
        if rival { Err(Refused::Rival(self.agent)) } else { Ok(()) }
    }
}

/// The `agent`'s terminal UI in `terminal`, and the conversation it has open in folder `cwd`.
pub fn find(agent: Agent, terminal: &Terminal, cwd: &Path, dirs: &Dirs, os: &impl Processes) -> Result<Found, Refused> {
    if agent == Agent::Devin {
        return Err(Refused::Devin);
    }
    let table = os.table().map_err(Refused::Table)?;
    let kids = children(&table);
    let (pid, in_command) = tui_process(agent, terminal, &table, &kids)?;
    let argv = table.iter().find(|p| p.pid == pid).map(|p| p.argv.clone()).unwrap_or_default();
    let since = os.started(pid).unwrap_or_else(|| SystemTime::now() - UNKNOWN_START) - START_SLACK;
    let tui = Tui { agent, tree: tree(&kids, pid), argv, cwd: real(cwd), since, table: &table };
    let open = os.open_files(&tui.tree);
    let resume = if matches!(agent, Agent::Pi | Agent::Omp) { os.resume_argv(&terminal.address, &tui.tree) } else { None };
    let session = match agent {
        Agent::Claude => claude(&dirs.claude, &tui)?,
        Agent::Codex => codex(&dirs.codex, &tui, open, os)?,
        Agent::Pi => header_session(&dirs.pi, &tui, open, resume.as_deref(), os)?.map(|(file, _)| file.to_string_lossy().into_owned()),
        Agent::Omp => Some(header_session(&dirs.omp, &tui, open, resume.as_deref(), os)?.ok_or(Refused::NoMessageYet(agent))?.1),
        Agent::Agy => agy(&dirs.agy, open)?,
        Agent::Devin => unreachable!("refused above"),
    };
    Ok(Found { pid, session, in_command })
}

/// A program's name: its path's last part, without a script's extension (`…/cli.js` → `cli`).
fn program_name(p: &str) -> &str {
    let name = p.rsplit(['/', '\\']).next().unwrap_or(p);
    [".js", ".mjs", ".cjs", ".ts", ".exe", ".cmd"].iter().find_map(|ext| name.strip_suffix(ext)).unwrap_or(name)
}

/// Whether a process runs the agent: its program, else an interpreter's script (`node …/bin/pi`).
fn runs(p: &Proc, command: &str) -> bool {
    let arg = |i: usize| p.argv.get(i).map_or("", |a| program_name(a));
    arg(0) == command || (matches!(arg(0), "node" | "bun") && arg(1) == command)
}

/// The TUI, and whether it runs under the terminal's command: the terminal's foreground or own program when its argv
/// names the agent, else the one process under the foreground, in its foreground group, that runs it (a terminal whose
/// own command started the agent). An agent under another (a launcher running the real one) is that one; two are
/// refused, as the caller stops the one found. Only a process of this computer's table is ever named.
fn tui_process(agent: Agent, terminal: &Terminal, table: &[Proc], kids: &HashMap<u32, Vec<&Proc>>) -> Result<(u32, bool), Refused> {
    let command = agent.id();
    let named = |l: &Launched| l.argv.iter().take(2).any(|a| program_name(a) == command) && table.iter().any(|p| p.pid == l.pid);
    if let Some(l) = [Some(&terminal.foreground), terminal.own.as_ref()].into_iter().flatten().find(|l| named(l)) {
        return Ok((l.pid, false));
    }
    let top = table.iter().find(|p| p.pid == terminal.foreground.pid).ok_or(Refused::NoAgent(agent))?;
    let group = u32::try_from(top.tpgid).ok().filter(|&g| g > 0).unwrap_or(top.pgid);
    let mut found = Vec::new();
    let mut seen = HashSet::from([top.pid]);
    let mut todo = vec![top.pid];
    while let Some(pid) = todo.pop() {
        for c in kids.get(&pid).into_iter().flatten().filter(|c| seen.insert(c.pid)) {
            if c.pgid == group && runs(c, command) {
                found.push(c.pid);
            } else {
                todo.push(c.pid);
            }
        }
    }
    found.sort_unstable();
    match found[..] {
        [] => Err(Refused::NoAgent(agent)),
        [pid] => Ok((pid, true)),
        _ => Err(Refused::Several(agent, found)),
    }
}

fn children(table: &[Proc]) -> HashMap<u32, Vec<&Proc>> {
    let mut kids: HashMap<u32, Vec<&Proc>> = HashMap::new();
    table.iter().filter(|p| p.pid != p.ppid).for_each(|p| kids.entry(p.ppid).or_default().push(p));
    kids
}

/// `pid` and every process under it.
fn tree(kids: &HashMap<u32, Vec<&Proc>>, pid: u32) -> Vec<u32> {
    let mut out = vec![pid];
    let mut seen = HashSet::from([pid]);
    let mut i = 0;
    while let Some(&p) = out.get(i) {
        out.extend(kids.get(&p).into_iter().flatten().map(|c| c.pid).filter(|c| seen.insert(*c)));
        i += 1;
    }
    out
}

fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned())
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// A file's first line, up to `HEADER_BYTES`, as JSON.
fn first_line(file: &Path) -> Option<serde_json::Value> {
    let mut line = String::new();
    BufReader::new(std::fs::File::open(file).ok()?.take(HEADER_BYTES)).read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok()
}

/// Claude Code registers each live process in `sessions/<pid>.json`; its transcript is written with its first message.
fn claude(config: &Path, tui: &Tui) -> Result<Option<String>, Refused> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Registered {
        session_id: String,
        cwd: Option<PathBuf>,
    }
    let (id, folder) = tui
        .tree
        .iter()
        .find_map(|pid| {
            let r: Registered = serde_json::from_slice(&std::fs::read(config.join(format!("sessions/{pid}.json"))).ok()?).ok()?;
            Some((r.session_id, r.cwd.map_or_else(|| tui.cwd.clone(), |c| real(&c))))
        })
        .ok_or(Refused::Unregistered)?;
    let transcript = crate::claude::history::transcript(config, &folder, &id);
    let Some(transcript) = transcript else { return Ok(None) };
    let code_mode = std::fs::File::open(&transcript).is_ok_and(|f| {
        BufReader::new(f).lines().map_while(Result::ok).filter(|l| l.contains("\"repl-mode\"")).any(|l| {
            serde_json::from_str::<serde_json::Value>(&l).is_ok_and(|r| r["type"] == "repl-mode" && r["replMode"] == true)
        })
    });
    if code_mode { Err(Refused::CodeMode) } else { Ok(Some(id)) }
}

/// Codex's thread: the rollout its TUI has open, else (a TUI on the shared daemon leaves the file to it) the one of its
/// folder written since it started. A sub-agent's thread, in a rollout of its own, isn't the conversation.
fn codex(home: &Path, tui: &Tui, open: Option<Vec<PathBuf>>, os: &impl Processes) -> Result<Option<String>, Refused> {
    let rollout = |p: &Path| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rollout-") && n.ends_with(".jsonl"));
    let threads = |files: Vec<PathBuf>| -> BTreeSet<String> { files.iter().filter(|p| rollout(p)).filter_map(|p| codex_meta(p)).filter(|m| !m.subagent).map(|m| m.id).collect() };
    let held = threads(open.into_iter().flatten().collect());
    if !held.is_empty() {
        return one(Agent::Codex, held);
    }
    if tui.resumed(&["resume", "fork", "-C", "--cd"]) {
        return Err(Refused::Resumed(Agent::Codex));
    }
    tui.alone(os)?;
    let sessions = home.join("sessions");
    let recent = walk(&sessions, 3).filter(|p| rollout(p) && modified(p).is_some_and(|m| m >= tui.since));
    let here: Vec<PathBuf> = recent.filter(|p| codex_meta(p).is_some_and(|m| real(&m.cwd) == tui.cwd)).collect();
    one(Agent::Codex, threads(here))
}

/// None, the one, or refused.
fn one(agent: Agent, ids: BTreeSet<String>) -> Result<Option<String>, Refused> {
    match ids.len() {
        0 | 1 => Ok(ids.into_iter().next()),
        n => Err(Refused::Unclear(agent, n)),
    }
}

struct CodexMeta {
    id: String,
    cwd: PathBuf,
    subagent: bool,
}

/// A rollout's thread, from its first line, `session_meta`.
fn codex_meta(file: &Path) -> Option<CodexMeta> {
    let v = first_line(file)?;
    (v["type"] == "session_meta").then_some(())?;
    let p = &v["payload"];
    Some(CodexMeta { id: p["id"].as_str()?.to_owned(), cwd: PathBuf::from(p["cwd"].as_str()?), subagent: p["source"].is_object() })
}

/// Pi's and omp's: the file its `--session` names or the terminal's OSC 7577 resume command names, else the session file
/// under `root` it has open, else the one of its folder written since it started.
fn header_session(root: &Path, tui: &Tui, open: Option<Vec<PathBuf>>, resume: Option<&[String]>, os: &impl Processes) -> Result<Option<(PathBuf, String)>, Refused> {
    let root = real(root);
    let with_id = |p: PathBuf| header(&p).map(|(id, folder)| (p, id, folder));
    let resolve = |raw: &str| -> Option<(PathBuf, String)> {
        let path = real(&tui.cwd.join(raw));
        if let Some((id, _)) = header(&path) {
            return Some((path, id));
        }
        if raw.contains('/') || raw.contains('\\') || raw.ends_with(".jsonl") {
            return None;
        }
        walk(&root, 1)
            .filter(|p| session_file(p))
            .filter_map(|p| header(&p).map(|(id, _)| (p, id)))
            .find(|(_, id)| id == raw)
    };
    if let Some(raw) = tui.flag("--session").or_else(|| resume.and_then(|argv| flag_of(argv, "--session"))) {
        return resolve(raw).map(|(path, id)| Some((path, id))).ok_or(Refused::Resumed(tui.agent));
    }
    let opened: BTreeSet<PathBuf> = open.into_iter().flatten().filter(|p| p.starts_with(&root) && session_file(p)).collect();
    let mut opened: Vec<_> = opened.into_iter().filter_map(with_id).collect();
    if opened.len() > 1 {
        return Err(Refused::Unclear(tui.agent, opened.len()));
    }
    if let Some((p, id, _)) = opened.pop() {
        return Ok(Some((p, id)));
    }
    if tui.resumed(&["-c", "--continue", "-r", "--resume", "--session", "--fork"]) {
        return Err(Refused::Resumed(tui.agent));
    }
    tui.alone(os)?;
    let mut recent: Vec<_> = walk(&root, 1)
        .filter(|p| session_file(p) && modified(p).is_some_and(|m| m >= tui.since))
        .filter_map(with_id)
        .filter(|(_, _, folder)| real(folder) == tui.cwd)
        .collect();
    if recent.len() > 1 {
        return Err(Refused::Unclear(tui.agent, recent.len()));
    }
    Ok(recent.pop().map(|(p, id, _)| (p, id)))
}

/// A session file's name: `<time>_<id>.jsonl`.
fn session_file(p: &Path) -> bool {
    p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".jsonl")).is_some_and(|stem| stem.split('_').count() == 2)
}

/// A session file's id and folder, from its first line.
fn header(file: &Path) -> Option<(String, PathBuf)> {
    let h = first_line(file)?;
    (h["type"] == "session").then_some(())?;
    Some((h["id"].as_str()?.to_owned(), PathBuf::from(h["cwd"].as_str()?)))
}

/// Antigravity's conversation: the SQLite file it has open (`<id>.db`, or one of SQLite's beside it). No guess where
/// open files can't be read: a conversation's folder is inside agy's own database.
fn agy(conversations: &Path, open: Option<Vec<PathBuf>>) -> Result<Option<String>, Refused> {
    let folder = real(conversations);
    let open = open.ok_or(Refused::Unclear(Agent::Agy, 0))?;
    let ids = open
        .iter()
        .filter(|p| p.parent() == Some(folder.as_path()))
        .filter_map(|p| p.file_name()?.to_str())
        .filter_map(|n| ["", "-wal", "-shm", "-journal"].iter().find_map(|s| n.strip_suffix(s)?.strip_suffix(".db")))
        .map(str::to_owned)
        .collect();
    one(Agent::Agy, ids)
}

/// Every file under `root`, down to `depth` folders.
fn walk(root: &Path, depth: usize) -> impl Iterator<Item = PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![(root.to_owned(), 0)];
    while let Some((dir, d)) = todo.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if d < depth {
                    todo.push((p, d + 1));
                }
            } else {
                out.push(p);
            }
        }
    }
    out.into_iter()
}

/// `ps -o etime`'s `[[dd-]hh:]mm:ss`.
pub fn parse_etime(etime: &str) -> Option<Duration> {
    let etime = etime.trim();
    let (days, clock) = match etime.split_once('-') {
        Some((d, c)) => (d.parse::<u64>().ok()?, c),
        None => (0, etime),
    };
    let parts: Vec<u64> = clock.split(':').map(str::parse).collect::<Result<_, _>>().ok()?;
    (2..=3).contains(&parts.len()).then_some(())?;
    Some(Duration::from_secs(days * 86_400 + parts.iter().fold(0, |a, x| a * 60 + x)))
}

/// A tool's output, or an error once it has run `TOOL_WITHIN`, when it is killed.
fn output_within(command: &mut Command) -> std::io::Result<Output> {
    let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(child.wait_with_output()));
    rx.recv_timeout(TOOL_WITHIN).unwrap_or_else(|_| {
        // SAFETY: kill(2) on the child's pid, which it keeps until it is waited for.
        unsafe { libc::kill(pid.cast_signed(), libc::SIGKILL) };
        Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "took too long"))
    })
}

/// This computer's processes: `ps`, with Linux's `/proc` for whole argvs, open files and folders, `lsof` elsewhere.
pub struct Os;

impl Os {
    fn ps(args: &[&str]) -> std::io::Result<String> {
        let out = output_within(Command::new("ps").args(args))?;
        if !out.status.success() {
            return Err(std::io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// A process's whole argv (Linux): `ps` cuts it at spaces.
    fn argv(pid: u32) -> Option<Vec<String>> {
        let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        let argv: Vec<String> = raw.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
        (!argv.is_empty()).then_some(argv)
    }

    /// The names `lsof` lists for these processes: `-b -w` keeps it from blocking on a dead mount, and it exits 1 when a
    /// pid has nothing to list, its output still counting.
    fn lsof(args: &[&str]) -> Option<Vec<PathBuf>> {
        let out = output_within(Command::new("lsof").args(["-b", "-w"]).args(args)).ok()?;
        Some(String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.strip_prefix('n')).map(PathBuf::from).collect())
    }
}

impl Processes for Os {
    fn table(&self) -> std::io::Result<Vec<Proc>> {
        let lines: HashMap<u32, String> = Self::ps(&["-A", "-ww", "-o", "pid=,args="])?
            .lines()
            .filter_map(|l| {
                let (pid, rest) = l.trim_start().split_once(' ')?;
                Some((pid.parse().ok()?, rest.to_owned()))
            })
            .collect();
        let procs = Self::ps(&["-A", "-o", "pid=,ppid=,pgid=,tpgid="])?
            .lines()
            .filter_map(|l| {
                let mut f = l.split_whitespace().map(str::parse);
                let (pid, ppid, pgid, tpgid) = (f.next()?.ok()?, f.next()?.ok()?, f.next()?.ok()?, l.split_whitespace().nth(3)?.parse().ok()?);
                let argv = Self::argv(pid).unwrap_or_else(|| lines.get(&pid).map_or_else(Vec::new, |l| l.split_whitespace().map(str::to_owned).collect()));
                Some(Proc { pid, ppid, pgid, tpgid, argv })
            })
            .collect();
        Ok(procs)
    }

    fn open_files(&self, pids: &[u32]) -> Option<Vec<PathBuf>> {
        if cfg!(target_os = "linux") {
            let fds = pids.iter().flat_map(|pid| std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten());
            return Some(fds.filter_map(|e| std::fs::read_link(e.path()).ok()).collect());
        }
        Self::lsof(&["-p", &pids.iter().map(u32::to_string).collect::<Vec<_>>().join(","), "-Fn"])
    }

    fn started(&self, pid: u32) -> Option<SystemTime> {
        SystemTime::now().checked_sub(parse_etime(&Self::ps(&["-o", "etime=", "-p", &pid.to_string()]).ok()?)?)
    }

    fn cwd(&self, pid: u32) -> Option<PathBuf> {
        if cfg!(target_os = "linux") {
            return std::fs::read_link(format!("/proc/{pid}/cwd")).ok();
        }
        Self::lsof(&["-a", "-d", "cwd", "-p", &pid.to_string(), "-Fn"])?.into_iter().next()
    }

    fn resume_argv(&self, address: &str, pids: &[u32]) -> Option<Vec<String>> {
        if address.is_empty() || pids.is_empty() {
            return None;
        }
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let mut roots = Vec::new();
        if let Some(state) = std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
            roots.push(PathBuf::from(state).join("herdr-core"));
        }
        roots.push(home.join(".local/state/herdr-core"));
        roots.push(home.join("Library/Application Support/herdr-core"));
        roots.into_iter().find_map(|dir| {
            std::fs::read_dir(dir).ok()?.flatten().find_map(|entry| {
                let text = std::fs::read_to_string(entry.path().join("terminals.json")).ok()?;
                resume_argv_in(&text, address, pids)
            })
        })
    }
}

/// The value of `flag` in `argv`.
fn flag_of<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    let prefix = format!("{flag}=");
    argv.iter().position(|a| a == flag).and_then(|i| argv.get(i + 1)).map(String::as_str).or_else(|| argv.iter().find_map(|a| a.strip_prefix(&prefix)))
}

/// The argv of the resume command a terminal's process tree reported, from the core's `terminals.json`.
fn resume_argv_in(text: &str, address: &str, pids: &[u32]) -> Option<Vec<String>> {
    let state: serde_json::Value = serde_json::from_str(text).ok()?;
    let terminal = state.get("terminals")?.as_object()?.values().find(|t| t.get("address").and_then(serde_json::Value::as_str) == Some(address))?;
    let words = terminal.get("resume")?.get("words")?.as_object()?;
    for pid in pids {
        let Some(word) = words.get(&pid.to_string()) else { continue };
        let Some(record) = word.get("record") else { continue };
        let argv: Vec<String> = record.get("argv")?.as_array()?.iter().filter_map(|arg| arg.as_str().map(str::to_owned)).collect();
        if !argv.is_empty() {
            return Some(argv);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::resume_argv_in;

    #[test]
    fn resume_argv_reads_the_processes_resume_command() {
        let text = r#"{"terminals":{"1":{"address":"t7","resume":{"words":{"42":{"record":{"argv":["pi","--session","s-1"]}},"43":{"record":{"argv":["bash"]}}}}}}}"#;
        assert_eq!(resume_argv_in(text, "t7", &[42]), Some(vec!["pi".to_owned(), "--session".to_owned(), "s-1".to_owned()]));
        assert_eq!(resume_argv_in(text, "t7", &[43]), Some(vec!["bash".to_owned()]));
        assert_eq!(resume_argv_in(text, "t8", &[42]), None);
        assert_eq!(resume_argv_in(text, "t7", &[44]), None);
    }
}
