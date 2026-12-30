use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, FileTimes, Metadata, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};

use parking_lot::Mutex;
use rustix::{
    fs::{
        CWD, OFlags, RenameFlags, XattrFlags, copy_file_range, fgetxattr, fgetxattr_query,
        flistxattr, flistxattr_query, fsetxattr, ioctl_ficlone, renameat_with,
    },
    io::Errno,
};
use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    held::{Held, Owner, opened, without_links_above},
};

const PART: &str = ".vde-part-";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Clash {
    KeepBoth,
    Replace,
    ReplaceForGood,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keeps {
    pub owner: Owner,
    pub everything: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Told {
    pub done: u64,
    pub whole: u64,
    pub name: String,
}

pub struct Going {
    is_stopped: AtomicBool,
    done: AtomicU64,
    whole: AtomicU64,
    name: Mutex<String>,
    said_at: Mutex<Instant>,
    says: Box<dyn Fn(Told) + Send + Sync>,
}

impl Going {
    pub fn new(says: impl Fn(Told) + Send + Sync + 'static) -> Self {
        Self {
            is_stopped: AtomicBool::new(false),
            done: AtomicU64::new(0),
            whole: AtomicU64::new(0),
            name: Mutex::default(),
            said_at: Mutex::new(Instant::now()),
            says: Box::new(says),
        }
    }

    pub fn stop(&self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.is_stopped.load(Ordering::Relaxed)
    }

    pub fn goes_on(&self) -> Result<()> {
        if self.is_stopped() {
            Err(Error::Stopped)
        } else {
            Ok(())
        }
    }

    pub fn expect(&self, bytes: u64) {
        self.whole.fetch_add(bytes, Ordering::Relaxed);
    }

    pub fn at(&self, name: &OsStr) {
        *self.name.lock() = name.to_string_lossy().into_owned();
        self.advance(0);
    }

    pub fn advance(&self, bytes: u64) {
        const EVERY: Duration = Duration::from_millis(120);

        self.done.fetch_add(bytes, Ordering::Relaxed);

        let mut said_at = self.said_at.lock();

        if said_at.elapsed() >= EVERY {
            *said_at = Instant::now();
            drop(said_at);
            (self.says)(Told {
                done: self.done.load(Ordering::Relaxed),
                whole: self.whole.load(Ordering::Relaxed),
                name: self.name.lock().clone(),
            });
        }
    }
}

pub fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

pub fn weight_of(path: &Path, going: &Going) -> u64 {
    let Ok(about) = fs::symlink_metadata(path) else {
        return 0;
    };

    if !about.is_dir() || going.is_stopped() {
        return about.len().max(1);
    }

    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| weight_of(&entry.path(), going))
        .sum::<u64>()
        + 1
}

pub fn another_name(folder: &Path, name: &OsStr) -> PathBuf {
    other_names(folder, name)
        .find(|path| !is_there(path))
        .unwrap_or_else(|| folder.join(name))
}

pub fn other_names(folder: &Path, name: &OsStr) -> impl Iterator<Item = PathBuf> {
    const DOUBLE: &str = ".tar.";

    let text = name.to_string_lossy();
    let is_a_folder = folder.join(name).is_dir();

    let cut = text
        .find(DOUBLE)
        .or_else(|| text.rfind('.'))
        .filter(|at| *at > 0 && !is_a_folder)
        .unwrap_or(text.len());
    let (stem, ending) = (text[..cut].to_owned(), text[cut..].to_owned());
    let folder = folder.to_path_buf();

    (2_u32..).map(move |number| folder.join(format!("{stem} ({number}){ending}")))
}

pub fn moved(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) if !is_there(to) => fs::rename(from, to),

        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => {
            Err(io::ErrorKind::AlreadyExists.into())
        }

        moved => moved.map_err(io::Error::from),
    }
}

pub fn brought(
    from: &Path,
    to: &Path,
    (overwrites, keeps): (bool, Keeps),
    going: &Going,
    failed: &mut Vec<Error>,
) -> Result<()> {
    let from = &without_links_above(from).map_err(|source| Error::read(from, source))?;
    let to = &without_links_above(to).map_err(|source| Error::written(to, source))?;
    let part = part_in(to.parent().unwrap_or(Path::new("/")));

    let brought = copied(from, &part, keeps, going, failed).and_then(|()| {
        if overwrites {
            fs::rename(&part, to)
        } else {
            moved(&part, to)
        }
        .map_err(|source| Error::written(to, source))
    });

    if brought.is_err() {
        let _ = gone(&part);
    }

    brought
}

