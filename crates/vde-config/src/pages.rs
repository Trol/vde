#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Appearance,
    Panel,
    Start,
    Windows,
    Animations,
    Notifications,
    Screens,
    Sound,
    Keyboard,
    Pointing,
    Bluetooth,
    Network,
    Security,
    Pictures,
    Rest,
    Language,
    Beginning,
    Defaults,
    Shortcuts,
    About,
}

impl Page {
    pub const GROUPS: [(&str, &[Self]); 3] = [
        (
            "Desktop",
            &[
                Self::Appearance,
                Self::Panel,
                Self::Start,
                Self::Windows,
                Self::Animations,
                Self::Notifications,
                Self::Pictures,
            ],
        ),
        (
            "Devices",
            &[
                Self::Screens,
                Self::Sound,
                Self::Keyboard,
                Self::Pointing,
                Self::Bluetooth,
            ],
        ),
        (
            "System",
            &[
                Self::Network,
                Self::Security,
                Self::Rest,
                Self::Language,
                Self::Beginning,
                Self::Defaults,
                Self::Shortcuts,
                Self::About,
            ],
        ),
    ];

    pub fn all() -> impl Iterator<Item = Self> {
        Self::GROUPS
            .into_iter()
            .flat_map(|(_, pages)| pages)
            .copied()
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::all().find(|page| page.name() == name)
    }

    pub const fn name(self) -> &'static str {
        self.told().0
    }

    pub const fn about(self) -> &'static str {
        self.told().1
    }

    const fn told(self) -> (&'static str, &'static str) {
        match self {
            Self::Appearance => ("Appearance", "How windows, text and icons look."),
            Self::Panel => (
                "Panel",
                "The bar with your windows, the clock and the signs.",
            ),
            Self::Start => (
                "Start menu",
                "What opens with the Super key or the button on the panel.",
            ),
            Self::Windows => ("Windows", "Their title bars, and the desktops they lie on."),
            Self::Animations => (
                "Animations",
                "How things open, close and move, and how fast.",
            ),
            Self::Notifications => ("Notifications", "Where they appear and how long they stay."),
            Self::Pictures => (
                "Screenshots",
                "What the Print key does, and where pictures of the screen go.",
            ),
            Self::Screens => (
                "Screens",
                "Pick a screen to change it. Drag them to where they really stand.",
            ),
            Self::Sound => ("Sound", "What plays and records, and how loud."),
            Self::Keyboard => (
                "Keyboard",
                "Which letters the keys write, and how they repeat.",
            ),
            Self::Pointing => ("Mouse and touchpad", "How the pointer and scrolling feel."),
            Self::Bluetooth => ("Bluetooth", "Headphones, controllers and phones."),
            Self::Network => ("Network", "Wi-Fi, cable and VPN."),
            Self::Security => ("Security", "What programs may do, and who is offered it."),
            Self::Rest => ("Power and lock", "Sleep, battery, lid and locking."),
            Self::Language => (
                "Language",
                "What VDE speaks, and how it writes dates and numbers.",
            ),
            Self::Beginning => (
                "Start-up programs",
                "What starts by itself when you log in.",
            ),
            Self::Defaults => (
                "Default programs",
                "Which program opens web pages, mail, files and the rest.",
            ),
            Self::Shortcuts => (
                "Shortcuts",
                "Click one and press the new keys. Backspace leaves it without.",
            ),
            Self::About => ("About", "This machine and the version of VDE."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Page;

    #[test]
    fn every_page_is_found_by_its_name() {
        for page in Page::all() {
            assert_eq!(Page::named(page.name()), Some(page));
        }

        assert_eq!(Page::named("Nothing"), None);
    }
}
