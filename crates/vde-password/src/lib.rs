mod checker;
mod error;
mod people;

pub use crate::{
    checker::{Checker, Standing, waits_after},
    error::{Error, Result},
    people::{People, Person, administrators, picture_of},
};
