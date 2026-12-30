mod console;
mod device;
mod error;
mod keys;
mod motion;
mod shortcut;
mod touchpad;
mod touchscreen;

use std::{fs, path::PathBuf};

use evdev::{AbsoluteAxisCode, KeyCode, PropType, RelativeAxisCode};

pub use crate::{
    console::Console,
    device::{Device, Gesture, Input, Lights, Manners},
    error::{Error, Result},
    keys::{Change, Keys, Modifiers},
    motion::{Manner, Pace},
    shortcut::{Chords, Command, Knob, Numbered, Shortcuts},
    touchpad::{Clicks, TouchManner},
    touchscreen::Touch,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyboard,
    Mouse,
    Touchpad,
    Touchscreen,
    Pointer,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    pub name: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Traits {
    types_letters: bool,
    moves_by_steps: bool,
    knows_positions: bool,
    points_at_places: bool,
    is_a_screen: bool,
    clicks: bool,
}

impl Traits {
    fn of(device: &evdev::Device) -> Self {
        let has_key = |key| {
            device
                .supported_keys()
                .is_some_and(|keys| keys.contains(key))
        };

        Self {
            types_letters: has_key(KeyCode::KEY_A) && has_key(KeyCode::KEY_ENTER),
            moves_by_steps: device
                .supported_relative_axes()
                .is_some_and(|axes| axes.contains(RelativeAxisCode::REL_X)),
            knows_positions: device
                .supported_absolute_axes()
                .is_some_and(|axes| axes.contains(AbsoluteAxisCode::ABS_MT_POSITION_X)),
            points_at_places: device
                .supported_absolute_axes()
                .is_some_and(|axes| axes.contains(AbsoluteAxisCode::ABS_X)),
            is_a_screen: device.properties().contains(PropType::DIRECT),
            clicks: has_key(KeyCode::BTN_LEFT),
        }
    }

    const fn kind(self) -> Kind {
        if self.knows_positions && self.is_a_screen {
            Kind::Touchscreen
        } else if self.knows_positions && self.clicks {
            Kind::Touchpad
        } else if self.moves_by_steps && self.clicks {
            Kind::Mouse
        } else if self.points_at_places && self.clicks {
            Kind::Pointer
        } else if self.types_letters {
            Kind::Keyboard
        } else {
            Kind::Other
        }
    }
}

pub fn openable() -> Vec<Found> {
    evdev::enumerate()
        .map(|(path, device)| Found {
            path,
            name: device.name().unwrap_or_default().to_owned(),
            kind: Traits::of(&device).kind(),
        })
        .collect()
}

pub fn nodes() -> Result<Vec<PathBuf>> {
    const FOLDER: &str = "/dev/input";
    const NODE: &str = "event";

    let listing = |source| Error::Listing {
        path: PathBuf::from(FOLDER),
        source,
    };
    let mut found = Vec::new();

    for entry in fs::read_dir(FOLDER).map_err(listing)? {
        let entry = entry.map_err(listing)?;

        if entry.file_name().to_string_lossy().starts_with(NODE) {
            found.push(entry.path());
        }
    }

    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::{Kind, Traits};

    #[test]
    fn a_device_is_told_by_what_it_can_do() {
        let touchpad = Traits {
            knows_positions: true,
            clicks: true,
            ..Traits::default()
        };
        let touchscreen = Traits {
            is_a_screen: true,
            ..touchpad
        };
        let mouse = Traits {
            moves_by_steps: true,
            clicks: true,
            ..Traits::default()
        };
        let pointer = Traits {
            points_at_places: true,
            clicks: true,
            ..Traits::default()
        };
        let keyboard = Traits {
            types_letters: true,
            ..Traits::default()
        };

        assert_eq!(touchpad.kind(), Kind::Touchpad);
        assert_eq!(touchscreen.kind(), Kind::Touchscreen);
        assert_eq!(mouse.kind(), Kind::Mouse);
        assert_eq!(pointer.kind(), Kind::Pointer);
        assert_eq!(keyboard.kind(), Kind::Keyboard);
        assert_eq!(Traits::default().kind(), Kind::Other);
    }
}
