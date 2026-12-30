use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use vde_core::Chord;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Does {
    Close,
    Minimize,
    Maximize,
    FillTheScreen,
    StayOnTop,
    StepLeft,
    StepRight,
    StepUp,
    StepDown,
    SendLeft,
    SendRight,
    SendUp,
    SendDown,
    DesktopBefore,
    DesktopAfter,
    TakeToTheDesktopBefore,
    TakeToTheDesktopAfter,
    ShowTheDesktop,
    ShowAllWindows,
    Search,
    Clipboard,
    Lock,
    Files,
    Settings,
    Terminal,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Bindings {
    pub programs: BTreeMap<Chord, String>,
    #[serde(flatten)]
    changed: BTreeMap<Does, Vec<Chord>>,
}

impl Does {
    pub const ALL: [Self; 25] = [
        Self::Close,
        Self::Minimize,
        Self::Maximize,
        Self::FillTheScreen,
        Self::StayOnTop,
        Self::StepLeft,
        Self::StepRight,
        Self::StepUp,
        Self::StepDown,
        Self::SendLeft,
        Self::SendRight,
        Self::SendUp,
        Self::SendDown,
        Self::DesktopBefore,
        Self::DesktopAfter,
        Self::TakeToTheDesktopBefore,
        Self::TakeToTheDesktopAfter,
        Self::ShowTheDesktop,
        Self::ShowAllWindows,
        Self::Search,
        Self::Clipboard,
        Self::Lock,
        Self::Files,
        Self::Settings,
        Self::Terminal,
    ];

    const fn written(self) -> &'static str {
        match self {
            Self::Close => "alt+f4",
            Self::Minimize => "super+page-down",
            Self::Maximize => "super+page-up",
            Self::FillTheScreen => "super+f",
            Self::StayOnTop => "super+t",
            Self::StepLeft => "super+left",
            Self::StepRight => "super+right",
            Self::StepUp => "super+up",
            Self::StepDown => "super+down",
            Self::SendLeft => "shift+super+left",
            Self::SendRight => "shift+super+right",
            Self::SendUp => "shift+super+up",
            Self::SendDown => "shift+super+down",
            Self::DesktopBefore => "ctrl+super+left",
            Self::DesktopAfter => "ctrl+super+right",
            Self::TakeToTheDesktopBefore => "ctrl+shift+super+left",
            Self::TakeToTheDesktopAfter => "ctrl+shift+super+right",
            Self::ShowTheDesktop => "super+d",
            Self::ShowAllWindows => "super+w",
            Self::Search => "alt+space",
            Self::Clipboard => "super+v",
            Self::Lock => "super+l",
            Self::Files => "super+e",
            Self::Settings => "super+i",
            Self::Terminal => "ctrl+alt+t",
        }
    }

    pub fn usual(self) -> Vec<Chord> {
        self.written().parse().into_iter().collect()
    }
}

impl Bindings {
    pub fn of(&self, does: Does) -> Vec<Chord> {
        self.changed
            .get(&does)
            .cloned()
            .unwrap_or_else(|| does.usual())
    }

    pub fn change(&mut self, does: Does, chords: Vec<Chord>) {
        for other in Does::ALL.into_iter().filter(|other| *other != does) {
            let mut kept = self.of(other);

            let before = kept.len();

            kept.retain(|chord| !chords.contains(chord));

            if kept.len() != before {
                self.put(other, kept);
            }
        }

        self.put(does, chords);
    }

    pub fn unless_usual(&self, does: Does) -> Option<&Vec<Chord>> {
        self.changed.get(&does)
    }

    fn put(&mut self, does: Does, chords: Vec<Chord>) {
        if chords == does.usual() {
            self.changed.remove(&does);
        } else {
            self.changed.insert(does, chords);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bindings, Does};

    #[test]
    fn everything_has_a_key_of_its_own_from_the_start() {
        let mut seen = Vec::new();

        for does in Does::ALL {
            let [chord] = does.usual()[..] else {
                panic!("{does:?}");
            };

            assert!(!seen.contains(&chord), "{does:?}");

            seen.push(chord);
        }
    }

    #[test]
    fn a_key_does_one_thing_and_is_taken_from_what_it_did() {
        let mut bindings = Bindings::default();
        let lock = Does::Lock.usual();

        bindings.change(Does::Close, lock.clone());

        assert_eq!(bindings.of(Does::Close), lock);
        assert!(bindings.of(Does::Lock).is_empty());

        bindings.change(Does::Lock, lock);
        bindings.change(Does::Close, Does::Close.usual());

        assert_eq!(bindings, Bindings::default());
    }
}
