mod error;
mod screens;
mod settings;
mod watch;
mod written;

pub use crate::{
    error::{Error, Result},
    screens::{NoMode, NoPlace, Screen, Side, Stands, Varies, WishedMode, turning},
    settings::{
        Arranged, Buttons, Clicks, Clipboard, Corner, Files, Hours, Icons, Keyboard, Notifications,
        Opens, Pace, Panel, Part, Pointer, Rest, Settings, Sorted, Start, Text, Time, Touchpad,
        VERSION, Wallpaper,
    },
    watch::Watch,
};