fn copied(
    from: &Path,
    to: &Path,
    keeps: Keeps,
    going: &Going,
    failed: &mut Vec<Error>,
) -> Result<()> {
    going.goes_on()?;
    going.at(from.file_name().unwrap_or_default());

    let about = Held::new(from)
        .and_then(|held| held.about())
        .map_err(|source| Error::read(from, source))?;
    let kind = about.file_type();

    if kind.is_dir() {
        let source = opened(from, OFlags::RDONLY | OFlags::DIRECTORY)
            .map_err(|source| Error::read(from, source))?;
        let entries = Held::from(&source)
            .and_then(|held| held.entries())
            .map_err(|source| Error::read(from, source))?;

        fs::create_dir(to).map_err(|source| Error::written(to, source))?;
        going.advance(1);

        for entry in entries {
            let entry = entry.map_err(|source| Error::read(from, source))?;
            let name = entry.file_name();

            match copied(&from.join(&name), &to.join(&name), keeps, going, failed) {
                Err(error) if error.ends_it_all() => return Err(error),
                Err(error) => failed.push(error),
                Ok(()) => {}
            }
        }

        let into = opened(to, OFlags::RDONLY | OFlags::DIRECTORY)
            .map_err(|source| Error::written(to, source))?;

        dress(&source, &into, &about, keeps).map_err(|source| Error::written(to, source))?;

        let _ = keeps.owner.takes(to, &about);
        Ok(())
    } else if kind.is_symlink() {
        let aim = fs::read_link(from).map_err(|source| Error::read(from, source))?;

        symlink(aim, to).map_err(|source| Error::written(to, source))?;

        let _ = keeps.owner.takes(to, &about);

        going.advance(about.len().max(1));
        Ok(())
    } else if kind.is_file() {
        let poured = pour(from, to, &about, keeps, going);

        if poured.is_ok() {
            let _ = keeps.owner.takes(to, &about);
        } else {
            let _ = fs::remove_file(to);
        }

        poured
    } else {
        Err(Error::NotAFile {
            path: from.to_path_buf(),
        })
    }
}

pub fn gone(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn part_in(folder: &Path) -> PathBuf {
    static NUMBER: AtomicU64 = AtomicU64::new(0);

    let number = NUMBER.fetch_add(1, Ordering::Relaxed);

    folder.join(format!("{PART}{}-{number}", process::id()))
}

pub fn is_a_part(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(PART.as_bytes())
}

fn pour(from: &Path, to: &Path, about: &Metadata, keeps: Keeps, going: &Going) -> Result<()> {
    let mut source = opened(from, OFlags::RDONLY | OFlags::NONBLOCK)
        .map_err(|source| Error::read(from, source))?;
    let mut into = opened(to, OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL)
        .map_err(|source| Error::written(to, source))?;

    if ioctl_ficlone(&into, &source).is_ok() {
        going.advance(about.len().max(1));
    } else {
        pour_by_the_piece((from, &mut source), (to, &mut into), going)?;

        if about.len() == 0 {
            going.advance(1);
        }
    }

    dress(&source, &into, about, keeps).map_err(|source| Error::written(to, source))
}

fn pour_by_the_piece(
    (from, source): (&Path, &mut File),
    (to, into): (&Path, &mut File),
    going: &Going,
) -> Result<()> {
    const PIECE: usize = 8 << 20;
    const BY_HAND: usize = 1 << 20;

    let mut is_by_the_kernel = true;
    let mut held = Vec::new();

    loop {
        going.goes_on()?;

        let poured = if is_by_the_kernel {
            match copy_file_range(&*source, None, &*into, None, PIECE) {
                Err(Errno::XDEV | Errno::INVAL | Errno::NOSYS | Errno::NOTSUP | Errno::PERM) => {
                    is_by_the_kernel = false;
                    held.resize(BY_HAND, 0);
                    continue;
                }

                Err(Errno::INTR) => continue,
                poured => poured.map_err(|source| Error::written(to, source.into()))?,
            }
        } else {
            match source.read(&mut held) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(Error::read(from, error)),

                Ok(read) => {
                    into.write_all(&held[..read])
                        .map_err(|source| Error::written(to, source))?;
                    read
                }
            }
        };

        if poured == 0 && is_by_the_kernel && held.is_empty() {
            is_by_the_kernel = false;
            held.resize(BY_HAND, 0);
        } else if poured == 0 {
            return Ok(());
        }

        going.advance(poured as u64);
    }
}

