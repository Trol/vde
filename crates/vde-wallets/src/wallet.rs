use std::{
    fs, io,
    path::{Path, PathBuf},
};

use kwallet_parser::KWalletFile;
use vde_core::Secret;
use vde_vault::{Content, Ring, USUAL};

use crate::{
    aside::{Aside, read_whole},
    attributes::Told,
    error::{Error, Result},
    held::item_of,
};

const ENDS: &str = "kwl";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wallet {
    pub name: String,
    is_the_usual: bool,
    file: PathBuf,
}

impl Wallet {
    pub fn read(&self, password: &Secret, copied_into: &Path) -> Result<Content> {
        let aside = Aside::within(copied_into)?;
        let copy = aside.takes(&self.file, "wallet.kwl")?;
        let salt = self.file.with_extension("salt");

        if salt.exists() {
            aside.takes(&salt, "wallet.salt")?;
        }

        let told = self.told()?;
        let wallet = KWalletFile::open(copy, password.reveal().as_bytes())?;

        let mut items: Vec<_> = wallet
            .wallet()
            .iter()
            .flat_map(|(folder, held)| held.iter().map(move |(key, entry)| (folder, key, entry)))
            .filter_map(|(folder, key, entry)| item_of(folder, key, entry, &told))
            .collect();

        items.sort_by(|one, other| {
            (&one.label, &one.attributes).cmp(&(&other.label, &other.attributes))
        });

        let mut content = Content::default();

        content.rings = vec![Ring {
            id: if self.is_the_usual {
                USUAL.to_owned()
            } else {
                String::new()
            },
            label: if self.is_the_usual {
                String::new()
            } else {
                self.name.clone()
            },
            items,
            ..Ring::default()
        }];
        Ok(content)
    }

    fn told(&self) -> Result<Told> {
        let Some(encoded) = self.file.file_stem().and_then(|stem| stem.to_str()) else {
            return Ok(Told::default());
        };

        match read_whole(
            &self
                .file
                .with_file_name(format!("{encoded}_attributes.json")),
        ) {
            Ok(json) => Told::understood(&json),
            Err(Error::NotRead { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Ok(Told::default())
            }
            Err(error) => Err(error),
        }
    }
}

pub fn kept_in(folder: &Path) -> Vec<Wallet> {
    const USUALLY_CALLED: &str = "kdewallet";

    let Ok(listed) = fs::read_dir(folder) else {
        return Vec::new();
    };

    let mut wallets: Vec<Wallet> = listed
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|file| file.extension().is_some_and(|ends| ends == ENDS) && file.is_file())
        .filter_map(|file| {
            let name = decoded(file.file_stem()?.to_str()?);

            Some(Wallet {
                is_the_usual: name == USUALLY_CALLED,
                name,
                file,
            })
        })
        .collect();

    wallets.sort_by(|one, other| {
        (!one.is_the_usual, &one.name).cmp(&(!other.is_the_usual, &other.name))
    });

    if let [only] = &mut wallets[..] {
        only.is_the_usual = true;
    }

    wallets
}

