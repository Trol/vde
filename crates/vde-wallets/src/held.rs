use std::collections::BTreeMap;

use kwallet_parser::{Entry, EntryType};
use vde_vault::{Attributes, Bytes, Item};

use crate::attributes::{Known, Told};

const SCHEMA: &str = "xdg:schema";
const FOR_ALL_PROGRAMS: &str = "Secret Service";

struct Plain {
    value: Bytes,
    kind: &'static str,
    content: &'static str,
}

pub fn item_of(folder: &str, key: &str, entry: &Entry, told: &Told) -> Option<Item> {
    let Plain {
        value,
        kind,
        content,
    } = plain(entry)?;
    let Known {
        attributes,
        content: said,
    } = told.of(folder, key);

    let attributes = match built_on_chromium(folder, key) {
        Some(program) => found_by_chromium(&program),

        None if attributes.is_empty() => [("server", folder), ("user", key), ("type", kind)]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into(),

        None => attributes,
    };

    Some(Item {
        label: label_of(folder, key),
        schema: attributes.get(SCHEMA).cloned().unwrap_or_default(),
        attributes,
        value,
        content: said.unwrap_or_else(|| content.to_owned()),
        ..Item::default()
    })
}

fn plain(entry: &Entry) -> Option<Plain> {
    match entry.entry_type() {
        EntryType::Password => Some(Plain {
            value: Bytes::owned(entry.as_password().ok()?.into_bytes()),
            kind: "plaintext",
            content: "text/plain",
        }),

        EntryType::Map => {
            let sorted: BTreeMap<String, String> = entry.as_map().ok()?.into_iter().collect();

            Some(Plain {
                value: Bytes::owned(serde_json::to_vec(&sorted).ok()?),
                kind: "map",
                content: "application/json",
            })
        }

        EntryType::Stream => Some(Plain {
            value: Bytes::of(entry.as_stream()),
            kind: "binary",
            content: "application/octet-stream",
        }),

        EntryType::Unknown => None,
    }
}

fn built_on_chromium(folder: &str, key: &str) -> Option<String> {
    const BROWSERS: [&str; 3] = ["Brave", "Chrome", "Chromium"];

    let name = folder.strip_suffix(" Keys")?;
    let is_its_key = key.strip_suffix(" Safe Storage") == Some(name);

    is_its_key.then(|| {
        if BROWSERS.contains(&name) {
            name.to_lowercase()
        } else {
            name.to_owned()
        }
    })
}

fn found_by_chromium(program: &str) -> Attributes {
    const SCHEMA_OF_CHROMIUM: &str = "chrome_libsecret_os_crypt_password_v2";

    [(SCHEMA, SCHEMA_OF_CHROMIUM), ("application", program)]
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .into()
}

fn label_of(folder: &str, key: &str) -> String {
    let key = without_its_number(key);

    if folder == FOR_ALL_PROGRAMS || folder.is_empty() {
        key.to_owned()
    } else {
        format!("{folder}/{key}")
    }
}

fn without_its_number(key: &str) -> &str {
    key.strip_suffix('_')
        .and_then(|key| key.rsplit_once("__"))
        .filter(|(_, number)| {
            !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit())
        })
        .map_or(key, |(label, _)| label)
}

#[cfg(test)]
mod tests {
    use super::{built_on_chromium, found_by_chromium, label_of};

    #[test]
    fn a_label_is_freed_of_the_number_that_told_it_from_its_like() {
        for (folder, key, label) in [
            ("Secret Service", "Mail", "Mail"),
            ("Secret Service", "Mail__2_", "Mail"),
            ("Secret Service", "Mail__x_", "Mail__x_"),
            ("Secret Service", "Mail___", "Mail___"),
            ("Network Management", "home", "Network Management/home"),
            ("", "home", "home"),
        ] {
            assert_eq!(label_of(folder, key), label);
        }
    }

    #[test]
    fn what_is_built_on_chromium_finds_its_key_by_the_name_it_asks_with() {
        for (folder, key, program) in [
            ("Chrome Keys", "Chrome Safe Storage", Some("chrome")),
            ("Chromium Keys", "Chromium Safe Storage", Some("chromium")),
            ("Code Keys", "Code Safe Storage", Some("Code")),
            ("Code Keys", "Other Safe Storage", None),
            ("Passwords", "Code Safe Storage", None),
        ] {
            assert_eq!(built_on_chromium(folder, key).as_deref(), program);
        }

        let found = found_by_chromium("chrome");

        assert_eq!(found["application"], "chrome");
        assert_eq!(found["xdg:schema"], "chrome_libsecret_os_crypt_password_v2");
    }
}
