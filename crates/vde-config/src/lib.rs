mod error;
mod settings;

pub use crate::{
    error::{Error, Result},
    settings::{Keyboard, Screen, Settings, VERSION},
};
