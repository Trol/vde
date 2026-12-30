use std::{
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
};

use evdev::{Device, EventSummary, KeyCode};

use crate::{
    Kind, Traits,
    error::{Error, Result},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    SwitchTo { console: u32 },
    Leave,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    controls: [bool; 2],
    alts: [bool; 2],
}

impl Held {
    fn heard(&mut self, key: KeyCode, value: i32) -> Option<Command> {
        const UP: i32 = 0;
        const DOWN: i32 = 1;
        const CONSOLES: [KeyCode; 12] = [
            KeyCode::KEY_F1,
            KeyCode::KEY_F2,
            KeyCode::KEY_F3,
            KeyCode::KEY_F4,
            KeyCode::KEY_F5,
            KeyCode::KEY_F6,
            KeyCode::KEY_F7,
            KeyCode::KEY_F8,
            KeyCode::KEY_F9,
            KeyCode::KEY_F10,
            KeyCode::KEY_F11,
            KeyCode::KEY_F12,
        ];

        let is_held = value != UP;

        match key {
            KeyCode::KEY_LEFTCTRL => self.controls[0] = is_held,
            KeyCode::KEY_RIGHTCTRL => self.controls[1] = is_held,
            KeyCode::KEY_LEFTALT => self.alts[0] = is_held,
            KeyCode::KEY_RIGHTALT => self.alts[1] = is_held,
            _ => {}
        }

        if value != DOWN || !self.controls.contains(&true) || !self.alts.contains(&true) {
            return None;
        }

        if key == KeyCode::KEY_BACKSPACE {
            return Some(Command::Leave);
        }

        (1..)
            .zip(CONSOLES)
            .find(|(_, known)| *known == key)
            .map(|(console, _)| Command::SwitchTo { console })
    }
}

pub struct Keyboard {
    device: Device,
    held: Held,
}

impl AsFd for Keyboard {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.device.as_fd()
    }
}

impl Keyboard {
    pub fn over(fd: OwnedFd) -> Result<Option<Self>> {
        let device = Device::from_fd(fd).map_err(|source| Error::Unknown { source })?;

        if Traits::of(&device).kind() != Kind::Keyboard {
            return Ok(None);
        }

        device
            .set_nonblocking(true)
            .map_err(|source| Error::Unknown { source })?;

        Ok(Some(Self {
            device,
            held: Held::default(),
        }))
    }

    pub fn commands(&mut self) -> Result<Vec<Command>> {
        let events = match self.device.fetch_events() {
            Ok(events) => events,
            Err(source) if source.kind() == io::ErrorKind::WouldBlock => return Ok(Vec::new()),
            Err(source) => return Err(Error::Reading { source }),
        };

        Ok(events
            .filter_map(|event| match event.destructure() {
                EventSummary::Key(_, key, value) => self.held.heard(key, value),
                _ => None,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use evdev::KeyCode;

    use super::{Command, Held};

    fn typed(keys: &[(KeyCode, i32)]) -> Vec<Command> {
        let mut held = Held::default();

        keys.iter()
            .filter_map(|(key, value)| held.heard(*key, *value))
            .collect()
    }

    #[test]
    fn control_and_alt_with_a_function_key_name_a_console() {
        assert_eq!(
            typed(&[
                (KeyCode::KEY_LEFTCTRL, 1),
                (KeyCode::KEY_RIGHTALT, 1),
                (KeyCode::KEY_F3, 1),
                (KeyCode::KEY_F3, 2),
                (KeyCode::KEY_F3, 0),
                (KeyCode::KEY_F12, 1),
                (KeyCode::KEY_BACKSPACE, 1),
            ]),
            [
                Command::SwitchTo { console: 3 },
                Command::SwitchTo { console: 12 },
                Command::Leave
            ]
        );
    }

    #[test]
    fn a_key_let_go_of_no_longer_counts() {
        assert_eq!(typed(&[(KeyCode::KEY_F3, 1)]), []);
        assert_eq!(
            typed(&[
                (KeyCode::KEY_LEFTCTRL, 1),
                (KeyCode::KEY_LEFTALT, 1),
                (KeyCode::KEY_LEFTCTRL, 0),
                (KeyCode::KEY_BACKSPACE, 1),
            ]),
            []
        );
    }
}
