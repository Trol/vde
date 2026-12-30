use std::io;

use serde::{Deserialize, Serialize};

use crate::{
    asking::{Asked, answered_by},
    said::{heard, told},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct OneSetting {
    pub page: String,
    pub group: String,
    pub name: String,
    pub about: String,
}

impl OneSetting {
    pub const LISTED_BY: &str = "--list";

    pub fn id(&self) -> String {
        format!("{}\t{}", self.group, self.name)
    }

    pub fn all() -> io::Result<Vec<Self>> {
        let listed = answered_by(
            "vde-settings",
            [Self::LISTED_BY.to_owned()],
            &[],
            &Asked::default(),
        )?;

        listed.map_or_else(|| Ok(Vec::new()), |listed| heard(listed.as_slice()))
    }

    pub fn tell(all: &[Self], into: impl io::Write) -> io::Result<()> {
        told(&all, into)
    }
}
