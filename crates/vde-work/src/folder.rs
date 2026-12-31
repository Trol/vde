use std::{
    cmp::{Ordering, Reverse},
    collections::{BTreeMap, HashMap},
    env,
    ffi::{OsStr, OsString},
    fs::{self, Metadata},
    io,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use vde_config::{Files, Sorted};
use vde_programs::{FOLDER, Mimes};

use crate::{
    about::{Names, made_at},
    bin::{self, About, Bin},
    copying::is_a_part,
    error::{Error, Result},
    mounts::Mounts,
    said,
    sought::Sought,
    words,
};

pub const UNKNOWN: &str = "application/octet-stream";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Entry {
    pub name: OsString,
    pub shown: String,
    pub kind: String,
    pub size: u64,
    pub changed: i64,
    pub created: Option<i64>,
    pub mode: u32,
    pub owner: u32,
    pub is_folder: bool,
    pub is_hidden: bool,
    pub is_link: bool,
    pub is_broken: bool,
    sorted_as: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
enum Part {
    Dot,
    Number(u128, usize),
    Words(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Folder {
    #[serde(with = "said::path")]
    pub path: PathBuf,
    pub entries: Vec<Entry>,
    pub kinds: HashMap<String, String>,
    pub owners: Names,
    pub space: Option<Space>,
    #[serde(with = "said::maybe_path")]
    pub bin: Option<PathBuf>,
    pub is_far_away: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Space {
    pub free: u64,
    pub whole: u64,
}

impl Entry {
    pub fn new(name: OsString, about: Option<&Metadata>, is_link: bool, mimes: &Mimes) -> Self {
        const EXECUTABLE: u32 = 0o111;

        let shown = name.to_string_lossy().into_owned();
        let is_folder = about.is_some_and(Metadata::is_dir);
        let can_be_run = about.is_some_and(|about| about.permissions().mode() & EXECUTABLE != 0);

        let kind = if is_folder {
            FOLDER
        } else {
            mimes.of_a_name(&shown).unwrap_or(if can_be_run {
                "application/x-executable"
            } else {
                UNKNOWN
            })
        };

        Self {
            kind: kind.to_owned(),
            size: about.map_or(0, Metadata::len),
            changed: about.map_or(0, Metadata::mtime),
            created: about.and_then(made_at),
            mode: about.map_or(0, |about| about.permissions().mode() & 0o7777),
            owner: about.map_or(0, Metadata::uid),
            is_folder,
            is_hidden: shown.starts_with('.') || shown.ends_with('~'),
            is_link,
            is_broken: about.is_none(),
            sorted_as: parts_of(&shown),
            shown,
            name,
        }
    }

    pub(crate) fn unasked(name: OsString, mimes: &Mimes) -> Self {
        Self {
            kind: FOLDER.to_owned(),
            is_folder: true,
            is_broken: false,
            ..Self::new(name, None, false, mimes)
        }
    }

    fn unasked_link(name: OsString, mimes: &Mimes) -> Self {
        let mut link = Self {
            is_broken: false,
            ..Self::new(name, None, true, mimes)
        };

        if link.kind == UNKNOWN {
            FOLDER.clone_into(&mut link.kind);
            link.is_folder = true;
        }

        link
    }

    pub fn has_no_details(&self) -> bool {
        self.is_folder && self.mode == 0 && self.changed == 0 && self.created.is_none()
    }

    fn is_in_the_bin(&mut self, about: About) {
        self.shown = name_of(&about.was_at);
        self.sorted_as = parts_of(&self.shown);
        self.is_hidden = false;
        self.changed = about.since.unwrap_or(self.changed);
    }

    fn against(&self, other: &Self, by: &Files, ranks: (u32, u32)) -> Ordering {
        let named = || {
            self.sorted_as
                .cmp(&other.sorted_as)
                .then_with(|| self.name.cmp(&other.name))
        };
        let weighs = |entry: &Self| if entry.is_folder { 0 } else { entry.size };

        let order = match by.sorted {
            Sorted::Name => named(),
            Sorted::Size => weighs(self).cmp(&weighs(other)).then_with(named),
            Sorted::Kind | Sorted::Owner => ranks.0.cmp(&ranks.1).then_with(named),
            Sorted::Changed => self.changed.cmp(&other.changed).then_with(named),
            Sorted::Created => self.created.cmp(&other.created).then_with(named),
            Sorted::Permissions => self.mode.cmp(&other.mode).then_with(named),
        };
        let order = if by.is_falling {
            order.reverse()
        } else {
            order
        };

        if by.puts_folders_first {
            Reverse(self.is_folder)
                .cmp(&Reverse(other.is_folder))
                .then(order)
        } else {
            order
        }
    }
}

impl Folder {
    pub fn read(path: PathBuf, mimes: &Mimes) -> Result<Self> {
        Self::read_with(path, mimes, &Bin::of_the_person())
    }

    pub(crate) fn read_with(path: PathBuf, mimes: &Mimes, bin: &Bin) -> Result<Self> {
        if !bin.files().as_os_str().is_empty() && path == bin.files() && !path.exists() {
            bin.prepare()?;
        }

        match entries_of(&path, mimes) {
            Ok(mut entries) => {
                if bin::holds(&path) {
                    for entry in &mut entries {
                        if let Some(about) = bin::about(&path.join(&entry.name)) {
                            entry.is_in_the_bin(about);
                        }
                    }
                }

                let mut kinds = HashMap::new();

                let owners = Names::in_the_file("/etc/passwd");

                for entry in &entries {
                    if !kinds.contains_key(&entry.kind) {
                        kinds.insert(entry.kind.clone(), mimes.name_of(&entry.kind));
                    }
                }

                Ok(Self {
                    space: Space::at(&path),
                    bin: path
                        .ancestors()
                        .find(|folder| bin::holds(folder))
                        .map(Path::to_path_buf),
                    is_far_away: is_far_away(&path),
                    path,
                    entries,
                    kinds,
                    owners,
                })
            }

            Err(source) => Err(Error::Read { path, source }),
        }
    }

    pub fn order(&self, by: &Files, sought: &str) -> Vec<usize> {
        let sought = Sought::of(sought);
        let mut order: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| by.shows_hidden || !entry.is_hidden)
            .filter(|(_, entry)| sought.is_in(&entry.shown))
            .map(|(at, _)| at)
            .collect();

        let ranks = self.ranks(by.sorted);
        let rank = |at: usize| ranks.get(at).copied().unwrap_or_default();

        order.sort_unstable_by(|one, other| {
            self.entries[*one].against(&self.entries[*other], by, (rank(*one), rank(*other)))
        });
        order
    }

    pub fn is_a_bin(&self) -> bool {
        self.bin.as_deref() == Some(self.path.as_path())
    }

    pub fn title(&self) -> String {
        self.title_of(&self.path)
    }

    pub fn title_of(&self, path: &Path) -> String {
        if self.bin.as_deref() == Some(path) {
            words::title_bin().to_owned()
        } else {
            title_of(path)
        }
    }

    pub fn kind_of(&self, entry: &Entry) -> &str {
        self.kinds.get(&entry.kind).map_or("", String::as_str)
    }

    fn ranks(&self, sorted: Sorted) -> Vec<u32> {
        let told: Vec<String> = match sorted {
            Sorted::Kind => self
                .entries
                .iter()
                .map(|entry| self.kind_of(entry).to_lowercase())
                .collect(),
            Sorted::Owner => self
                .entries
                .iter()
                .map(|entry| self.owners.of(entry.owner).to_lowercase())
                .collect(),
            _ => return Vec::new(),
        };
        let in_order: BTreeMap<&str, u32> = told
            .iter()
            .map(|told| (told.as_str(), 0))
            .collect::<BTreeMap<_, _>>()
            .into_keys()
            .zip(0..)
            .collect();

        told.iter()
            .map(|told| in_order.get(told.as_str()).copied().unwrap_or_default())
            .collect()
    }
}

pub fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub fn title_of(path: &Path) -> String {
    if bin::is_named_as_one(path) {
        words::title_bin().to_owned()
    } else if path.parent().is_none() {
        words::title_this_computer().to_owned()
    } else if env::home_dir().is_some_and(|home| home == path) {
        words::title_home().to_owned()
    } else {
        name_of(path)
    }
}

impl Space {
    pub fn at(path: &Path) -> Option<Self> {
        let about = rustix::fs::statvfs(path).ok()?;

        Some(Self {
            free: about.f_bavail * about.f_frsize,
            whole: about.f_blocks * about.f_frsize,
        })
    }

    pub fn full(&self) -> f32 {
        let taken = self.whole.saturating_sub(self.free);

        (taken as f64 / self.whole.max(1) as f64) as f32
    }
}

pub fn is_far_away(path: &Path) -> bool {
    const FAR: [i64; 7] = [
        0x6969,
        0xff53_4d42,
        0xfe53_4d42,
        0x517b,
        0x6573_5546,
        0x0102_1997,
        0x00c3_6400,
    ];

    rustix::fs::statfs(path).is_ok_and(|about| FAR.contains(&(about.f_type & 0xffff_ffff)))
}

fn entries_of(path: &Path, mimes: &Mimes) -> io::Result<Vec<Entry>> {
    entries_of_with(path, mimes, is_a_part, &Mounts::now())
}

fn entries_of_with(
    path: &Path,
    mimes: &Mimes,
    is_live_part: impl Fn(&OsStr) -> bool,
    mounts: &Mounts,
) -> io::Result<Vec<Entry>> {
    const MOST_LOOKED_INTO: usize = 400;

    let is_made_up = ["/proc", "/sys", "/dev"]
        .iter()
        .any(|root| path.starts_with(root));
    let unasked = mounts.that_may_not_answer_in(path);
    let may_ask = mounts.asked_from(path);
    let mut looked_into = 0;

    let entries = fs::read_dir(path)?
        .flatten()
        .filter(|entry| !is_live_part(&entry.file_name()))
        .map(|entry| {
            if unasked.contains(&entry.file_name()) {
                return Entry::unasked(entry.file_name(), mimes);
            }

            let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());

            if is_link && !may_ask(&entry.path()) {
                return Entry {
                    changed: entry.metadata().map_or(0, |about| about.mtime()),
                    ..Entry::unasked_link(entry.file_name(), mimes)
                };
            }

            let about = if is_link {
                fs::metadata(entry.path())
            } else {
                entry.metadata()
            };

            let about = about.ok();
            let changed = about
                .as_ref()
                .or(entry.metadata().ok().as_ref())
                .map(Metadata::mtime);
            let mut found = Entry::new(entry.file_name(), about.as_ref(), is_link, mimes);
            let holds_something = about.is_some_and(|about| about.is_file() && about.len() > 0);

            if found.kind == UNKNOWN
                && holds_something
                && !is_made_up
                && looked_into < MOST_LOOKED_INTO
            {
                looked_into += 1;
                found.kind = mimes.of_a_file(&entry.path());
            }

            found.changed = changed.unwrap_or_default();
            found
        })
        .collect();

    Ok(entries)
}

fn parts_of(name: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = name.trim_start_matches('.');

    while let Some(first) = rest.chars().next() {
        if first == '.' {
            parts.push(Part::Dot);
            rest = &rest[first.len_utf8()..];
            continue;
        }

        let is_a_number = first.is_ascii_digit();
        let end = rest
            .find(|letter: char| letter == '.' || letter.is_ascii_digit() != is_a_number)
            .unwrap_or(rest.len());
        let (part, after) = rest.split_at(end);

        parts.push(match part.parse() {
            Ok(number) if is_a_number => Part::Number(number, part.len()),
            _ => Part::Words(part.to_lowercase()),
        });
        rest = after;
    }

    parts
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap, ffi::OsStr, fs, os::unix::fs::symlink, path::PathBuf, process,
    };

    use vde_config::{Files, Sorted};
    use vde_programs::{FOLDER, Mimes};

    use super::{Entry, Folder, entries_of_with, title_of};
    use crate::{
        about::Names,
        bin::Bin,
        copying::{Clash, Going, is_a_part_of},
        mounts::Mounts,
        scratch::Scratch,
        work::{Way, Work},
    };

    #[test]
    fn a_share_mounted_inside_a_folder_is_shown_as_a_folder_without_being_asked() {
        let scratch = Scratch::new("share-inside");
        let dir = scratch.at("dir");
        let link = scratch.at("link");

        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("photos"), "not asked").unwrap();
        symlink(&dir, &link).unwrap();

        let table = format!(
            "22 1 0:20 / / rw - btrfs /dev/a rw\n50 22 0:44 / {} rw - cifs //box/photos rw\n",
            fs::canonicalize(&dir).unwrap().join("photos").display()
        );
        let read = |folder: &PathBuf, table: &str| {
            entries_of_with(folder, &Mimes::default(), |_| false, &Mounts::read(table))
                .unwrap()
                .remove(0)
        };

        let asked = read(&dir, "");

        assert!(!asked.is_folder && !asked.has_no_details());
        assert_eq!(asked.size, 9);

        for folder in [&dir, &link] {
            let share = read(folder, &table);

            assert!(share.is_folder && share.has_no_details());
            assert!(!share.is_broken && !share.is_link);
            assert_eq!((share.size, share.kind.as_str()), (0, FOLDER));
        }
    }

    #[test]
    fn a_link_onto_a_share_is_shown_without_asking_the_share_unless_the_folder_lies_there_too() {
        let scratch = Scratch::new("link-onto-share");
        let (dir, share) = (scratch.at("dir"), scratch.at("share"));

        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(share.join("photos.zip")).unwrap();
        fs::write(share.join("inside"), "not asked").unwrap();

        for folder in [&dir, &share] {
            symlink(share.join("inside"), folder.join("a link")).unwrap();
            symlink(share.join("photos.zip"), folder.join("a link.txt")).unwrap();
        }

        let table = format!(
            "22 1 0:20 / / rw - btrfs /dev/a rw\n50 22 0:44 / {} rw - cifs //box/photos rw\n",
            fs::canonicalize(&share).unwrap().display()
        );
        let read = |folder: &PathBuf, table: &str, name: &str| {
            entries_of_with(folder, &Mimes::load(), |_| false, &Mounts::read(table))
                .unwrap()
                .into_iter()
                .find(|entry| entry.name == name)
                .unwrap()
        };

        for (folder, table) in [(&dir, ""), (&share, &*table)] {
            let asked = read(folder, table, "a link");

            assert!(asked.is_link && !asked.is_folder && !asked.is_broken);
            assert_eq!(asked.size, 9);
        }

        let unasked = read(&dir, &table, "a link");

        assert!(unasked.is_link && unasked.is_folder && !unasked.is_broken);
        assert_eq!(unasked.size, 0);
        assert!(!read(&dir, &table, "a link.txt").is_folder);
    }

    #[test]
    fn a_leftover_of_a_dead_process_is_seen_hidden_deletable_and_copied() {
        let scratch = Scratch::new("dead-part");
        let dir = scratch.at("dir");
        let into = scratch.at("into");
        let dead = dir.join(".vde-part-4294967295-0");
        let dead_dir = dir.join(".vde-part-4294967295-1");

        fs::create_dir_all(&dead_dir).unwrap();
        fs::create_dir_all(&into).unwrap();
        fs::write(&dead, "half").unwrap();
        fs::write(dead_dir.join("inside.txt"), "part").unwrap();
        fs::write(dir.join("good.txt"), "ok").unwrap();

        let folder = Folder::read(dir.clone(), &Mimes::default()).unwrap();
        let seen = folder
            .entries
            .iter()
            .find(|entry| entry.name == ".vde-part-4294967295-0");

        assert!(seen.is_some());
        assert!(seen.unwrap().is_hidden);
        assert!(
            folder
                .entries
                .iter()
                .any(|entry| entry.name == ".vde-part-4294967295-1")
        );

        let bin = Bin::at(scratch.at("Trash"));
        let copied = Work::Bring {
            paths: vec![dir],
            into: into.clone(),
            way: Way::Copy,
            clash: Clash::KeepBoth,
        }
        .done_by(&bin, &Going::new(|_| {}));

        assert!(copied.failed.is_empty(), "{:?}", copied.failed);
        assert_eq!(fs::read_to_string(into.join("dir/good.txt")).unwrap(), "ok");
        assert_eq!(
            fs::read_to_string(into.join("dir/.vde-part-4294967295-0")).unwrap(),
            "half"
        );

        let deleted =
            Work::Delete(vec![dead.clone(), dead_dir.clone()]).done_by(&bin, &Going::new(|_| {}));

        assert!(deleted.failed.is_empty(), "{:?}", deleted.failed);
        assert!(!dead.exists());
        assert!(!dead_dir.exists());
    }

    #[test]
    fn what_is_read_says_in_which_bin_it_lies_so_that_nobody_has_to_look_again() {
        let scratch = Scratch::new("in-a-bin");
        let bin = scratch.at("Trash");

        fs::create_dir_all(bin.join("files/kept")).unwrap();
        fs::create_dir_all(bin.join("info")).unwrap();

        let read = |path| Folder::read(path, &Mimes::default()).unwrap();
        let (the_bin, inside) = (read(bin.join("files")), read(bin.join("files/kept")));

        assert!(the_bin.is_a_bin());
        assert_eq!(the_bin.title(), "Bin");
        assert!(!inside.is_a_bin());
        assert_eq!(inside.bin, Some(bin.join("files")));
        assert_eq!(inside.title_of(&bin.join("files")), "Bin");
        assert!(!read(scratch.at(".")).is_a_bin());
        assert_eq!(title_of(&bin.join("files")), "files");
        assert_eq!(title_of(&PathBuf::from("/mnt/a/.Trash-1000/files")), "Bin");
        assert_eq!(title_of(&PathBuf::from("/mnt/a/.Trash/1000/files")), "Bin");
    }

    #[test]
    fn a_part_of_a_living_process_is_hidden_while_a_dead_or_other_process_is_seen() {
        let scratch = Scratch::new("live-part");
        let dir = scratch.at("dir");
        let live_pid = process::id();
        let live_name = format!(".vde-part-{live_pid}-0");
        let dead_name = ".vde-part-4294967295-0";

        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(&live_name), "active").unwrap();
        fs::write(dir.join(dead_name), "stale").unwrap();
        fs::write(dir.join("normal.txt"), "ok").unwrap();

        let own_comm = fs::read_to_string(format!("/proc/{live_pid}/comm")).unwrap();
        let is_live = |name: &OsStr| {
            is_a_part_of(name, |pid| {
                fs::read_to_string(format!("/proc/{pid}/comm"))
                    .ok()
                    .is_some_and(|comm| comm == own_comm)
            })
        };
        let entries = entries_of_with(&dir, &Mimes::default(), is_live, &Mounts::read("")).unwrap();
        let names: Vec<String> = entries
            .iter()
            .map(|entry| entry.name.to_string_lossy().into_owned())
            .collect();

        assert!(!names.contains(&live_name));
        assert!(names.contains(&dead_name.to_owned()));
        assert!(names.contains(&"normal.txt".to_owned()));

        let real = Folder::read(dir, &Mimes::default()).unwrap();

        assert!(
            real.entries
                .iter()
                .any(|entry| entry.name == live_name.as_str())
        );
        assert!(real.entries.iter().any(|entry| entry.name == dead_name));
    }

    fn entry(name: &str, size: u64, is_folder: bool) -> Entry {
        Entry {
            size,
            is_folder,
            ..Entry::new(name.into(), None, false, &Mimes::default())
        }
    }

    fn sorted(by: &Files, sought: &str) -> Vec<String> {
        let folder = Folder {
            path: PathBuf::from("/"),
            entries: vec![
                entry("file 10", 1, false),
                entry("File 9", 5, false),
                entry(".hidden", 2, false),
                entry("zoo", 0, true),
                entry("a", 9, false),
            ],
            kinds: HashMap::new(),
            owners: Names::default(),
            space: None,
            bin: None,
            is_far_away: false,
        };

        folder
            .order(by, sought)
            .into_iter()
            .map(|at| folder.entries[at].shown.clone())
            .collect()
    }

    fn names_in_order(entries: Vec<Entry>, sorted: Sorted, kinds: &[(&str, &str)]) -> Vec<String> {
        let folder = Folder {
            entries,
            kinds: kinds
                .iter()
                .map(|(kind, name)| ((*kind).to_owned(), (*name).to_owned()))
                .collect(),
            ..Folder::default()
        };
        let by = Files {
            sorted,
            ..Files::default()
        };

        folder
            .order(&by, "")
            .into_iter()
            .map(|at| folder.entries[at].shown.clone())
            .collect()
    }

    #[test]
    fn a_name_comes_before_the_numbered_ones_and_two_before_ten() {
        let names = [
            "file10.txt",
            "file2.txt",
            "file.txt",
            "file (2).txt",
            "File3.txt",
        ];
        let entries = names.map(|name| entry(name, 0, false)).into();

        assert_eq!(
            names_in_order(entries, Sorted::Name, &[]),
            [
                "file.txt",
                "file2.txt",
                "File3.txt",
                "file10.txt",
                "file (2).txt"
            ]
        );
    }

    #[test]
    fn folders_of_any_weight_are_sorted_by_name_when_sorting_by_size() {
        let entries = vec![
            entry("b", 9000, true),
            entry("a", 100, true),
            entry("large", 5, false),
            entry("small", 2, false),
        ];

        assert_eq!(
            names_in_order(entries, Sorted::Size, &[]),
            ["a", "b", "small", "large"]
        );
    }

    #[test]
    fn kinds_are_sorted_by_what_they_are_called() {
        let of_kind = |name: &str, kind: &str| Entry {
            kind: kind.to_owned(),
            ..entry(name, 0, false)
        };
        let entries = vec![of_kind("one", "x/a"), of_kind("two", "x/b")];

        assert_eq!(
            names_in_order(entries, Sorted::Kind, &[("x/a", "Video"), ("x/b", "Audio")]),
            ["two", "one"]
        );
    }

    #[test]
    fn what_was_created_first_comes_first() {
        let created = |name: &str, created| Entry {
            created,
            ..entry(name, 0, false)
        };
        let entries = vec![created("a", Some(20)), created("b", Some(10))];

        assert_eq!(names_in_order(entries, Sorted::Created, &[]), ["b", "a"]);
    }

    #[test]
    fn numbers_in_names_are_sorted_as_numbers_and_folders_come_first() {
        assert_eq!(
            sorted(&Files::default(), ""),
            ["zoo", "a", "File 9", "file 10"]
        );
        assert_eq!(
            sorted(
                &Files {
                    sorted: Sorted::Size,
                    is_falling: true,
                    puts_folders_first: false,
                    shows_hidden: true,
                    ..Files::default()
                },
                ""
            ),
            ["a", "File 9", ".hidden", "file 10", "zoo"]
        );
    }

    #[test]
    fn what_is_sought_is_found_anywhere_in_a_name() {
        assert_eq!(sorted(&Files::default(), "FILE"), ["File 9", "file 10"]);
        assert_eq!(sorted(&Files::default(), "nothing"), Vec::<String>::new());
    }
}
