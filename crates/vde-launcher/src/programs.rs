use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

use crate::{
    command::found,
    entry::{Entry, Kind, Person},
};

pub fn all() -> Vec<Entry> {
    let said = |name: &str| env::var(name).ok().filter(|value| !value.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(said)
        .unwrap_or_default();
    let desktops = said("XDG_CURRENT_DESKTOP").unwrap_or_default();

    let own = said("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(".local/share")));
    let shared = said("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());

    let folders: Vec<PathBuf> = own.into_iter().chain(env::split_paths(&shared)).collect();

    let mut entries = within(&folders, &Person::of(&locale, &desktops));

    entries.extend(beside_this_program());
    entries.sort_by_cached_key(|entry| entry.name.to_lowercase());
    entries
}

fn beside_this_program() -> impl Iterator<Item = Entry> {
    const OWN: [(&str, &str, &str, Kind); 2] = [
        ("vde-files", "Files", "File Manager", Kind::Files),
        (
            "vde-settings",
            "Settings",
            "Desktop Settings",
            Kind::Settings,
        ),
    ];

    let this = env::current_exe().unwrap_or_default();

    OWN.into_iter()
        .map(move |(program, name, about, kind)| (this.with_file_name(program), name, about, kind))
        .filter(|(program, ..)| program.is_file())
        .map(|(program, name, about, kind)| Entry {
            name: name.to_owned(),
            about: about.to_owned(),
            kind,
            command: format!("\"{}\"", program.display()),
            folder: None,
            needs: None,
            is_in_a_terminal: false,
        })
}

fn within(folders: &[PathBuf], person: &Person) -> Vec<Entry> {
    let mut files = BTreeMap::new();

    for folder in folders {
        find(&folder.join("applications"), "", &mut files);
    }

    files
        .into_values()
        .filter_map(|path| Entry::read(&fs::read_to_string(path).ok()?, person))
        .filter(|entry| {
            entry
                .needs
                .as_deref()
                .is_none_or(|program| found(program).is_some())
        })
        .collect()
}

fn find(folder: &Path, before: &str, files: &mut BTreeMap<String, PathBuf>) {
    let Ok(listed) = fs::read_dir(folder) else {
        return;
    };

    for file in listed.flatten() {
        let path = file.path();
        let name = format!("{before}{}", file.file_name().to_string_lossy());

        if file.file_type().is_ok_and(|kind| kind.is_dir()) {
            find(&path, &format!("{name}-"), files);
        } else if name.ends_with(".desktop") {
            files.entry(name).or_insert(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process};

    use super::within;
    use crate::entry::Person;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("vde-launcher-{name}-{}", process::id()));

            fs::create_dir_all(folder.join("applications/kit")).unwrap();
            Self(folder)
        }

        fn holds(&self, file: &str, name: &str, more: &str) {
            fs::write(
                self.0.join("applications").join(file),
                format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true\n{more}"),
            )
            .unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn what_the_person_has_wins_over_what_is_shared_and_may_hide_it() {
        let own = Folder::new("own");
        let shared = Folder::new("shared");

        shared.holds("a.desktop", "zebra", "");
        shared.holds("b.desktop", "Hidden by the person", "");
        shared.holds("c.desktop", "Broken", "TryExec=/no/such/program");
        shared.holds("kit/d.desktop", "Kit", "");
        shared.holds("notes.txt", "No program", "");
        own.holds("a.desktop", "Apple", "");
        own.holds("b.desktop", "b", "Hidden=true");
        own.holds("e.desktop", "mine", "");

        let folders = [own.0.clone(), shared.0.clone(), PathBuf::from("/no/such")];
        let mut names: Vec<String> = within(&folders, &Person::default())
            .into_iter()
            .map(|entry| entry.name)
            .collect();

        names.sort();

        assert_eq!(names, ["Apple", "Kit", "mine"]);
    }
}
