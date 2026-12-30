mod beginning;
mod command;
mod entry;
mod error;
mod folders;
mod icons;
mod mimes;
mod openers;
pub mod own_icons;
mod programs;
mod used;

pub use crate::{
    beginning::{Beginner, Beginners},
    command::{begin, found, open, run, start, visit},
    entry::{Action, Entry, Group, Kind},
    error::{Error, Result},
    folders::{own_folder, own_folder_said_in, own_folders},
    icons::{
        Dress, Icons, Shelf, icon_of, icon_themes, picture_of, pointer_themes, usual_pointer_theme,
    },
    mimes::{FOLDER, Mimes},
    openers::Openers,
    programs::{all, of_a_file, of_a_window, own},
    used::Used,
};
