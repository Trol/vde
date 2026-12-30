use evdev::KeyCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    SwitchTo { console: u32 },
    Leave,
    OpenTheLauncher,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shortcuts {
    controls: [bool; 2],
    alts: [bool; 2],
    is_tapped: bool,
}

impl Shortcuts {
    pub const fn interrupted(&mut self) {
        self.is_tapped = false;
    }

    pub fn heard(&mut self, code: u16, is_pressed: bool) -> Option<Command> {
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

        let key = KeyCode(code);

        match key {
            KeyCode::KEY_LEFTCTRL => self.controls[0] = is_pressed,
            KeyCode::KEY_RIGHTCTRL => self.controls[1] = is_pressed,
            KeyCode::KEY_LEFTALT => self.alts[0] = is_pressed,
            KeyCode::KEY_RIGHTALT => self.alts[1] = is_pressed,
            _ => {}
        }

        let is_super = matches!(key, KeyCode::KEY_LEFTMETA | KeyCode::KEY_RIGHTMETA);

        if is_super && !is_pressed {
            return std::mem::take(&mut self.is_tapped).then_some(Command::OpenTheLauncher);
        }

        if is_pressed {
            self.is_tapped =
                is_super && !self.controls.contains(&true) && !self.alts.contains(&true);
        }

        if !is_pressed || !self.controls.contains(&true) || !self.alts.contains(&true) {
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

#[cfg(test)]
mod tests {
    use evdev::KeyCode;

    use super::{Command, Shortcuts};

    fn typed(keys: &[(KeyCode, i32)]) -> Vec<Command> {
        let mut held = Shortcuts::default();

        keys.iter()
            .filter_map(|(key, value)| held.heard(key.0, *value == 1))
            .collect()
    }

    #[test]
    fn control_and_alt_with_a_function_key_name_a_console() {
        assert_eq!(
            typed(&[
                (KeyCode::KEY_LEFTCTRL, 1),
                (KeyCode::KEY_RIGHTALT, 1),
                (KeyCode::KEY_F3, 1),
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
    fn the_super_key_opens_the_launcher_only_when_it_is_struck_alone() {
        const SUPER: KeyCode = KeyCode::KEY_LEFTMETA;

        assert_eq!(typed(&[(SUPER, 1), (SUPER, 0)]), [Command::OpenTheLauncher]);

        for other in [KeyCode::KEY_A, KeyCode::KEY_LEFTSHIFT] {
            assert_eq!(typed(&[(SUPER, 1), (other, 1), (other, 0), (SUPER, 0)]), []);
        }

        assert_eq!(
            typed(&[(KeyCode::KEY_LEFTALT, 1), (SUPER, 1), (SUPER, 0)]),
            []
        );

        let mut held = Shortcuts::default();

        held.heard(SUPER.0, true);
        held.interrupted();

        assert_eq!(held.heard(SUPER.0, false), None);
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
