use std::time::{Duration, Instant};

use crossterm::event::{KeyEvent, KeyEventKind, MouseButton, MouseEventKind};

use crate::input::{
    AttachedKey, DeviceKey, InputAction, InputText, PickerKey, attached_key, picker_key, plan_touch,
};
use crate::render::{CellPoint, ImageRect, fit_image};
use crate::runtime::{Backend, Frame, ProbeFailure, Tools, WorkerEvent};
use crate::state::{Connect, DeviceState, Picker, single_running};

const HEADER_ROWS: u16 = 2;
const FRAME_INTERVAL_FOCUSED: Duration = Duration::from_millis(300);
const FRAME_INTERVAL_UNFOCUSED: Duration = Duration::from_millis(1500);
const FRAME_RETRY_INTERVAL: Duration = Duration::from_millis(1500);
const TEXT_DEBOUNCE: Duration = Duration::from_millis(80);
const TOOL_POLL: Duration = Duration::from_millis(20);
const IDLE_POLL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Quit,
}

pub enum Render<'a> {
    Text(Vec<String>),
    Attached {
        header: Vec<String>,
        frame: &'a Frame,
        rect: ImageRect,
    },
}

struct Press {
    start: CellPoint,
    started: Instant,
}

#[derive(Default)]
struct Live {
    frame: Option<Frame>,
    frame_error: Option<String>,
    notice: Option<String>,
    confirm_stop: bool,
    pending_text: String,
    text_deadline: Option<Instant>,
    press: Option<Press>,
    capture_in_flight: bool,
    capture_after_input: bool,
    capture_due: Option<Instant>,
}

pub struct App<B: Backend> {
    backend: B,
    generation: u64,
    state: DeviceState,
    tools: Option<Tools>,
    pending_auto_attach: bool,
    live: Live,
    focused: bool,
    dirty: bool,
    cols: u16,
    rows: u16,
}

