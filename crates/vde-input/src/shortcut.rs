use evdev::KeyCode;
use vde_core::Edge;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Louder,
    Quieter,
    Silent,
    Microphone,
    Brighter,
    Darker,
    PlayOrPause,
    Stop,
    Next,
    Previous,
    Picture,
    PictureOfTheScreen,
    PictureOfTheWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Turn {
        knob: Knob,
        is_pressed: bool,
    },
    SwitchTo {
        console: u32,
    },
    Leave,
    OpenTheLauncher,
    ShowWhatWasCopied,
    Lock,
    CloseTheWindow,
    StepTheWindow {
        toward: Edge,
    },
    SendTheWindow {
        toward: Edge,
    },
    StepTheDesk {
        is_backwards: bool,
        takes_the_window: bool,
    },
    SwitchWindows {
        is_backwards: bool,
    },
    TakeTheWindow,
    KeepTheWindow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shortcuts {
    controls: [bool; 2],
    alts: [bool; 2],
    supers: [bool; 2],
    shifts: [bool; 2],
    is_tapped: bool,
    is_switching: bool,
}

impl Knob {
    pub const fn takes_a_picture(self) -> bool {
        matches!(
            self,
            Self::Picture | Self::PictureOfTheScreen | Self::PictureOfTheWindow
        )
    }

    const fn of(key: KeyCode) -> Option<Self> {
        Some(match key {
            KeyCode::KEY_VOLUMEUP => Self::Louder,
            KeyCode::KEY_VOLUMEDOWN => Self::Quieter,
            KeyCode::KEY_MUTE => Self::Silent,
            KeyCode::KEY_MICMUTE => Self::Microphone,
            KeyCode::KEY_BRIGHTNESSUP => Self::Brighter,
            KeyCode::KEY_BRIGHTNESSDOWN => Self::Darker,
            KeyCode::KEY_PLAYPAUSE => Self::PlayOrPause,
            KeyCode::KEY_STOPCD => Self::Stop,
            KeyCode::KEY_NEXTSONG => Self::Next,
            KeyCode::KEY_PREVIOUSSONG => Self::Previous,
            _ => return None,
        })
    }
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
            KeyCode::KEY_LEFTMETA => self.supers[0] = is_pressed,
            KeyCode::KEY_RIGHTMETA => self.supers[1] = is_pressed,
            KeyCode::KEY_LEFTSHIFT => self.shifts[0] = is_pressed,
            KeyCode::KEY_RIGHTSHIFT => self.shifts[1] = is_pressed,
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

        if let Some(knob) = Knob::of(key).or_else(|| self.pictures_by(key)) {
            return Some(Command::Turn { knob, is_pressed });
        }

        let locks =
            key == KeyCode::KEY_COFFEE || key == KeyCode::KEY_L && self.supers.contains(&true);

        if is_pressed && locks {
            return Some(Command::Lock);
        }

        if is_pressed && key == KeyCode::KEY_V && self.supers.contains(&true) {
            return Some(Command::ShowWhatWasCopied);
        }

        let has_control = self.controls.contains(&true);

        if is_pressed
            && has_control
            && self.supers.contains(&true)
            && let Some(Edge::Left | Edge::Right) = edge_of(key)
        {
            return Some(Command::StepTheDesk {
                is_backwards: key == KeyCode::KEY_LEFT,
                takes_the_window: self.shifts.contains(&true),
            });
        }

        if is_pressed
            && !has_control
            && self.supers.contains(&true)
            && let Some(toward) = edge_of(key)
        {
            return Some(if self.shifts.contains(&true) {
                Command::SendTheWindow { toward }
            } else {
                Command::StepTheWindow { toward }
            });
        }

        if self.is_switching && !self.alts[0] {
            self.is_switching = false;
            return Some(Command::TakeTheWindow);
        }

        if is_pressed && self.alts[0] && !has_control {
            return self.of_the_windows(key);
        }