fn dress(from: &File, to: &File, about: &Metadata, keeps: Keeps) -> io::Result<()> {
    const OF_A_FILE: u32 = 0o777;

    let mut times = FileTimes::new();

    if let Ok(changed) = about.modified() {
        times = times.set_modified(changed);
    }

    if let Ok(read) = about.accessed() {
        times = times.set_accessed(read);
    }

    let _ = to.set_permissions(Permissions::from_mode(
        about.permissions().mode() & OF_A_FILE,
    ));

    for name in names_of_attributes(from, keeps) {
        let kept =
            held_as(from, &name).and_then(|held| fsetxattr(to, &*name, &held, XattrFlags::empty()));

        match kept {
            Err(errno) if keeps.everything && is_a_loss(&name, errno) => return Err(errno.into()),
            _ => {}
        }
    }

    let _ = to.set_times(times);

    Ok(())
}

fn is_a_loss(name: &str, errno: Errno) -> bool {
    let is_of_the_machine = ["security.", "trusted."]
        .iter()
        .any(|kind| name.starts_with(kind));

    !is_of_the_machine && !matches!(errno, Errno::NOTSUP | Errno::NODATA)
}

fn held_as(file: &File, name: &str) -> rustix::io::Result<Vec<u8>> {
    let mut held = vec![0; fgetxattr_query(file, name)?];

    let length = fgetxattr(file, name, &mut held)?;

    held.truncate(length);
    Ok(held)
}

fn names_of_attributes(file: &File, keeps: Keeps) -> Vec<String> {
    const OF_THE_PERSON: &str = "user.";

    let mut held = match flistxattr_query(file) {
        Ok(length) => vec![0_u8; length],
        Err(_) => return Vec::new(),
    };

    match flistxattr(file, &mut held) {
        Ok(length) => held[..length]
            .split(|byte| *byte == 0)
            .filter_map(|name| std::str::from_utf8(name).ok())
            .filter(|name| !name.is_empty())
            .filter(|name| keeps.everything || name.starts_with(OF_THE_PERSON))
            .map(str::to_owned)
            .collect(),
        Err(_) => Vec::new(),
    }
}

pub fn is_a_name(name: &OsStr) -> bool {
    const LONGEST: usize = 255;

    let bytes = name.as_encoded_bytes();

    !bytes.is_empty()
        && bytes.len() <= LONGEST
        && !bytes.contains(&b'/')
        && !bytes.contains(&0)
        && ![OsString::from("."), OsString::from("..")].contains(&name.to_os_string())
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};

    use rustix::fs::{XattrFlags, fgetxattr, fsetxattr};

    use super::{Going, Keeps, brought};
    use crate::{held::Owner, scratch::Scratch};

    #[test]
    fn what_goes_to_another_drive_takes_the_rights_of_single_people_along() {
        const NAME: &str = "system.posix_acl_access";
        const SOMEONE_READS: [u8; 44] = [
            2, 0, 0, 0, 1, 0, 6, 0, 255, 255, 255, 255, 2, 0, 4, 0, 1, 0, 0, 0, 4, 0, 4, 0, 255,
            255, 255, 255, 16, 0, 4, 0, 255, 255, 255, 255, 32, 0, 0, 0, 255, 255, 255, 255,
        ];

        let scratch = Scratch::new("rights");
        let (from, to) = (scratch.at("from"), scratch.at("to"));

        fs::write(&from, "a").unwrap();

        let file = File::open(&from).unwrap();

        if fsetxattr(&file, NAME, &SOMEONE_READS, XattrFlags::empty()).is_err() {
            return;
        }

        let keeps = Keeps {
            owner: Owner::WhoeverCopies,
            everything: true,
        };

        brought(
            &from,
            &to,
            (false, keeps),
            &Going::new(|_| {}),
            &mut Vec::new(),
        )
        .unwrap();

        let mut held = [0; 44];

        assert_eq!(
            fgetxattr(File::open(to).unwrap(), NAME, &mut held),
            Ok(SOMEONE_READS.len())
        );
        assert_eq!(held, SOMEONE_READS);
    }
}
