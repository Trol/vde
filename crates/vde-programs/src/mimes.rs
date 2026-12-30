use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use crate::folders::of_data;

pub const FOLDER: &str = "inode/directory";
const TEXT: &str = "text/plain";
const ANYTHING: &str = "application/octet-stream";

#[derive(Debug, Default)]
pub struct Mimes {
    names: HashMap<String, (u32, String)>,
    endings: HashMap<String, (u32, String)>,
    icons: HashMap<String, String>,
    parents: HashMap<String, Vec<String>>,
    aliases: HashMap<String, String>,
    folders: Vec<PathBuf>,
}

impl Mimes {
    pub fn load() -> Self {
        let folders: Vec<PathBuf> = of_data()
            .into_iter()
            .map(|folder| folder.join("mime"))
            .collect();

        Self::within(&folders)
    }

    fn within(folders: &[PathBuf]) -> Self {
        let mut mimes = Self {
            folders: folders.to_vec(),
            ..Self::default()
        };

        for folder in folders {
            let lines = |name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default();

            for line in lines("globs2").lines() {
                mimes.learn_a_glob(line);
            }

            for line in lines("generic-icons").lines() {
                if let Some((mime, icon)) = line.split_once(':') {
                    mimes
                        .icons
                        .entry(mime.to_owned())
                        .or_insert_with(|| icon.to_owned());
                }
            }

            for line in lines("subclasses").lines() {
                if let Some((mime, parent)) = line.split_once(' ') {
                    mimes
                        .parents
                        .entry(mime.to_owned())
                        .or_default()
                        .push(parent.to_owned());
                }
            }

            for line in lines("aliases").lines() {
                if let Some((alias, mime)) = line.split_once(' ') {
                    mimes.aliases.insert(alias.to_owned(), mime.to_owned());
                }
            }
        }

        mimes
    }

    fn learn_a_glob(&mut self, line: &str) {
        let mut parts = line.split(':');

        let (Some(weight), Some(mime), Some(glob)) = (
            parts.next().and_then(|weight| weight.parse::<u32>().ok()),
            parts.next(),
            parts.next(),
        ) else {
            return;
        };
        let (known, name) = match glob.strip_prefix('*') {
            Some(ending) => (&mut self.endings, ending),
            None => (&mut self.names, glob),
        };

        if name.is_empty() || name.contains(['*', '?', '[']) {
            return;
        }

        let known = known.entry(name.to_owned()).or_default();

        if weight > known.0 {
            *known = (weight, mime.to_owned());
        }
    }

    pub fn of_a_name(&self, name: &str) -> Option<&str> {
        let lower = name.to_lowercase();
        let whole = self.names.get(name).or_else(|| self.names.get(&lower));

        if let Some((_, mime)) = whole {
            return Some(mime);
        }

        [name, &lower].into_iter().find_map(|name| {
            name.char_indices()
                .filter(|(at, letter)| *letter == '.' || at + 1 == name.len())
                .find_map(|(at, _)| self.endings.get(&name[at..]))
                .map(|(_, mime)| mime.as_str())
        })
    }

    pub fn of_a_file(&self, path: &Path) -> String {
        if path.is_dir() {
            return FOLDER.to_owned();
        }

        let name = path.file_name().unwrap_or_default().to_string_lossy();

        self.of_a_name(&name).map_or_else(
            || {
                let mut start = Vec::new();

                let read = File::open(path)
                    .and_then(|file| file.take(512).read_to_end(&mut start))
                    .is_ok();

                if read {
                    of_what_it_holds(&start)
                } else {
                    ANYTHING
                }
                .to_owned()
            },
            str::to_owned,
        )
    }

    pub fn name_of(&self, mime: &str) -> String {
        self.folders
            .iter()
            .filter_map(|folder| fs::read_to_string(folder.join(format!("{mime}.xml"))).ok())
            .find_map(|text| {
                let start = text.find("<comment>")? + "<comment>".len();
                let name = text[start..].split('<').next()?;

                Some(name.replace("&amp;", "&"))
            })
            .map_or_else(
                || mime.to_owned(),
                |name| {
                    let mut letters = name.chars();

                    let first = letters.next().into_iter().flat_map(char::to_uppercase);

                    first.chain(letters.clone()).collect()
                },
            )
    }

    pub fn known_as<'a>(&'a self, mime: &'a str) -> &'a str {
        self.aliases.get(mime).map_or(mime, String::as_str)
    }

    pub fn icons_of(&self, mime: &str) -> Vec<String> {
        let own = mime.replace('/', "-");
        let kind = mime.split('/').next().unwrap_or_default();

        std::iter::once(own)
            .chain(self.icons.get(mime).cloned())
            .chain([format!("{kind}-x-generic"), "unknown".to_owned()])
            .collect()
    }