fn wrap_push(lines: &mut Vec<String>, text: &str, cols: u16) {
    let limit = (cols as usize).saturating_sub(1).max(1);
    for source in text.lines() {
        if source.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut used = 0usize;
        for c in source.chars() {
            let c = if c.is_control() { ' ' } else { c };
            let width = if c.is_ascii() { 1 } else { 2 };
            if used + width > limit && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                used = 0;
            }
            current.push(c);
            used += width;
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
}

impl<B: Backend> App<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            generation: 0,
            state: DeviceState::CheckingTools,
            tools: None,
            pending_auto_attach: false,
            live: Live::default(),
            focused: true,
            dirty: true,
            cols: 80,
            rows: 24,
        }
    }

    pub fn state(&self) -> &DeviceState {
        &self.state
    }

    pub fn poll_event(&self) -> Option<WorkerEvent> {
        self.backend.poll_event()
    }

    pub fn start(&mut self, auto_attach: bool) {
        self.generation += 1;
        self.state = DeviceState::CheckingTools;
        self.tools = None;
        self.pending_auto_attach = auto_attach;
        self.live = Live::default();
        self.dirty = true;
        if let Err(message) = self.backend.probe(self.generation) {
            self.state = DeviceState::Error { message };
        }
    }

    pub fn size(&self) -> (u16, u16) {
        (self.cols, self.rows)
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        if self.cols != cols || self.rows != rows {
            self.cols = cols;
            self.rows = rows;
            self.dirty = true;
        }
    }

    fn begin_connect(&mut self, connect: Connect) {
        let Some(tools) = self.tools.clone() else {
            self.state = DeviceState::Error {
                message: "Android tools aren't ready.".to_owned(),
            };
            self.dirty = true;
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        self.live = Live::default();
        self.state = match &connect {
            Connect::Attach(session) => DeviceState::Connecting {
                session: session.clone(),
            },
            Connect::Start { avd_id } => DeviceState::Starting {
                avd_id: avd_id.clone(),
            },
        };
        self.dirty = true;
        if let Err(message) = self.backend.connect(generation, tools, connect) {
            self.state = DeviceState::Error { message };
        }
    }

    fn queue_action(&mut self, action: InputAction) -> bool {
        let DeviceState::Attached { session, tools } = &self.state else {
            return false;
        };
        let serial = session.serial.clone();
        let tools = tools.clone();
        if let Err(message) = self.backend.input(self.generation, tools, serial, action) {
            self.live.notice = Some(message);
            self.dirty = true;
            return false;
        }
        true
    }

    fn flush_text(&mut self) {
        self.live.text_deadline = None;
        if self.live.pending_text.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.live.pending_text);
        let mut parts = Vec::new();
        let mut rest = text.as_str();
        loop {
            match rest.find("%s") {
                Some(index) => {
                    if index > 0 {
                        parts.push(&rest[..index]);
                    }
                    parts.push("%");
                    parts.push("s");
                    rest = &rest[index + 2..];
                }
                None => {
                    if !rest.is_empty() {
                        parts.push(rest);
                    }
                    break;
                }
            }
        }
        let actions = parts
            .into_iter()
            .map(InputText::parse)
            .collect::<Result<Vec<_>, _>>();
        match actions {
            Ok(parts) => {
                for text in parts {
                    if !self.queue_action(InputAction::Text(text)) {
                        break;
                    }
                }
            }
            Err(error) => {
                self.live.notice = Some(format!("Couldn't type text: {error}"));
                self.dirty = true;
            }
        }
    }

    fn attached_hint(&self) -> String {
        if self.live.confirm_stop {
            "Stop the emulator? Press Enter to confirm; any other key cancels.".to_owned()
        } else if let Some(notice) = &self.live.notice {
            notice.clone()
        } else {
            "Esc Back   F1 Home   F2 Recents   F3 Stop   Ctrl-Q Quit".to_owned()
        }
    }

    pub fn render(&mut self) -> Option<Render<'_>> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        if let DeviceState::Attached { session, .. } = &self.state
            && let Some(frame) = &self.live.frame
            && let Some(rect) = fit_image(self.cols, self.rows, HEADER_ROWS, frame.size)
        {
            return Some(Render::Attached {
                header: vec![
                    format!("Android emulator - {} ({})", session.avd_id, session.serial),
                    self.attached_hint(),
                ],
                frame,
                rect,
            });
        }
        let mut lines = vec!["Android emulator".to_owned()];
        match &self.state {
            DeviceState::CheckingTools => {
                lines.push("Checking Android tools...".to_owned());
                lines.push("q Quit".to_owned());
            }
            DeviceState::ToolsMissing { missing } => {
                wrap_push(&mut lines, &format!("Missing: {missing}"), self.cols);
                wrap_push(
                    &mut lines,
                    "Install Android CLI and the Android SDK (platform-tools, emulator, a system image), then press Enter to try again.",
                    self.cols,
                );
                lines.push("q Quit".to_owned());
            }
            DeviceState::NoAvds => {
                lines.push("No virtual devices are set up.".to_owned());
                lines.push("Create one: android emulator create medium_phone".to_owned());
                lines.push("Press Enter to try again, or q to quit.".to_owned());
            }
            DeviceState::Picker(picker) => {
                let entries = picker.entries();
                let selected = picker.selected_index();
                let max_entries = (self.rows as usize).saturating_sub(4).max(1);
                let start = if entries.len() > max_entries {
                    selected
                        .saturating_sub(max_entries / 2)
                        .min(entries.len() - max_entries)
                } else {
                    0
                };
                let end = (start + max_entries).min(entries.len());
                lines.push(format!("Virtual devices ({}):", entries.len()));
                for (index, entry) in entries.iter().enumerate().take(end).skip(start) {
                    let marker = if index == selected { ">" } else { " " };
                    let running = entry
                        .running
                        .as_ref()
                        .map(|serial| format!("  (running on {serial})"))
                        .unwrap_or_default();
                    lines.push(format!("{marker} {}{running}", entry.id));
                }
                lines.push(String::new());
                lines.push("Up/Down Select   Enter Start or Attach   q Quit".to_owned());
            }
            DeviceState::Starting { avd_id } => {
                lines.push(format!("Starting {avd_id} in headless mode..."));
                lines.push("This can take a minute on first boot.".to_owned());
                lines.push("q Quit".to_owned());
            }
            DeviceState::Connecting { session } => {
                lines.push(format!(
                    "Connecting to {} ({})...",
                    session.avd_id, session.serial
                ));
                lines.push("q Quit".to_owned());
            }
            DeviceState::Attached { session, .. } => {
                lines.clear();
                lines.push(format!(
                    "Android emulator - {} ({})",
                    session.avd_id, session.serial
                ));
                lines.push(self.attached_hint());
                if self.live.frame.is_some() {
                    lines.push("Terminal is too small for the screen.".to_owned());
                } else if let Some(error) = &self.live.frame_error {
                    wrap_push(
                        &mut lines,
                        &format!("Screen unavailable: {error}"),
                        self.cols,
                    );
                    lines.push("Retrying...".to_owned());
                } else {
                    lines.push("Waiting for the first screen frame...".to_owned());
                }
            }
            DeviceState::Stopping { session } => {
                lines.push(format!("Stopping {}...", session.avd_id));
                lines.push("q Quit".to_owned());
            }
            DeviceState::Error { message } => {
                wrap_push(&mut lines, message, self.cols);
                lines.push("Press Enter to try again, or q to quit.".to_owned());
            }
        }
        Some(Render::Text(lines))
    }

    pub fn handle_key(&mut self, key: KeyEvent, now: Instant) -> Flow {
        if key.kind == KeyEventKind::Release {
            return Flow::Continue;
        }
        if self.live.notice.take().is_some() {
            self.dirty = true;
        }
        if self.live.confirm_stop {
            self.live.confirm_stop = false;
            match attached_key(key) {
                Some(AttachedKey::Device(DeviceKey::Enter)) => {
                    if let DeviceState::Attached { session, tools } = &self.state {
                        let session = session.clone();
                        let tools = tools.clone();
                        self.generation += 1;
                        let generation = self.generation;
                        self.live = Live::default();
                        self.state = DeviceState::Stopping {
                            session: session.clone(),
                        };
                        self.dirty = true;
                        if let Err(message) = self.backend.stop(generation, tools, session) {
                            self.state = DeviceState::Error { message };
                        }
                    }
                }
                Some(AttachedKey::Quit) => return Flow::Quit,
                _ => {}
            }
            self.dirty = true;
            return Flow::Continue;
        }
        if matches!(self.state, DeviceState::Picker(_)) {
            match picker_key(key) {
                Some(PickerKey::Up) => {
                    if let DeviceState::Picker(picker) = &mut self.state {
                        picker.step(false);
                    }
                    self.dirty = true;
                }
                Some(PickerKey::Down) => {
                    if let DeviceState::Picker(picker) = &mut self.state {
                        picker.step(true);
                    }
                    self.dirty = true;
                }
                Some(PickerKey::Confirm) => {
                    let connect = match &self.state {
                        DeviceState::Picker(picker) => Some(picker.connect()),
                        _ => None,
                    };
                    if let Some(connect) = connect {
                        self.begin_connect(connect);
                    }
                }
                Some(PickerKey::Quit) => return Flow::Quit,
                None => {}
            }
        } else if matches!(self.state, DeviceState::Attached { .. }) {
            match attached_key(key) {
                Some(AttachedKey::Quit) => return Flow::Quit,
                Some(AttachedKey::Stop) => {
                    self.live.confirm_stop = true;
                    self.dirty = true;
                }
                Some(AttachedKey::Char(c)) => {
                    self.live.pending_text.push(c);
                    self.live.text_deadline = Some(now + TEXT_DEBOUNCE);
                }
                Some(AttachedKey::Device(device_key)) => {
                    self.flush_text();
                    self.queue_action(InputAction::Key(device_key));
                }
                None => {}
            }
        } else {
            match picker_key(key) {
                Some(PickerKey::Quit) => return Flow::Quit,
                Some(PickerKey::Confirm)
                    if matches!(
                        self.state,
                        DeviceState::ToolsMissing { .. }
                            | DeviceState::NoAvds
                            | DeviceState::Error { .. }
                    ) =>
                {
                    self.start(false);
                }
                _ => {}
            }
        }
        Flow::Continue
    }

    pub fn handle_mouse(&mut self, kind: MouseEventKind, column: u16, row: u16, now: Instant) {
        if !matches!(self.state, DeviceState::Attached { .. }) || self.live.confirm_stop {
            return;
        }
        if matches!(
            kind,
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left)
        ) && self.live.notice.take().is_some()
        {
            self.dirty = true;
        }
        let Some(rect) = self
            .live
            .frame
            .as_ref()
            .and_then(|frame| fit_image(self.cols, self.rows, HEADER_ROWS, frame.size))
        else {
            return;
        };
        let cell = CellPoint { col: column, row };
        match kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.live.press = rect.contains(cell).then_some(Press {
                    start: cell,
                    started: now,
                });
            }
            MouseEventKind::Up(MouseButton::Left) => {
                let Some(press) = self.live.press.take() else {
                    return;
                };
                let Some(size) = self.live.frame.as_ref().map(|frame| frame.size) else {
                    return;
                };
                let duration =
                    u32::try_from(now.saturating_duration_since(press.started).as_millis())
                        .unwrap_or(u32::MAX);
                self.flush_text();
                if let Some(action) = plan_touch(press.start, cell, duration, rect, size) {
                    self.queue_action(action);
                }
            }
            _ => {}
        }
    }

    pub fn handle_event(&mut self, event: WorkerEvent, now: Instant) {
        match event {
            WorkerEvent::Probed { generation, result } => {
                if generation != self.generation {
                    return;
                }
                match result {
                    Ok((tools, probe)) => {
                        self.tools = Some(tools);
                        let auto_attach = std::mem::take(&mut self.pending_auto_attach);
                        if auto_attach && let Some(connect) = single_running(&probe.running) {
                            self.begin_connect(connect);
                        } else if let Some(picker) = Picker::from_avds(probe.avds, &probe.running) {
                            self.state = DeviceState::Picker(picker);
                            self.dirty = true;
                        } else {
                            self.state = DeviceState::NoAvds;
                            self.dirty = true;
                        }
                    }
                    Err(ProbeFailure::ToolsMissing(missing)) => {
                        self.state = DeviceState::ToolsMissing { missing };
                        self.dirty = true;
                    }
                    Err(ProbeFailure::Failed(message)) => {
                        self.state = DeviceState::Error { message };
                        self.dirty = true;
                    }
                }
            }
            WorkerEvent::Connected { generation, result } => {
                if generation != self.generation {
                    return;
                }
                match result {
                    Ok(session) => {
                        let Some(tools) = self.tools.take() else {
                            self.state = DeviceState::Error {
                                message: "Android tools aren't ready.".to_owned(),
                            };
                            self.dirty = true;
                            return;
                        };
                        self.state = DeviceState::Attached { session, tools };
                        self.live = Live::default();
                        self.live.capture_due = Some(now);
                        self.dirty = true;
                    }
                    Err(message) => {
                        self.state = DeviceState::Error { message };
                        self.dirty = true;
                    }
                }
            }
            WorkerEvent::Stopped { generation, result } => {
                if generation != self.generation {
                    return;
                }
                match result {
                    Ok(()) => self.start(false),
                    Err(message) => {
                        self.state = DeviceState::Error { message };
                        self.dirty = true;
                    }
                }
            }
            WorkerEvent::Captured { generation, result } => {
                if generation != self.generation
                    || !matches!(self.state, DeviceState::Attached { .. })
                {
                    return;
                }
                self.live.capture_in_flight = false;
                match result {
                    Ok(frame) => {
                        let changed = self
                            .live
                            .frame
                            .as_ref()
                            .is_none_or(|old| old.png != frame.png);
                        if changed {
                            self.live.frame = Some(frame);
                            self.live.frame_error = None;
                            self.dirty = true;
                        }
                        if self.live.capture_after_input {
                            self.live.capture_after_input = false;
                            self.live.capture_due = Some(now);
                        } else {
                            let interval = if self.focused {
                                FRAME_INTERVAL_FOCUSED
                            } else {
                                FRAME_INTERVAL_UNFOCUSED
                            };
                            self.live.capture_due = Some(now + interval);
                        }
                    }
                    Err(message) => {
                        self.live.frame = None;
                        self.live.frame_error = Some(message);
                        self.live.capture_after_input = false;
                        self.live.capture_due = Some(now + FRAME_RETRY_INTERVAL);
                        self.dirty = true;
                    }
                }
            }
            WorkerEvent::InputDone { generation, result } => {
                if generation != self.generation
                    || !matches!(self.state, DeviceState::Attached { .. })
                {
                    return;
                }
                match result {
                    Ok(()) => {
                        self.live.capture_after_input = true;
                    }
                    Err(message) => {
                        self.live.notice = Some(message);
                        self.dirty = true;
                    }
                }
            }
        }
    }

    pub fn set_focus(&mut self, focused: bool) {
        if self.focused == focused {
            return;
        }
        self.focused = focused;
        if focused && matches!(self.state, DeviceState::Attached { .. }) {
            self.live.capture_after_input = true;
        }
    }

    pub fn tick(&mut self, now: Instant) {
        if self
            .live
            .text_deadline
            .is_some_and(|deadline| now >= deadline)
        {
            self.flush_text();
        }
        if !matches!(self.state, DeviceState::Attached { .. }) || self.live.capture_in_flight {
            return;
        }
        let due = if self.live.capture_after_input {
            Some(now)
        } else {
            self.live.capture_due
        };
        if due.is_none_or(|due| now < due) {
            return;
        }
        let DeviceState::Attached { session, tools } = &self.state else {
            return;
        };
        let serial = session.serial.clone();
        let tools = tools.clone();
        self.live.capture_after_input = false;
        match self.backend.capture(self.generation, tools, serial) {
            Ok(()) => {
                self.live.capture_in_flight = true;
                self.live.capture_due = None;
            }
            Err(message) => {
                self.live.frame = None;
                self.live.frame_error = Some(message);
                self.live.capture_due = Some(now + FRAME_RETRY_INTERVAL);
                self.dirty = true;
            }
        }
    }

    pub fn poll_timeout(&self, now: Instant) -> Duration {
        let busy = self.live.capture_in_flight
            || matches!(
                self.state,
                DeviceState::CheckingTools
                    | DeviceState::Starting { .. }
                    | DeviceState::Connecting { .. }
                    | DeviceState::Stopping { .. }
            );
        let mut wait = if busy { TOOL_POLL } else { IDLE_POLL };
        if let Some(deadline) = self.live.text_deadline {
            wait = wait.min(deadline.saturating_duration_since(now));
        }
        if matches!(self.state, DeviceState::Attached { .. }) && !self.live.capture_in_flight {
            if self.live.capture_after_input {
                wait = Duration::from_millis(1);
            } else if let Some(due) = self.live.capture_due {
                wait = wait.min(due.saturating_duration_since(now));
            }
        }
        wait.max(Duration::from_millis(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{DeviceKey, Point};
    use crate::render::DeviceSize;
    use crate::runtime::Probe;
    use crate::state::Session;
    use crate::tools::Avd;
    use crossterm::event::{KeyCode, KeyModifiers};
    use std::path::PathBuf;

    #[derive(Debug, PartialEq)]
    enum Call {
        Probe(u64),
        Connect(u64, Tools, Connect),
        Stop(u64, Tools, Session),
        Capture(u64, Tools, String),
        Input(u64, Tools, String, InputAction),
    }

    struct FakeBackend {
        calls: Vec<Call>,
    }

    impl Backend for FakeBackend {
        fn probe(&mut self, generation: u64) -> Result<(), String> {
            self.calls.push(Call::Probe(generation));
            Ok(())
        }

        fn connect(
            &mut self,
            generation: u64,
            tools: Tools,
            connect: Connect,
        ) -> Result<(), String> {
            self.calls.push(Call::Connect(generation, tools, connect));
            Ok(())
        }

        fn stop(&mut self, generation: u64, tools: Tools, session: Session) -> Result<(), String> {
            self.calls.push(Call::Stop(generation, tools, session));
            Ok(())
        }

        fn capture(&mut self, generation: u64, tools: Tools, serial: String) -> Result<(), String> {
            self.calls.push(Call::Capture(generation, tools, serial));
            Ok(())
        }

        fn input(
            &mut self,
            generation: u64,
            tools: Tools,
            serial: String,
            action: InputAction,
        ) -> Result<(), String> {
            self.calls
                .push(Call::Input(generation, tools, serial, action));
            Ok(())
        }

        fn poll_event(&self) -> Option<WorkerEvent> {
            None
        }

        fn next_event(&self, _timeout: Duration) -> Option<WorkerEvent> {
            None
        }
    }

    impl FakeBackend {
        fn new() -> Self {
            Self { calls: Vec::new() }
        }
    }

    fn tools() -> Tools {
        Tools {
            android: PathBuf::from("/fake/android"),
            adb: PathBuf::from("/fake/adb"),
        }
    }

    fn session() -> Session {
        Session {
            serial: "emulator-5554".to_owned(),
            avd_id: "medium_phone".to_owned(),
        }
    }

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    fn frame() -> Frame {
        Frame {
            png: vec![1, 2, 3],
            size: DeviceSize {
                width: 1080,
                height: 2400,
            },
        }
    }

    fn probe(avds: &[&str], running: &[(&str, &str)]) -> Probe {
        Probe {
            avds: avds
                .iter()
                .map(|id| Avd {
                    id: (*id).to_owned(),
                })
                .collect(),
            running: running
                .iter()
                .map(|(serial, avd_id)| Session {
                    serial: (*serial).to_owned(),
                    avd_id: (*avd_id).to_owned(),
                })
                .collect(),
        }
    }

    fn render_lines<B: Backend>(app: &mut App<B>) -> Vec<String> {
        match app.render().expect("render") {
            Render::Text(lines) => lines,
            Render::Attached { .. } => panic!("expected text render"),
        }
    }

    fn attached() -> (App<FakeBackend>, Instant) {
        let mut app = App::new(FakeBackend::new());
        app.resize(100, 50);
        let now = Instant::now();
        app.start(true);
        app.handle_event(
            WorkerEvent::Probed {
                generation: 1,
                result: Ok((
                    tools(),
                    probe(&["medium_phone"], &[("emulator-5554", "medium_phone")]),
                )),
            },
            now,
        );
        app.handle_event(
            WorkerEvent::Connected {
                generation: 2,
                result: Ok(session()),
            },
            now,
        );
        app.tick(now);
        app.backend.calls.clear();
        (app, now)
    }

    fn attached_with_frame() -> (App<FakeBackend>, Instant) {
        let (mut app, now) = attached();
        app.handle_event(
            WorkerEvent::Captured {
                generation: 2,
                result: Ok(frame()),
            },
            now,
        );
        app.backend.calls.clear();
        (app, now)
    }

    #[test]
    fn auto_attaches_running_emulator_and_renders_frame() {
        let mut app = App::new(FakeBackend::new());
        app.resize(100, 50);
        let now = Instant::now();
        app.start(true);
        assert!(matches!(app.state(), DeviceState::CheckingTools));
        assert_eq!(app.backend.calls, [Call::Probe(1)]);
        let lines = render_lines(&mut app);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Checking Android tools"))
        );

        app.handle_event(
            WorkerEvent::Probed {
                generation: 1,
                result: Ok((
                    tools(),
                    probe(&["medium_phone"], &[("emulator-5554", "medium_phone")]),
                )),
            },
            now,
        );
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Connect(2, tools(), Connect::Attach(session()))
        );
        let lines = render_lines(&mut app);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Connecting to medium_phone"))
        );

        app.handle_event(
            WorkerEvent::Connected {
                generation: 2,
                result: Ok(session()),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::Attached { .. }));
        let lines = render_lines(&mut app);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Waiting for the first screen frame"))
        );
        app.tick(now);
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Capture(2, tools(), "emulator-5554".to_owned())
        );
        app.handle_event(
            WorkerEvent::Captured {
                generation: 2,
                result: Ok(frame()),
            },
            now,
        );
        match app.render().unwrap() {
            Render::Attached {
                header,
                frame,
                rect,
            } => {
                assert_eq!(header[0], "Android emulator - medium_phone (emulator-5554)");
                assert!(header[1].contains("Esc Back"));
                assert_eq!(
                    rect,
                    ImageRect {
                        col: 28,
                        row: 2,
                        cols: 43,
                        rows: 48
                    }
                );
                assert_eq!(
                    frame.size,
                    DeviceSize {
                        width: 1080,
                        height: 2400
                    }
                );
            }
            Render::Text(_) => panic!("expected attached render"),
        }
    }

    #[test]
    fn missing_tools_errors_and_empty_avd_list_retry_or_quit() {
        let mut app = App::new(FakeBackend::new());
        app.resize(80, 24);
        let now = Instant::now();
        app.start(true);
        app.handle_event(
            WorkerEvent::Probed {
                generation: 1,
                result: Err(ProbeFailure::ToolsMissing(
                    "Android CLI (android)".to_owned(),
                )),
            },
            now,
        );
        let lines = render_lines(&mut app);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Missing: Android CLI (android)"))
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(app.backend.calls.last(), Some(&Call::Probe(2)));

        app.handle_event(
            WorkerEvent::Probed {
                generation: 2,
                result: Err(ProbeFailure::Failed("boom".to_owned())),
            },
            now,
        );
        let lines = render_lines(&mut app);
        assert!(lines.iter().any(|line| line.contains("boom")));
        assert_eq!(
            app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(app.backend.calls.last(), Some(&Call::Probe(3)));

        app.handle_event(
            WorkerEvent::Probed {
                generation: 3,
                result: Ok((tools(), probe(&[], &[]))),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::NoAvds));
        let lines = render_lines(&mut app);
        assert!(lines.iter().any(|line| line.contains("No virtual devices")));
        assert_eq!(
            app.handle_key(key(KeyCode::Char('q'), KeyModifiers::NONE), now),
            Flow::Quit
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Esc, KeyModifiers::NONE), now),
            Flow::Quit
        );
    }

    #[test]
    fn picker_steps_and_starts_selected_avd_headless() {
        let mut app = App::new(FakeBackend::new());
        app.resize(100, 40);
        let now = Instant::now();
        app.start(true);
        app.handle_event(
            WorkerEvent::Probed {
                generation: 1,
                result: Ok((tools(), probe(&["Pixel_8", "medium_phone"], &[]))),
            },
            now,
        );
        let lines = render_lines(&mut app);
        assert!(lines.iter().any(|line| line == "> Pixel_8"));
        assert!(lines.iter().any(|line| line == "  medium_phone"));
        assert_eq!(
            app.handle_key(key(KeyCode::Down, KeyModifiers::NONE), now),
            Flow::Continue
        );
        let lines = render_lines(&mut app);
        assert!(lines.iter().any(|line| line == "  Pixel_8"));
        assert!(lines.iter().any(|line| line == "> medium_phone"));
        assert_eq!(
            app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Connect(
                2,
                tools(),
                Connect::Start {
                    avd_id: "medium_phone".to_owned()
                }
            )
        );
        let lines = render_lines(&mut app);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Starting medium_phone in headless mode"))
        );
    }

    #[test]
    fn typing_batches_flushes_before_keys_and_confirms_stop() {
        let (mut app, now) = attached_with_frame();
        assert_eq!(
            app.handle_key(key(KeyCode::Char('a'), KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Char('b'), KeyModifiers::NONE), now),
            Flow::Continue
        );
        app.tick(now + Duration::from_millis(79));
        assert!(app.backend.calls.is_empty());
        app.tick(now + Duration::from_millis(80));
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Input(
                2,
                tools(),
                "emulator-5554".to_owned(),
                InputAction::Text(InputText::parse("ab").unwrap())
            )
        );
        app.backend.calls.clear();
        assert_eq!(
            app.handle_key(key(KeyCode::Char('x'), KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(
            app.backend.calls,
            [
                Call::Input(
                    2,
                    tools(),
                    "emulator-5554".to_owned(),
                    InputAction::Text(InputText::parse("x").unwrap())
                ),
                Call::Input(
                    2,
                    tools(),
                    "emulator-5554".to_owned(),
                    InputAction::Key(DeviceKey::Enter)
                )
            ]
        );
        app.backend.calls.clear();
        assert_eq!(
            app.handle_key(key(KeyCode::Char('q'), KeyModifiers::NONE), now),
            Flow::Continue
        );
        app.tick(now + Duration::from_millis(80));
        assert!(app.backend.calls.iter().any(|call| matches!(
            call,
            Call::Input(_, _, _, InputAction::Text(text)) if *text == InputText::parse("q").unwrap()
        )));
        assert_eq!(
            app.handle_key(key(KeyCode::Char('q'), KeyModifiers::CONTROL), now),
            Flow::Quit
        );

        let (mut app, now) = attached_with_frame();
        assert_eq!(
            app.handle_key(key(KeyCode::F(3), KeyModifiers::NONE), now),
            Flow::Continue
        );
        match app.render().unwrap() {
            Render::Attached { header, .. } => assert!(header[1].contains("Stop the emulator?")),
            Render::Text(_) => panic!("expected attached render"),
        }
        assert_eq!(
            app.handle_key(key(KeyCode::Char('z'), KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert!(app.backend.calls.is_empty());
        assert_eq!(
            app.handle_key(key(KeyCode::F(3), KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(
            app.handle_key(key(KeyCode::F(3), KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert!(app.backend.calls.is_empty());
        assert_eq!(
            app.handle_key(key(KeyCode::F(3), KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(
            app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Stop(3, tools(), session())
        );
        let lines = render_lines(&mut app);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Stopping medium_phone"))
        );
        app.handle_event(
            WorkerEvent::Stopped {
                generation: 3,
                result: Ok(()),
            },
            now,
        );
        assert_eq!(app.backend.calls.last(), Some(&Call::Probe(4)));
    }

    #[test]
    fn identical_captured_frames_do_not_redraw() {
        let (mut app, now) = attached_with_frame();
        assert!(app.render().is_some());
        app.tick(now + Duration::from_millis(300));
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Capture(2, tools(), "emulator-5554".to_owned())
        );
        app.backend.calls.clear();
        app.handle_event(
            WorkerEvent::Captured {
                generation: 2,
                result: Ok(frame()),
            },
            now + Duration::from_millis(400),
        );
        assert!(app.render().is_none());
        app.tick(now + Duration::from_millis(700));
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Capture(2, tools(), "emulator-5554".to_owned())
        );
        let mut changed = frame();
        changed.png.push(4);
        app.handle_event(
            WorkerEvent::Captured {
                generation: 2,
                result: Ok(changed),
            },
            now + Duration::from_millis(800),
        );
        assert!(matches!(app.render(), Some(Render::Attached { .. })));
    }

    #[test]
    fn splits_reserved_text_and_ignores_stale_events() {
        let (mut app, now) = attached_with_frame();
        for ch in "50%sure".chars() {
            assert_eq!(
                app.handle_key(key(KeyCode::Char(ch), KeyModifiers::NONE), now),
                Flow::Continue
            );
        }
        app.tick(now + Duration::from_millis(80));
        let actual: Vec<InputAction> = app
            .backend
            .calls
            .iter()
            .map(|call| match call {
                Call::Input(_, _, _, action) => action.clone(),
                _ => panic!("expected text input"),
            })
            .collect();
        let expected: Vec<InputAction> = ["50", "%", "s", "ure"]
            .iter()
            .map(|part| InputAction::Text(InputText::parse(part).unwrap()))
            .collect();
        assert_eq!(actual, expected);

        let mut app = App::new(FakeBackend::new());
        app.resize(100, 50);
        let now = Instant::now();
        app.start(true);
        app.handle_event(
            WorkerEvent::Probed {
                generation: 1,
                result: Ok((tools(), probe(&["Pixel_8"], &[]))),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::Picker(_)));
        app.backend.calls.clear();
        assert_eq!(
            app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Connect(
                2,
                tools(),
                Connect::Start {
                    avd_id: "Pixel_8".to_owned()
                }
            )
        );
        app.backend.calls.clear();
        app.handle_event(
            WorkerEvent::Probed {
                generation: 1,
                result: Err(ProbeFailure::Failed("stale".to_owned())),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::Starting { .. }));
        let connected = Session {
            serial: "emulator-5554".to_owned(),
            avd_id: "Pixel_8".to_owned(),
        };
        app.handle_event(
            WorkerEvent::Connected {
                generation: 2,
                result: Ok(connected.clone()),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::Attached { .. }));
        app.tick(now);
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Capture(2, tools(), "emulator-5554".to_owned())
        );
        app.backend.calls.clear();
        app.handle_key(key(KeyCode::F(3), KeyModifiers::NONE), now);
        app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), now);
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Stop(3, tools(), connected.clone())
        );
        app.backend.calls.clear();
        app.handle_event(
            WorkerEvent::Captured {
                generation: 2,
                result: Ok(frame()),
            },
            now,
        );
        app.handle_event(
            WorkerEvent::InputDone {
                generation: 2,
                result: Ok(()),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::Stopping { .. }));
        let lines = render_lines(&mut app);
        assert!(lines.iter().any(|line| line.contains("Stopping Pixel_8")));
        app.handle_event(
            WorkerEvent::Stopped {
                generation: 3,
                result: Ok(()),
            },
            now,
        );
        assert_eq!(app.backend.calls.last(), Some(&Call::Probe(4)));
        app.handle_event(
            WorkerEvent::Connected {
                generation: 2,
                result: Ok(connected),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::CheckingTools));
    }

    #[test]
    fn retry_after_failed_auto_attach_shows_picker() {
        let mut app = App::new(FakeBackend::new());
        app.resize(100, 50);
        let now = Instant::now();
        app.start(true);
        app.handle_event(
            WorkerEvent::Probed {
                generation: 1,
                result: Ok((
                    tools(),
                    probe(&["medium_phone"], &[("emulator-5554", "medium_phone")]),
                )),
            },
            now,
        );
        app.handle_event(
            WorkerEvent::Connected {
                generation: 2,
                result: Err("Timed out waiting for medium_phone to finish booting".to_owned()),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::Error { .. }));
        assert_eq!(
            app.handle_key(key(KeyCode::Enter, KeyModifiers::NONE), now),
            Flow::Continue
        );
        assert_eq!(app.backend.calls.last(), Some(&Call::Probe(3)));
        app.handle_event(
            WorkerEvent::Probed {
                generation: 3,
                result: Ok((
                    tools(),
                    probe(&["medium_phone"], &[("emulator-5554", "medium_phone")]),
                )),
            },
            now,
        );
        assert!(matches!(app.state(), DeviceState::Picker(_)));
        let lines = render_lines(&mut app);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("> medium_phone  (running on emulator-5554)"))
        );
    }

    #[test]
    fn mouse_moves_do_not_clear_notices_and_text_flushes_before_taps() {
        let (mut app, now) = attached_with_frame();
        app.handle_event(
            WorkerEvent::InputDone {
                generation: 2,
                result: Err("Input failed: boom".to_owned()),
            },
            now,
        );
        assert!(app.attached_hint().contains("boom"));
        app.handle_mouse(MouseEventKind::Moved, 1, 1, now);
        assert!(app.attached_hint().contains("boom"));
        app.handle_mouse(MouseEventKind::Down(MouseButton::Left), 28, 2, now);
        assert!(!app.attached_hint().contains("boom"));
        app.backend.calls.clear();
        app.handle_key(key(KeyCode::Char('a'), KeyModifiers::NONE), now);
        app.handle_mouse(
            MouseEventKind::Up(MouseButton::Left),
            28,
            2,
            now + Duration::from_millis(100),
        );
        assert_eq!(
            app.backend.calls,
            [
                Call::Input(
                    2,
                    tools(),
                    "emulator-5554".to_owned(),
                    InputAction::Text(InputText::parse("a").unwrap())
                ),
                Call::Input(
                    2,
                    tools(),
                    "emulator-5554".to_owned(),
                    InputAction::Tap(Point { x: 12, y: 25 })
                )
            ]
        );
    }

    #[test]
    fn touches_plan_taps_swipes_long_presses_and_clamped_releases() {
        let (mut app, now) = attached_with_frame();
        app.handle_mouse(MouseEventKind::Down(MouseButton::Left), 28, 2, now);
        app.handle_mouse(
            MouseEventKind::Up(MouseButton::Left),
            28,
            2,
            now + Duration::from_millis(100),
        );
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Input(
                2,
                tools(),
                "emulator-5554".to_owned(),
                InputAction::Tap(Point { x: 12, y: 25 })
            )
        );
        app.backend.calls.clear();
        app.handle_mouse(MouseEventKind::Down(MouseButton::Left), 28, 2, now);
        app.handle_mouse(
            MouseEventKind::Up(MouseButton::Left),
            70,
            49,
            now + Duration::from_millis(200),
        );
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Input(
                2,
                tools(),
                "emulator-5554".to_owned(),
                InputAction::Swipe {
                    from: Point { x: 12, y: 25 },
                    to: Point { x: 1067, y: 2375 },
                    duration_ms: 200
                }
            )
        );
        app.backend.calls.clear();
        app.handle_mouse(MouseEventKind::Down(MouseButton::Left), 28, 2, now);
        app.handle_mouse(
            MouseEventKind::Up(MouseButton::Left),
            28,
            2,
            now + Duration::from_millis(900),
        );
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Input(
                2,
                tools(),
                "emulator-5554".to_owned(),
                InputAction::Swipe {
                    from: Point { x: 12, y: 25 },
                    to: Point { x: 12, y: 25 },
                    duration_ms: 900
                }
            )
        );
        app.backend.calls.clear();
        app.handle_mouse(MouseEventKind::Down(MouseButton::Left), 28, 2, now);
        app.handle_mouse(
            MouseEventKind::Up(MouseButton::Left),
            99,
            99,
            now + Duration::from_millis(100),
        );
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Input(
                2,
                tools(),
                "emulator-5554".to_owned(),
                InputAction::Swipe {
                    from: Point { x: 12, y: 25 },
                    to: Point { x: 1067, y: 2375 },
                    duration_ms: 100
                }
            )
        );
        app.backend.calls.clear();
        app.handle_mouse(MouseEventKind::Down(MouseButton::Left), 1, 1, now);
        app.handle_mouse(
            MouseEventKind::Up(MouseButton::Left),
            1,
            1,
            now + Duration::from_millis(100),
        );
        assert!(app.backend.calls.is_empty());
    }

    #[test]
    fn capture_errors_are_replaced_on_retry_and_focus_slows_refresh() {
        let (mut app, now) = attached();
        app.handle_event(
            WorkerEvent::Captured {
                generation: 2,
                result: Err("Screen capture failed: offline".to_owned()),
            },
            now + Duration::from_millis(50),
        );
        let lines = render_lines(&mut app);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("Screen unavailable: Screen capture failed: offline"))
        );
        assert!(app.poll_timeout(now + Duration::from_millis(60)) <= Duration::from_millis(1500));
        app.tick(now + Duration::from_millis(1000));
        assert!(app.backend.calls.is_empty());
        app.tick(now + Duration::from_millis(1550));
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Capture(2, tools(), "emulator-5554".to_owned())
        );
        app.backend.calls.clear();
        assert!(app.poll_timeout(now + Duration::from_millis(1600)) <= Duration::from_millis(20));
        app.set_focus(false);
        app.handle_event(
            WorkerEvent::Captured {
                generation: 2,
                result: Ok(frame()),
            },
            now + Duration::from_millis(1600),
        );
        app.tick(now + Duration::from_millis(1700));
        assert!(app.backend.calls.is_empty());
        app.tick(now + Duration::from_millis(3100));
        assert_eq!(
            app.backend.calls.last().unwrap(),
            &Call::Capture(2, tools(), "emulator-5554".to_owned())
        );
        app.set_focus(true);
        app.handle_event(
            WorkerEvent::Captured {
                generation: 2,
                result: Ok(frame()),
            },
            now + Duration::from_millis(3200),
        );
        app.tick(now + Duration::from_millis(3200));
        let captures = app
            .backend
            .calls
            .iter()
            .filter(|call| matches!(call, Call::Capture(..)))
            .count();
        assert_eq!(captures, 2);
    }

    #[cfg(unix)]
    #[test]
    fn workers_feed_probe_results_into_app() {
        use crate::runtime::{ToolEnv, spawn_workers};
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let _guard = crate::TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let dir = std::env::temp_dir().join(format!("t4-android-app-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for (name, body) in [
            (
                "android",
                "case \"$1 $2\" in \"emulator list\") printf 'medium_phone\\n' ;; *) exit 1 ;; esac",
            ),
            (
                "adb",
                "case \"$*\" in \"devices -l\") printf 'List of devices attached\\n' ;; *) exit 0 ;; esac",
            ),
        ] {
            let path = dir.join(name);
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let env = ToolEnv {
            path: Some(dir.as_os_str().to_owned()),
            shell: None,
        };
        let workers = spawn_workers(env).unwrap();
        let mut app = App::new(workers);
        app.resize(80, 24);
        assert_eq!(app.size(), (80, 24));
        app.start(true);
        let event = app
            .backend
            .next_event(Duration::from_secs(2))
            .expect("probe event");
        app.handle_event(event, Instant::now());
        assert!(matches!(app.state(), DeviceState::Picker(_)));
        let lines = render_lines(&mut app);
        assert!(lines.iter().any(|line| line.contains("medium_phone")));
        let _ = fs::remove_dir_all(&dir);
    }
}
