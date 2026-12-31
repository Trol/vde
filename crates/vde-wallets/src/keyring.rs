use std::collections::BTreeMap;

use aes::Aes128;
use cbc::{
    Decryptor,
    cipher::{BlockModeDecrypt, KeyIvInit, block_padding::NoPadding},
};
use md5::Md5;
use sha2::{Digest, Sha256};
use vde_core::Secret;
use vde_vault::{Attributes, Bytes, Item};
use zeroize::Zeroizing;

use crate::error::{Error, Result};

const SCHEMA: &str = "xdg:schema";
const BLOCK: usize = 16;

#[derive(Debug, Default)]
pub struct Keyring {
    pub name: String,
    pub items: Vec<Item>,
}

struct Reader<'bytes>(&'bytes [u8]);

#[derive(Default)]
struct Group<'text> {
    name: &'text str,
    values: BTreeMap<&'text str, Zeroizing<String>>,
}

impl<'bytes> Reader<'bytes> {
    fn take(&mut self, count: usize) -> Result<&'bytes [u8]> {
        let (taken, left) = self.0.split_at_checked(count).ok_or(Error::CutShort)?;

        self.0 = left;
        Ok(taken)
    }

    fn array<const LONG: usize>(&mut self) -> Result<[u8; LONG]> {
        let (taken, left) = self.0.split_first_chunk().ok_or(Error::CutShort)?;

        self.0 = left;
        Ok(*taken)
    }

    fn number(&mut self) -> Result<u32> {
        self.array().map(u32::from_be_bytes)
    }

    fn time(&mut self) -> Result<u64> {
        self.array().map(u64::from_be_bytes)
    }

    fn bytes(&mut self) -> Result<Option<&'bytes [u8]>> {
        const NOTHING: u32 = u32::MAX;

        match self.number()? {
            NOTHING => Ok(None),
            long => self.take(long as usize).map(Some),
        }
    }

    fn text(&mut self) -> Result<String> {
        self.bytes()
            .map(|bytes| String::from_utf8_lossy(bytes.unwrap_or_default()).into_owned())
    }

    fn attributes(&mut self) -> Result<Attributes> {
        const TEXT: u32 = 0;
        const NUMBER: u32 = 1;

        let mut attributes = Attributes::new();

        for _ in 0..self.number()? {
            let name = self.text()?;
            let value = match self.number()? {
                TEXT => self.text()?,
                NUMBER => self.number()?.to_string(),
                kind => return Err(Error::OfAnUnknownKind { kind }),
            };

            attributes.insert(name, value);
        }

        Ok(attributes)
    }

    fn passes_over_the_hashes(&mut self) -> Result<Vec<u32>> {
        const NUMBER: u32 = 1;

        (0..self.number()?)
            .map(|_| {
                let _ = self.number()?;
                let kind = self.number()?;

                for _ in 0..self.number()? {
                    self.bytes()?;

                    if self.number()? == NUMBER {
                        self.number()?;
                    } else {
                        self.bytes()?;
                    }
                }

                Ok(kind)
            })
            .collect()
    }

    fn passes_over_who_may_read_it(&mut self) -> Result<()> {
        for _ in 0..self.number()? {
            self.number()?;

            for _ in 0..3 {
                self.bytes()?;
            }

            self.number()?;
        }

        Ok(())
    }

    fn item(&mut self, kind: u32) -> Result<Option<Item>> {
        const LEFT_FREE: usize = 16;

        let label = self.text()?;
        let value = Bytes::of(self.bytes()?.unwrap_or_default());
        let (made, changed) = (self.time()?, self.time()?);

        self.bytes()?;
        self.take(LEFT_FREE)?;

        let attributes = self.attributes()?;

        self.passes_over_who_may_read_it()?;
        Ok(item_of(
            kind,
            attributes,
            Item {
                label,
                value,
                made,
                changed,
                ..Item::default()
            },
        ))
    }
}

