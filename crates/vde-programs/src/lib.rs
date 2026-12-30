mod command;
mod entry;
mod error;
mod folders;
mod icons;
mod programs;

pub use crate::{
    command::{found, start},
    entry::{Entry, Kind},
    error::{Error, Result},
    icons::{Icons, Shelf, icon_themes},
    programs::{all, of_a_window},
};
