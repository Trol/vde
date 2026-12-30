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
mod running;
mod used;
mod words;

pub use crate::{
    beginning::{Beginner, Beginners},
    command::{begin, can_run, found, open, run, start, visit},
    entry::{Action, Entry, Group, Kind},
    error::{Error, Result},
    folders::{own_folder, own_folder_said_in, own_folders},
    icons::{Dress, Icons, Shelf, icon_of, icon_themes, picture_of, pointer_themes},
    mimes::{FOLDER, Mimes},
    openers::Openers,
    programs::{APP_IMAGE, FLATPAK, all, behind, kept_by, of_a_file, of_a_window, own},
    running::of_a_process,
    used::Used,
};