pub fn is_open_to_all(bytes: &[u8]) -> bool {
    bytes.trim_ascii_start().starts_with(b"[keyring]")
}

pub fn read(bytes: &[u8], password: &Secret) -> Result<Keyring> {
    if is_open_to_all(bytes) {
        read_openly(bytes)
    } else {
        read_with(bytes, password)
    }
}

fn read_with(bytes: &[u8], password: &Secret) -> Result<Keyring> {
    const BEGINS: &[u8] = b"GnomeKeyring\n\r\0\n";
    const KNOWN: [u8; 4] = [0; 4];
    const AFTER_THE_SALT: usize = 16;
    const MOST_ROUNDS: u32 = 20_000_000;

    let mut reader = Reader(bytes.strip_prefix(BEGINS).ok_or(Error::NotAKeyring)?);

    let written_as: [u8; 4] = reader.array()?;

    if written_as != KNOWN {
        return Err(Error::WrittenAnotherWay { written_as });
    }

    let name = reader.text()?;
    let (_made, _changed) = (reader.time()?, reader.time()?);
    let (_flags, _locks_after) = (reader.number()?, reader.number()?);
    let rounds = reader.number()?;
    let salt: [u8; 8] = reader.array()?;

    if rounds > MOST_ROUNDS {
        return Err(Error::TooManyRounds { rounds });
    }

    reader.take(AFTER_THE_SALT)?;

    let kinds = reader.passes_over_the_hashes()?;
    let long = reader.number()? as usize;
    let opened = opened(reader.take(long)?, password, &salt, rounds)?;
    let mut reader = Reader(&opened);

    let items = kinds
        .into_iter()
        .map(|kind| reader.item(kind))
        .filter_map(Result::transpose)
        .collect::<Result<_>>()?;

    Ok(Keyring { name, items })
}

fn opened(
    sealed: &[u8],
    password: &Secret,
    salt: &[u8; 8],
    rounds: u32,
) -> Result<Zeroizing<Vec<u8>>> {
    let mixed = Sha256::new()
        .chain_update(password.reveal().as_bytes())
        .chain_update(salt)
        .finalize();
    let made = Zeroizing::new((1..rounds).fold(<[u8; 32]>::from(mixed), |mixed, _| {
        Sha256::digest(mixed).into()
    }));
    let (key, begins) = made
        .split_first_chunk::<BLOCK>()
        .and_then(|(key, rest)| Some((key, rest.first_chunk::<BLOCK>()?)))
        .ok_or(Error::CutShort)?;

    let mut opened = Zeroizing::new(sealed.to_vec());

    Decryptor::<Aes128>::new(key.into(), begins.into())
        .decrypt_padded::<NoPadding>(&mut opened)
        .map_err(|_| Error::CutShort)?;

    let (sum, held) = opened.split_first_chunk::<BLOCK>().ok_or(Error::CutShort)?;

    if <[u8; BLOCK]>::from(Md5::digest(held)) != *sum {
        return Err(Error::NotThePassword);
    }

    Ok(Zeroizing::new(held.to_vec()))
}

fn item_of(kind: u32, mut attributes: Attributes, item: Item) -> Option<Item> {
    const OF_A_PLACE: u32 = 1;
    const NOTE: u32 = 2;
    const LAST_THAT_HOLDS_A_SECRET: u32 = 2;
    const KEPT_FOR_ITSELF: &str = "gkr:compat:";

    if kind > LAST_THAT_HOLDS_A_SECRET {
        return None;
    }

    attributes.retain(|name, _| !name.starts_with(KEPT_FOR_ITSELF));

    let schema = match kind {
        OF_A_PLACE => Some("org.gnome.keyring.NetworkPassword"),
        NOTE => Some("org.gnome.keyring.Note"),
        _ => None,
    };

    if let Some(schema) = schema {
        attributes
            .entry(SCHEMA.to_owned())
            .or_insert_with(|| schema.to_owned());
    }

    Some(Item {
        schema: attributes.get(SCHEMA).cloned().unwrap_or_default(),
        content: if item.value.as_text().is_some() {
            "text/plain"
        } else {
            "application/octet-stream"
        }
        .to_owned(),
        attributes,
        ..item
    })
}

