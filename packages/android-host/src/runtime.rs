use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

use crate::input::{InputAction, adb_input_args};
use crate::render::{DeviceSize, png_size};
use crate::state::{Connect, Session};
use crate::tools::{
    AdbState, Avd, boot_completed, parse_adb_devices, parse_avd_name, parse_avds,
    parse_boot_avd_name, parse_sdk,
};

const LIST_TIMEOUT: Duration = Duration::from_secs(15);
const ADB_TIMEOUT: Duration = Duration::from_secs(10);
const STOP_TIMEOUT: Duration = Duration::from_secs(30);
const START_TIMEOUT: Duration = Duration::from_secs(300);
const ATTACH_BOOT_TIMEOUT: Duration = Duration::from_secs(30);
const START_BOOT_TIMEOUT: Duration = Duration::from_secs(120);
const AFTER_START_WAIT: Duration = Duration::from_secs(30);
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(10);
const INPUT_TIMEOUT: Duration = Duration::from_secs(5);
const SHELL_TIMEOUT: Duration = Duration::from_secs(3);
const BOOT_POLL: Duration = Duration::from_millis(300);
const READER_GRACE: Duration = Duration::from_millis(500);
const CHILD_POLL: Duration = Duration::from_millis(5);

#[derive(Debug, Clone, Default)]
pub struct ToolEnv {
    pub path: Option<OsString>,
    pub shell: Option<PathBuf>,
}

