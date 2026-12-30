mod error;
mod settings;
mod watch;
mod written;

pub use crate::{
    error::{Error, Result},
    settings::{
        Arranged, Buttons, Corner, Icons, Keyboard, Notifications, Opens, Panel, Part, Pointer,
        Screen, Settings, Start, Text, VERSION, Wallpaper,
    },
    watch::Watch,
};
