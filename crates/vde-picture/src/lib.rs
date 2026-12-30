mod error;
mod read;
mod shot;
mod written;

pub use crate::{
    error::{Error, Result},
    read::{decoded, opened, read},
    shot::{Shot, Taken, shot, shot_in},
    written::{write_a_png, write_an_opaque_png},
};
