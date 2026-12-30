mod command;
mod entry;
mod error;
mod folders;
mod icons;
mod programs;
mod used;

pub use crate::{
    command::{found, start},
    entry::{Entry, Group, Kind},
    error::{Error, Result},
    icons::{Icons, Shelf, icon_themes, pointer_themes},
    programs::{all, of_a_window},
    used::Used,
};
