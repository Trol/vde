use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, FileTimes, Metadata, Permissions},
    io::{self, Read, Write},
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{PermissionsExt, symlink},
    },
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
pub(crate) const LONGEST_NAME: usize = 255;
const LONGEST_ENDING: usize = 32;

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
    let is_a_folder = fs::symlink_metadata(folder.join(name)).is_ok_and(|about| about.is_dir());

    numbered_names(name, is_a_folder, LONGEST_NAME)
        .map(|candidate| folder.join(candidate))
        .find(|path| !is_there(path))
        .unwrap_or_else(|| folder.join(name))
}

pub(crate) fn fitted_name(name: &OsStr, is_a_folder: bool, longest: usize) -> OsString {
    let bytes = name.as_bytes();

    if bytes.len() <= longest {
        return name.to_os_string();
    }

    let (stem, ending) = split_name(bytes, is_a_folder, longest);

    let kept = shortened(stem, longest.saturating_sub(ending.len()));
    let mut fitted = Vec::with_capacity(kept.len() + ending.len());

    fitted.extend_from_slice(kept);
    fitted.extend_from_slice(ending);
    OsString::from_vec(fitted)
}

pub(crate) fn numbered_names(
    name: &OsStr,
    is_a_folder: bool,
    longest: usize,
) -> impl Iterator<Item = OsString> {
    let (stem, ending) = split_name(name.as_bytes(), is_a_folder, longest);

    let (stem, ending) = (stem.to_vec(), ending.to_vec());

    (2_u32..).map(move |number| {
        let suffix = format!(" ({number})");
        let room = longest.saturating_sub(suffix.len() + ending.len());
        let kept = shortened(&stem, room);

        let mut built = Vec::with_capacity(kept.len() + suffix.len() + ending.len());

        built.extend_from_slice(kept);
        built.extend_from_slice(suffix.as_bytes());
        built.extend_from_slice(&ending);
        OsString::from_vec(built)
    })
}

fn split_name(bytes: &[u8], is_a_folder: bool, longest: usize) -> (&[u8], &[u8]) {
    const DOUBLE: &[u8] = b".tar.";

    if is_a_folder {
        return (bytes, &[]);
    }

    let most = LONGEST_ENDING.min(longest / 2);
    let fits = |at: &usize| *at > 0 && bytes.len() - *at <= most;
    let cut = bytes
        .windows(DOUBLE.len())
        .position(|part| part == DOUBLE)
        .filter(fits)
        .or_else(|| bytes.iter().rposition(|byte| *byte == b'.').filter(fits))
        .unwrap_or(bytes.len());

    (&bytes[..cut], &bytes[cut..])
}

fn shortened(bytes: &[u8], limit: usize) -> &[u8] {
    if bytes.len() <= limit {
        return bytes;
    }

    let mut kept = 0;

    for chunk in bytes.utf8_chunks() {
        let valid = chunk.valid();

        if kept + valid.len() > limit {
            let mut end = limit - kept;

            while !valid.is_char_boundary(end) {
                end -= 1;
            }

            return &bytes[..kept + end];
        }

        kept += valid.len();

        let invalid = chunk.invalid();

        if kept + invalid.len() > limit {
            return &bytes[..limit];
        }

        kept += invalid.len();
    }

    &bytes[..kept]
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

pub fn checked_name(name: &OsStr) -> Result<()> {
    let bytes = name.as_bytes();

    if bytes.is_empty()
        || bytes.contains(&b'/')
        || bytes.contains(&0)
        || matches!(bytes, b"." | b"..")
    {
        return Err(Error::NotAName {
            name: name.to_os_string(),
        });
    }

    if bytes.len() > LONGEST_NAME {
        return Err(Error::TooLong {
            name: name.to_os_string(),
        });
    }

    Ok(())
}

pub fn is_a_name(name: &OsStr) -> bool {
    checked_name(name).is_ok()
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsString,
        fs::{self, File},
        os::unix::ffi::{OsStrExt, OsStringExt},
    };

    use rustix::fs::{XattrFlags, fgetxattr, fsetxattr};

    use super::{Going, Keeps, another_name, brought};
    use crate::{held::Owner, scratch::Scratch};

    #[test]
    fn non_utf8_names_keep_their_bytes_when_doubled() {
        let scratch = Scratch::new("non-utf8-doubled");
        let name = OsString::from_vec(vec![b'a', 0xff, b'.', b't', b'a', b'r', b'.', b'g', b'z']);

        fs::write(scratch.at(".").join(&name), "x").unwrap();

        let doubled = another_name(&scratch.at("."), &name);

        assert_eq!(doubled.file_name().unwrap().as_bytes(), b"a\xff (2).tar.gz");
    }

    #[test]
    fn longest_names_shorten_the_stem_without_splitting_utf8_or_losing_the_ending() {
        let scratch = Scratch::new("long-doubled");

        let ascii = OsString::from(format!("{}.tar.gz", "a".repeat(248)));
        let two_byte = OsString::from(format!("{}a.txt", "é".repeat(125)));
        let three_byte = OsString::from(format!("{}ab.txt", "漢".repeat(83)));
        let long_ending = OsString::from(format!("1.{}", "b".repeat(253)));

        for (name, ending) in [
            (&ascii, ".tar.gz"),
            (&two_byte, ".txt"),
            (&three_byte, ".txt"),
            (&long_ending, ""),
        ] {
            assert_eq!(name.as_bytes().len(), 255);

            let path = scratch.at(".").join(name);

            fs::write(&path, "x").unwrap();

            let doubled = another_name(&scratch.at("."), name);
            let doubled_name = doubled.file_name().unwrap();
            let text = doubled_name.to_str().expect("valid UTF-8");

            assert!(doubled_name.as_bytes().len() <= 255);
            assert!(text.ends_with(&format!(" (2){ending}")), "{text}");

            fs::write(&doubled, "y").unwrap();
        }
    }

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
