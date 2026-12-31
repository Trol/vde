use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use parking_lot::Mutex;
use vde_vault::{Bytes, Sealing};
use zbus::{
    ObjectServer, OwnedObjectPath, OwnedVariant, Variant, connection::Builder, fdo, interface,
};

const ROOT: &str = "/org/freedesktop/secrets";
const USUAL: &str = "/org/freedesktop/secrets/aliases/default";

type Sent = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);
type Attributes = HashMap<String, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub label: String,
    pub attributes: Attributes,
    pub value: Vec<u8>,
}

#[derive(Default)]
struct Held {
    items: BTreeMap<u64, Stored>,
    last: u64,
    sealing: Sealing,
}

#[derive(Clone, Default)]
pub struct Shelf(Arc<Mutex<Held>>);

struct Service(Shelf);

struct Collection(Shelf);

struct Item(Shelf, u64);

impl Shelf {
    pub fn all(&self) -> Vec<Stored> {
        self.0.lock().items.values().cloned().collect()
    }

    pub fn served<'a>(&self, builder: Builder<'a>) -> Builder<'a> {
        builder
            .serve_at(ROOT, Service(self.clone()))
            .serve_at(USUAL, Collection(self.clone()))
    }

    fn adds(&self, stored: Stored, replaces: bool) -> (u64, bool) {
        let mut held = self.0.lock();

        let known = held
            .items
            .iter()
            .find(|(_, item)| replaces && item.attributes == stored.attributes)
            .map(|(number, _)| *number);
        let number = known.unwrap_or_else(|| {
            held.last += 1;
            held.last
        });

        held.items.insert(number, stored);
        (number, known.is_none())
    }
}

pub async fn keeps(shelf: &Shelf, server: &ObjectServer, stored: Stored, replaces: bool) -> u64 {
    let (number, is_new) = shelf.adds(stored, replaces);

    if is_new {
        server
            .at(path_of(number), Item(shelf.clone(), number))
            .await
            .expect("an object for the item");
    }

    number
}

fn path_of(number: u64) -> OwnedObjectPath {
    OwnedObjectPath::try_from(format!("{ROOT}/collection/usual/{number}")).expect("a path")
}

fn nowhere() -> OwnedObjectPath {
    OwnedObjectPath::try_from("/").expect("a path")
}

fn failed(why: impl ToString) -> fdo::Error {
    fdo::Error::Failed(why.to_string())
}

#[interface(name = "org.freedesktop.Secret.Service")]
impl Service {
    fn open_session(
        &self,
        _algorithm: String,
        input: OwnedVariant,
    ) -> fdo::Result<(OwnedVariant, OwnedObjectPath)> {
        let theirs = Vec::<u8>::try_from(input).map_err(failed)?;
        let (sealing, ours) = Sealing::agreed(&theirs)
            .map_err(failed)?
            .ok_or_else(|| failed("no public key"))?;
        let ours = OwnedVariant::try_from(Variant::from(ours)).map_err(failed)?;

        self.0.0.lock().sealing = sealing;
        Ok((ours, path_of(0)))
    }

    fn search_items(&self, wanted: Attributes) -> (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) {
        let found = self
            .0
            .0
            .lock()
            .items
            .iter()
            .filter(|(_, item)| {
                wanted
                    .iter()
                    .all(|(name, value)| item.attributes.get(name) == Some(value))
            })
            .map(|(number, _)| path_of(*number))
            .collect();

        (found, Vec::new())
    }
}

#[interface(name = "org.freedesktop.Secret.Collection")]
impl Collection {
    async fn create_item(
        &self,
        mut properties: HashMap<String, OwnedVariant>,
        secret: Sent,
        replace: bool,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> fdo::Result<(OwnedObjectPath, OwnedObjectPath)> {
        let mut told = |name: &str| {
            properties
                .remove(&format!("org.freedesktop.Secret.Item.{name}"))
                .ok_or_else(|| failed("a property is missing"))
        };

        let label = String::try_from(told("Label")?).map_err(failed)?;
        let attributes = Attributes::try_from(told("Attributes")?).map_err(failed)?;
        let value = self
            .0
            .0
            .lock()
            .sealing
            .receives(&secret.1, &secret.2)
            .ok_or_else(|| failed("not sealed"))?;

        let stored = Stored {
            label,
            attributes,
            value: value.reveal().to_vec(),
        };
        let number = keeps(&self.0, server, stored, replace).await;

        Ok((path_of(number), nowhere()))
    }
}

#[interface(name = "org.freedesktop.Secret.Item")]
impl Item {
    fn get_secret(&self, session: OwnedObjectPath) -> fdo::Result<(Sent,)> {
        let held = self.0.0.lock();
        let item = held.items.get(&self.1).ok_or_else(|| failed("gone"))?;

        let (begins, sent) = held
            .sealing
            .sends(&Bytes::of(&item.value))
            .map_err(failed)?;

        Ok(((session, begins, sent, "text/plain".to_owned()),))
    }

    fn delete(&self) -> OwnedObjectPath {
        self.0.0.lock().items.remove(&self.1);
        nowhere()
    }

    #[zbus(property)]
    fn attributes(&self) -> Attributes {
        self.0
            .0
            .lock()
            .items
            .get(&self.1)
            .map_or_else(Attributes::new, |item| item.attributes.clone())
    }
}
