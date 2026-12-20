use std::fmt;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::render::{CellPoint, DeviceSize, ImageRect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: u32,
    pub y: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKey {
    Back,
    Home,
    Recents,
    Enter,
    Backspace,
    Tab,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
}

impl DeviceKey {
    pub fn keycode(self) -> &'static str {
        match self {
            Self::Back => "KEYCODE_BACK",
            Self::Home => "KEYCODE_HOME",
            Self::Recents => "KEYCODE_APP_SWITCH",
            Self::Enter => "KEYCODE_ENTER",
            Self::Backspace => "KEYCODE_DEL",
            Self::Tab => "KEYCODE_TAB",
            Self::DpadUp => "KEYCODE_DPAD_UP",
            Self::DpadDown => "KEYCODE_DPAD_DOWN",
            Self::DpadLeft => "KEYCODE_DPAD_LEFT",
            Self::DpadRight => "KEYCODE_DPAD_RIGHT",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputText(String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextError {
    Empty,
    Unsupported(char),
    ReservedSequence,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("empty text"),
            Self::Unsupported(c) => write!(f, "unsupported character {c:?}"),
            Self::ReservedSequence => f.write_str("reserved sequence %s"),
        }
    }
}

impl InputText {
    pub fn parse(text: &str) -> Result<Self, TextError> {
        if text.is_empty() {
            return Err(TextError::Empty);
        }
        for c in text.chars() {
            if !(' '..='~').contains(&c) {
                return Err(TextError::Unsupported(c));
            }
        }
        if text.contains("%s") {
            return Err(TextError::ReservedSequence);
        }
        Ok(Self(text.to_owned()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputAction {
    Tap(Point),
    Swipe {
        from: Point,
        to: Point,
        duration_ms: u32,
    },
    Key(DeviceKey),
    Text(InputText),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKey {
    Up,
    Down,
    Confirm,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachedKey {
    Quit,
    Stop,
    Char(char),
    Device(DeviceKey),
}

fn is_quit(key: &KeyEvent) -> bool {
    matches!(key.code, KeyCode::Char('c' | 'q')) && key.modifiers.contains(KeyModifiers::CONTROL)
}

pub fn picker_key(key: KeyEvent) -> Option<PickerKey> {
    if key.kind != KeyEventKind::Press {
        return None;
    }
    if is_quit(&key) {
        return Some(PickerKey::Quit);
    }
    let plain = key.modifiers == KeyModifiers::NONE;
    match key.code {
        KeyCode::Up if plain => Some(PickerKey::Up),
        KeyCode::Down if plain => Some(PickerKey::Down),
        KeyCode::Enter if plain => Some(PickerKey::Confirm),
        KeyCode::Esc if plain => Some(PickerKey::Quit),
        KeyCode::Char('q') if plain => Some(PickerKey::Quit),
        _ => None,
    }
}

pub fn attached_key(key: KeyEvent) -> Option<AttachedKey> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    let press = key.kind == KeyEventKind::Press;
    if press && is_quit(&key) {
        return Some(AttachedKey::Quit);
    }
    let plain = key.modifiers == KeyModifiers::NONE;
    let repeatable = matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat);
    match key.code {
        KeyCode::Esc if press && plain => Some(AttachedKey::Device(DeviceKey::Back)),
        KeyCode::F(1) if press && plain => Some(AttachedKey::Device(DeviceKey::Home)),
        KeyCode::F(2) if press && plain => Some(AttachedKey::Device(DeviceKey::Recents)),
        KeyCode::F(3) if press && plain => Some(AttachedKey::Stop),
        KeyCode::Enter if repeatable && plain => Some(AttachedKey::Device(DeviceKey::Enter)),
        KeyCode::Backspace if repeatable && plain => {
            Some(AttachedKey::Device(DeviceKey::Backspace))
        }
        KeyCode::Tab if repeatable && plain => Some(AttachedKey::Device(DeviceKey::Tab)),
        KeyCode::Up if repeatable && plain => Some(AttachedKey::Device(DeviceKey::DpadUp)),
        KeyCode::Down if repeatable && plain => Some(AttachedKey::Device(DeviceKey::DpadDown)),
        KeyCode::Left if repeatable && plain => Some(AttachedKey::Device(DeviceKey::DpadLeft)),
        KeyCode::Right if repeatable && plain => Some(AttachedKey::Device(DeviceKey::DpadRight)),
        KeyCode::Char(c) if repeatable && plain && (' '..='~').contains(&c) => {
            Some(AttachedKey::Char(c))
        }
        KeyCode::Char(c)
            if repeatable && key.modifiers == KeyModifiers::SHIFT && (' '..='~').contains(&c) =>
        {
            Some(AttachedKey::Char(c))
        }
        _ => None,
    }
}

const TAP_MAX_MS: u32 = 250;
const SWIPE_MAX_MS: u32 = 10_000;

fn cell_to_device(cell: CellPoint, rect: ImageRect, device: DeviceSize) -> Option<Point> {
    if !rect.contains(cell) {
        return None;
    }
    let x = ((cell.col - rect.col) as f64 + 0.5) / rect.cols as f64 * device.width as f64;
    let y = ((cell.row - rect.row) as f64 + 0.5) / rect.rows as f64 * device.height as f64;
    Some(Point {
        x: (x.floor() as u32).min(device.width.saturating_sub(1)),
        y: (y.floor() as u32).min(device.height.saturating_sub(1)),
    })
}

pub fn plan_touch(
    press: CellPoint,
    release: CellPoint,
    duration_ms: u32,
    rect: ImageRect,
    device: DeviceSize,
) -> Option<InputAction> {
    let release = rect.clamp(release);
    let from = cell_to_device(press, rect, device)?;
    let to = cell_to_device(release, rect, device)?;
    let duration_ms = duration_ms.clamp(1, SWIPE_MAX_MS);
    if duration_ms <= TAP_MAX_MS && release == press {
        return Some(InputAction::Tap(from));
    }
    Some(InputAction::Swipe {
        from,
        to,
        duration_ms,
    })
}

pub fn adb_input_args(serial: &str, action: &InputAction) -> Vec<String> {
    let mut args = vec![
        "-s".to_owned(),
        serial.to_owned(),
        "shell".to_owned(),
        "input".to_owned(),
    ];
    match action {
        InputAction::Tap(point) => {
            args.push("tap".to_owned());
            args.push(point.x.to_string());
            args.push(point.y.to_string());
        }
        InputAction::Swipe {
            from,
            to,
            duration_ms,
        } => {
            args.push("swipe".to_owned());
            args.push(from.x.to_string());
            args.push(from.y.to_string());
            args.push(to.x.to_string());
            args.push(to.y.to_string());
            args.push(duration_ms.to_string());
        }
        InputAction::Key(key) => {
            args.push("keyevent".to_owned());
            args.push(key.keycode().to_owned());
        }
        InputAction::Text(text) => {
            let encoded = text.0.replace(' ', "%s").replace('\'', "'\\''");
            args.push("text".to_owned());
            args.push(format!("'{encoded}'"));
        }
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    fn repeat(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        let mut event = KeyEvent::new(code, modifiers);
        event.kind = KeyEventKind::Repeat;
        event
    }

    fn release(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        let mut event = KeyEvent::new(code, modifiers);
        event.kind = KeyEventKind::Release;
        event
    }

    #[test]
    fn builds_tap_and_swipe_commands() {
        assert_eq!(
            adb_input_args("emulator-5554", &InputAction::Tap(Point { x: 120, y: 640 })),
            vec![
                "-s",
                "emulator-5554",
                "shell",
                "input",
                "tap",
                "120",
                "640"
            ]
        );
        assert_eq!(
            adb_input_args(
                "emulator-5554",
                &InputAction::Swipe {
                    from: Point { x: 10, y: 20 },
                    to: Point { x: 30, y: 40 },
                    duration_ms: 300
                }
            ),
            vec![
                "-s",
                "emulator-5554",
                "shell",
                "input",
                "swipe",
                "10",
                "20",
                "30",
                "40",
                "300"
            ]
        );
    }

    #[test]
    fn maps_hardware_keys_to_keycodes() {
        assert_eq!(DeviceKey::Back.keycode(), "KEYCODE_BACK");
        assert_eq!(DeviceKey::Home.keycode(), "KEYCODE_HOME");
        assert_eq!(DeviceKey::Recents.keycode(), "KEYCODE_APP_SWITCH");
        assert_eq!(
            adb_input_args("emulator-5554", &InputAction::Key(DeviceKey::Back)),
            vec![
                "-s",
                "emulator-5554",
                "shell",
                "input",
                "keyevent",
                "KEYCODE_BACK"
            ]
        );
    }

    #[test]
    fn quotes_and_encodes_printable_ascii_text() {
        assert_eq!(InputText::parse("").unwrap_err(), TextError::Empty);
        assert_eq!(
            InputText::parse("hé").unwrap_err(),
            TextError::Unsupported('é')
        );
        assert_eq!(
            InputText::parse("a\nb").unwrap_err(),
            TextError::Unsupported('\n')
        );
        assert_eq!(
            InputText::parse("100%sure").unwrap_err(),
            TextError::ReservedSequence
        );
        let text = InputText::parse("it's ok").unwrap();
        assert_eq!(
            adb_input_args("emulator-5554", &InputAction::Text(text)),
            vec![
                "-s",
                "emulator-5554",
                "shell",
                "input",
                "text",
                "'it'\\''s%sok'"
            ]
        );
    }

    #[test]
    fn maps_picker_keys_and_ignores_releases_and_repeats() {
        assert_eq!(
            picker_key(key(KeyCode::Up, KeyModifiers::NONE)),
            Some(PickerKey::Up)
        );
        assert_eq!(
            picker_key(key(KeyCode::Down, KeyModifiers::NONE)),
            Some(PickerKey::Down)
        );
        assert_eq!(
            picker_key(key(KeyCode::Enter, KeyModifiers::NONE)),
            Some(PickerKey::Confirm)
        );
        assert_eq!(
            picker_key(key(KeyCode::Esc, KeyModifiers::NONE)),
            Some(PickerKey::Quit)
        );
        assert_eq!(
            picker_key(key(KeyCode::Char('q'), KeyModifiers::NONE)),
            Some(PickerKey::Quit)
        );
        assert_eq!(
            picker_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(PickerKey::Quit)
        );
        assert_eq!(
            picker_key(repeat(KeyCode::Up, KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            picker_key(release(KeyCode::Enter, KeyModifiers::NONE)),
            None
        );
        assert_eq!(picker_key(key(KeyCode::Char('a'), KeyModifiers::NONE)), None);
    }

    #[test]
    fn maps_attached_keys_and_typing() {
        assert_eq!(
            attached_key(key(KeyCode::Esc, KeyModifiers::NONE)),
            Some(AttachedKey::Device(DeviceKey::Back))
        );
        assert_eq!(
            attached_key(key(KeyCode::F(1), KeyModifiers::NONE)),
            Some(AttachedKey::Device(DeviceKey::Home))
        );
        assert_eq!(
            attached_key(key(KeyCode::F(2), KeyModifiers::NONE)),
            Some(AttachedKey::Device(DeviceKey::Recents))
        );
        assert_eq!(
            attached_key(key(KeyCode::F(3), KeyModifiers::NONE)),
            Some(AttachedKey::Stop)
        );
        assert_eq!(
            attached_key(key(KeyCode::Char('q'), KeyModifiers::NONE)),
            Some(AttachedKey::Char('q'))
        );
        assert_eq!(
            attached_key(key(KeyCode::Char('A'), KeyModifiers::SHIFT)),
            Some(AttachedKey::Char('A'))
        );
        assert_eq!(
            attached_key(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(AttachedKey::Quit)
        );
        assert_eq!(
            attached_key(key(KeyCode::Char('a'), KeyModifiers::CONTROL)),
            None
        );
        assert_eq!(
            attached_key(repeat(KeyCode::Char('x'), KeyModifiers::NONE)),
            Some(AttachedKey::Char('x'))
        );
        assert_eq!(
            attached_key(repeat(KeyCode::Up, KeyModifiers::NONE)),
            Some(AttachedKey::Device(DeviceKey::DpadUp))
        );
        assert_eq!(
            attached_key(release(KeyCode::Esc, KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            attached_key(key(KeyCode::Char('é'), KeyModifiers::NONE)),
            None
        );
    }

    #[test]
    fn maps_touch_cells_to_device_points_and_gestures() {
        let rect = ImageRect {
            col: 10,
            row: 2,
            cols: 20,
            rows: 20,
        };
        let device = DeviceSize {
            width: 200,
            height: 400,
        };
        let press = CellPoint { col: 10, row: 2 };
        let release = CellPoint { col: 10, row: 2 };
        assert_eq!(
            plan_touch(press, release, 100, rect, device),
            Some(InputAction::Tap(Point { x: 5, y: 10 }))
        );
        assert_eq!(
            plan_touch(
                CellPoint { col: 29, row: 21 },
                CellPoint { col: 29, row: 21 },
                100,
                rect,
                device
            ),
            Some(InputAction::Tap(Point { x: 195, y: 390 }))
        );
        assert_eq!(
            plan_touch(press, CellPoint { col: 29, row: 2 }, 80, rect, device),
            Some(InputAction::Swipe {
                from: Point { x: 5, y: 10 },
                to: Point { x: 195, y: 10 },
                duration_ms: 80
            })
        );
        assert_eq!(
            plan_touch(press, release, 900, rect, device),
            Some(InputAction::Swipe {
                from: Point { x: 5, y: 10 },
                to: Point { x: 5, y: 10 },
                duration_ms: 900
            })
        );
        assert_eq!(
            plan_touch(
                press,
                CellPoint { col: 99, row: 99 },
                80,
                rect,
                device
            ),
            Some(InputAction::Swipe {
                from: Point { x: 5, y: 10 },
                to: Point { x: 195, y: 390 },
                duration_ms: 80
            })
        );
        assert_eq!(
            plan_touch(CellPoint { col: 9, row: 2 }, release, 100, rect, device),
            None
        );
    }
}
