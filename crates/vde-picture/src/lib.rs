mod error;
mod read;
mod scaled;
mod written;

pub use crate::{
    error::{Error, Result},
    read::{decoded, read},
    scaled::{centred, covering, fitting, scaled, tiled},
    written::{write_a_png, write_an_opaque_png},
};
