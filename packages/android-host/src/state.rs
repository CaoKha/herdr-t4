use crate::runtime::Tools;
use crate::tools::Avd;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvdEntry {
    pub id: String,
    pub running: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    entries: Vec<AvdEntry>,
    selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub serial: String,
    pub avd_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceState {
    CheckingTools,
    ToolsMissing { missing: String },
    NoAvds,
    Picker(Picker),
    Starting { avd_id: String },
    Connecting { session: Session },
    Attached { session: Session, tools: Tools },
    Stopping { session: Session },
    Error { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Connect {
    Attach(Session),
    Start { avd_id: String },
}

impl Picker {
    pub fn from_avds(avds: Vec<Avd>, running: &[Session]) -> Option<Self> {
        let mut entries: Vec<AvdEntry> = avds
            .into_iter()
            .map(|avd| AvdEntry {
                id: avd.id,
                running: None,
            })
            .collect();
        for session in running {
            if let Some(entry) = entries.iter_mut().find(|entry| entry.id == session.avd_id) {
                entry.running.get_or_insert_with(|| session.serial.clone());
            } else {
                entries.push(AvdEntry {
                    id: session.avd_id.clone(),
                    running: Some(session.serial.clone()),
                });
            }
        }
        if entries.is_empty() {
            return None;
        }
        let selected = entries
            .iter()
            .position(|entry| entry.running.is_some())
            .unwrap_or(0);
        Some(Self { entries, selected })
    }

    pub fn entries(&self) -> &[AvdEntry] {
        &self.entries
    }

    pub fn selected(&self) -> &AvdEntry {
        &self.entries[self.selected]
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn step(&mut self, forward: bool) {
        let len = self.entries.len();
        self.selected = if forward {
            (self.selected + 1) % len
        } else {
            (self.selected + len - 1) % len
        };
    }

    pub fn connect(&self) -> Connect {
        let entry = self.selected();
        match &entry.running {
            Some(serial) => Connect::Attach(Session {
                serial: serial.clone(),
                avd_id: entry.id.clone(),
            }),
            None => Connect::Start {
                avd_id: entry.id.clone(),
            },
        }
    }
}

pub fn single_running(running: &[Session]) -> Option<Connect> {
    match running {
        [session] => Some(Connect::Attach(session.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn avd(id: &str) -> Avd {
        Avd { id: id.to_owned() }
    }

    fn session(serial: &str, avd_id: &str) -> Session {
        Session {
            serial: serial.to_owned(),
            avd_id: avd_id.to_owned(),
        }
    }

    #[test]
    fn merges_installed_and_running_avds_and_selects_a_running_one() {
        let picker = Picker::from_avds(
            vec![avd("Pixel_8"), avd("medium_phone")],
            &[session("emulator-5554", "medium_phone")],
        )
        .unwrap();
        assert_eq!(
            picker.entries(),
            &[
                AvdEntry {
                    id: "Pixel_8".to_owned(),
                    running: None
                },
                AvdEntry {
                    id: "medium_phone".to_owned(),
                    running: Some("emulator-5554".to_owned())
                }
            ]
        );
        assert_eq!(picker.selected().id, "medium_phone");
        assert_eq!(picker.selected_index(), 1);
        assert_eq!(
            picker.connect(),
            Connect::Attach(session("emulator-5554", "medium_phone"))
        );
    }

    #[test]
    fn adds_running_avds_missing_from_the_installed_list() {
        let picker = Picker::from_avds(vec![], &[session("emulator-5554", "Pixel_8")]).unwrap();
        assert_eq!(picker.entries().len(), 1);
        assert_eq!(
            picker.connect(),
            Connect::Attach(session("emulator-5554", "Pixel_8"))
        );
        assert!(Picker::from_avds(vec![], &[]).is_none());
    }

    #[test]
    fn steps_wrapping_and_starts_stopped_avds() {
        let mut picker = Picker::from_avds(vec![avd("Pixel_8"), avd("medium_phone")], &[]).unwrap();
        assert_eq!(picker.selected().id, "Pixel_8");
        assert_eq!(
            picker.connect(),
            Connect::Start {
                avd_id: "Pixel_8".to_owned()
            }
        );
        picker.step(false);
        assert_eq!(picker.selected().id, "medium_phone");
        assert_eq!(
            picker.connect(),
            Connect::Start {
                avd_id: "medium_phone".to_owned()
            }
        );
        picker.step(true);
        assert_eq!(picker.selected().id, "Pixel_8");
    }

    #[test]
    fn auto_attaches_only_a_single_running_emulator() {
        assert_eq!(
            single_running(&[session("emulator-5554", "Pixel_8")]),
            Some(Connect::Attach(session("emulator-5554", "Pixel_8")))
        );
        assert_eq!(single_running(&[]), None);
        assert_eq!(
            single_running(&[
                session("emulator-5554", "Pixel_8"),
                session("emulator-5556", "medium_phone")
            ]),
            None
        );
    }
}
