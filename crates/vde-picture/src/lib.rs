mod error;
mod exposed;
mod preview;
mod read;
mod round;
mod shot;
mod turn;
mod written;

pub use crate::{
    error::{Error, Result},
    preview::preview,
    read::{decoded, opened, read},
    round::round,
    shot::{Shot, Taken, shot, shot_in},
    written::{write_a_png, write_an_opaque_png},
};