        if !is_pressed || !has_control || !self.alts.contains(&true) {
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

    fn pictures_by(self, key: KeyCode) -> Option<Knob> {
        (key == KeyCode::KEY_SYSRQ).then(|| {
            if self.alts.contains(&true) {
                Knob::PictureOfTheWindow
            } else if self.shifts.contains(&true) {
                Knob::PictureOfTheScreen
            } else {
                Knob::Picture
            }
        })
    }

    fn of_the_windows(&mut self, key: KeyCode) -> Option<Command> {
        match key {
            KeyCode::KEY_TAB => {
                self.is_switching = true;
                Some(Command::SwitchWindows {
                    is_backwards: self.shifts.contains(&true),
                })
            }

            KeyCode::KEY_ESC if self.is_switching => {
                self.is_switching = false;
                Some(Command::KeepTheWindow)
            }

            KeyCode::KEY_F4 if !self.is_switching => Some(Command::CloseTheWindow),
            _ => None,
        }
    }
}

const fn edge_of(key: KeyCode) -> Option<Edge> {
    Some(match key {
        KeyCode::KEY_LEFT => Edge::Left,
        KeyCode::KEY_RIGHT => Edge::Right,
        KeyCode::KEY_UP => Edge::Top,
        KeyCode::KEY_DOWN => Edge::Bottom,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use evdev::KeyCode;
    use vde_core::Edge;

    use super::{Command, Knob, Shortcuts};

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
    fn super_and_an_arrow_move_the_window_and_not_the_launcher() {
        const SUPER: KeyCode = KeyCode::KEY_LEFTMETA;

        assert_eq!(
            typed(&[
                (SUPER, 1),
                (KeyCode::KEY_LEFT, 1),
                (KeyCode::KEY_LEFT, 0),
                (KeyCode::KEY_LEFTSHIFT, 1),
                (KeyCode::KEY_UP, 1),
                (KeyCode::KEY_LEFTSHIFT, 0),
                (SUPER, 0),
                (KeyCode::KEY_DOWN, 1),
            ]),
            [
                Command::StepTheWindow { toward: Edge::Left },
                Command::SendTheWindow { toward: Edge::Top },
            ]
        );
    }

    #[test]
    fn super_control_and_an_arrow_go_to_the_desktop_beside() {
        assert_eq!(
            typed(&[
                (KeyCode::KEY_RIGHTMETA, 1),
                (KeyCode::KEY_LEFTCTRL, 1),
                (KeyCode::KEY_RIGHT, 1),
                (KeyCode::KEY_LEFTSHIFT, 1),
                (KeyCode::KEY_LEFT, 1),
                (KeyCode::KEY_UP, 1),
            ]),
            [
                Command::StepTheDesk {
                    is_backwards: false,
                    takes_the_window: false,
                },
                Command::StepTheDesk {
                    is_backwards: true,
                    takes_the_window: true,
                },
            ]
        );
    }

    #[test]
    fn super_and_l_lock_the_session() {
        const SUPER: KeyCode = KeyCode::KEY_LEFTMETA;

        assert_eq!(
            typed(&[
                (SUPER, 1),
                (KeyCode::KEY_L, 1),
                (KeyCode::KEY_L, 0),
                (SUPER, 0),
                (KeyCode::KEY_L, 1),
            ]),
            [Command::Lock]
        );
    }

    #[test]
    fn alt_and_tab_go_through_the_windows_until_alt_is_let_go_of() {
        const ALT: KeyCode = KeyCode::KEY_LEFTALT;
        const TAB: KeyCode = KeyCode::KEY_TAB;
        const ON: Command = Command::SwitchWindows {
            is_backwards: false,
        };
        const BACK: Command = Command::SwitchWindows { is_backwards: true };

        assert_eq!(
            typed(&[
                (ALT, 1),
                (TAB, 1),
                (TAB, 0),
                (KeyCode::KEY_LEFTSHIFT, 1),
                (TAB, 1),
                (KeyCode::KEY_LEFTSHIFT, 0),
                (ALT, 0),
                (TAB, 1),
            ]),
            [ON, BACK, Command::TakeTheWindow]
        );
        assert_eq!(
            typed(&[(ALT, 1), (TAB, 1), (KeyCode::KEY_ESC, 1), (ALT, 0)]),
            [ON, Command::KeepTheWindow]
        );
        assert_eq!(typed(&[(KeyCode::KEY_RIGHTALT, 1), (TAB, 1)]), []);
        assert_eq!(
            typed(&[(ALT, 1), (KeyCode::KEY_F4, 1)]),
            [Command::CloseTheWindow]
        );
    }

    #[test]
    fn a_knob_is_turned_whatever_else_is_held() {
        let turned = |is_pressed| Command::Turn {
            knob: Knob::Louder,
            is_pressed,
        };

        assert_eq!(
            typed(&[
                (KeyCode::KEY_LEFTALT, 1),
                (KeyCode::KEY_VOLUMEUP, 1),
                (KeyCode::KEY_VOLUMEUP, 0),
            ]),
            [turned(true), turned(false)]
        );
    }

    #[test]
    fn super_and_v_show_what_was_copied_and_not_the_launcher() {
        const SUPER: KeyCode = KeyCode::KEY_LEFTMETA;
        const V: KeyCode = KeyCode::KEY_V;

        assert_eq!(
            typed(&[(SUPER, 1), (V, 1), (V, 0), (SUPER, 0), (V, 1)]),
            [Command::ShowWhatWasCopied]
        );
    }

    #[test]
    fn what_is_held_says_what_the_picture_is_of() {
        const PRINT: KeyCode = KeyCode::KEY_SYSRQ;

        let taken = |knob| {
            [Command::Turn {
                knob,
                is_pressed: true,
            }]
        };

        assert_eq!(typed(&[(PRINT, 1)]), taken(Knob::Picture));
        assert_eq!(
            typed(&[(KeyCode::KEY_RIGHTSHIFT, 1), (PRINT, 1)]),
            taken(Knob::PictureOfTheScreen)
        );
        assert_eq!(
            typed(&[(KeyCode::KEY_LEFTALT, 1), (PRINT, 1)]),
            taken(Knob::PictureOfTheWindow)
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
