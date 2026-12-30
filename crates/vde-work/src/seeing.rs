use std::io;

use serde::{Deserialize, Serialize};

use crate::{
    asking::Asked,
    keyring::{Given, put},
    said::heard,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct WantsToSee {
    pub program: String,
}

impl WantsToSee {
    pub const ASKED_BY: &str = "--see-the-screen";

    pub fn put(&self, asked: &Asked) -> io::Result<Option<Given>> {
        put(Self::ASKED_BY, self, asked)
    }

    pub fn heard(source: impl io::Read) -> io::Result<Self> {
        heard(source)
    }
}
