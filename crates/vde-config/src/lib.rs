mod error;
mod screens;
mod settings;
mod watch;
mod written;

pub use crate::{
    error::{Error, Result},
    screens::{NoMode, NoPlace, Screen, Side, Stands, Varies, WishedMode, turning},
    settings::{
        Arranged, Buttons, Corner, Files, Icons, Keyboard, Notifications, Opens, Panel, Part,
        Pointer, Rest, Settings, Sorted, Start, Text, VERSION, Wallpaper,
    },
    watch::Watch,
};
