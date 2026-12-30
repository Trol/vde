mod error;
mod settings;
mod watch;
mod written;

pub use crate::{
    error::{Error, Result},
    settings::{
        Arranged, Buttons, Corner, Files, Icons, Keyboard, Notifications, Opens, Panel, Part,
        Pointer, Rest, Screen, Settings, Sorted, Start, Text, VERSION, Varies, Wallpaper,
    },
    watch::Watch,
};
