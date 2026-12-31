use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::{
    bytes::Bytes,
    content::Content,
    error::Result,
    item::{Attributes, Id},
    key::fill,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Index {
    salt: Bytes,
    pub rings: Vec<String>,
    pub usual: String,
    pub known: Vec<Known>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Known {
    pub id: Id,
    pub ring: String,
    marks: Vec<Bytes>,
}

impl Index {
    pub fn of(content: &Content) -> Result<Self> {
        let mut salt = [0; 32];

        fill(&mut salt)?;

        let known = content
            .items()
            .map(|(ring, item)| Known {
                id: item.id,
                ring: ring.id.clone(),
                marks: marks(&salt, &item.attributes),
            })
            .collect();

        Ok(Self {
            salt: Bytes::of(&salt),
            rings: content.rings.iter().map(|ring| ring.id.clone()).collect(),
            usual: content.usual.clone(),
            known,
        })
    }

    pub fn with_all(&self, wanted: &Attributes) -> impl Iterator<Item = &Known> {
        let wanted = marks(self.salt.reveal(), wanted);

        self.known
            .iter()
            .filter(move |known| wanted.iter().all(|mark| known.marks.contains(mark)))
    }
}

fn marks(salt: &[u8], attributes: &Attributes) -> Vec<Bytes> {
    const LONG: usize = 16;

    attributes
        .iter()
        .map(|(name, value)| {
            let mut mark = Hmac::<Sha256>::new_from_slice(salt).expect("any length is taken");

            mark.update(&(name.len() as u64).to_le_bytes());
            mark.update(name.as_bytes());
            mark.update(value.as_bytes());
            Bytes::of(&mark.finalize().into_bytes()[..LONG])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Index;
    use crate::{
        content::{Content, USUAL},
        item::{Attributes, Item},
    };

    fn attributes<const MANY: usize>(told: [(&str, &str); MANY]) -> Attributes {
        told.map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into()
    }

    #[test]
    fn what_is_kept_is_found_without_being_opened_and_says_nothing_of_itself() {
        let mut content = Content::default();

        let id = content
            .keeps(
                USUAL,
                Item {
                    attributes: attributes([("server", "example.org"), ("user", "nora")]),
                    ..Item::default()
                },
                true,
                1,
            )
            .unwrap();
        let index = Index::of(&content).unwrap();
        let found = |wanted: &Attributes| {
            index
                .with_all(wanted)
                .map(|known| known.id)
                .collect::<Vec<_>>()
        };

        assert_eq!(found(&attributes([("user", "nora")])), [id]);
        assert_eq!(found(&Attributes::new()), [id]);
        assert_eq!(found(&attributes([("user", "ben")])), []);
        assert_eq!(found(&attributes([("usern", "ora")])), []);

        let told = serde_json::to_string(&index).unwrap();

        assert!(!told.contains("example") && !told.contains("nora"));
    }
}
