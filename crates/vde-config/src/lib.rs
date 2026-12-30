mod error;
mod settings;
mod watch;
mod written;

pub use crate::{
    error::{Error, Result},
    settings::{
        Buttons, Corner, Icons, Keyboard, Notifications, Panel, Part, Screen, Settings, Text,
        VERSION, Wallpaper,
    },
    watch::Watch,
};