fn read_openly(bytes: &[u8]) -> Result<Keyring> {
    let text = str::from_utf8(bytes).map_err(|_| Error::NotAKeyring)?;
    let groups = groups_in(text);
    let said = |group: &Group<'_>, key: &str| {
        group
            .values
            .get(key)
            .map(|value| unescaped(value))
            .unwrap_or_default()
    };

    let mut attributes: BTreeMap<&str, Attributes> = BTreeMap::new();

    for group in &groups {
        if let Some((item, _)) = group.name.split_once(":attribute") {
            attributes
                .entry(item)
                .or_default()
                .insert(said(group, "name"), said(group, "value"));
        }
    }

    let items = groups
        .iter()
        .filter(|group| group.name.parse::<u32>().is_ok())
        .filter_map(|group| {
            let number = |key| said(group, key).parse().unwrap_or_default();
            let value = match (
                group.values.get("secret"),
                group.values.get("binary-secret"),
            ) {
                (Some(secret), _) => Bytes::of(secret.as_bytes()),
                (None, Some(hex)) => Bytes::owned(out_of_hex(hex)?),
                (None, None) => Bytes::default(),
            };

            item_of(
                said(group, "item-type").parse().unwrap_or_default(),
                attributes.remove(group.name).unwrap_or_default(),
                Item {
                    label: said(group, "display-name"),
                    value,
                    made: number("ctime"),
                    changed: number("mtime"),
                    ..Item::default()
                },
            )
        })
        .collect();
    let name = groups
        .iter()
        .find(|group| group.name == "keyring")
        .map(|group| said(group, "display-name"))
        .unwrap_or_default();

    Ok(Keyring { name, items })
}

fn groups_in(text: &str) -> Vec<Group<'_>> {
    const KEYS: [&str; 6] = [
        "item-type",
        "display-name",
        "secret",
        "binary-secret",
        "mtime",
        "ctime",
    ];

    let mut groups: Vec<Group<'_>> = Vec::new();
    let mut goes_on_from = None;

    for line in text.split('\n') {
        let begins = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
            .filter(|name| {
                goes_on_from.is_none() || name.starts_with(|first: char| first.is_ascii_digit())
            });

        if let Some(name) = begins {
            goes_on_from = None;
            groups.push(Group {
                name,
                ..Group::default()
            });
            continue;
        }

        let Some(group) = groups.last_mut() else {
            continue;
        };
        let said = line
            .split_once('=')
            .filter(|(key, _)| goes_on_from.is_none() || KEYS.contains(key));

        match (said, goes_on_from) {
            (Some((key, value)), _) => {
                goes_on_from = (key == "secret").then_some(key);
                group.values.insert(key, Zeroizing::new(value.to_owned()));
            }

            (None, Some(key)) => {
                if let Some(value) = group.values.get_mut(key) {
                    value.push('\n');
                    value.push_str(line);
                }
            }

            (None, None) => {}
        }
    }

    groups
}

fn unescaped(value: &str) -> String {
    let mut written = String::with_capacity(value.len());
    let mut letters = value.chars();

    while let Some(letter) = letters.next() {
        written.push(match letter {
            '\\' => match letters.next() {
                Some('s') => ' ',
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some(other) => other,
                None => '\\',
            },
            letter => letter,
        });
    }

    written
}

fn out_of_hex(hex: &str) -> Option<Vec<u8>> {
    hex.as_bytes()
        .chunks(2)
        .map(|digits| u8::from_str_radix(str::from_utf8(digits).ok()?, 16).ok())
        .collect()
}