    pub fn lineage(&self, mime: &str) -> Vec<String> {
        let mut lineage = vec![self.known_as(mime).to_owned()];
        let mut at = 0;

        while let Some(mime) = lineage.get(at) {
            let parents = self.parents.get(mime).cloned().unwrap_or_default();

            for parent in parents {
                if !lineage.contains(&parent) {
                    lineage.push(parent);
                }
            }

            at += 1;
        }

        let is_text = lineage.iter().any(|mime| mime.starts_with("text/"));

        if is_text && !lineage.iter().any(|mime| mime == TEXT) {
            lineage.push(TEXT.to_owned());
        }

        lineage
    }
}

fn of_what_it_holds(start: &[u8]) -> &'static str {
    const KNOWN: [(&[u8], &str); 9] = [
        (b"\x7fELF", "application/x-executable"),
        (b"#!", "application/x-shellscript"),
        (b"\x89PNG", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"%PDF", "application/pdf"),
        (b"PK\x03\x04", "application/zip"),
        (b"\x1f\x8b", "application/gzip"),
        (b"GIF8", "image/gif"),
        (b"SQLite format 3", "application/vnd.sqlite3"),
    ];

    let is_text = match std::str::from_utf8(start) {
        Ok(text) => !text.contains('\0'),
        Err(error) => error.error_len().is_none() && !start.contains(&0),
    };

    KNOWN
        .into_iter()
        .find(|(mark, _)| start.starts_with(mark))
        .map_or(if is_text { TEXT } else { ANYTHING }, |(_, mime)| mime)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process, thread};

    use super::{Mimes, of_what_it_holds};

    fn mimes() -> Mimes {
        let folder = env::temp_dir().join(format!(
            "vde-mimes-{}-{:?}",
            process::id(),
            thread::current().id()
        ));

        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("globs2"),
            "# made up\n50:application/gzip:*.gz\n50:application/x-tar-gz:*.tar.gz\n\
             50:text/x-c++src:*.C:cs\n50:text/x-csrc:*.c\n50:text/x-makefile:makefile\n\
             10:text/plain:*.c\n50:application/x-trash:*~\n50:text/x-readme:readme*\n",
        )
        .unwrap();
        fs::write(folder.join("subclasses"), "text/x-c++src text/x-csrc\n").unwrap();
        fs::write(folder.join("aliases"), "text/x-c text/x-csrc\n").unwrap();
        fs::write(
            folder.join("generic-icons"),
            "application/gzip:package-x-generic\n",
        )
        .unwrap();

        let mimes = Mimes::within(std::slice::from_ref(&folder));

        fs::remove_dir_all(&folder).unwrap();
        mimes
    }

    #[test]
    fn a_file_is_known_by_the_longest_end_of_its_name() {
        let mimes = mimes();
        let of = |name| mimes.of_a_name(name);

        assert_eq!(of("a.gz"), Some("application/gzip"));
        assert_eq!(of("a.b.tar.gz"), Some("application/x-tar-gz"));
        assert_eq!(of("A.TAR.GZ"), Some("application/x-tar-gz"));
        assert_eq!(of("a.c"), Some("text/x-csrc"));
        assert_eq!(of("a.C"), Some("text/x-c++src"));
        assert_eq!(of("Makefile"), Some("text/x-makefile"));
        assert_eq!(of("notes~"), Some("application/x-trash"));
        assert_eq!(of("nothing"), None);
        assert_eq!(of(""), None);
    }

    #[test]
    fn a_kind_is_opened_by_what_opens_those_it_comes_from() {
        let mimes = mimes();

        assert_eq!(
            mimes.lineage("text/x-c++src"),
            ["text/x-c++src", "text/x-csrc", "text/plain"]
        );
        assert_eq!(mimes.lineage("text/x-c")[0], "text/x-csrc");
        assert_eq!(mimes.lineage("image/png"), ["image/png"]);
        assert_eq!(
            mimes.icons_of("application/gzip"),
            [
                "application-gzip",
                "package-x-generic",
                "application-x-generic",
                "unknown"
            ]
        );
    }

    #[test]
    fn a_file_without_an_end_is_known_by_what_it_holds() {
        assert_eq!(
            of_what_it_holds(b"#!/bin/sh\n"),
            "application/x-shellscript"
        );
        assert_eq!(of_what_it_holds("Grüße".as_bytes()), "text/plain");
        assert_eq!(of_what_it_holds(&"ü".as_bytes()[..1]), "text/plain");
        assert_eq!(of_what_it_holds(b"a\0b"), "application/octet-stream");
        assert_eq!(of_what_it_holds(b""), "text/plain");
    }
}
