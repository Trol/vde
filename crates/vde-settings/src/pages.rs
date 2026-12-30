pub mod accent;
mod animations;
pub mod appearance;
pub mod beginning;
pub mod connections;
pub mod keyboard;
mod notifications;
mod panel;
pub mod picker;
mod pointing;
mod rest;
pub mod screens;
mod shortcuts;
mod start;
mod windows;

use vde_toolkit::widgets::Icon;

use crate::{SettingsApp, pages::connections::Connection, sheet::Sheet};

pub const GROUPS: [(&str, &[Page]); 3] = [
    (
        "Desktop",
        &[
            Page::Appearance,
            Page::Panel,
            Page::Start,
            Page::Windows,
            Page::Animations,
            Page::Notifications,
        ],
    ),
    (
        "Devices",
        &[
            Page::Screens,
            Page::Sound,
            Page::Keyboard,
            Page::Pointing,
            Page::Bluetooth,
        ],
    ),
    (
        "System",
        &[Page::Network, Page::Rest, Page::Beginning, Page::Shortcuts],
    ),
];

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
    Rest,
    Beginning,
    Shortcuts,
}

impl Page {
    pub fn all() -> impl Iterator<Item = Self> {
        GROUPS.into_iter().flat_map(|(_, pages)| pages).copied()
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::all().find(|page| page.told().1 == name)
    }

    pub fn told(self) -> (Icon, &'static str, &'static str) {
        match self {
            Self::Appearance => (
                Icon::Palette,
                "Appearance",
                "How windows, text and icons look.",
            ),
            Self::Panel => (
                Icon::Window,
                "Panel",
                "The bar with your windows, the clock and the signs.",
            ),
            Self::Start => (
                Icon::Start,
                "Start menu",
                "What opens with the Super key or the button on the panel.",
            ),
            Self::Windows => (
                Icon::Windows,
                "Windows",
                "Their title bars, and the desktops they lie on.",
            ),
            Self::Animations => (
                Icon::Play,
                "Animations",
                "How things open, close and move, and how fast.",
            ),
            Self::Notifications => (
                Icon::Bell,
                "Notifications",
                "Where they appear and how long they stay.",
            ),
            Self::Screens => (
                Icon::Screen,
                "Screens",
                "Pick a screen to change it. Drag them to where they really stand.",
            ),
            Self::Sound => (Icon::Loud, "Sound", "What plays and records, and how loud."),
            Self::Keyboard => (
                Icon::Keys,
                "Keyboard",
                "Which letters the keys write, and how they repeat.",
            ),
            Self::Pointing => (
                Icon::Mouse,
                "Mouse and touchpad",
                "How the pointer and scrolling feel.",
            ),
            Self::Bluetooth => (
                Icon::Bluetooth,
                "Bluetooth",
                "Headphones, controllers and phones.",
            ),
            Self::Network => (Icon::Strong, "Network", "Wi-Fi, cable and VPN."),
            Self::Rest => (
                Icon::Lock,
                "Power and lock",
                "What happens when nobody is here.",
            ),
            Self::Beginning => (
                Icon::Power,
                "Start-up programs",
                "What starts by itself when you log in.",
            ),
            Self::Shortcuts => (
                Icon::Command,
                "Shortcuts",
                "Click one and press the new keys. Backspace leaves it without.",
            ),
        }
    }

    pub const fn connection(self) -> Option<Connection> {
        match self {
            Self::Sound => Some(Connection::Sound),
            Self::Network => Some(Connection::Network),
            Self::Bluetooth => Some(Connection::Bluetooth),
            _ => None,
        }
    }

    pub fn sheet(self, app: &SettingsApp) -> Sheet {
        let mut sheet = Sheet::of(&app.settings);

        match self {
            Self::Appearance => appearance::fill(&mut sheet, app),
            Self::Panel => panel::fill(&mut sheet, app),
            Self::Start => start::fill(&mut sheet),
            Self::Windows => windows::fill(&mut sheet),
            Self::Animations => animations::fill(&mut sheet),
            Self::Notifications => notifications::fill(&mut sheet),
            Self::Screens => screens::fill(&mut sheet, app),
            Self::Keyboard => keyboard::fill(&mut sheet, app),
            Self::Pointing => pointing::fill(&mut sheet),
            Self::Rest => rest::fill(&mut sheet),
            Self::Shortcuts => shortcuts::fill(&mut sheet),
            Self::Beginning => sheet.free("", app.beginning.view()),

            Self::Sound | Self::Network | Self::Bluetooth => {
                let view = self
                    .connection()
                    .and_then(|connection| app.connections.view(connection));

                if let Some(view) = view {
                    sheet.free("", view);
                }
            }
        }

        sheet
    }
}
