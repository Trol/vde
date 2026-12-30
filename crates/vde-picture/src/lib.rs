mod error;
mod read;
mod scaled;
mod written;

pub use crate::{
    error::{Error, Result},
    read::{decoded, read},
    scaled::{covering, scaled},
    written::write_an_opaque_png,
};
