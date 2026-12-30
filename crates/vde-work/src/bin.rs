use std::{
    env,
    ffi::OsStr,
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
};

use jiff::{ZonedDateTime, civil::DateTime, tz::TimeZone};
use rustix::process::getuid;
use serde::{Deserialize, Serialize};
use vde_core::{address_of, path_of};

use crate::{
    copying::{another_name, is_there, moved, other_names},
    error::{Error, Result},
    said,
};

const FILES: &str = "files";
const INFO: &str = "info";
const ONLY_THEIRS: u32 = 0o700;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bin {
    home: PathBuf,
    person: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Binned {
    #[serde(with = "said::path")]
    pub file: PathBuf,
    #[serde(with = "said::path")]
    pub was_at: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub was_at: PathBuf,
    pub since: Option<i64>,
}

impl Bin {
    pub fn of_the_person() -> Self {
        let home = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(env::home_dir()?.join(".local/share")))
            .unwrap_or_default()
            .join("Trash");

        Self::at(home)
    }

    pub fn at(home: PathBuf) -> Self {
        Self {
            home,
            person: getuid().as_raw(),
        }
    }

    pub fn files(&self) -> PathBuf {
        self.home.join(FILES)
    }

    pub fn prepare(&self) -> io::Result<()> {
        [FILES, INFO]
            .iter()
            .try_for_each(|part| make_a_folder(&self.home.join(part)))
    }

    pub fn take(&self, path: &Path) -> Result<Binned> {
        let refused = |source| Error::NotBinned {
            path: path.to_path_buf(),
            source,
        };
        let name = path
            .file_name()
            .ok_or_else(|| refused(io::ErrorKind::InvalidInput.into()))?;
        let (root, below) = self.root_for(path).map_err(refused)?;

        for part in [FILES, INFO] {
            make_a_folder(&root.join(part)).map_err(refused)?;
        }

        let (file, info) = self.claimed(&root, name, path, below).map_err(refused)?;

        if let Err(source) = moved(path, &file) {
            let _ = fs::remove_file(info);

            return Err(refused(source));
        }

        Ok(Binned {
            file,
            was_at: path.to_path_buf(),
        })
    }

    fn claimed(
        &self,
        root: &Path,
        name: &OsStr,
        path: &Path,
        below: Option<&Path>,
    ) -> io::Result<(PathBuf, PathBuf)> {
        let said = address_of(below.unwrap_or(path)).split_off("file://".len());
        let when = ZonedDateTime::now().strftime("%Y-%m-%dT%H:%M:%S");
        let text = format!("[Trash Info]\nPath={said}\nDeletionDate={when}\n");
        let files = root.join(FILES);

        for file in [files.join(name)]
            .into_iter()
            .chain(other_names(&files, name))
        {
            let info = info_of(&file);

            if is_there(&file) {
                continue;
            }

            match OpenOptions::new().write(true).create_new(true).open(&info) {
                Ok(mut opened) => {
                    opened.write_all(text.as_bytes())?;
                    return Ok((file, info));
                }

                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }

        Err(io::ErrorKind::AlreadyExists.into())
    }

    fn root_for<'a>(&self, path: &'a Path) -> io::Result<(PathBuf, Option<&'a Path>)> {
        const STICKY: u32 = 0o1000;

        let folder = path.parent().unwrap_or(path);
        let device = fs::symlink_metadata(path)?.dev();
        let of_home = self
            .home
            .ancestors()
            .find_map(|folder| fs::metadata(folder).ok())
            .map(|about| about.dev());

        if of_home == Some(device) {
            return Ok((self.home.clone(), None));
        }

        let top = folder
            .ancestors()
            .take_while(|folder| fs::metadata(folder).is_ok_and(|about| about.dev() == device))
            .last()
            .ok_or(io::ErrorKind::CrossesDevices)?;
        let below = path.strip_prefix(top).ok();
        let shared = top.join(".Trash");
        let is_shared = fs::symlink_metadata(&shared)
            .is_ok_and(|about| about.is_dir() && about.permissions().mode() & STICKY != 0);

        let own = if is_shared {
            shared.join(self.person.to_string())
        } else {
            top.join(format!(".Trash-{}", self.person))
        };

        make_a_folder(&own)?;
        Ok((own, below))
    }

    pub fn put_back(&self, binned: &Binned) -> Result<PathBuf> {
        let folder = binned.was_at.parent().unwrap_or(Path::new("/"));
        let refused = |source| Error::written(&binned.was_at, source);

        fs::create_dir_all(folder).map_err(refused)?;

        let to = if is_there(&binned.was_at) {
            another_name(folder, binned.was_at.file_name().unwrap_or_default())
        } else {
            binned.was_at.clone()
        };

        moved(&binned.file, &to).map_err(refused)?;

        let _ = fs::remove_file(info_of(&binned.file));

        Ok(to)
    }
}

