use std::fmt;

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
}
