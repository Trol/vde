use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};

use crate::{
    command::found,
    entry::{Entry, Person},
    error::{Error, Result},
    folders::said,
};

const FOLDER: &str = "autostart";
const HIDDEN: &str = "Hidden";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beginner {
    pub entry: Entry,
    pub is_on: bool,
}

#[derive(Clone, Debug)]
pub struct Beginners {
    own: PathBuf,
    shared: Vec<PathBuf>,
}

impl Beginners {
    pub fn of_the_person() -> Option<Self> {
        let own = said("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(env::home_dir()?.join(".config")))?;
        let shared = said("XDG_CONFIG_DIRS").unwrap_or_else(|| "/etc/xdg".to_owned());

        Some(Self {
            own: own.join(FOLDER),
            shared: env::split_paths(&shared)
                .map(|folder| folder.join(FOLDER))
                .collect(),
        })
    }

    pub fn in_folders(own: PathBuf, shared: Vec<PathBuf>) -> Self {
        Self { own, shared }
    }

    pub fn all(&self) -> Vec<Beginner> {
        self.for_the(&Person::here())
    }

    fn for_the(&self, person: &Person) -> Vec<Beginner> {
        let mut files: BTreeMap<String, String> = BTreeMap::new();

        for folder in self.shared.iter().rev().chain([&self.own]) {
            for file in fs::read_dir(folder).into_iter().flatten().flatten() {
                let name = file.file_name().to_string_lossy().into_owned();

                if let Some(id) = name.strip_suffix(".desktop")
                    && let Ok(text) = fs::read_to_string(file.path())
                {
                    files.insert(id.to_owned(), text);
                }
            }
        }

        let mut all: Vec<Beginner> = files
            .into_iter()
            .filter_map(|(id, text)| {
                let is_on = !is_put_away(&text);
                let told = if is_on {
                    text
                } else {
                    self.told_by_others(&id).unwrap_or(text)
                };
                let entry = Entry::told(&id, &told, person)?;
                let is_there = entry
                    .needs
                    .as_deref()
                    .is_none_or(|program| found(program).is_some());

                is_there.then_some(Beginner { entry, is_on })
            })
            .collect();

        all.sort_by_cached_key(|beginner| beginner.entry.name.to_lowercase());
        all
    }

    fn told_by_others(&self, id: &str) -> Option<String> {
        self.shared
            .iter()
            .find_map(|folder| fs::read_to_string(folder.join(format!("{id}.desktop"))).ok())
    }

    fn file_of(&self, id: &str) -> PathBuf {
        self.own.join(format!("{id}.desktop"))
    }

    pub fn add(&self, entry: &Entry) -> Result<()> {
        self.write(&self.file_of(&entry.id), &entry.written())
    }

    pub fn turn(&self, id: &str, is_on: bool) -> Result<()> {
        let file = self.file_of(id);
        let own = fs::read_to_string(&file).ok();
        let shared = self.told_by_others(id);

        match (own.or(shared), is_on) {
            (Some(text), _) => self.write(&file, &put_away(&text, !is_on)),
            (None, _) => Ok(()),
        }
    }

    pub fn can_be_taken_away(&self, id: &str) -> bool {
        self.told_by_others(id).is_none()
    }

    pub fn take_away(&self, id: &str) -> Result<()> {
        let file = self.file_of(id);

        match fs::remove_file(&file) {
            Err(source) if source.kind() != io::ErrorKind::NotFound => {
                Err(Error::NotKept { path: file, source })
            }

            _ => Ok(()),
        }
    }

    fn write(&self, file: &Path, text: &str) -> Result<()> {
        fs::create_dir_all(&self.own)
            .and_then(|()| fs::write(file, text))
            .map_err(|source| Error::NotKept {
                path: file.to_path_buf(),
                source,
            })
    }
}

fn is_put_away(text: &str) -> bool {
    lines_of_the_entry(text).any(|line| {
        line.split_once('=').is_some_and(|(key, value)| {
            matches!(
                (key.trim(), value.trim()),
                (HIDDEN, "true") | ("X-GNOME-Autostart-enabled", "false")
            )
        })
    })
}

fn put_away(text: &str, is_away: bool) -> String {
    const TELLS_OF_IT: [&str; 2] = [HIDDEN, "X-GNOME-Autostart-enabled"];

    let mut is_in_the_entry = false;
    let mut written = String::with_capacity(text.len());

    for line in text.lines() {
        let key = line.split_once('=').map_or("", |(key, _)| key.trim());

        if is_in_the_entry && TELLS_OF_IT.contains(&key) {
            continue;
        }

        written.push_str(line);
        written.push('\n');

        if line.trim_start().starts_with('[') {
            is_in_the_entry = line.trim() == "[Desktop Entry]";

            if is_in_the_entry && is_away {
                written.push_str("Hidden=true\n");
            }
        }
    }

    written
}

fn lines_of_the_entry(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process};

