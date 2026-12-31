use std::{
    collections::HashMap,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use zbus::{OwnedVariant, Variant};

use crate::{
    disk::Part,
    objects::{Said, path_in, path_of, taken},
};

const FSTAB: &str = "fstab";
const OPTIONS: &str = "opts";
const WAITS: &str = "noauto";

pub type Item = (String, Said);

#[derive(Clone, Debug, PartialEq)]
pub struct Begins {
    pub at: PathBuf,
    pub is_on: bool,
    item: Item,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Adds(Item),
    Replaces { old: Item, new: Item },
}

impl Begins {
    pub(crate) fn of(block: &Said) -> Option<Self> {
        let items: Vec<Item> = taken(block, "Configuration")?;
        let item = items.into_iter().find(|(kind, _)| kind == FSTAB)?;

        Some(Self {
            at: path_in(&item.1, "dir")?,
            is_on: !options_of(&item.1).iter().any(|option| option == WAITS),
            item,
        })
    }

    fn turned(&self, is_on: bool) -> Option<Change> {
        if self.is_on == is_on {
            return None;
        }

        let kept = options_of(&self.item.1)
            .into_iter()
            .filter(|option| option != WAITS);
        let options: Vec<String> = if is_on {
            kept.collect()
        } else {
            kept.chain([WAITS.to_owned()]).collect()
        };

        let mut new = self.item.clone();

        new.1
            .insert(OPTIONS.to_owned(), bytes(options.join(",").as_bytes()));

        Some(Change::Replaces {
            old: self.item.clone(),
            new,
        })
    }
}

pub fn change_of(part: &Part, is_on: bool) -> Option<Change> {
    match &part.begins {
        Some(begins) => begins.turned(is_on),
        None => is_on.then(|| Change::Adds(added(part))),
    }
}

fn added(part: &Part) -> Item {
    const HARMLESS: &str = "nosuid,nodev,nofail,x-gvfs-show";

    let name = part.called().unwrap_or(&part.uuid).replace('/', "-");
    let source = format!("UUID={}", part.uuid);
    let at = Path::new("/mnt").join(name);

    let said = HashMap::from([
        ("fsname".to_owned(), bytes(source.as_bytes())),
        ("dir".to_owned(), bytes(at.as_os_str().as_bytes())),
        ("type".to_owned(), bytes(b"auto")),
        (OPTIONS.to_owned(), bytes(HARMLESS.as_bytes())),
        ("freq".to_owned(), number(0)),
        ("passno".to_owned(), number(0)),
    ]);

    (FSTAB.to_owned(), said)
}

fn options_of(said: &Said) -> Vec<String> {
    taken::<Vec<u8>>(said, OPTIONS)
        .map(|bytes| {
            path_of(bytes)
                .to_string_lossy()
                .split(',')
                .filter(|option| !option.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn bytes(text: &[u8]) -> OwnedVariant {
    let ended: Vec<u8> = text.iter().copied().chain([0]).collect();

    owned(Variant::from(ended))
}

fn number(number: i32) -> OwnedVariant {
    owned(Variant::from(number))
}

fn owned(value: Variant<'_>) -> OwnedVariant {
    OwnedVariant::try_from(value).expect("a value without a file in it can be kept")
}
