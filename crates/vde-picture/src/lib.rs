mod error;
mod read;
mod scaled;

pub use crate::{
    error::{Error, Result},
    read::{decoded, read},
    scaled::{covering, scaled},
};
