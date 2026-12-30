mod bindings;
mod error;
mod motion;
mod pages;
mod screens;
mod settings;
mod trial;
mod watch;
mod written;

pub use crate::{
    bindings::{Bindings, Does},
    error::{Error, Result},
    motion::{Comes, Crosses, Motion},
    pages::Page,
    screens::{NoMode, NoPlace, Screen, Side, Stands, Varies, WishedMode, turning},
    settings::{
        Arranged, Buttons, Clicks, Clipboard, Corner, Day, Desks, Files, Hours, Icons, Keyboard,
        Notifications, Opens, Pace, Painted, Panel, Part, Pointer, Rest, Settings, Sorted, Start,
        Switcher, Text, Time, TitleBars, Touchpad, VERSION, Wallpaper, Windows,
    },
    trial::Trial,
    watch::Watch,
};
