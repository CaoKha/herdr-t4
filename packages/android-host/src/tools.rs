use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Avd {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdbState {
    Device,
    Offline,
    Unauthorized,
    Other(String),
}

impl AdbState {
    fn parse(raw: &str) -> Self {
        match raw {
            "device" => Self::Device,
            "offline" => Self::Offline,
            "unauthorized" => Self::Unauthorized,
            other => Self::Other(other.to_owned()),
        }
    }
}

impl fmt::Display for AdbState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Device => f.write_str("device"),
            Self::Offline => f.write_str("offline"),
            Self::Unauthorized => f.write_str("unauthorized"),
            Self::Other(raw) => f.write_str(raw),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub state: AdbState,
}

pub fn parse_avds(stdout: &str) -> Vec<Avd> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|id| Avd { id: id.to_owned() })
        .collect()
}

pub fn parse_adb_devices(stdout: &str) -> Vec<AdbDevice> {
    stdout
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('*') || line.starts_with("List of devices") {
                return None;
            }
            let mut fields = line.split_whitespace();
            let serial = fields.next()?;
            let state = fields.next()?;
            Some(AdbDevice {
                serial: serial.to_owned(),
                state: AdbState::parse(state),
            })
        })
        .collect()
}

pub fn parse_avd_name(stdout: &str) -> Option<String> {
    let mut lines = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let name = lines.next()?;
    if name == "KO" || name.starts_with("KO:") || lines.next_back() != Some("OK") {
        return None;
    }
    Some(name.to_owned())
}

pub fn parse_sdk(stdout: &str) -> Option<String> {
    let lines: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if let Some(path) = lines
        .iter()
        .find_map(|line| line.strip_prefix("sdk:").map(str::trim))
    {
        return (!path.is_empty()).then(|| path.to_owned());
    }
    lines
        .into_iter()
        .find(|line| std::path::Path::new(line).is_absolute())
        .map(str::to_owned)
}

pub fn parse_boot_avd_name(stdout: &str) -> Option<String> {
    let line = stdout.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

pub fn boot_completed(stdout: &str) -> bool {
    stdout.trim() == "1"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_avd_names_from_list_lines() {
        let listed = "medium_phone\nPixel_8\n";
        assert_eq!(
            parse_avds(listed),
            vec![
                Avd {
                    id: "medium_phone".to_owned()
                },
                Avd {
                    id: "Pixel_8".to_owned()
                }
            ]
        );
        assert!(parse_avds("  \n").is_empty());
    }

    #[test]
    fn parses_adb_device_states_and_skips_daemon_noise() {
        let raw = [
            "* daemon not running; starting now at tcp:5037",
            "* daemon started successfully",
            "List of devices attached",
            "emulator-5554\tdevice product:sdk_gphone64_x86_64 transport_id:1",
            "emulator-5556\toffline",
            "R58M123\tunauthorized",
            "10.0.0.2:5555\trecovery",
        ]
        .join("\n");
        let devices = parse_adb_devices(&raw);
        assert_eq!(
            devices,
            vec![
                AdbDevice {
                    serial: "emulator-5554".to_owned(),
                    state: AdbState::Device
                },
                AdbDevice {
                    serial: "emulator-5556".to_owned(),
                    state: AdbState::Offline
                },
                AdbDevice {
                    serial: "R58M123".to_owned(),
                    state: AdbState::Unauthorized
                },
                AdbDevice {
                    serial: "10.0.0.2:5555".to_owned(),
                    state: AdbState::Other("recovery".to_owned())
                }
            ]
        );
        assert_eq!(
            AdbState::Other("recovery".to_owned()).to_string(),
            "recovery"
        );
        assert!(parse_adb_devices("List of devices attached\n").is_empty());
    }

    #[test]
    fn parses_avd_name_ignoring_ok_trailer() {
        assert_eq!(
            parse_avd_name("medium_phone\nOK\n"),
            Some("medium_phone".to_owned())
        );
        assert_eq!(parse_avd_name("\nOK\n"), None);
        assert_eq!(parse_avd_name("KO: no emulator\n"), None);
        assert_eq!(parse_avd_name("medium_phone\n"), None);
    }

    #[test]
    fn parses_sdk_from_info_output() {
        assert_eq!(
            parse_sdk("/home/me/Android/Sdk\n"),
            Some("/home/me/Android/Sdk".to_owned())
        );
        assert_eq!(
            parse_sdk("sdk: /opt/sdk\nversion: 1\n"),
            Some("/opt/sdk".to_owned())
        );
        assert_eq!(parse_sdk("version: 1\n"), None);
    }

    #[test]
    fn parses_boot_avd_name_property() {
        assert_eq!(
            parse_boot_avd_name("medium_phone\n"),
            Some("medium_phone".to_owned())
        );
        assert_eq!(parse_boot_avd_name("\n"), None);
        assert_eq!(parse_boot_avd_name("KO_Test\n"), Some("KO_Test".to_owned()));
    }

    #[test]
    fn reads_boot_completed_flag() {
        assert!(boot_completed("1\n"));
        assert!(!boot_completed("0\n"));
        assert!(!boot_completed(""));
    }
}
