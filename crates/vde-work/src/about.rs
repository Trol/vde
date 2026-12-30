use std::{
    collections::HashMap,
    fs::{self, Metadata},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use rustix::process::{getgroups, getuid};
use serde::{Deserialize, Serialize};

use crate::copying::Going;

const OF_A_BLOCK: u64 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Whose {
    Owner,
    Group,
    Others,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum May {
    Nothing,
    Read,
    Change,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Allowed {
    To(Whose, May),
    ToBeRun(bool),
    Group(u32),
    Owner(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weight {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub on_the_drive: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct One {
    pub path: PathBuf,
    pub is_folder: bool,
    pub points_to: Option<PathBuf>,
    pub mode: u32,
    pub owner: u32,
    pub group: u32,
    pub changed: i64,
    pub read: i64,
    pub made: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct About {
    pub all: Vec<One>,
    pub weight: Weight,
    pub is_counted: bool,
    pub people: Names,
    pub groups: Names,
    pub number: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Names(HashMap<u32, String>);

impl Whose {
    pub const ALL: [(&str, Self); 3] = [
        ("The owner may", Self::Owner),
        ("The group may", Self::Group),
        ("Everyone else may", Self::Others),
    ];

    const fn shift(self) -> u32 {
        match self {
            Self::Owner => 6,
            Self::Group => 3,
            Self::Others => 0,
        }
    }
}

impl May {
    pub const ALL: [Self; 3] = [Self::Nothing, Self::Read, Self::Change];
    const READ: u32 = 4;
    const WRITE: u32 = 2;
    const RUN: u32 = 1;

    pub const fn name(self, is_folder: bool) -> &'static str {
        match (self, is_folder) {
            (Self::Nothing, _) => "Nothing",
            (Self::Read, false) => "Read",
            (Self::Read, true) => "Look inside",
            (Self::Change, false) => "Read and write",
            (Self::Change, true) => "Change",
        }
    }

    pub const fn of(mode: u32, whose: Whose) -> Option<Self> {
        match (mode >> whose.shift()) & (Self::READ | Self::WRITE) {
            0 => Some(Self::Nothing),
            Self::READ => Some(Self::Read),
            6 => Some(Self::Change),
            _ => None,
        }
    }

    const fn bits(self, is_run: bool) -> u32 {
        let run = if is_run { Self::RUN } else { 0 };

        match self {
            Self::Nothing => 0,
            Self::Read => Self::READ | run,
            Self::Change => Self::READ | Self::WRITE | run,
        }
    }
}

impl Allowed {
    pub fn applied(self, mode: u32, is_folder: bool) -> u32 {
        const EVERY_RUN: u32 = 0o111;
        const OF_ONE: u32 = 0o7;

        match self {
            Self::To(whose, may) => {
                let is_run = is_folder || can_be_run(mode);
                let bits = may.bits(is_run) << whose.shift();

                mode & !(OF_ONE << whose.shift()) | bits
            }

            Self::ToBeRun(_) if is_folder => mode,
            Self::ToBeRun(true) => mode | (mode >> 2) & EVERY_RUN,
            Self::ToBeRun(false) => mode & !EVERY_RUN,
            Self::Group(_) | Self::Owner(_) => mode,
        }
    }
}

impl Names {
    pub fn in_the_file(path: &str) -> Self {
        Self::read(&fs::read_to_string(path).unwrap_or_default())
    }

    fn read(text: &str) -> Self {
        Self(
            text.lines()
                .filter_map(|line| {
                    let mut parts = line.split(':');

                    let name = parts.next()?;

                    Some((parts.nth(1)?.parse().ok()?, name.to_owned()))
                })
                .collect(),
        )
    }

    pub fn of(&self, number: u32) -> String {
        self.0
            .get(&number)
            .cloned()
            .unwrap_or_else(|| number.to_string())
    }
}

impl One {
    pub fn at(path: &Path) -> Option<Self> {
        let own = fs::symlink_metadata(path).ok()?;
        let points_to = own.is_symlink().then(|| fs::read_link(path).ok()).flatten();
        let about = fs::metadata(path).unwrap_or(own);

        Some(Self {
            path: path.to_path_buf(),
            is_folder: about.is_dir(),
            points_to,
            mode: about.permissions().mode() & 0o7777,
            owner: about.uid(),
            group: about.gid(),
            changed: about.mtime(),
            read: about.atime(),
            made: made_at(&about),
        })
    }

    pub fn is_theirs(&self) -> bool {
        let person = getuid();

        person.is_root() || self.owner == person.as_raw()
    }
}

impl About {
    pub fn of(paths: &[PathBuf], number: u64) -> Self {
        Self {
            all: paths.iter().filter_map(|path| One::at(path)).collect(),
            people: Names::in_the_file("/etc/passwd"),
            groups: Names::in_the_file("/etc/group"),
            number,
            ..Self::default()
        }
    }

    pub fn look_again(&mut self) {
        for one in &mut self.all {
            if let Some(now) = One::at(&one.path) {
                *one = now;
            }
        }
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.all.iter().map(|one| one.path.clone()).collect()
    }

    pub fn shared<T: PartialEq>(&self, of: impl Fn(&One) -> T) -> Option<T> {
        let first = of(self.all.first()?);

        self.all.iter().all(|one| of(one) == first).then_some(first)
    }

    pub fn are_theirs(&self) -> bool {
        self.all.iter().all(One::is_theirs)
    }

    pub fn people_to_choose(&self) -> Vec<(String, u32)> {
        const FIRST: u32 = 1000;
        const NOBODY: u32 = 65534;

        let mut people: Vec<(String, u32)> = self
            .people
            .0
            .iter()
            .filter(|(number, _)| **number == 0 || (FIRST..NOBODY).contains(*number))
            .map(|(number, name)| (name.clone(), *number))
            .collect();

        people.sort_by_key(|(_, number)| *number);
        people
    }

    pub fn groups_to_choose(&self) -> Vec<(String, u32)> {
        let mut groups: Vec<(String, u32)> = getgroups()
            .unwrap_or_default()
            .into_iter()
            .map(rustix::process::Gid::as_raw)
            .chain(self.shared(|one| one.group))
            .map(|group| (self.groups.of(group), group))
            .collect();

        groups.sort();
        groups.dedup();
        groups
    }
}

impl Weight {
    pub fn of(path: &Path, going: &Going, told: &mut impl FnMut(&Self)) -> Self {
        let mut weight = Self::default();
        let mut waiting = vec![path.to_path_buf()];

        while let Some(path) = waiting.pop() {
            let Ok(about) = fs::symlink_metadata(&path) else {
                continue;
            };

            if going.is_stopped() {
                break;
            }

            weight.on_the_drive += about.blocks() * OF_A_BLOCK;

            if about.is_dir() {
                weight.folders += 1;
                waiting.extend(
                    fs::read_dir(&path)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|entry| entry.path()),
                );
            } else {
                weight.files += 1;
                weight.bytes += about.len();
            }

            told(&weight);
        }

        weight
    }

    #[must_use]
    pub const fn and(self, other: &Self) -> Self {
        Self {
            files: self.files + other.files,
            folders: self.folders + other.folders,
            bytes: self.bytes + other.bytes,
            on_the_drive: self.on_the_drive + other.on_the_drive,
        }
    }
}

pub const fn can_be_run(mode: u32) -> bool {
    mode & 0o111 != 0
}

pub fn spelled(mode: u32) -> String {
    let letters: String = (0..9)
        .rev()
        .map(|bit| {
            if mode & (1 << bit) == 0 {
                '-'
            } else {
                ['x', 'w', 'r'][bit % 3]
            }
        })
        .collect();

    format!("{letters}, {mode:03o}")
}

fn made_at(about: &Metadata) -> Option<i64> {
    let since = about.created().ok()?.duration_since(UNIX_EPOCH).ok()?;

    i64::try_from(since.as_secs()).ok()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Allowed, May, Names, Weight, Whose, spelled};
    use crate::{copying::Going, scratch::Scratch};

    #[test]
    fn what_someone_may_is_changed_without_what_the_others_may() {
        let change = Allowed::To(Whose::Group, May::Change);

        assert_eq!(change.applied(0o644, false), 0o664);
        assert_eq!(change.applied(0o755, false), 0o775);
        assert_eq!(change.applied(0o755, true), 0o775);
        assert_eq!(
            Allowed::To(Whose::Others, May::Nothing).applied(0o4755, false),
            0o4750
        );
        assert_eq!(
            Allowed::To(Whose::Others, May::Read).applied(0o700, true),
            0o705
        );
        assert_eq!(May::of(0o640, Whose::Group), Some(May::Read));
        assert_eq!(May::of(0o620, Whose::Group), None);
    }

    #[test]
    fn a_file_is_run_by_those_who_may_read_it_and_a_folder_is_left_alone() {
        assert_eq!(Allowed::ToBeRun(true).applied(0o640, false), 0o750);
        assert_eq!(Allowed::ToBeRun(false).applied(0o755, false), 0o644);
        assert_eq!(Allowed::ToBeRun(false).applied(0o755, true), 0o755);
    }

    #[test]
    fn numbers_of_people_have_names_unless_nobody_knows_them() {
        let names = Names::read("root:x:0:0::/root:/bin/sh\n\nodd\nuser:x:1000:1000\n");

        assert_eq!(names.of(1000), "user");
        assert_eq!(names.of(7), "7");
        assert_eq!(spelled(0o754), "rwxr-xr--, 754");
    }

    #[test]
    fn a_folder_weighs_what_everything_in_it_does() {
        let scratch = Scratch::new("weight");

        fs::create_dir_all(scratch.at("a/b")).unwrap();
        fs::write(scratch.at("a/one"), "12345").unwrap();
        fs::write(scratch.at("a/b/two"), "123").unwrap();

        let weight = Weight::of(&scratch.at("a"), &Going::new(|_| {}), &mut |_| {});

        assert_eq!((weight.files, weight.folders, weight.bytes), (2, 2, 8));
    }
}
