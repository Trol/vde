mod error;
mod read;
mod scaled;
mod shot;
mod written;

pub use crate::{
    error::{Error, Result},
    read::{decoded, opened, read},
    scaled::{centred, covering, fitting, scaled, tiled},
    shot::{Shot, Taken, shot, shot_in},
    written::{write_a_png, write_an_opaque_png},
};
