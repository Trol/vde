mod error;
mod settings;
mod watch;
mod written;

pub use crate::{
    error::{Error, Result},
    settings::{Keyboard, Panel, Screen, Settings, VERSION, Wallpaper},
    watch::Watch,
};
