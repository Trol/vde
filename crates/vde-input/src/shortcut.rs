use evdev::KeyCode;
use vde_core::{Chord, Edge, Modifiers};

use crate::keys::Keys;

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
    Search,
    CloseTheWindow,
    MinimizeTheWindow,
    MaximizeTheWindow,
    FillTheScreen,
    StayOnTop,
    ShowTheDesk,
    ShowAllWindows,
    OpenTheFiles,
    OpenTheSettings,
    OpenATerminal,
    BeginAProgram {
        place: usize,
    },
    StrikeAButton {
        place: usize,
    },
    HearThemAgain,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bound {
    held: Modifiers,
    code: u16,
    does: Command,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shortcuts {
    bound: Vec<Bound>,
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
    pub fn bound(&mut self, chords: impl IntoIterator<Item = (Chord, Command)>, keys: &Keys) {
        self.bound = chords
            .into_iter()
            .filter_map(|(chord, does)| {
                Some(Bound {
                    held: chord.held,
                    code: keys.code_of(chord.key)?,
                    does,
                })
            })
            .collect();
    }

    pub fn let_go(&mut self) {
        *self = Self {
            bound: std::mem::take(&mut self.bound),
            ..Self::default()
        };
    }

    fn held(&self) -> Modifiers {
        [
            (self.controls.contains(&true), Modifiers::CONTROL),
            (self.alts[0], Modifiers::ALT),
            (self.shifts.contains(&true), Modifiers::SHIFT),
            (self.supers.contains(&true), Modifiers::SUPER),
        ]
        .into_iter()
        .filter(|(is_held, _)| *is_held)
        .fold(Modifiers::NONE, |held, (_, modifier)| held | modifier)
    }

    fn does(&self, code: u16) -> Option<Command> {
        let held = self.held();

        self.bound
            .iter()
            .find(|bound| (bound.held, bound.code) == (held, code))
            .map(|bound| bound.does)
    }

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

        const NUMBERS: [KeyCode; 9] = [
            KeyCode::KEY_1,
            KeyCode::KEY_2,
            KeyCode::KEY_3,
            KeyCode::KEY_4,
            KeyCode::KEY_5,
            KeyCode::KEY_6,
            KeyCode::KEY_7,
            KeyCode::KEY_8,
            KeyCode::KEY_9,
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

        if is_pressed && key == KeyCode::KEY_COFFEE {
            return Some(Command::Lock);
        }

        if is_pressed && self.held() == Modifiers::SUPER {
            if key == KeyCode::KEY_ESC {
                return Some(Command::HearThemAgain);
            }

            if let Some(place) = NUMBERS.iter().position(|known| *known == key) {
                return Some(Command::StrikeAButton { place });
            }
        }

        let has_control = self.controls.contains(&true);

        if self.is_switching && !self.alts[0] {
            self.is_switching = false;
            return Some(Command::TakeTheWindow);
        }

        if !is_pressed {
            return None;
        }

        if self.alts[0]
            && !has_control
            && let Some(command) = self.of_the_windows(key)
        {
            return Some(command);
        }

        if has_control && self.alts.contains(&true) {
            let console = (1..).zip(CONSOLES).find(|(_, known)| *known == key);

            if key == KeyCode::KEY_BACKSPACE {
                return Some(Command::Leave);
            }

            if let Some((console, _)) = console {
                return Some(Command::SwitchTo { console });
            }
        }

        self.does(code)
    }

    fn pictures_by(&self, key: KeyCode) -> Option<Knob> {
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

            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use evdev::KeyCode;
    use vde_core::Edge;

    use super::{Command, Knob, Shortcuts};
    use crate::keys::Keys;

    fn typed(keys: &[(KeyCode, i32)]) -> Vec<Command> {
        typed_with(&[("super+l", Command::Lock)], keys)
    }

    fn typed_with(bound: &[(&str, Command)], keys: &[(KeyCode, i32)]) -> Vec<Command> {
        let mut held = Shortcuts::default();
        let bound = bound
            .iter()
            .map(|(chord, command)| (chord.parse().unwrap(), *command));

        held.bound(bound, &Keys::of(Some("us"), "", &[]));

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
    fn a_chord_does_what_it_is_bound_to_with_exactly_what_is_held() {
        const SUPER: KeyCode = KeyCode::KEY_LEFTMETA;

        let left = Command::StepTheWindow { toward: Edge::Left };
        let before = Command::StepTheDesk {
            is_backwards: true,
            takes_the_window: false,
        };

        let bound = [("super+left", left), ("ctrl+super+left", before)];

        assert_eq!(
            typed_with(
                &bound,
                &[
                    (SUPER, 1),
                    (KeyCode::KEY_LEFT, 1),
                    (KeyCode::KEY_LEFT, 0),
                    (KeyCode::KEY_LEFTCTRL, 1),
                    (KeyCode::KEY_LEFT, 1),
                    (KeyCode::KEY_LEFTSHIFT, 1),
                    (KeyCode::KEY_LEFT, 1),
                    (SUPER, 0),
                    (KeyCode::KEY_LEFT, 1),
                ]
            ),
            [left, before]
        );
    }

    #[test]
    fn a_letter_is_where_the_layout_has_it() {
        let struck = |layout, code: KeyCode| {
            let mut held = Shortcuts::default();

            held.bound(
                [("super+q".parse().unwrap(), Command::CloseTheWindow)],
                &Keys::of(Some(layout), "", &[]),
            );
            held.heard(KeyCode::KEY_LEFTMETA.0, true);
            held.heard(code.0, true)
        };

        assert_eq!(struck("us", KeyCode::KEY_Q), Some(Command::CloseTheWindow));
        assert_eq!(struck("fr", KeyCode::KEY_A), Some(Command::CloseTheWindow));
        assert_eq!(struck("fr", KeyCode::KEY_Q), None);
        assert_eq!(struck("ru", KeyCode::KEY_Q), Some(Command::CloseTheWindow));
    }

    #[test]
    fn super_and_a_number_strike_a_button_of_the_panel() {
        assert_eq!(
            typed(&[
                (KeyCode::KEY_RIGHTMETA, 1),
                (KeyCode::KEY_3, 1),
                (KeyCode::KEY_ESC, 1),
                (KeyCode::KEY_LEFTSHIFT, 1),
                (KeyCode::KEY_3, 1),
            ]),
            [Command::StrikeAButton { place: 2 }, Command::HearThemAgain,]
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
            typed_with(
                &[("alt+f4", Command::CloseTheWindow)],
                &[(ALT, 1), (KeyCode::KEY_F4, 1)]
            ),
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
