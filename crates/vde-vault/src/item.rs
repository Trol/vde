use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::bytes::Bytes;

pub type Attributes = BTreeMap<String, String>;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize,
)]
#[serde(transparent)]
pub struct Id(pub u64);

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Item {
    pub id: Id,
    pub label: String,
    pub schema: String,
    pub attributes: Attributes,
    pub value: Bytes,
    pub content: String,
    pub by: String,
    pub readers: BTreeMap<String, u64>,
    pub made: u64,
    pub changed: u64,
    pub read: Option<u64>,
}

impl Item {
    pub fn length(&self) -> usize {
        let attributes: usize = self
            .attributes
            .iter()
            .map(|(name, value)| name.len() + value.len())
            .sum();

        self.label.len()
            + self.schema.len()
            + self.content.len()
            + self.value.reveal().len()
            + attributes
    }

    pub fn has_all(&self, wanted: &Attributes) -> bool {
        wanted
            .iter()
            .all(|(name, value)| self.attributes.get(name) == Some(value))
    }
}