pub fn holds(folder: &Path) -> bool {
    folder.ends_with(FILES)
        && folder
            .parent()
            .is_some_and(|root| root.join(INFO).is_dir() && is_a_root(root))
}

pub fn about(file: &Path) -> Option<About> {
    let text = fs::read_to_string(info_of(file)).ok()?;
    let said = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
    };
    let path = path_of(&format!(
        "file:///{}",
        said("Path")?.trim_start_matches('/')
    ))?;
    let is_whole = said("Path")?.starts_with('/');
    let root = file.parent()?.parent()?;

    let was_at = if is_whole {
        path
    } else {
        top_of(root)?.join(path.strip_prefix("/").ok()?)
    };
    let since = said("DeletionDate")
        .and_then(|when| when.parse::<DateTime>().ok())
        .and_then(|when| when.to_zoned_datetime(TimeZone::system()).ok())
        .map(|when| when.timestamp().as_second());

    Some(About { was_at, since })
}

pub fn forget(file: &Path) {
    let _ = fs::remove_file(info_of(file));
}

fn is_a_root(root: &Path) -> bool {
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    let above = root.parent().and_then(Path::file_name);

    name == "Trash" || name.starts_with(".Trash-") || above.is_some_and(|above| above == ".Trash")
}

fn top_of(root: &Path) -> Option<&Path> {
    let above = root.parent()?;

    if above.ends_with(".Trash") {
        above.parent()
    } else {
        Some(above)
    }
}

fn info_of(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();

    name.push(".trashinfo");
    file.parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new("/"))
        .join(INFO)
        .join(name)
}

fn make_a_folder(path: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(ONLY_THEIRS)
        .create(path)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Bin, about, holds};
    use crate::scratch::Scratch;

    #[test]
    fn what_is_put_in_the_bin_says_where_it_was_and_goes_back_there() {
        let scratch = Scratch::new("bin");
        let bin = Bin::at(scratch.at("Trash"));
        let file = scratch.at("a b.txt");

        for said in ["one", "two"] {
            fs::write(&file, said).unwrap();
            bin.take(&file).unwrap();
        }

        assert!(!file.exists());
        assert!(holds(&bin.files()));
        assert!(!holds(&scratch.at("files")));

        let second = bin.files().join("a b (2).txt");
        let known = about(&second).unwrap();

        assert_eq!(known.was_at, file);
        assert!(known.since.is_some());

        let binned = super::Binned {
            file: second.clone(),
            was_at: known.was_at,
        };

        fs::write(&file, "three").unwrap();

        assert_eq!(bin.put_back(&binned).unwrap(), scratch.at("a b (2).txt"));
        assert_eq!(
            fs::read_to_string(scratch.at("a b (2).txt")).unwrap(),
            "two"
        );
        assert_eq!(about(&second), None);
    }

    #[test]
    fn what_another_program_is_about_to_throw_away_keeps_its_note() {
        let scratch = Scratch::new("claimed");
        let bin = Bin::at(scratch.at("Trash"));

        bin.prepare().unwrap();
        fs::write(scratch.at("Trash/info/a.txt.trashinfo"), "of another").unwrap();
        fs::write(scratch.at("a.txt"), "a").unwrap();

        let binned = bin.take(&scratch.at("a.txt")).unwrap();

        assert_eq!(binned.file, scratch.at("Trash/files/a (2).txt"));
        assert_eq!(
            fs::read_to_string(scratch.at("Trash/info/a.txt.trashinfo")).unwrap(),
            "of another"
        );
    }
}