impl ToolEnv {
    pub fn from_env() -> Self {
        let shell = std::env::var_os("SHELL").map(PathBuf::from).or_else(|| {
            #[cfg(unix)]
            {
                Some(PathBuf::from("/bin/sh"))
            }
            #[cfg(not(unix))]
            {
                None
            }
        });
        Self {
            path: std::env::var_os("PATH"),
            shell,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub android: PathBuf,
    pub adb: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub avds: Vec<Avd>,
    pub running: Vec<Session>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeFailure {
    ToolsMissing(String),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub png: Vec<u8>,
    pub size: DeviceSize,
}

#[derive(Debug)]
pub struct CommandOutput {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl CommandOutput {
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).trim().to_owned()
    }

    pub fn stdout_text(&self) -> String {
        Self::text(&self.stdout)
    }

    pub fn summary(&self) -> String {
        let stderr = Self::text(&self.stderr);
        if !stderr.is_empty() {
            return stderr;
        }
        let stdout = Self::text(&self.stdout);
        if !stdout.is_empty() {
            return stdout;
        }
        format!("exit {}", self.code)
    }
}

#[derive(Debug)]
pub enum ToolJob {
    Probe {
        generation: u64,
    },
    Connect {
        generation: u64,
        tools: Tools,
        connect: Connect,
    },
    Stop {
        generation: u64,
        tools: Tools,
        session: Session,
    },
}

#[derive(Debug)]
pub struct CaptureJob {
    pub generation: u64,
    pub tools: Tools,
    pub serial: String,
}

#[derive(Debug)]
pub struct InputJob {
    pub generation: u64,
    pub tools: Tools,
    pub serial: String,
    pub action: InputAction,
}

#[derive(Debug)]
pub enum WorkerEvent {
    Probed {
        generation: u64,
        result: Result<(Tools, Probe), ProbeFailure>,
    },
    Connected {
        generation: u64,
        result: Result<Session, String>,
    },
    Stopped {
        generation: u64,
        result: Result<(), String>,
    },
    Captured {
        generation: u64,
        result: Result<Frame, String>,
    },
    InputDone {
        generation: u64,
        result: Result<(), String>,
    },
}

pub trait Backend {
    fn probe(&mut self, generation: u64) -> Result<(), String>;
    fn connect(&mut self, generation: u64, tools: Tools, connect: Connect) -> Result<(), String>;
    fn stop(&mut self, generation: u64, tools: Tools, session: Session) -> Result<(), String>;
    fn capture(&mut self, generation: u64, tools: Tools, serial: String) -> Result<(), String>;
    fn input(
        &mut self,
        generation: u64,
        tools: Tools,
        serial: String,
        action: InputAction,
    ) -> Result<(), String>;
    fn poll_event(&self) -> Option<WorkerEvent>;
    fn next_event(&self, timeout: Duration) -> Option<WorkerEvent>;
}

pub struct Workers {
    tool_tx: SyncSender<ToolJob>,
    capture_tx: SyncSender<CaptureJob>,
    input_tx: SyncSender<InputJob>,
    rx: Receiver<WorkerEvent>,
}

fn send_job<T>(sender: &SyncSender<T>, job: T, worker: &str) -> Result<(), String> {
    sender.try_send(job).map_err(|error| match error {
        TrySendError::Full(_) => format!("{worker} is busy; try again."),
        TrySendError::Disconnected(_) => format!("{worker} stopped."),
    })
}

impl Backend for Workers {
    fn probe(&mut self, generation: u64) -> Result<(), String> {
        send_job(
            &self.tool_tx,
            ToolJob::Probe { generation },
            "Android tools",
        )
    }

    fn connect(&mut self, generation: u64, tools: Tools, connect: Connect) -> Result<(), String> {
        send_job(
            &self.tool_tx,
            ToolJob::Connect {
                generation,
                tools,
                connect,
            },
            "Android tools",
        )
    }

    fn stop(&mut self, generation: u64, tools: Tools, session: Session) -> Result<(), String> {
        send_job(
            &self.tool_tx,
            ToolJob::Stop {
                generation,
                tools,
                session,
            },
            "Android tools",
        )
    }

    fn capture(&mut self, generation: u64, tools: Tools, serial: String) -> Result<(), String> {
        send_job(
            &self.capture_tx,
            CaptureJob {
                generation,
                tools,
                serial,
            },
            "Screen capture",
        )
    }

    fn input(
        &mut self,
        generation: u64,
        tools: Tools,
        serial: String,
        action: InputAction,
    ) -> Result<(), String> {
        send_job(
            &self.input_tx,
            InputJob {
                generation,
                tools,
                serial,
                action,
            },
            "Input",
        )
    }

    fn poll_event(&self) -> Option<WorkerEvent> {
        self.rx.try_recv().ok()
    }

    fn next_event(&self, timeout: Duration) -> Option<WorkerEvent> {
        self.rx.recv_timeout(timeout).ok()
    }
}

pub fn spawn_workers(env: ToolEnv) -> Result<Workers, String> {
    let (tool_tx, tool_rx) = mpsc::sync_channel::<ToolJob>(4);
    let (capture_tx, capture_rx) = mpsc::sync_channel::<CaptureJob>(2);
    let (input_tx, input_rx) = mpsc::sync_channel::<InputJob>(32);
    let (event_tx, event_rx) = mpsc::channel::<WorkerEvent>();

    let tool_events = event_tx.clone();
    thread::Builder::new()
        .name("t4-android-tools".to_owned())
        .spawn(move || {
            while let Ok(job) = tool_rx.recv() {
                let event = match job {
                    ToolJob::Probe { generation } => WorkerEvent::Probed {
                        generation,
                        result: probe(&env),
                    },
                    ToolJob::Connect {
                        generation,
                        tools,
                        connect,
                    } => WorkerEvent::Connected {
                        generation,
                        result: connect_session(&tools, &connect),
                    },
                    ToolJob::Stop {
                        generation,
                        tools,
                        session,
                    } => WorkerEvent::Stopped {
                        generation,
                        result: stop_session(&tools, &session),
                    },
                };
                if tool_events.send(event).is_err() {
                    break;
                }
            }
        })
        .map_err(|error| format!("Couldn't start the Android tools worker: {error}"))?;

    let capture_events = event_tx.clone();
    thread::Builder::new()
        .name("t4-android-capture".to_owned())
        .spawn(move || {
            while let Ok(job) = capture_rx.recv() {
                let result = capture_frame(&job.tools, &job.serial);
                if capture_events
                    .send(WorkerEvent::Captured {
                        generation: job.generation,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .map_err(|error| format!("Couldn't start the screen capture worker: {error}"))?;

    thread::Builder::new()
        .name("t4-android-input".to_owned())
        .spawn(move || {
            while let Ok(job) = input_rx.recv() {
                let result = send_input(&job.tools, &job.serial, &job.action);
                if event_tx
                    .send(WorkerEvent::InputDone {
                        generation: job.generation,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .map_err(|error| format!("Couldn't start the input worker: {error}"))?;

    Ok(Workers {
        tool_tx,
        capture_tx,
        input_tx,
        rx: event_rx,
    })
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

fn find_program(name: &str, env: &ToolEnv) -> Option<PathBuf> {
    if let Some(path) = env.path.as_deref() {
        for dir in std::env::split_paths(path) {
            let candidate = dir.join(name);
            if is_executable(&candidate) {
                return Some(candidate);
            }
            #[cfg(windows)]
            {
                let candidate = dir.join(format!("{name}.exe"));
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }
    let shell = env.shell.as_deref()?;
    if !is_executable(shell) {
        return None;
    }
    let output = {
        let label = format!("{}", shell.display());
        let mut command = Command::new(shell);
        command.args(["-lic", &format!("command -v {name}")]);
        #[cfg(unix)]
        {
            // SAFETY: setsid has no preconditions and runs in the forked child before exec, detaching it from the host's controlling terminal.
            unsafe {
                command.pre_exec(|| {
                    if libc::setsid() == -1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
        spawn_collect(command, &label, SHELL_TIMEOUT, true)
    }
    .ok()?;
    if output.code != 0 {
        return None;
    }
    let line = output
        .stdout_text()
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())?
        .to_owned();
    let path = PathBuf::from(line);
    (path.is_absolute() && is_executable(&path)).then_some(path)
}

pub fn resolve_tools(env: &ToolEnv) -> Result<Tools, String> {
    let android = find_program("android", env).ok_or_else(|| "Android CLI (android)".to_owned())?;
    let info = run_command(&android, ["info", "sdk"], ADB_TIMEOUT);
    let sdk = match &info {
        Ok(output) if output.code == 0 => parse_sdk(&output.stdout_text()).map(PathBuf::from),
        _ => None,
    };
    let sdk_adb = sdk
        .map(|sdk| sdk.join("platform-tools").join("adb"))
        .filter(|adb| is_executable(adb));
    let adb = match sdk_adb {
        Some(adb) => adb,
        None => find_program("adb", env).ok_or_else(|| {
            let reason = match info {
                Err(error) => format!("couldn't ask android CLI for its SDK: {error}"),
                Ok(output) if output.code != 0 => {
                    format!("android info sdk: {}", output.summary())
                }
                Ok(_) => "android info sdk returned no path".to_owned(),
            };
            format!("Android SDK platform-tools (adb); {reason}")
        })?,
    };
    Ok(Tools { android, adb })
}

fn wait_child(
    child: &mut std::process::Child,
    timeout: Duration,
    label: &str,
) -> Result<i32, String> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.code().unwrap_or(-1)),
            Ok(None) => {
                if started.elapsed() >= timeout {
                    #[cfg(unix)]
                    {
                        // SAFETY: child was spawned in its own process group; killing the negative pid targets only that group before the child is reaped.
                        unsafe {
                            libc::kill(-(child.id() as i32), libc::SIGKILL);
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("{label} timed out after {}s", timeout.as_secs()));
                }
                thread::sleep(CHILD_POLL);
            }
            Err(error) => return Err(format!("Couldn't wait for {label}: {error}")),
        }
    }
}

fn pump<R: Read>(mut reader: R, tx: mpsc::Sender<Vec<u8>>) {
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn drain_chunks(rx: &Receiver<Vec<u8>>, deadline: Instant) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        match rx.recv_timeout(deadline.saturating_duration_since(now)) {
            Ok(chunk) => out.extend_from_slice(&chunk),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }
    out
}

fn spawn_collect(
    mut command: Command,
    label: &str,
    timeout: Duration,
    new_session: bool,
) -> Result<CommandOutput, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        if !new_session {
            command.process_group(0);
        }
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("Couldn't run {label}: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "No stdout pipe".to_owned())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "No stderr pipe".to_owned())?;
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let (err_tx, err_rx) = mpsc::channel::<Vec<u8>>();
    thread::spawn(move || pump(stdout, out_tx));
    thread::spawn(move || pump(stderr, err_tx));
    let code = wait_child(&mut child, timeout, label)?;
    let deadline = Instant::now() + READER_GRACE;
    let stdout = drain_chunks(&out_rx, deadline);
    let stderr = drain_chunks(&err_rx, deadline);
    Ok(CommandOutput {
        code,
        stdout,
        stderr,
    })
}

fn run_command<I, S>(program: &Path, args: I, timeout: Duration) -> Result<CommandOutput, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let label = format!("{}", program.display());
    let mut command = Command::new(program);
    command.args(args);
    spawn_collect(command, &label, timeout, false)
}

static LAUNCH_SEQ: AtomicU64 = AtomicU64::new(0);

fn run_launcher<I, S>(program: &Path, args: I, timeout: Duration) -> Result<CommandOutput, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let label = format!("{}", program.display());
    let path = std::env::temp_dir().join(format!(
        "t4-android-host-{}-{}.log",
        std::process::id(),
        LAUNCH_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let file =
        fs::File::create(&path).map_err(|error| format!("Couldn't create {label} log: {error}"))?;
    let err_file = file
        .try_clone()
        .map_err(|error| format!("Couldn't create {label} log: {error}"))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::from(file))
        .stderr(Stdio::from(err_file));
    #[cfg(unix)]
    {
        command.process_group(0);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = fs::remove_file(&path);
            return Err(format!("Couldn't run {label}: {error}"));
        }
    };
    let result = wait_child(&mut child, timeout, &label);
    let contents = fs::read(&path).unwrap_or_default();
    let _ = fs::remove_file(&path);
    let code = result?;
    Ok(CommandOutput {
        code,
        stdout: Vec::new(),
        stderr: contents,
    })
}

fn command_failed(context: &str, output: &CommandOutput) -> String {
    format!("{context}: {}", output.summary())
}

pub fn probe(env: &ToolEnv) -> Result<(Tools, Probe), ProbeFailure> {
    let tools = resolve_tools(env).map_err(ProbeFailure::ToolsMissing)?;
    let listed = run_command(&tools.android, ["emulator", "list"], LIST_TIMEOUT)
        .map_err(|error| ProbeFailure::Failed(format!("Couldn't list virtual devices: {error}")))?;
    if listed.code != 0 {
        return Err(ProbeFailure::Failed(command_failed(
            "Couldn't list virtual devices",
            &listed,
        )));
    }
    let avds = parse_avds(&listed.stdout_text());
    let running = running_sessions(&tools.adb)
        .map_err(|error| ProbeFailure::Failed(format!("Couldn't ask adb for devices: {error}")))?;
    Ok((tools, Probe { avds, running }))
}

fn running_sessions(adb: &Path) -> Result<Vec<Session>, String> {
    let output = run_command(adb, ["devices", "-l"], ADB_TIMEOUT)
        .map_err(|error| format!("Couldn't ask adb for devices: {error}"))?;
    if output.code != 0 {
        return Err(command_failed("Couldn't ask adb for devices", &output));
    }
    let mut running = Vec::new();
    for device in parse_adb_devices(&output.stdout_text()) {
        if device.state != AdbState::Device || !device.serial.starts_with("emulator-") {
            continue;
        }
        let mut found = None;
        for prop in ["ro.boot.qemu.avd_name", "ro.kernel.qemu.avd_name"] {
            let args = [
                "-s".to_owned(),
                device.serial.clone(),
                "shell".to_owned(),
                "getprop".to_owned(),
                prop.to_owned(),
            ];
            let Ok(answer) = run_command(adb, args, ADB_TIMEOUT) else {
                continue;
            };
            if answer.code == 0
                && let Some(avd_id) = parse_boot_avd_name(&answer.stdout_text())
            {
                found = Some(avd_id);
                break;
            }
        }
        if found.is_none() {
            let args = [
                "-s".to_owned(),
                device.serial.clone(),
                "emu".to_owned(),
                "avd".to_owned(),
                "name".to_owned(),
            ];
            if let Ok(answer) = run_command(adb, args, ADB_TIMEOUT)
                && answer.code == 0
            {
                found = parse_avd_name(&answer.stdout_text());
            }
        }
        if let Some(avd_id) = found {
            running.push(Session {
                serial: device.serial,
                avd_id,
            });
        }
    }
    Ok(running)
}

fn wait_boot(adb: &Path, session: &Session, timeout: Duration) -> Result<(), String> {
    let started = Instant::now();
    let args = [
        "-s".to_owned(),
        session.serial.clone(),
        "shell".to_owned(),
        "getprop".to_owned(),
        "sys.boot_completed".to_owned(),
    ];
    loop {
        if let Ok(output) = run_command(adb, args.clone(), ADB_TIMEOUT)
            && output.code == 0
            && boot_completed(&output.stdout_text())
        {
            return Ok(());
        }
        if started.elapsed() >= timeout {
            return Err(format!(
                "Timed out waiting for {} to finish booting",
                session.avd_id
            ));
        }
        thread::sleep(BOOT_POLL);
    }
}

fn connect_session(tools: &Tools, connect: &Connect) -> Result<Session, String> {
    match connect {
        Connect::Attach(session) => {
            wait_boot(&tools.adb, session, ATTACH_BOOT_TIMEOUT)?;
            Ok(session.clone())
        }
        Connect::Start { avd_id } => {
            let output = run_launcher(
                &tools.android,
                [
                    "emulator".to_owned(),
                    "start".to_owned(),
                    "--headless".to_owned(),
                    avd_id.clone(),
                ],
                START_TIMEOUT,
            )
            .map_err(|error| format!("Couldn't start {avd_id}: {error}"))?;
            if output.code != 0 {
                return Err(command_failed(&format!("Couldn't start {avd_id}"), &output));
            }
            let started = Instant::now();
            loop {
                if let Ok(sessions) = running_sessions(&tools.adb)
                    && let Some(session) = sessions
                        .into_iter()
                        .find(|session| session.avd_id == *avd_id)
                {
                    wait_boot(&tools.adb, &session, START_BOOT_TIMEOUT)?;
                    return Ok(session);
                }
                if started.elapsed() >= AFTER_START_WAIT {
                    return Err(format!(
                        "Started {avd_id}, but its adb device didn't appear"
                    ));
                }
                thread::sleep(BOOT_POLL);
            }
        }
    }
}

fn stop_session(tools: &Tools, session: &Session) -> Result<(), String> {
    let output = run_launcher(
        &tools.android,
        [
            "emulator".to_owned(),
            "stop".to_owned(),
            session.serial.clone(),
        ],
        STOP_TIMEOUT,
    )
    .map_err(|error| format!("Couldn't stop {}: {error}", session.avd_id))?;
    if output.code != 0 {
        return Err(command_failed(
            &format!("Couldn't stop {}", session.avd_id),
            &output,
        ));
    }
    Ok(())
}

fn capture_frame(tools: &Tools, serial: &str) -> Result<Frame, String> {
    let output = run_command(
        &tools.adb,
        [
            "-s".to_owned(),
            serial.to_owned(),
            "exec-out".to_owned(),
            "screencap".to_owned(),
            "-p".to_owned(),
        ],
        CAPTURE_TIMEOUT,
    )
    .map_err(|error| format!("Screen capture failed: {error}"))?;
    if output.code != 0 {
        return Err(command_failed("Screen capture failed", &output));
    }
    let size = png_size(&output.stdout)
        .ok_or_else(|| "Screen capture returned an invalid PNG".to_owned())?;
    Ok(Frame {
        png: output.stdout,
        size,
    })
}

fn send_input(tools: &Tools, serial: &str, action: &InputAction) -> Result<(), String> {
    let args = adb_input_args(serial, action);
    let output = run_command(&tools.adb, args, INPUT_TIMEOUT)
        .map_err(|error| format!("Input failed: {error}"))?;
    if output.code != 0 {
        return Err(command_failed("Input failed", &output));
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir(name: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("t4-android-host-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn env_with(dir: &Path) -> ToolEnv {
        ToolEnv {
            path: Some(dir.as_os_str().to_owned()),
            shell: None,
        }
    }

    #[test]
    fn resolves_android_and_adb_through_path_or_sdk_layout() {
        let _guard = crate::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = temp_dir("resolve");
        let sdk = dir.join("sdk");
        fs::create_dir_all(sdk.join("platform-tools")).unwrap();
        let adb = script(&sdk.join("platform-tools"), "adb", "printf 'device\\n'");
        script(
            &dir,
            "android",
            &format!("printf '%s\\n' '{}'", sdk.display()),
        );
        let tools = resolve_tools(&env_with(&dir)).unwrap();
        assert_eq!(tools.android, dir.join("android"));
        assert_eq!(tools.adb, adb);
        assert_eq!(
            resolve_tools(&env_with(&temp_dir("empty"))).unwrap_err(),
            "Android CLI (android)"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn probe_lists_avds_and_running_emulators() {
        let _guard = crate::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = temp_dir("probe");
        let sdk = dir.join("sdk");
        fs::create_dir_all(sdk.join("platform-tools")).unwrap();
        script(
            &sdk.join("platform-tools"),
            "adb",
            r#"case "$*" in
  "devices -l") printf 'List of devices attached\nemulator-5554\tdevice\n' ;;
  "-s emulator-5554 shell getprop ro.boot.qemu.avd_name") exit 0 ;;
  "-s emulator-5554 shell getprop ro.kernel.qemu.avd_name") printf 'medium_phone\n' ;;
  *) exit 2 ;;
esac"#,
        );
        script(
            &dir,
            "android",
            &format!(
                r#"case "$1 $2" in
  "info sdk") printf '%s\n' '{}' ;;
  "emulator list") printf 'medium_phone\n' ;;
  *) exit 2 ;;
esac"#,
                sdk.display()
            ),
        );
        let tools = resolve_tools(&env_with(&dir)).unwrap();
        let (_, probe) = probe(&env_with(&dir)).unwrap();
        assert_eq!(
            probe.avds,
            vec![Avd {
                id: "medium_phone".to_owned()
            }]
        );
        assert_eq!(
            probe.running,
            vec![Session {
                serial: "emulator-5554".to_owned(),
                avd_id: "medium_phone".to_owned()
            }]
        );
        assert_eq!(tools.adb, sdk.join("platform-tools").join("adb"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn connects_captures_inputs_and_stops_against_fake_tools() {
        let _guard = crate::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = temp_dir("flow");
        let log = dir.join("calls.log");
        let sdk = dir.join("sdk");
        fs::create_dir_all(sdk.join("platform-tools")).unwrap();
        let adb = script(
            &sdk.join("platform-tools"),
            "adb",
            &format!(
                r#"printf '%s\n' "adb $*" >> '{}'
case "$*" in
  "devices -l") printf 'List of devices attached\nemulator-5554\tdevice\n' ;;
  "-s emulator-5554 shell getprop ro.boot.qemu.avd_name") printf 'medium_phone\n' ;;
  "-s emulator-5554 shell getprop sys.boot_completed") printf '1\n' ;;
  "-s emulator-5554 exec-out screencap -p") printf '\211PNG\r\n\032\n\000\000\000\rIHDR\000\000\000\001\000\000\000\002' ;;
  *) exit 0 ;;
esac"#,
                log.display()
            ),
        );
        let android = script(
            &dir,
            "android",
            &format!(
                r#"printf '%s\n' "android $*" >> '{}'
case "$1 $2" in
  "info sdk") printf '%s\n' '{}' ;;
  *) exit 0 ;;
esac"#,
                log.display(),
                sdk.display()
            ),
        );
        let tools = Tools {
            android: android.clone(),
            adb: adb.clone(),
        };
        assert_eq!(
            connect_session(
                &tools,
                &Connect::Attach(Session {
                    serial: "emulator-5554".to_owned(),
                    avd_id: "medium_phone".to_owned()
                })
            )
            .unwrap(),
            Session {
                serial: "emulator-5554".to_owned(),
                avd_id: "medium_phone".to_owned()
            }
        );
        assert_eq!(
            connect_session(
                &tools,
                &Connect::Start {
                    avd_id: "medium_phone".to_owned()
                }
            )
            .unwrap(),
            Session {
                serial: "emulator-5554".to_owned(),
                avd_id: "medium_phone".to_owned()
            }
        );
        let frame = capture_frame(&tools, "emulator-5554").unwrap();
        assert_eq!(
            frame.size,
            DeviceSize {
                width: 1,
                height: 2
            }
        );
        assert_eq!(frame.png.len(), 24);
        send_input(
            &tools,
            "emulator-5554",
            &InputAction::Tap(crate::input::Point { x: 10, y: 20 }),
        )
        .unwrap();
        stop_session(
            &tools,
            &Session {
                serial: "emulator-5554".to_owned(),
                avd_id: "medium_phone".to_owned(),
            },
        )
        .unwrap();
        let calls = fs::read_to_string(&log).unwrap();
        assert!(calls.contains("android emulator start --headless medium_phone"));
        assert!(calls.contains("adb -s emulator-5554 shell input tap 10 20"));
        assert!(calls.contains("android emulator stop emulator-5554"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_command_times_out_and_reports_failures() {
        let _guard = crate::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = temp_dir("timeout");
        let slow = script(&dir, "slow", "sleep 2");
        let error = run_command(&slow, [] as [&str; 0], Duration::from_millis(50)).unwrap_err();
        assert!(error.contains("timed out"));
        let failing = script(&dir, "failing", "echo nope >&2; exit 3");
        let output = run_command(&failing, [] as [&str; 0], Duration::from_secs(2)).unwrap();
        assert_eq!(output.code, 3);
        assert_eq!(output.summary(), "nope");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_programs_through_the_login_shell_fallback() {
        let _guard = crate::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = temp_dir("shell");
        let empty = dir.join("empty");
        fs::create_dir_all(&empty).unwrap();
        let target = script(&dir, "android", "exit 0");
        let shell = script(
            &dir,
            "fake-shell",
            &format!(
                "case \"$*\" in *android*) printf '%s\\n' '{}' ;; *) exit 1 ;; esac",
                target.display()
            ),
        );
        let env = ToolEnv {
            path: Some(empty.as_os_str().to_owned()),
            shell: Some(shell),
        };
        assert_eq!(find_program("android", &env), Some(target));
        assert_eq!(find_program("missing", &env), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_partial_output_when_a_grandchild_holds_the_pipe() {
        let _guard = crate::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = temp_dir("partial");
        let leaky = script(&dir, "leaky", "printf 'medium_phone\\n'; sleep 1 &");
        let output = run_command(&leaky, [] as [&str; 0], Duration::from_secs(2)).unwrap();
        assert_eq!(output.code, 0);
        assert_eq!(output.stdout_text(), "medium_phone");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn workers_deliver_probe_and_capture_events() {
        let _guard = crate::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = temp_dir("workers");
        let sdk = dir.join("sdk");
        fs::create_dir_all(sdk.join("platform-tools")).unwrap();
        script(
            &sdk.join("platform-tools"),
            "adb",
            r#"case "$*" in
  "devices -l") printf 'List of devices attached\n' ;;
  *) exit 0 ;;
esac"#,
        );
        script(
            &dir,
            "android",
            &format!(
                r#"case "$1 $2" in
  "info sdk") printf '%s\n' '{}' ;;
  "emulator list") printf 'medium_phone\n' ;;
  *) exit 0 ;;
esac"#,
                sdk.display()
            ),
        );
        let mut workers = spawn_workers(env_with(&dir)).unwrap();
        workers.probe(9).unwrap();
        let (generation, result) = match workers.next_event(Duration::from_secs(2)).unwrap() {
            WorkerEvent::Probed { generation, result } => (generation, result),
            _ => panic!("expected probe event"),
        };
        assert_eq!(generation, 9);
        let (tools, probe) = result.unwrap();
        assert_eq!(
            probe.avds,
            vec![Avd {
                id: "medium_phone".to_owned()
            }]
        );
        workers
            .capture(10, tools, "emulator-5554".to_owned())
            .unwrap();
        match workers.next_event(Duration::from_secs(2)).unwrap() {
            WorkerEvent::Captured { generation, .. } => assert_eq!(generation, 10),
            _ => panic!("expected capture event"),
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
