use std::{
    env, fs, io,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use crate::folder::name_of;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub name: String,
    pub icon: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub own: Vec<Place>,
    pub favourites: Vec<Place>,
}

impl Places {
    pub fn here() -> Self {
        let home = env::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let said = fs::read_to_string(of_settings().join("user-dirs.dirs")).unwrap_or_default();

        Self {
            own: own(&home, &said),
            favourites: favourites_in(&fs::read_to_string(bookmarks()).unwrap_or_default()),
        }
    }

    pub fn is_a_favourite(&self, path: &Path) -> bool {
        self.favourites.iter().any(|place| place.path == path)
    }

    pub fn keep(&mut self, path: &Path, is_kept: bool) -> io::Result<()> {
        self.favourites.retain(|place| place.path != path);

        if is_kept {
            self.favourites.push(Place {
                path: path.to_path_buf(),
                name: name_of(path),
                icon: "folder",
            });
        }

        let lines: String = self
            .favourites
            .iter()
            .map(|place| {
                let address = address_of(&place.path);

                if place.name == name_of(&place.path) {
                    format!("{address}\n")
                } else {
                    format!("{address} {}\n", place.name)
                }
            })
            .collect();
        let file = bookmarks();

        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }

        fs::write(file, lines)
    }
}

pub fn bin() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".local/share")))
        .unwrap_or_default()
        .join("Trash")
}

pub fn address_of(path: &Path) -> String {
    let mut address = "file://".to_owned();

    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~!$&'()*+,;=:@".contains(byte) {
            address.push(char::from(*byte));
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }

    address
}

pub fn path_of(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    let path = rest.get(rest.find('/')?..)?;
    let mut bytes = Vec::with_capacity(path.len());
    let mut left = path.as_bytes();

    while let Some((first, after)) = left.split_first() {
        let escaped = (*first == b'%')
            .then(|| std::str::from_utf8(after.get(..2)?).ok())
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());

        bytes.push(escaped.unwrap_or(*first));
        left = if escaped.is_some() {
            &after[2..]
        } else {
            after
        };
    }

    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

fn of_settings() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".config")))
        .unwrap_or_default()
}

fn bookmarks() -> PathBuf {
    of_settings().join("gtk-3.0/bookmarks")
}

fn own(home: &Path, said: &str) -> Vec<Place> {
    const KNOWN: [(&str, &str, &str); 7] = [
        ("XDG_DESKTOP_DIR", "Desktop", "user-desktop"),
        ("XDG_DOCUMENTS_DIR", "Documents", "folder-documents"),
        ("XDG_DOWNLOAD_DIR", "Downloads", "folder-download"),
        ("XDG_MUSIC_DIR", "Music", "folder-music"),
        ("XDG_PICTURES_DIR", "Pictures", "folder-pictures"),
        ("XDG_VIDEOS_DIR", "Videos", "folder-videos"),
        ("XDG_PUBLICSHARE_DIR", "Public", "folder-publicshare"),
    ];

    let place = |path: PathBuf, name: &str, icon| Place {
        path,
        name: name.to_owned(),
        icon,
    };
    let of_the_person = KNOWN.into_iter().filter_map(|(key, name, icon)| {
        let path = said
            .lines()
            .filter_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
            .map(|path| path.trim_matches('"'))
            .map(|path| match path.strip_prefix("$HOME") {
                Some(rest) => home.join(rest.trim_start_matches('/')),
                None => PathBuf::from(path),
            })
            .next_back()
            .unwrap_or_else(|| home.join(name));

        (path != home && path.is_dir()).then(|| place(path, name, icon))
    });

    std::iter::once(place(home.to_path_buf(), "Home", "user-home"))
        .chain(of_the_person)
        .chain([
            place(bin().join("files"), "Bin", "user-trash"),
            place(PathBuf::from("/"), "This computer", "computer"),
        ])
        .collect()
}

fn favourites_in(text: &str) -> Vec<Place> {
    text.lines()
        .filter_map(|line| {
            let (address, name) = line.split_once(' ').unwrap_or((line, ""));
            let path = path_of(address)?;

            Some(Place {
                name: if name.is_empty() {
                    name_of(&path)
                } else {
                    name.to_owned()
                },
                path,
                icon: "folder",
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{address_of, favourites_in, own, path_of};

    #[test]
    fn a_path_becomes_an_address_and_comes_back() {
        for (path, address) in [
            ("/a b/ü", "file:///a%20b/%C3%BC"),
            ("/50%", "file:///50%25"),
            ("/", "file:///"),
        ] {
            assert_eq!(address_of(Path::new(path)), address);
            assert_eq!(path_of(address), Some(PathBuf::from(path)));
        }

        assert_eq!(path_of("smb://host/share"), None);
        assert_eq!(path_of("file://host/a"), Some(PathBuf::from("/a")));
    }

    #[test]
    fn favourites_are_those_of_every_other_program() {
        let named: Vec<(String, PathBuf)> =
            favourites_in("file:///srv/a%20b\nfile:///srv/c Work\nsmb://host/x\n")
                .into_iter()
                .map(|place| (place.name, place.path))
                .collect();

        assert_eq!(
            named,
            [
                ("a b".to_owned(), PathBuf::from("/srv/a b")),
                ("Work".to_owned(), PathBuf::from("/srv/c"))
            ]
        );
    }

    #[test]
    fn folders_of_the_person_are_where_they_say_they_are() {
        let places = own(
            Path::new("/"),
            "# made up\nXDG_DOWNLOAD_DIR=\"/usr\"\nXDG_MUSIC_DIR=\"$HOME/etc\"\nXDG_VIDEOS_DIR=\"/none\"\n",
        );
        let of = |name: &str| {
            places
                .iter()
                .find(|place| place.name == name)
                .map(|place| place.path.clone())
        };

        assert_eq!(of("Home"), Some(PathBuf::from("/")));
        assert_eq!(of("Downloads"), Some(PathBuf::from("/usr")));
        assert_eq!(of("Music"), Some(PathBuf::from("/etc")));
        assert_eq!(of("Videos"), None);
    }
}