    use super::{Beginners, put_away};
    use crate::entry::{Entry, Person};

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str, shared: &[(&str, &str)]) -> (Folder, Beginners) {
        let folder = env::temp_dir().join(format!("vde-begins-{name}-{}", process::id()));
        let beginners = Beginners {
            own: folder.join("own"),
            shared: vec![folder.join("shared")],
        };

        fs::create_dir_all(folder.join("shared")).unwrap();

        for (id, more) in shared {
            let text = format!("[Desktop Entry]\nType=Application\nName={id}\nExec={id}\n{more}\n");

            fs::write(folder.join("shared").join(format!("{id}.desktop")), text).unwrap();
        }

        (Folder(folder), beginners)
    }

    fn shown(beginners: &Beginners) -> Vec<(String, bool)> {
        beginners
            .for_the(&Person::of("en_GB", "VDE"))
            .into_iter()
            .map(|beginner| (beginner.entry.id, beginner.is_on))
            .collect()
    }

    #[test]
    fn what_begins_is_for_this_desktop_and_may_be_seen_nowhere_else() {
        let (_folder, beginners) = folder(
            "which",
            &[
                ("mail", "NoDisplay=true"),
                ("plasma", "OnlyShowIn=KDE;"),
                ("gone", "TryExec=/no/such/program"),
                ("quiet", "X-GNOME-Autostart-enabled=false"),
            ],
        );

        assert_eq!(
            shown(&beginners),
            [("mail".to_owned(), true), ("quiet".to_owned(), false)]
        );
    }

    #[test]
    fn one_is_added_put_away_brought_back_and_taken_away() {
        let (_folder, beginners) = folder("turned", &[("mail", "Icon=mail")]);
        let chat = Entry::of_a_command("chat".to_owned(), "chat --quiet \"a b\"".to_owned());

        beginners.add(&chat).unwrap();
        beginners.turn("mail", false).unwrap();

        assert_eq!(
            shown(&beginners),
            [("chat".to_owned(), true), ("mail".to_owned(), false)]
        );

        let all = beginners.for_the(&Person::of("en_GB", "VDE"));

        assert_eq!(all[0].entry.command, "chat --quiet \"a b\"");
        assert_eq!(all[1].entry.icon.as_deref(), Some("mail"));

        beginners.turn("mail", true).unwrap();
        beginners.turn("chat", false).unwrap();

        assert_eq!(
            shown(&beginners),
            [("chat".to_owned(), false), ("mail".to_owned(), true)]
        );

        assert!(beginners.can_be_taken_away("chat") && !beginners.can_be_taken_away("mail"));

        beginners.take_away("chat").unwrap();

        assert_eq!(shown(&beginners), [("mail".to_owned(), true)]);
    }

    #[test]
    fn only_the_entry_itself_is_changed() {
        let text = "[Desktop Entry]\nHidden=false\nName=A\n[Desktop Action b]\nHidden=false\n";

        assert_eq!(
            put_away(text, true),
            "[Desktop Entry]\nHidden=true\nName=A\n[Desktop Action b]\nHidden=false\n"
        );
        assert_eq!(
            put_away(text, false),
            "[Desktop Entry]\nName=A\n[Desktop Action b]\nHidden=false\n"
        );
    }
}
