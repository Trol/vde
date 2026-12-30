mod error;
mod preview;
mod read;
mod shot;
mod turn;
mod written;

pub use crate::{
    error::{Error, Result},
    preview::preview,
    read::{decoded, opened, read},
    shot::{Shot, Taken, shot, shot_in},
    written::{write_a_png, write_an_opaque_png},
};