fn decoded(name: &str) -> String {
    let mut bytes = Vec::with_capacity(name.len());
    let mut rest = name.as_bytes();

    while let Some((&first, after)) = rest.split_first() {
        let written = after
            .first_chunk::<2>()
            .filter(|_| first == b';')
            .and_then(|digits| str::from_utf8(digits).ok())
            .filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());

        match written {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }

            None => {
                bytes.push(first);
                rest = after;
            }
        }
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        path::{Path, PathBuf},
        process,
    };

    use vde_core::Secret;
    use vde_vault::{Content, Item, USUAL};

    use super::{Wallet, decoded, kept_in};
    use crate::error::Error;

    struct Folder(PathBuf);

    impl Folder {
        fn with_the_wallets(name: &str) -> Self {
            let folder =
                Self(env::temp_dir().join(format!("vde-wallets-{name}-{}", process::id())));

            fs::create_dir_all(&folder.0).unwrap();

            for made in fs::read_dir(made()).unwrap() {
                let made = made.unwrap();

                fs::copy(made.path(), folder.0.join(made.file_name())).unwrap();
            }

            folder
        }

        fn wallets(&self) -> Vec<Wallet> {
            kept_in(&self.0)
        }

        fn listed(&self) -> Vec<(PathBuf, Vec<u8>)> {
            let mut listed: Vec<_> = fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .map(|path| (path.clone(), fs::read(path).unwrap()))
                .collect();

            listed.sort();
            listed
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn made() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wallets")
    }

    fn only(content: &Content) -> &Item {
        let [item] = &content.rings[0].items[..] else {
            panic!("{:?}", content.rings);
        };

        item
    }

    #[test]
    fn wallets_are_listed_by_their_names_and_the_usual_one_goes_first() {
        let names: Vec<String> = kept_in(&made())
            .into_iter()
            .map(|wallet| wallet.name)
            .collect();

        assert_eq!(names, ["kdewallet", "Old one"]);
        assert_eq!(kept_in(Path::new("/nowhere/at/all")), []);
        assert_eq!(decoded("caf;C3;A9;2"), "café;2");
    }

    #[test]
    fn an_entry_without_attributes_is_found_by_where_it_lay() {
        let folder = Folder::with_the_wallets("plain");
        let before = folder.listed();
        let content = folder.wallets()[0]
            .read(&Secret::of("password"), &folder.0)
            .unwrap();
        let item = only(&content);

        assert_eq!(content.rings[0].id, USUAL);
        assert_eq!(item.label, "test2/help");
        assert_eq!(item.value.reveal(), b"ttttt");
        assert_eq!(item.attributes["server"], "test2");
        assert_eq!(item.attributes["user"], "help");
        assert_eq!(item.attributes["type"], "plaintext");
        assert_eq!(item.by, "");
        assert_eq!(folder.listed(), before);
    }

    #[test]
    fn an_entry_keeps_the_attributes_that_lie_beside_its_wallet() {
        let folder = Folder::with_the_wallets("attributes");

        fs::write(
            folder.0.join("kdewallet_attributes.json"),
            r#"{"test2/help":{"$fdo_mime_type":"text/x-own","attributes":{"xdg:schema":"org.example","id":"7"}}}"#,
        )
        .unwrap();

        let content = folder.wallets()[0]
            .read(&Secret::of("password"), &folder.0)
            .unwrap();
        let item = only(&content);

        assert_eq!(item.schema, "org.example");
        assert_eq!(item.content, "text/x-own");
        assert_eq!(item.attributes["id"], "7");
        assert!(!item.attributes.contains_key("server"));
    }

    #[test]
    fn an_older_wallet_goes_into_a_keyring_of_its_name() {
        let folder = Folder::with_the_wallets("older");
        let content = folder.wallets()[1]
            .read(&Secret::default(), &folder.0)
            .unwrap();
        let ring = &content.rings[0];
        let kept = ring
            .items
            .iter()
            .find(|item| item.label == "Passwords/abcdef")
            .unwrap();

        assert_eq!(ring.label, "Old one");
        assert_eq!(ring.items.len(), 3);
        assert_eq!(kept.value.reveal(), b"qwerty");
    }

    #[test]
    fn what_cannot_be_opened_says_why_and_leaves_no_copy() {
        let folder = Folder::with_the_wallets("refused");
        let [usual, old] = &folder.wallets()[..] else {
            panic!("two wallets were made");
        };

        for wallet in [usual, old] {
            assert!(matches!(
                wallet.read(&Secret::of("wrong"), &folder.0),
                Err(Error::NotThePassword)
            ));
        }

        fs::remove_file(folder.0.join("kdewallet.salt")).unwrap();

        assert!(matches!(
            usual.read(&Secret::of("password"), &folder.0),
            Err(Error::NoSalt)
        ));

        fs::write(folder.0.join("kdewallet.kwl"), [7; 100]).unwrap();

        assert!(matches!(
            usual.read(&Secret::of("password"), &folder.0),
            Err(Error::NotAWallet { .. })
        ));
        assert!(folder.listed().iter().all(|(path, _)| path.is_file()));
    }
}
